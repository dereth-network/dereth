//! Not ACE (V-layer-migrations): what becomes of the things a character holds that its world's
//! layers removed or renamed.
//!
//! A world of layers says, in a layer's `migrations.toml`, what a weenie characters may hold or a
//! spell they may know becomes when the layer takes it away, and the world's pack carries every
//! layer's that says any, in lineage order (`empyrean_content::world_migrations`). A character
//! records the last of those layers it has had (`Character::world_migrated`). Entering the world, it
//! has every later layer's applied once, in order, to what it holds (its packs, what is in them and
//! what it wields) and to its spellbook, and is told of each change with its reason:
//!
//! - **a thing that becomes another** is made anew as that class, keeping its stack (up to the new
//!   class's most) and its enchantments, in the character's pack; a spell becomes the new spell, in
//!   the spellbook and on the spell bars;
//! - **a thing taken away** is destroyed, and its refund given in pyreals, for each one of a stack.
//!
//! A character with no layer recorded, from before this or copied in from another world, has every
//! layer's applied: a migration only touches what the character holds. One whose recorded layer its
//! world's pack doesn't carry (a world served at an older layer, or another world's) has nothing
//! applied and keeps its record.

use empyrean_content::world_migrations::{Held, LayerMigrations, Migration};
use empyrean_entity::enums::ChatMessageType;
use empyrean_entity::ObjectGuid;
use empyrean_store::models::shard::Character;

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

/// Applies to the character `this`, entering the world, every layer's migrations its world's pack
/// carries after the last it has had, and records the newest. Before the character is sent itself,
/// so its client is sent what it holds afterwards.
pub fn migrate_on_login(w: &mut World, this: ObjectGuid) {
    let layers = w.content.get_world_migrations();
    let recorded = character(w, this).world_migrated.clone();
    let from = match &recorded {
        None => 0,
        Some(id) => match layers.iter().position(|l| &l.layer == id) {
            Some(n) => n + 1,
            None => {
                if !layers.is_empty() {
                    log::warn!(
                        "{}: migrated to layer {id}, which this world's pack doesn't carry; nothing applied",
                        character(w, this).name
                    );
                }
                return;
            }
        },
    };
    let Some(newest) = layers.last().map(|l| l.layer.clone()) else {
        return;
    };
    if from >= layers.len() {
        return;
    }
    let mut told = Vec::new();
    let mut refund: u64 = 0;
    for layer in &layers[from..] {
        for m in &layer.migrations {
            if let Some(done) = apply(w, this, layer, m) {
                refund = refund.saturating_add(done.refund);
                told.push(done.told);
            }
        }
    }
    if refund > 0 {
        give_pyreals(w, this, refund);
    }
    character_mut(w, this).world_migrated = Some(newest);
    obj_mut(w, this)
        .player
        .as_mut()
        .expect("a player")
        .player_database
        .character_changes_detected = true;
    // What it held is gone from the shard already: save what took its place, and the record, now.
    crate::world_objects::player_database::save_player_to_database(w, this);
    for line in told {
        crate::world_objects::player::send_message(w, this, &line, ChatMessageType::Broadcast);
    }
}

/// One migration, applied to what the character holds; `None` when it holds none of it.
fn apply(w: &mut World, this: ObjectGuid, layer: &LayerMigrations, m: &Migration) -> Option<Done> {
    let done = match (m.item, m.to) {
        (Held::Weenie(class), to) => {
            let to = to.map(|t| match t {
                Held::Weenie(c) => c,
                Held::Spell(_) => unreachable!("a migration's record keeps one kind"),
            });
            migrate_weenie(w, this, class, to, m)
        }
        (Held::Spell(id), to) => {
            let to = to.map(|t| match t {
                Held::Spell(s) => s,
                Held::Weenie(_) => unreachable!("a migration's record keeps one kind"),
            });
            migrate_spell(w, this, id, to, m)
        }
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
    use crate::world_objects::{container, creature_equipment, player_inventory, world_object};
    let held: Vec<ObjectGuid> = player_inventory::get_all_possessions(w, this)
        .into_iter()
        .filter(|&g| obj(w, g).weenie_class_id() == class)
        .collect();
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

/// The line the character is told of one change.
fn told(old: &str, new: Option<&str>, refund: u64, reason: &str) -> String {
    match (new, refund) {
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
