//! Divergence: V593
//! A monster attacks at `1 / (1 - Quickness/300 + weapon speed/150)`, clamped to 0.5-2.0, with
//! the weapon speed of its own wielded weapon, or 0 when it fights unarmed; a player's attack
//! speed keeps ACE's rule.
//! Fixture: stand-ins with the Quickness and weapon speed of the named creatures and their
//! weapons in the world database, synthetic dats, isolated world state.

use empyrean_entity::enums::{
    EquipMask, MotionCommand as Mc, PropertyAttribute, PropertyInt, PropertyString, WeenieType,
};
use empyrean_entity::ObjectGuid;
use empyrean_world::dispatch::Class;
use empyrean_world::network::game_messages::game_message::{start_capture, take_sent};
use empyrean_world::world_objects::world_object::WorldObject;
use empyrean_world::world_objects::{
    creature_combat, creature_equipment, monster_melee, world_object_weapon,
};

use super::monster_ai::{lb_id, wake, H, MONSTER, PLAYER};

const WEAPON: ObjectGuid = ObjectGuid::new(0x8000_0110);
const UPDATE_MOTION: u32 = 0xF74C;

/// ACE's attack speed for a weapon speed of 40, the speed it gives every monster.
fn ace_speed(quickness: f32) -> f32 {
    (1.0 / (1.0 - quickness / 300.0 + 40.0 / 150.0)).clamp(0.5, 2.0)
}

fn assert_speed(actual: f32, expected: f32, what: &str) {
    assert!(
        (actual - expected).abs() < 1e-4,
        "{what}: {actual} (expected {expected})"
    );
}

/// A world with the player `distance` m north of the monster, at `quickness`.
fn monster_with_quickness(quickness: u32, distance: f32) -> H {
    let mut h = H::new();
    empyrean_world::managers::landblock_manager::get_landblock(&mut h.w, lb_id(), false, false);
    h.player(100.0 + distance, 100.0);
    h.monster(100.0, 100.0);
    set_quickness(&mut h, MONSTER, quickness);
    h
}

fn set_quickness(h: &mut H, g: ObjectGuid, quickness: u32) {
    h.w.objects
        .get_mut(g)
        .expect("the creature")
        .biota
        .properties_attribute
        .as_mut()
        .expect("attributes")
        .get_mut(&PropertyAttribute::Quickness)
        .expect("Quickness")
        .init_level = quickness;
}

/// `wielder` wields a melee weapon of `weapon_time` in its right hand.
fn wield_melee_weapon(h: &mut H, wielder: ObjectGuid, weapon_time: i32) {
    let mut weapon = WorldObject::allocate(Class::MeleeWeapon);
    weapon.guid = WEAPON;
    weapon.biota.id = WEAPON.full();
    weapon.biota.weenie_type = WeenieType::MeleeWeapon;
    weapon.biota.properties_enchantment_registry = Some(Vec::new());
    weapon.set_property(PropertyString::Name, "Weapon".to_owned());
    weapon.set_property(PropertyInt::WeaponTime, weapon_time);
    h.w.objects.insert(weapon).expect("a fresh guid");
    assert!(creature_equipment::try_equip_object(
        &mut h.w,
        wielder,
        WEAPON,
        EquipMask::MeleeWeapon
    ));
    assert_eq!(
        creature_equipment::get_equipped_melee_weapon(&h.w, wielder, false),
        Some(WEAPON),
        "wielded in the right hand"
    );
}

/// The monster swings `motion` at the player: the speed of the swing it sends.
fn swing(h: &mut H, motion: Mc) -> f32 {
    monster_melee::do_swing_motion(&mut h.w, MONSTER, PLAYER, motion);
    let state = h
        .o(MONSTER)
        .wo
        .world_object_properties
        .current_motion_state
        .clone()
        .expect("the swing's motion");
    assert_eq!(state.motion_state.forward_command, motion);
    state.motion_state.forward_speed
}

/// An Olthoi Harvester (Quickness 60, unarmed) swung at 1.25 in retail (ACE: 0.9375).
#[test]
fn an_unarmed_monster_swings_at_its_quickness_alone() {
    let mut h = monster_with_quickness(60, 1.0);
    assert_eq!(
        world_object_weapon::get_weapon_speed(&mut h.w, Some(MONSTER)),
        0
    );
    assert_speed(swing(&mut h, Mc::AttackHigh1), 1.25, "Olthoi Harvester");
    assert_speed(ace_speed(60.0), 0.9375, "ACE's");
}

