//! Not ACE (V-layer-migrations): what becomes of the things a character holds that its world's
//! layers removed or renamed.
//!
//! A world of layers says, in a layer's `migrations.toml`, what a weenie characters may hold or a
//! spell they may know becomes when the layer takes it away, and the world's pack carries every
//! layer's, in lineage order (`empyrean_content::world_migrations`). Entering the world, a
//! character has every line it hasn't had applied, in order, to what it holds (its packs, what is
//! in them and what it wields) and to its spellbook, and is told of each change with its reason:
//!
//! - **a thing that becomes another** is made anew as that class, keeping its stack (up to the new
//!   class's most) and its enchantments, in the character's pack; a spell becomes the new spell, in
//!   the spellbook and on the spell bars;
//! - **a thing taken away** is destroyed, and its refund given in pyreals, for each one of a stack.
//! - **training changes** can refund Appraisal, change the specialization bonus, grant
//!   Salvaging or consolidate weapon skills and retire the original heritage grants.
//! - **rooms** can move with a dungeon or lead to a shared landing if they disappeared.
//!
//! The character keeps the layer it last entered and each line it has had ([`Had`]). A line is
//! known by its layer and the thing it is about, so it is applied once however the layer's file is
//! reordered or cut, and one added later to a layer the character has had still reaches it. What
//! such a line makes then follows the later lines the character has already had. A character with
//! nothing kept, from before this or copied in from another world, has every line applied: a line
//! only touches what the character holds.
//!
//! A saved position doesn't say which layer's rooms it is in, so a room's move applies only on the
//! way past its layer ([`move_positions`]).

mod training;

pub(crate) use training::retired;
pub use training::{consolidation_retires, replacement};

use std::collections::{BTreeMap, BTreeSet};
use std::panic::{catch_unwind, resume_unwind, AssertUnwindSafe};

use empyrean_content::world_migrations::{Held, LayerMigrations, Migration};
use empyrean_entity::enums::ChatMessageType;
use empyrean_entity::ObjectGuid;
use empyrean_store::models::shard::Character;
use empyrean_store::ShardHandle;
use serde::{Deserialize, Serialize};

use crate::world_objects::player_database::Unmigrated;
use crate::world_objects::world_object::WorldObject;
use crate::World;

fn obj(w: &World, g: ObjectGuid) -> &WorldObject {
    w.objects.get(g).expect("a live object")
}

fn obj_mut(w: &mut World, g: ObjectGuid) -> &mut WorldObject {
    w.objects.get_mut(g).expect("a live object")
}

fn character(w: &World, this: ObjectGuid) -> &Character {
    obj(w, this)
        .player
        .as_ref()
        .and_then(|p| p.player.character.as_ref())
        .expect("a player's character")
}

fn character_mut(w: &mut World, this: ObjectGuid) -> &mut Character {
    obj_mut(w, this)
        .player
        .as_mut()
        .and_then(|p| p.player.character.as_mut())
        .expect("a player's character")
}

fn name_of(w: &World, g: ObjectGuid, or: impl FnOnce() -> String) -> String {
    crate::dispatch::name::name(w, g).unwrap_or_else(or)
}

fn spell_name(w: &World, id: u32) -> String {
    crate::entity::spell_formula::spell_table(w)
        .spells
        .get(&id)
        .map_or_else(|| id.to_string(), |s| s.name.clone())
}

/// What one migration did to the character: the line it is told, and the pyreals it is owed.
struct Done {
    told: String,
    refund: u64,
}

/// What a character has had of its world's layers, as `Character::world_migrated` keeps it.
#[derive(Debug, Default, Serialize, Deserialize)]
struct Had {
    /// The layer of the world it last entered.
    at: Option<String>,
    /// The lines it has had, by layer: the thing each is about. Rooms aren't among them.
    lines: BTreeMap<String, BTreeSet<String>>,
}

impl Had {
    /// The record in `kept`. An earlier build kept only the layer's name.
    fn read(kept: Option<&str>) -> Self {
        let Some(kept) = kept else {
            return Self::default();
        };
        serde_json::from_str(kept).unwrap_or_else(|_| Self {
            at: Some(kept.to_owned()),
            lines: BTreeMap::new(),
        })
    }

