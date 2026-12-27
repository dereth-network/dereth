//! What the travel is told each frame of the character and the world round it, gathered from
//! the object model and the bodies standing in the world: the character's state for choosing
//! teleports, its stance, the portals and the obstacles in sight, and in a Training Academy the
//! person who sends it on for a token handed back.
//!
//! A client gathers these the same way whatever keeps its bodies: [`Bodies`] says where each
//! object stands and what its body is, from a physics world of the client's own or from what the
//! server said of each.

use std::sync::Arc;

use dereth_physics::source::SetupGeometry;
use dereth_primitives::{AssetSource, ObjectId, Position};

/// Where the objects in the world stand and what their bodies are.
pub trait Bodies {
    /// Where object `id` stands and its scale, when it stands in the world.
    fn placed(&self, id: ObjectId) -> Option<(Position, f32)>;
    /// Object `id`'s body, for going round it: its collision half, and whether nothing is stopped
    /// by it (an open door's).
    fn body(&self, id: ObjectId) -> Option<(Arc<SetupGeometry>, bool)>;
}

impl Bodies for crate::character::Character {
    fn placed(&self, id: ObjectId) -> Option<(Position, f32)> {
        let o = self
            .world
            .by_object_id(id)
            .and_then(|h| self.world.get(h))?;
        Some((o.position, o.scale))
    }

    fn body(&self, id: ObjectId) -> Option<(Arc<SetupGeometry>, bool)> {
        let o = self
            .world
            .by_object_id(id)
            .and_then(|h| self.world.get(h))?;
        Some((Arc::clone(&o.geometry), o.state.is_ethereal()))
    }
}

/// The spell table, read from the data files: what the character's recalls are.
#[must_use]
pub fn spell_table(
    store: &dereth_dat::RetailDatStore,
) -> Option<Arc<dereth_assets::tables::SpellTable>> {
    let b = store.read(crate::hud::SPELL_TABLE).ok()?;
    <dereth_assets::tables::SpellTable as dereth_assets::Decode>::decode_payload(
        crate::hud::SPELL_TABLE,
        &b,
    )
    .ok()
    .map(Arc::new)
}

/// How fast the character's full-power jump leaves the ground, metres a second, as the jump
/// itself works it out (burden, jump skill and the world's jump scale): how high a drop a journey
/// may take. `None` while its qualities or the skill table are not known, or it is too burdened
/// to jump.
#[must_use]
pub fn jump_speed(
    qualities: Option<&dereth_client_model::Qualities>,
    skills: Option<&dereth_assets::tables::SkillTable>,
    filter: Option<&dereth_assets::tables::QualityFilter>,
    rules: &dereth_primitives::WorldRules,
) -> Option<f32> {
    let qualities = qualities?;
    let load = dereth_rules::burden::inq_load_in(qualities, rules);
    if load >= 2.0 {
        return None;
    }
    let skill = dereth_rules::skills::inq_jump_skill(qualities, skills?, filter)?;
    Some(dereth_rules::movement::jump_velocity(
        load,
        skill,
        1.0,
        rules.jump_scale,
    ))
}