/// An Olthoi Swarm Legionary (Quickness 140, unarmed) swung at 1.875 in retail (ACE: 1.25).
#[test]
fn a_quick_unarmed_monster_swings_faster_than_aces_default_weapon_allows() {
    let mut h = monster_with_quickness(140, 1.0);
    assert_speed(
        swing(&mut h, Mc::AttackMed1),
        1.875,
        "Olthoi Swarm Legionary",
    );
    assert_speed(ace_speed(140.0), 1.25, "ACE's");
}

/// Unarmed, Quickness 150 already reaches the fastest swing, 2.0 (a Tusker Guard, Quickness
/// 180, swung at 2.0 in retail; ACE: 1.5).
#[test]
fn an_unarmed_monster_reaches_the_fastest_swing_from_quickness_150() {
    let mut h = monster_with_quickness(150, 1.0);
    assert_speed(swing(&mut h, Mc::AttackLow1), 2.0, "Quickness 150");
    set_quickness(&mut h, MONSTER, 180);
    assert_speed(swing(&mut h, Mc::AttackHigh1), 2.0, "Tusker Guard");
    assert_speed(ace_speed(180.0), 1.5, "ACE's");
}

/// A Drudge Skulker (Quickness 110) slashed at 1.111 with a speed-40 weapon in retail, and
/// clawed at 1.579 unarmed (ACE: 1.111 both).
#[test]
fn an_armed_monster_swings_at_its_own_weapons_speed() {
    let mut h = monster_with_quickness(110, 1.0);
    assert_speed(swing(&mut h, Mc::AttackMed1), 1.5789, "the skulker's claws");
    wield_melee_weapon(&mut h, MONSTER, 40);
    assert_eq!(
        world_object_weapon::get_weapon_speed(&mut h.w, Some(MONSTER)),
        40
    );
    assert_speed(
        swing(&mut h, Mc::SlashHigh),
        1.1111,
        "the skulker's speed-40 weapon",
    );
}

/// A Small Shadow Child (Quickness 100) with a Fire Bow (speed 45) reloaded at 1.0345 in retail
/// (ACE: 1.0714): the reload the monster sends after a shot.
#[test]
fn a_monster_archer_reloads_at_its_own_launchers_speed() {
    let mut h = monster_with_quickness(100, 15.0);
    h.arm_with_bow();
    let bow = creature_equipment::get_equipped_missile_weapon(&h.w, MONSTER).expect("the bow");
    h.w.objects
        .get_mut(bow)
        .expect("the bow")
        .set_property(PropertyInt::WeaponTime, 45);
    wake(&mut h);
    start_capture();
    let mut reload = None;
    assert!(
        h.run_until(15.0, |_| {
            reload = reload.or_else(|| {
                take_sent()
                    .iter()
                    .filter(|(_, _, b)| b[..4] == UPDATE_MOTION.to_le_bytes())
                    .filter_map(|(_, _, b)| {
                        let m = dereth_protocol::read_body_padded::<
                            dereth_protocol::movement::MovementSetObjectMovement,
                        >(&b[4..])
                        .ok()?;
                        if m.id.0 != MONSTER.full() {
                            return None;
                        }
                        let s = m.decoded_movement().ok()?.body.interpreted?;
                        (u32::from(s.forward_command?) == Mc::Reload.0 & 0xFFFF)
                            .then(|| s.forward_speed.unwrap_or(1.0))
                    })
                    .next()
            });
            reload.is_some()
        }),
        "the monster shoots and reloads"
    );
    assert_speed(reload.expect("a reload"), 1.0345, "Small Shadow Child");
    assert_speed(ace_speed(100.0), 1.0714, "ACE's");
}

/// A player's attack speed keeps ACE's rule: an unarmed player at the default weapon speed (40),
/// an armed one at its weapon's.
#[test]
fn a_players_attack_speed_is_unchanged() {
    let mut h = monster_with_quickness(60, 1.0);
    assert_eq!(
        world_object_weapon::get_weapon_speed(&mut h.w, Some(PLAYER)),
        40
    );
    assert_speed(
        creature_combat::get_anim_speed(&mut h.w, PLAYER),
        ace_speed(60.0),
        "an unarmed player",
    );
    wield_melee_weapon(&mut h, PLAYER, 20);
    assert_eq!(
        world_object_weapon::get_weapon_speed(&mut h.w, Some(PLAYER)),
        20
    );
    assert_speed(
        creature_combat::get_anim_speed(&mut h.w, PLAYER),
        1.0 / (1.0 - 60.0 / 300.0 + 20.0 / 150.0),
        "a player with a speed-20 weapon",
    );
}