    fn has(&self, layer: &LayerMigrations, m: &Migration) -> bool {
        self.lines
            .get(&layer.layer)
            .is_some_and(|l| l.contains(&m.item.to_string()))
    }

    fn add(&mut self, layer: &LayerMigrations, m: &Migration) {
        self.lines
            .entry(layer.layer.clone())
            .or_default()
            .insert(m.item.to_string());
    }

    /// Line `k` of layer `n` as it applies now: what it makes has the later lines the character has
    /// already had, which had none of it to change then.
    fn followed(&self, layers: &[LayerMigrations], n: usize, k: usize) -> Migration {
        let mut m = layers[n].migrations[k].clone();
        let rest = layers[n].migrations[k + 1..]
            .iter()
            .map(|next| (&layers[n], next));
        let later = layers[n + 1..]
            .iter()
            .flat_map(|l| l.migrations.iter().map(move |next| (l, next)));
        for (layer, next) in rest.chain(later) {
            if m.to != Some(next.item) {
                continue;
            }
            if !self.has(layer, next) {
                break;
            }
            m.to = next.to;
            m.refund_pyreals = next.refund_pyreals;
        }
        m
    }
}

/// Applies to the character `this`, entering the world, every line its world's pack carries that it
/// hasn't had, and keeps what it has now had. Before the character is sent itself, so its client is
/// sent what it holds afterwards.
///
/// The shard has the character and its things as they were or as they become, never a thing gone
/// with its refund still owed: what a login changes is one write. A character whose changes panic
/// or can't be written is disconnected as it was, to have them at a later login.
///
/// # Panics
/// When a change does, once the character is out of the world.
pub fn migrate_on_login(w: &mut World, this: ObjectGuid) {
    let layers = w.content.get_world_migrations();
    if layers.is_empty() {
        return;
    }
    let before = Unmigrated {
        biota: obj(w, this).biota.clone(),
        things: crate::world_objects::player_inventory::get_all_possessions(w, this),
    };
    let changed = catch_unwind(AssertUnwindSafe(|| {
        ShardHandle::together(w, |w| &w.shard, |w| migrate(w, this, &layers, &before))
    }));
    let told = match changed {
        Ok(told) => told,
        Err(panic) => {
            turn_away(w, this, before);
            resume_unwind(panic);
        }
    };
    for line in told {
        crate::world_objects::player::send_message(w, this, &line, ChatMessageType::Broadcast);
    }
}

/// [`migrate_on_login`]'s changes and their save; answers what the character is told.
fn migrate(
    w: &mut World,
    this: ObjectGuid,
    layers: &[LayerMigrations],
    before: &Unmigrated,
) -> Vec<String> {
    let kept = character(w, this).world_migrated.clone();
    let mut had = Had::read(kept.as_deref());
    let mut told = move_positions(w, this, layers, had.at.as_deref());
    let mut refund: u64 = 0;
    for (n, layer) in layers.iter().enumerate() {
        for (k, line) in layer.migrations.iter().enumerate() {
            if matches!(line.item, Held::Rooms(_)) || had.has(layer, line) {
                continue;
            }
            let m = had.followed(layers, n, k);
            if let (Held::Weenie(from), Some(Held::Weenie(to))) = (m.item, m.to) {
                if !possessions(w, this, from).is_empty()
                    && w.content.get_cached_weenie(to).is_none()
                {
                    // Not had, so a world that has the class still changes it.
                    log::error!("weenie {from} becomes weenie {to}, which this world doesn't have");
                    continue;
                }
            }
            had.add(layer, line);
            if m.to == Some(m.item) {
                continue;
            }
            if let Some(done) = apply(w, this, layer, &m) {
                refund = refund.saturating_add(done.refund);
                told.push(done.told);
            }
        }
    }
    if refund > 0 {
        give_pyreals(w, this, refund);
    }
    had.at = layers.last().map(|l| l.layer.clone());
    let now = serde_json::to_string(&had).expect("a record serializes");
    if told.is_empty() && kept.as_deref() == Some(now.as_str()) {
        return told;
    }
    character_mut(w, this).world_migrated = Some(now);
    obj_mut(w, this)
        .player
        .as_mut()
        .expect("a player")
        .player_database
        .character_changes_detected = true;
    crate::world_objects::player_database::save_player_to_database(w, this);
    let before = before.clone();
    w.shard.confirm(Box::new(move |w: &mut World, written| {
        if !written {
            give_up(w, this, before);
        }
    }));
    told
}