/// What a journey needs of the player for choosing teleports: name, level, mana, the
/// recall-type spells in its spellbook and the recall items it carries.
#[must_use]
pub fn character(
    world: &dereth_client_model::world::World,
    spells: Option<&dereth_assets::tables::SpellTable>,
    features: dereth_primitives::era::EraFeatures,
) -> dereth_navigation::CharacterState {
    /// The character's level.
    const LEVEL: u32 = 25;
    /// Current health.
    const HEALTH: u32 = 2;
    /// Current mana.
    const MANA: u32 = 6;
    let mut out = dereth_navigation::CharacterState::default();
    let Some(player) = world.player else {
        return out;
    };
    if let Some(w) = world.weenie(player) {
        out.name.clone_from(&w.pwd.name);
    }
    // The object model's copy of the spell table, or the travel's own before it has one.
    let table = world.magic.spell_table.as_deref().or(spells);
    let recall = |spell: u32| -> Option<&dereth_assets::tables::SpellBase> {
        table?
            .spells
            .get(&spell)
            .filter(|b| super::RECALL_KINDS.contains(&b.meta_spell_type))
    };
    if let Some(q) = world.player_qualities() {
        out.level = q.ints.as_ref().and_then(|i| i.get(&LEVEL).copied());
        out.mana = q.attribute_2nd(MANA).map(|a| a.current_level);
        out.health = q.attribute_2nd(HEALTH).map(|a| a.current_level);
        for spell in q.spell_book.iter().flat_map(|b| b.keys()) {
            if let Some(b) = recall(*spell) {
                out.recall_spells.push((
                    *spell,
                    b.name.clone(),
                    u32::try_from(b.base_mana).unwrap_or(0),
                ));
            }
        }
    }
    // The pack and the side packs in it.
    let mut containers = vec![player];
    if let Some(inv) = world.inventory(player) {
        containers.extend(inv.containers.iter().copied());
    }
    for c in containers {
        let Some(inv) = world.inventory(c) else {
            continue;
        };
        for item in &inv.items {
            let Some(w) = world.weenie(*item) else {
                continue;
            };
            if let Some(spell) = w.pwd.spell_id.map(u32::from) {
                if recall(spell).is_some() {
                    out.recall_items.push((*item, spell, w.pwd.name.clone()));
                }
            }
        }
    }
    // A route may use only the recall commands the world has: `@lifestone` recalls only where
    // it is not a death, and `@marketplace` only where the world has the Marketplace recall.
    out.recall_commands = Vec::new();
    if dereth_rules::gates::Gate::LifestoneRecall.available(&features) {
        out.recall_commands.push((
            dereth_navigation::Recall::Lifestone,
            String::from("lifestone"),
        ));
    }
    if dereth_rules::gates::Gate::MarketplaceRecall.available(&features) {
        out.recall_commands.push((
            dereth_navigation::Recall::Marketplace,
            String::from("marketplace"),
        ));
    }
    // Casting needs the magic stance, which needs a caster in hand or in the pack to take up.
    // (Being busy is a moment's matter: the cast waits it out.)
    let stance = stance(world);
    out.can_cast = stance.magic || stance.caster_wielded || stance.caster_carried.is_some();
    out
}

/// The server removes a shared cooldown when an item can be used again.
/// An expired local countdown alone is insufficient.
#[must_use]
pub fn cooling(world: &dereth_client_model::world::World, item: ObjectId, now: f64) -> bool {
    let Some(id) = world.weenie(item).and_then(|w| w.pwd.cooldown_id) else {
        return false;
    };
    world.player_qualities().is_some_and(|q| {
        q.enchantments
            .cooldown_held(id.wrapping_add(0x8000), dereth_primitives::LocalTime(now))
            .is_some()
    })
}

/// The character's stance and caster, for the travel's casting.
#[must_use]
pub fn stance(world: &dereth_client_model::world::World) -> super::Stance {
    use dereth_rules::weenie::item_type::CASTER;
    let mut out = super::Stance {
        magic: world.combat.combat_mode == dereth_client_model::combat::CombatMode::Magic,
        busy: world.magic.busy_count != 0,
        ..super::Stance::default()
    };
    let Some(player) = world.player else {
        return out;
    };
    let is_caster = |id: dereth_primitives::ObjectId| {
        world
            .weenie(id)
            .is_some_and(|w| w.pwd.obj_type & CASTER != 0)
    };
    let Some(inv) = world.inventory(player) else {
        return out;
    };
    // In hand: among what the character wields.
    out.caster_wielded = inv.placements.iter().any(|p| is_caster(p.iid))
        || world
            .tables
            .weenies
            .iter()
            .any(|(id, w)| w.pwd.wielder_id == Some(player) && is_caster(id));
    // In the pack or a side pack, to take up.
    let mut containers = vec![player];
    containers.extend(inv.containers.iter().copied());
    out.caster_carried = containers
        .iter()
        .filter_map(|c| world.inventory(*c))
        .flat_map(|i| i.items.iter().copied())
        .find(|i| is_caster(*i));
    out
}