/// The shard doesn't have what the migrations made of the character: it is booted at its next
/// tick, as when any save fails, and nothing of it is saved until then.
fn give_up(w: &mut World, this: ObjectGuid, before: Unmigrated) {
    match w.objects.get_mut(this).and_then(|o| o.player.as_mut()) {
        Some(p) => {
            p.player_database.unmigrated = Some(Box::new(before));
            p.player_database.biota_save_failed = true;
        }
        None => put_back(w, this, before),
    }
}

/// Takes the character, half changed on its way in, out of the world with nothing of it saved, and
/// ends its session.
fn turn_away(w: &mut World, this: ObjectGuid, before: Unmigrated) {
    use crate::world_objects::{player, player_tick};
    let things = before.things.clone();
    give_up(w, this, before);
    let session = crate::managers::player_manager::player_session(w, this);
    player::finalize_logout(w, this);
    if let Some(session) = session {
        if let Some(s) = w.sessions.get_mut(session) {
            s.set_player(None);
        }
        w.net.set_player_active(session, false);
        player_tick::disconnect_unsaved(
            w,
            session,
            empyrean_net::enums::SessionTerminationReason::BiotaSaveFailed,
        );
    }
    player::release_logged_off_player(w, this);
    // What was on its way to becoming something else is in nobody's pack.
    for thing in things {
        w.objects.remove(thing);
    }
}

/// The logged-off character `this` as it was `before` its login's migrations. The shard still has
/// what they destroyed.
pub(crate) fn put_back(w: &mut World, this: ObjectGuid, before: Unmigrated) {
    crate::managers::guid_manager::keep_dynamic_guids(w, &before.things);
    if let Some(offline) = w.player_manager.offline_players.get_mut(&this.full()) {
        offline.biota = before.biota;
        offline.changes_detected = true;
    }
}

/// A saved place: its cell and the point in its block.
type Place = (u32, [f32; 3]);

/// Where `place` is after the moves of `layers`, one at most in each, and why.
fn walk(layers: &[LayerMigrations], mut place: Place) -> (Place, Vec<&str>) {
    let mut why = Vec::new();
    for layer in layers {
        let moved = layer.migrations.iter().find_map(|m| match (m.item, m.to) {
            (Held::Rooms(from), Some(Held::Rooms(to))) => from
                .relocate(to, place.0, place.1)
                .map(|p| (p, m.reason.as_str())),
            _ => None,
        });
        if let Some((to, reason)) = moved {
            place = to;
            why.push(reason);
        }
    }
    (place, why)
}

/// Whether the world has the room `cell`; every cell outdoors is there.
fn is_there(w: &World, cell: u32) -> bool {
    let Some(room) = (cell & 0xFFFF).checked_sub(0x100) else {
        return true;
    };
    w.dats
        .cell_dat()
        .read_from_dat::<empyrean_dat::file_types::LandblockInfo>(cell & 0xFFFF_0000 | 0xFFFE)
        .is_some_and(|info| room < info.num_cells)
}

/// Moves each saved position by the layers after `at`, the one the character last entered. A
/// position from before is in the rooms as that layer has them, so an earlier layer's move, added
/// since, would shift a place that is already right. It applies only to a position in a room the
/// world doesn't have, from the latest layer that leads to one it has. A character with no layer
/// kept, or one the pack doesn't carry, is taken to come from the world it enters.
fn move_positions(
    w: &mut World,
    this: ObjectGuid,
    layers: &[LayerMigrations],
    at: Option<&str>,
) -> Vec<String> {
    use empyrean_entity::enums::PositionType as Pt;
    use empyrean_entity::landblock_id::LandblockId;

    let mut told: Vec<String> = Vec::new();
    if character(w, this).total_logins <= 1 {
        return told;
    }
    let next = layers
        .iter()
        .position(|l| Some(l.layer.as_str()) == at)
        .map_or(layers.len(), |n| n + 1);
    for kind in [
        Pt::Location,
        Pt::Instantiation,
        Pt::Sanctuary,
        Pt::Home,
        Pt::LinkedPortalOne,
        Pt::LinkedPortalTwo,
        Pt::LastPortal,
        Pt::LinkedLifestone,
        Pt::Save1,
        Pt::Save2,
        Pt::Save3,
        Pt::Save4,
        Pt::Save5,
        Pt::Save6,
        Pt::Save7,
        Pt::Save8,
        Pt::Save9,
    ] {
        let Some(mut position) = obj(w, this).get_position(kind) else {
            continue;
        };
        let from = (
            position.cell(),
            [
                position.position_x,
                position.position_y,
                position.position_z,
            ],
        );
        let mut moved = walk(&layers[next..], from);
        if !is_there(w, moved.0 .0) {
            let found = (0..next)
                .rev()
                .map(|n| walk(&layers[n..], from))
                .find(|(to, why)| !why.is_empty() && is_there(w, to.0));
            moved = found.unwrap_or(moved);
        }
        let ((cell, [x, y, z]), why) = moved;
        if why.is_empty() {
            continue;
        }
        position.set_landblock_id(LandblockId::new(cell));
        position.position_x = x;
        position.position_y = y;
        position.position_z = z;
        obj_mut(w, this).set_position(kind, Some(position));
        for reason in why {
            if !told.iter().any(|t| t == reason) {
                told.push(reason.to_owned());
            }
        }
    }
    told
}

/// The weenies of `class` the character holds, packed or wielded.
fn possessions(w: &World, this: ObjectGuid, class: u32) -> Vec<ObjectGuid> {
    crate::world_objects::player_inventory::get_all_possessions(w, this)
        .into_iter()
        .filter(|&g| obj(w, g).weenie_class_id() == class)
        .collect()
}

/// One migration, applied to what the character holds; `None` when it holds none of it.
fn apply(w: &mut World, this: ObjectGuid, layer: &LayerMigrations, m: &Migration) -> Option<Done> {
    let done = match (m.item, m.to) {
        (Held::Weenie(class), to) => {
            let to = to.map(|t| match t {
                Held::Weenie(c) => c,
                _ => unreachable!("a migration's record keeps one kind"),
            });
            migrate_weenie(w, this, class, to, m)
        }
        (Held::Spell(id), to) => {
            let to = to.map(|t| match t {
                Held::Spell(s) => s,
                _ => unreachable!("a migration's record keeps one kind"),
            });
            migrate_spell(w, this, id, to, m)
        }
        (Held::Rooms(_), _) => None,
        _ => training::apply(w, this, m),
    }?;
    log::info!(
        "{}: {}: {} {}",
        character(w, this).name,
        layer.layer,
        m.item,
        match m.to {
            Some(to) => format!("became {to}"),
            None => format!("taken away, {} pyreals given", done.refund),
        }
    );
    Some(done)
}

/// Every weenie of `class` the character holds, packed or wielded, made anew as `to` or taken
/// away.
fn migrate_weenie(
    w: &mut World,
    this: ObjectGuid,
    class: u32,
    to: Option<u32>,
    m: &Migration,
) -> Option<Done> {
    use crate::world_objects::{container, creature_equipment, world_object};
    let held = possessions(w, this, class);
    let first = *held.first()?;
    let old_name = name_of(w, first, || format!("weenie {class}"));
    let mut new_name = None;
    let mut refund: u64 = 0;
    let mut changed = false;
    for item in held {
        let stack = obj(w, item).stack_size().unwrap_or(1).max(1);
        let enchantments = obj(w, item).biota.properties_enchantment_registry.clone();
        let wielded = obj(w, item).wielder_id().is_some();
        if wielded {
            creature_equipment::try_dequip_object(w, this, item);
        } else {
            container::try_remove_from_inventory(w, this, item, false);
        }
        if let Some(to) = to {
            let made =
                crate::factories::world_object_factory::create_new_world_object_by_wcid_in_world(
                    w, to,
                );
            let Some(made) = made else {
                log::error!("weenie {class} becomes weenie {to}, which this world doesn't have");
                container::try_add_to_inventory(w, this, item, 0, false, false);
                continue;
            };
            let g = made.guid;
            assert!(
                w.objects.insert(made).is_ok(),
                "a new dynamic guid 0x{:08X} is already live",
                g.full()
            );
            crate::world_objects::creature::post_insert(w, g);
            let o = obj_mut(w, g);
            let most = o.max_stack_size().map_or(1, i32::from);
            o.set_stack_size(Some(stack.min(most)));
            o.biota.properties_enchantment_registry = enchantments;
            o.wo.world_object_database.changes_detected = true;
            if !container::try_add_to_inventory(w, this, g, 0, false, false) {
                log::error!(
                    "{}: no room for its new weenie {to}",
                    character(w, this).name
                );
                world_object::destroy(w, g, true, false);
                container::try_add_to_inventory(w, this, item, 0, false, false);
                continue;
            }
            new_name.get_or_insert_with(|| name_of(w, g, || format!("weenie {to}")));
        } else {
            refund =
                refund.saturating_add(m.refund_pyreals.saturating_mul(stack.unsigned_abs().into()));
        }
        world_object::destroy(w, item, true, false);
        changed = true;
    }
    if !changed {
        return None;
    }
    Some(Done {
        told: told(&old_name, new_name.as_deref(), refund, &m.reason),
        refund,
    })
}