/// The Training Academy's exit person, who gives a new character a token and, handed it back,
/// sends it on to its town for good; the token; and what the player is asked before a journey
/// hands it back.
const ACADEMY_EXIT_PERSON: &str = "Jonathan";
const ACADEMY_EXIT_TOKEN: &str = "Academy Exit Token";
/// Why a journey out of the Academy that nobody can agree to ends.
const ACADEMY_EXIT_REFUSED: &str = "needs the player to agree to leave the Training Academy";
const ACADEMY_EXIT_QUESTION: &str = "Leave the Training Academy? Jonathan sends you on to your \
     town once you hand his Academy Exit Token back to him, and you can never come back to the \
     Academy.";

/// The Training Academy's landblocks: those of the character-creation table's starts that are
/// inside (the Academies new characters begin in; an era whose characters begin in towns has
/// none).
#[must_use]
pub fn academy_blocks(store: &dereth_dat::RetailDatStore) -> Vec<u16> {
    use dereth_assets::Decode;
    let id = dereth_primitives::DataId(0x0E00_0002);
    let Some(cg) = store
        .read(id)
        .ok()
        .and_then(|b| dereth_assets::tables::CharGen::decode_payload(id, &b).ok())
    else {
        return Vec::new();
    };
    let mut out: Vec<u16> = cg
        .starter_areas
        .iter()
        .flat_map(|a| a.locations.iter())
        .filter(|l| l.cell.0 & 0xFFFF >= 0x0100)
        .filter_map(|l| u16::try_from(l.cell.0 >> 16).ok())
        .collect();
    out.sort_unstable();
    out.dedup();
    out
}

/// The people in sight who send the character on for a token handed back: in a Training Academy
/// (one of `academies`' landblocks, where the character stands `here`), its exit person, where
/// `bodies` says they stand.
#[must_use]
pub fn hand_backs(
    world: &dereth_client_model::world::World,
    here: &Position,
    bodies: &dyn Bodies,
    academies: &[u16],
) -> Vec<super::HandBackSeen> {
    let block = |cell: dereth_primitives::CellId| u16::try_from(cell.0 >> 16).ok();
    let here = block(here.cell);
    if !here.is_some_and(|b| academies.contains(&b)) {
        return Vec::new();
    }
    let mut out = Vec::new();
    for (id, _) in world.tables.physics.iter() {
        let Some(w) = world.weenie(id) else { continue };
        if w.pwd.name != ACADEMY_EXIT_PERSON
            || w.pwd.obj_type & dereth_rules::weenie::item_type::CREATURE == 0
        {
            continue;
        }
        let Some((at, _)) = bodies.placed(id) else {
            continue;
        };
        if block(at.cell) != here {
            continue;
        }
        out.push(super::HandBackSeen {
            object: id,
            name: w.pwd.name.clone(),
            at,
            token: String::from(ACADEMY_EXIT_TOKEN),
            question: String::from(ACADEMY_EXIT_QUESTION),
            refused: String::from(ACADEMY_EXIT_REFUSED),
        });
    }
    out
}

/// An item of this name the character holds, in the pack or a side pack.
#[must_use]
pub fn held(
    world: &dereth_client_model::world::World,
    name: &str,
) -> Option<dereth_primitives::ObjectId> {
    let player = world.player?;
    let mut containers = vec![player];
    if let Some(inv) = world.inventory(player) {
        containers.extend(inv.containers.iter().copied());
    }
    containers
        .iter()
        .filter_map(|c| world.inventory(*c))
        .flat_map(|i| i.items.iter().copied())
        .find(|i| world.weenie(*i).is_some_and(|w| w.pwd.name == name))
}