/// The spell `id` in the character's spellbook and on its spell bars, become `to` or taken away.
fn migrate_spell(
    w: &mut World,
    this: ObjectGuid,
    id: u32,
    to: Option<u32>,
    m: &Migration,
) -> Option<Done> {
    use crate::world_objects::player_spells;
    if !player_spells::remove_known_spell(w, this, id) {
        return None;
    }
    obj_mut(w, this).wo.world_object_database.changes_detected = true;
    let old_name = spell_name(w, id);
    if let Some(to) = to {
        player_spells::add_known_spell(w, this, to);
    }
    let ch = character_mut(w, this);
    let bars: Vec<u32> = ch
        .character_properties_spell_bar
        .iter()
        .filter(|e| e.spell_id == id)
        .map(|e| e.spell_bar_number)
        .collect();
    for bar in bars {
        let has_new = to.is_some_and(|to| {
            ch.character_properties_spell_bar
                .iter()
                .any(|e| e.spell_bar_number == bar && e.spell_id == to)
        });
        match to {
            Some(to) if !has_new => {
                for e in &mut ch.character_properties_spell_bar {
                    if e.spell_bar_number == bar && e.spell_id == id {
                        e.spell_id = to;
                    }
                }
            }
            _ => {
                ch.try_remove_spell_from_bar(bar.wrapping_sub(1), id);
            }
        }
    }
    let new_name = to.map(|to| spell_name(w, to));
    let refund = if to.is_none() { m.refund_pyreals } else { 0 };
    Some(Done {
        told: told(
            &format!("spell {old_name}"),
            new_name.as_deref(),
            refund,
            &m.reason,
        ),
        refund,
    })
}

/// The line the character is told of one change. A thing that keeps its name was only renumbered,
/// and why is nothing to a player.
fn told(old: &str, new: Option<&str>, refund: u64, reason: &str) -> String {
    match (new, refund) {
        (Some(new), _) if new == old.strip_prefix("spell ").unwrap_or(old) => {
            format!("Your {old} was updated.")
        }
        (Some(new), _) => format!("Your {old} is now {new}: {reason}"),
        (None, 0) => format!("Your {old} was taken away: {reason}"),
        (None, n) => format!("Your {old} was taken away, and you were given {n} pyreals: {reason}"),
    }
}

/// `amount` pyreals put in the character's pack, in as many stacks as they need.
fn give_pyreals(w: &mut World, this: ObjectGuid, amount: u64) {
    use crate::world_objects::{container, player_commerce, world_object};
    let amount = i32::try_from(amount).unwrap_or(i32::MAX);
    for stack in player_commerce::create_payout_coin_stacks(w, amount) {
        if !container::try_add_to_inventory(w, this, stack, 0, false, false) {
            log::error!("{}: no room for refunded pyreals", character(w, this).name);
            world_object::destroy(w, stack, true, false);
        }
    }
    player_commerce::update_coin_value(w, this, false);
}