/// The portals in sight, where `bodies` says they stand, for the travel.
#[must_use]
pub fn portals(
    world: &dereth_client_model::world::World,
    bodies: &dyn Bodies,
) -> Vec<super::PortalSeen> {
    /// `ObjectDescriptionFlag` bit 18: the object is a portal.
    const PORTAL: u32 = 0x0004_0000;
    /// The physics state's bit for an object nothing collides with.
    const IGNORE_COLLISIONS: u32 = 0x10;
    let mut out = Vec::new();
    for (id, presence) in world.tables.physics.iter() {
        let Some(w) = world.weenie(id) else { continue };
        if w.pwd.bitfield & PORTAL == 0 {
            continue;
        }
        let Some((position, scale)) = bodies.placed(id) else {
            continue;
        };
        out.push(super::PortalSeen {
            id,
            sighting: dereth_navigation::PortalSighting {
                wcid: (w.pwd.wcid != 0).then_some(w.pwd.wcid),
                name: w.pwd.name.clone(),
                position,
                // Its body, as the client builds it: the setup it is drawn as, at its scale.
                shape: (presence.setup_id >> 24 == 0x02).then_some(
                    dereth_navigation::PortalShape {
                        setup: presence.setup_id,
                        scale,
                        touches: presence.state & IGNORE_COLLISIONS == 0,
                    },
                ),
            },
        });
    }
    out
}

/// Every object standing in the world but the player's own, where `bodies` says it stands, those a
/// walk passes through among them: the levers of the doors are looked for here.
#[must_use]
pub fn things(
    world: &dereth_client_model::world::World,
    bodies: &dyn Bodies,
) -> Vec<super::ThingSeen> {
    world
        .tables
        .physics
        .iter()
        .filter(|(id, _)| world.player != Some(*id))
        .filter_map(|(id, _)| {
            let w = world.weenie(id)?;
            let (position, _) = bodies.placed(id)?;
            Some(super::ThingSeen {
                id,
                position,
                wcid: w.pwd.wcid,
                useable: super::useable(w.pwd.useability),
            })
        })
        .collect()
}

/// The world's objects as obstacles, where `bodies` says they stand and as their bodies are:
/// every door, open when its body is ethereal, every portal (which the driver keeps off unless
/// the walk starts or ends at it), every other solid body, and every creature (which the driver
/// keeps only while it stands or ambles near the route).
#[must_use]
pub fn obstacles(
    world: &dereth_client_model::world::World,
    bodies: &dyn Bodies,
) -> Vec<super::WorldObstacle> {
    use dereth_navigation::{Obstacle, ObstacleKind};
    /// `ObjectDescriptionFlag` bit 12: the object is a door.
    const DOOR: u32 = 0x0000_1000;
    /// `ObjectDescriptionFlag` bit 18: the object is a portal.
    const PORTAL: u32 = 0x0004_0000;
    let mut out = Vec::new();
    for (id, _) in world.tables.physics.iter() {
        if world.player == Some(id) {
            continue;
        }
        let Some(w) = world.weenie(id) else { continue };
        let (Some((position, scale)), Some((setup, open))) = (bodies.placed(id), bodies.body(id))
        else {
            continue;
        };
        let creature = w.pwd.obj_type & dereth_rules::weenie::item_type::CREATURE != 0;
        let door = w.pwd.bitfield & DOOR != 0;
        let portal = w.pwd.bitfield & PORTAL != 0;
        if open && !door && !portal {
            continue;
        }
        let kind = if portal {
            ObstacleKind::Portal
        } else if creature {
            ObstacleKind::Creature
        } else if door {
            ObstacleKind::Door(super::door_state(open, w.pwd.useability))
        } else {
            ObstacleKind::Solid
        };
        out.push(super::WorldObstacle {
            obstacle: Obstacle {
                id,
                position,
                setup,
                scale,
                kind,
            },
            name: w.pwd.name.clone(),
        });
    }
    out
}
