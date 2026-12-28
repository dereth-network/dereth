//! Divergence: V470
//! Launch omits attribute-derived benefits while preserving other vital and resistance factors.
//! Fixture: isolated combatants, explicit enchantments and seeded random draws.

use super::*;
use dereth_primitives::era::EraId;
use empyrean_common::era::{with_features, EraFeatures};
use empyrean_entity::enums::{EquipMask, ParentLocation};
use empyrean_world::world_objects::{creature_properties, creature_vitals};

fn actor(
    era: EraId,
    class: &str,
    endurance: u32,
    trained: u32,
    combat: bool,
) -> (World, ObjectGuid) {
    let mut w = world();
    w.era = era.rules();
    let mut input = spec(class, 0x5000_0001, None, endurance, trained, combat);
    input["skills"]
        .as_array_mut()
        .unwrap()
        .push(json!([Skill::MissileDefense.0, trained, 200, 0]));
    let p = combatant_in(&mut w, &input);
    if class == "Player" {
        with_experience(&mut w, p);
        with_session(&mut w, p);
    }
    (w, p)
}

fn enchant(w: &mut World, p: ObjectGuid, values: &[(PropertyFloat, f32)]) {
    w.objects
        .get_mut(p)
        .unwrap()
        .biota
        .properties_enchantment_registry = Some(
        values
            .iter()
            .enumerate()
            .map(|(i, (key, value))| PropertiesEnchantmentRegistry {
                spell_id: i32::try_from(i + 1).unwrap(),
                layer_id: 1,
                spell_category: SpellCategory(u32::try_from(i + 1).unwrap()),
                power_level: 100,
                stat_mod_type: EnchantmentTypeFlags(0x5008),
                stat_mod_key: u32::from(key.0),
                stat_mod_value: *value,
                ..PropertiesEnchantmentRegistry::default()
            })
            .collect(),
    );
}

#[test]
fn launch_attack_costs_ignore_endurance_for_melee_and_missile_slots() {
    for era in EraId::ALL {
        for endurance in [10, 50, 170, 290, 500] {
            for (class, slot) in [
                (Class::MeleeWeapon, EquipMask::MeleeWeapon),
                (Class::MissileLauncher, EquipMask::MissileWeapon),
                (Class::Missile, EquipMask::MissileWeapon),
            ] {
                let (mut w, p) = actor(era, "Player", endurance, 2, true);
                let mut item = WorldObject::allocate(class);
                item.guid = ObjectGuid::new(0x8000_0020);
                item.set_current_wielded_location(Some(slot));
                item.set_parent_location(Some(ParentLocation::RightHand));
                item.set_encumbrance_val(Some(3200));
                let item_id = item.guid;
                w.objects.insert(item).unwrap();
                w.objects
                    .get_mut(p)
                    .unwrap()
                    .creature
                    .as_mut()
                    .unwrap()
                    .creature_equipment
                    .equipped_objects
                    .insert(item_id, ());
                assert_eq!(player_combat::get_held_item_burden(&w, p), 3200);
                let expected = if era == EraId::Launch || endurance <= 50 {
                    [3, 6, 12]
                } else if endurance == 170 {
                    [2, 4, 9]
                } else {
                    [2, 3, 6]
                };
                for (bar, cost) in [
                    PowerAccuracy::Low,
                    PowerAccuracy::Medium,
                    PowerAccuracy::High,
                ]
                .into_iter()
                .zip(expected)
                {
                    assert_eq!(
                        player_combat::get_attack_stamina(&w, p, bar),
                        cost,
                        "{era:?}, endurance {endurance}, {slot:?}, {bar:?}"
                    );
                }
                w.objects
                    .get_mut(item_id)
                    .unwrap()
                    .set_encumbrance_val(Some(0));
                assert_eq!(
                    player_combat::get_attack_stamina(&w, p, PowerAccuracy::High),
                    1
                );
            }
        }
    }
}

#[test]
fn launch_evades_spend_stamina_in_combat_regardless_of_endurance_or_training() {
    for era in EraId::ALL {
        for attack in [CombatType::Melee, CombatType::Missile] {
            for trained in [1, 2, 3] {
                for combat in [false, true] {
                    for seed in 0..12 {
                        let (mut w, p) = actor(era, "Player", 500, trained, combat);
                        let m = combatant_in(
                            &mut w,
                            &spec("Creature", 0x8000_0001, None, 100, 2, false),
                        );
                        ThreadSafeRandom::seed(seed);
                        let roll = ThreadSafeRandom::next_float(0.0, 1.0);
                        let expected = u32::from(
                            combat && (era == EraId::Launch || trained < 2 || roll >= 0.75),
                        );
                        ThreadSafeRandom::seed(seed);
                        start_capture();
                        player_combat::on_evade(&mut w, p, m, attack);
                        take_sent();
                        let o = w.objects.get(p).unwrap();
                        assert_eq!(
                            100 - o.stamina().current(o),
                            expected,
                            "{era:?}, {attack:?}, trained {trained}, combat {combat}, seed {seed}"
                        );
                    }
                }
            }
        }
    }
}

#[test]
fn launch_regeneration_keeps_stance_and_spells_without_the_attribute_bonus() {
    for era in EraId::ALL {
        for class in ["Player", "Creature"] {
            for combat in [false, true] {
                let (mut w, p) = actor(era, class, 500, 2, combat);
                enchant(
                    &mut w,
                    p,
                    &[
                        (PropertyFloat::HealthRate, 2.0),
                        (PropertyFloat::StaminaRate, 2.0),
                    ],
                );
                let o = w.objects.get_mut(p).unwrap();
                for vital in [
                    PropertyAttribute2nd::MaxHealth,
                    PropertyAttribute2nd::MaxStamina,
                    PropertyAttribute2nd::MaxMana,
                ] {
                    let v = *o.vitals().get(&vital).unwrap();
                    v.set_current(o, 10);
                    o.vital_mut(vital).regen_rate = 10.0;
                }
                if let Some(player) = o.player.as_mut() {
                    player.player_tick.heartbeat_elapsed = Some(5.0);
                }
                let stance = if class == "Player" && combat {
                    0.5
                } else {
                    1.0
                };
                let health = if class == "Player" && era != EraId::Launch {
                    2.1_f32
                } else {
                    1.0
                };
                start_capture();
                for (vital, expected) in [
                    (
                        PropertyAttribute2nd::MaxHealth,
                        20.0 * stance * f64::from(health),
                    ),
                    (PropertyAttribute2nd::MaxStamina, 20.0 * stance),
                    (PropertyAttribute2nd::MaxMana, 10.0),
                ] {
                    assert!(creature_vitals::vital_heart_beat(&mut w, p, vital));
                    let o = w.objects.get(p).unwrap();
                    let v = o.vitals().get(&vital).unwrap();
                    let actual = f64::from(v.current(o) - 10) + v.partial_regen;
                    assert!(
                        (actual - expected).abs() < 0.0001,
                        "{era:?}, {class}, combat {combat}, {vital:?}: {actual} vs {expected}"
                    );
                }
                take_sent();
            }
        }
    }
}

#[test]
fn launch_resistance_preserves_protections_vulnerabilities_and_explicit_drain_modifiers() {
    for era in EraId::ALL {
        for dtype in [
            DamageType::Slash,
            DamageType::Pierce,
            DamageType::Bludgeon,
            DamageType::Fire,
            DamageType::Cold,
            DamageType::Acid,
            DamageType::Electric,
        ] {
            let (mut w, p) = actor(era, "Player", 500, 2, true);
            assert_eq!(
                player_combat::get_natural_resistance(&w, p, dtype),
                if era == EraId::Launch { 1.0 } else { 0.5 }
            );
            assert_eq!(
                creature_properties::get_resistance_mod_damage(&mut w, p, dtype, None, None, 1.0),
                if era == EraId::Launch { 1.0 } else { 0.5 }
            );
        }
        for (protection, vulnerability) in [(0.75, 1.0), (0.25, 1.0), (0.75, 2.0)] {
            let (mut w, p) = actor(era, "Player", 500, 2, true);
            enchant(
                &mut w,
                p,
                &[
                    (PropertyFloat::ResistSlash, protection),
                    (PropertyFloat::ResistSlash, vulnerability),
                ],
            );
            let expected = if era == EraId::Launch {
                protection
            } else {
                protection.min(0.5)
            } * vulnerability;
            assert_eq!(
                creature_properties::get_resistance_mod_damage(
                    &mut w,
                    p,
                    DamageType::Slash,
                    None,
                    None,
                    1.0
                ),
                expected
            );
        }
        let (mut w, p) = actor(era, "Player", 500, 2, true);
        let o = w.objects.get_mut(p).unwrap();
        o.set_resist_health_drain(Some(0.8));
        o.set_resist_stamina_drain(Some(0.8));
        o.set_resist_mana_drain(Some(0.8));
        o.set_resist_health_boost(Some(1.25));
        for resistance in [
            ResistanceType::HealthDrain,
            ResistanceType::StaminaDrain,
            ResistanceType::ManaDrain,
        ] {
            let got =
                creature_properties::get_resistance_mod(&mut w, p, resistance, None, None, 1.0);
            assert_eq!(got, if era == EraId::Launch { 0.8 } else { 0.4 });
        }
        assert_eq!(
            creature_properties::get_resistance_mod(
                &mut w,
                p,
                ResistanceType::HealthBoost,
                None,
                None,
                1.0
            ),
            1.25
        );
        assert_eq!(
            player_combat::get_natural_resistance(&w, p, DamageType::Nether),
            0.5
        );
        assert_eq!(
            player_combat::get_natural_resistance(&w, p, DamageType::Undef),
            1.0
        );
        assert_eq!(
            player_combat::get_natural_resistance_string(&w, p, ResistanceType::Slash),
            if era == EraId::Launch {
                "None"
            } else {
                "Indomitable"
            }
        );
        assert_eq!(
            player_combat::get_regen_bonus_string(&w, p),
            if era == EraId::Launch {
                "None"
            } else {
                "Indomitable"
            }
        );
    }
}

/// A world's `[era]` setting turns the benefits on in Launch, and off at the end of retail, all
/// of them together.
#[test]
fn a_world_turns_the_endurance_benefits_on_and_off_whatever_its_era() {
    for (era, on) in [(EraId::Launch, true), (EraId::Eor, false)] {
        let (mut w, p) = actor(era, "Player", 500, 2, true);
        let features = EraFeatures {
            endurance_benefits: on,
            ..era.features()
        };
        w.era = with_features(era.rules(), features);
        let expected = if on { 0.5 } else { 1.0 };
        assert_eq!(
            player_combat::get_natural_resistance(&w, p, DamageType::Slash),
            expected,
            "{era}"
        );
        assert_eq!(
            player_combat::get_natural_resistance(&w, p, DamageType::Health),
            expected,
            "{era}"
        );
        assert_eq!(player_combat::get_stamina_mod(&w, p) < 1.0, on, "{era}");
        assert_eq!(
            player_combat::get_regen_bonus_string(&w, p) != "None",
            on,
            "{era}"
        );
    }
}

/// Divergence: V-natural-resistance-by-month
/// April and May 2002's natural resistances reduce a Hollow weapon's damage; protection spells
/// still don't. Without the rule nothing does, and other weapons are the same either way.
#[test]
fn a_world_can_let_natural_resistances_reduce_hollow_damage() {
    for on in [false, true] {
        for (strength_and_endurance, resisted) in [(500, 0.5), (10, 1.0)] {
            let (mut w, p) = actor(EraId::Eor, "Player", strength_and_endurance, 2, true);
            let mut rules = *w.era;
            rules.formulas.natural_resistances_resist_hollow = on;
            w.era = Box::leak(Box::new(rules));
            enchant(&mut w, p, &[(PropertyFloat::ResistSlash, 0.25)]);
            let attacker = combatant_in(&mut w, &spec("Creature", 0x5000_0002, None, 100, 2, true));
            let hit = |w: &mut World| {
                creature_properties::get_resistance_mod_damage(
                    w,
                    p,
                    DamageType::Slash,
                    Some(attacker),
                    None,
                    1.0,
                )
            };
            assert_eq!(hit(&mut w), 0.25, "an ordinary hit");
            w.objects
                .get_mut(attacker)
                .unwrap()
                .set_ignore_magic_resist(true);
            assert_eq!(hit(&mut w), if on { resisted } else { 1.0 }, "a Hollow hit");
        }
    }
}

/// Divergence: V-natural-resistance-by-month
/// Until June 2003 Endurance resists health drains and not stamina or mana drains. What a
/// character's own properties resist stays.
#[test]
fn a_world_can_keep_drain_resistance_to_health_drains() {
    for only_health in [false, true] {
        let (mut w, p) = actor(EraId::Eor, "Player", 500, 2, true);
        let mut rules = *w.era;
        rules.formulas.drain_resistance_is_for_health = only_health;
        w.era = Box::leak(Box::new(rules));
        let o = w.objects.get_mut(p).unwrap();
        o.set_resist_health_drain(Some(0.8));
        o.set_resist_stamina_drain(Some(0.8));
        o.set_resist_mana_drain(Some(0.8));
        let vital = if only_health { 0.8 } else { 0.4 };
        for (resistance, expected) in [
            (ResistanceType::HealthDrain, 0.4),
            (ResistanceType::StaminaDrain, vital),
            (ResistanceType::ManaDrain, vital),
        ] {
            let got =
                creature_properties::get_resistance_mod(&mut w, p, resistance, None, None, 1.0);
            assert_eq!(got, expected, "{resistance:?}");
        }
    }
}

/// Divergence: V-early-evades-without-training
/// From April 2002 to December 2003 Endurance could save the stamina of an evade without the
/// defense trained.
#[test]
fn a_world_can_let_an_untrained_defense_save_the_stamina_of_an_evade() {
    for attack in [CombatType::Melee, CombatType::Missile] {
        for untrained_saves in [false, true] {
            let mut spent = 0;
            for seed in 0..40 {
                let (mut w, p) = actor(EraId::Eor, "Player", 500, 1, true);
                let mut rules = *w.era;
                rules.formulas.untrained_evades_save_stamina = untrained_saves;
                w.era = Box::leak(Box::new(rules));
                let monster = spec("Creature", 0x8000_0001, None, 100, 2, false);
                let m = combatant_in(&mut w, &monster);
                ThreadSafeRandom::seed(seed);
                start_capture();
                player_combat::on_evade(&mut w, p, m, attack);
                take_sent();
                let o = w.objects.get(p).unwrap();
                spent += 100 - o.stamina().current(o);
            }
            if untrained_saves {
                assert!((1..30).contains(&spent), "about a quarter of 40: {spent}");
            } else {
                assert_eq!(spent, 40);
            }
        }
    }
}

/// Divergence: V-early-missile-speed-penalty
/// The fast end of the missile bar costs 50% of the skill before May 2004 and 40% since.
#[test]
fn a_world_can_charge_missiles_half_their_skill_at_full_speed() {
    use empyrean_world::world_objects::player_missile;
    let (mut w, p) = actor(EraId::Eor, "Player", 100, 2, true);
    let mut bow = WorldObject::allocate(Class::MissileLauncher);
    bow.guid = ObjectGuid::new(0x8000_0021);
    bow.set_property(PropertyInt::DefaultCombatStyle, 0x10);
    let bow_id = bow.guid;
    w.objects.insert(bow).unwrap();
    let level = player_missile::accuracy_level(&w, p);
    for (penalty, least) in [(40, 0.6), (50, 0.5)] {
        let mut rules = *w.era;
        rules.formulas.missile_speed_penalty_percent = penalty;
        w.era = Box::leak(Box::new(rules));
        let modifier = player_combat::get_accuracy_mod(&w, p, Some(bow_id));
        assert!((modifier - level - least).abs() < 1e-6, "{modifier}");
        assert_eq!(player_combat::get_accuracy_mod(&w, p, None), 1.0);
    }
}

/// Divergence: V-early-banes-without-ceiling, V-appraised-protection-without-ceiling
/// Armor's protection stops at 2.0 from August 2002 in a fight. What appraising it shows goes past
/// that in every era.
#[test]
fn a_world_can_let_banes_raise_protection_past_two() {
    use empyrean_entity::enums::CombatBodyPart;
    use empyrean_world::network::structure::armor_profile;
    use empyrean_world::world_objects::creature_body_part::CreatureBodyPart;
    let (mut w, p) = actor(EraId::Eor, "Player", 100, 2, true);
    let mut plate = WorldObject::allocate(Class::Clothing);
    plate.guid = ObjectGuid::new(0x8000_0022);
    plate.set_property(PropertyInt::ArmorLevel, 100);
    plate.biota.properties_enchantment_registry = Some(Vec::new());
    let plate_id = plate.guid;
    w.objects.insert(plate).unwrap();
    let part = CreatureBodyPart::new(p, (CombatBodyPart::Chest, None));
    for (protection, limited) in [(2.8, 2.0), (1.3, 1.3), (-3.0, -2.0)] {
        w.objects
            .get_mut(plate_id)
            .unwrap()
            .set_property(PropertyFloat::ArmorModVsFire, protection);
        for without in [false, true] {
            let mut rules = *w.era;
            rules.formulas.banes_without_ceiling = without;
            w.era = Box::leak(Box::new(rules));
            #[allow(clippy::cast_possible_truncation)]
            let expected = if without && protection > 0.0 {
                protection as f32
            } else {
                limited
            };
            let worn = part.get_armor_mod_piece(&mut w, plate_id, DamageType::Fire, false);
            assert!((worn - 100.0 * expected).abs() < 0.01, "{worn}");
            let shown = armor_profile::get_armor_mod(&w, plate_id, DamageType::Fire);
            #[allow(clippy::cast_possible_truncation)]
            let whole = protection.max(-2.0) as f32;
            assert!((shown - whole).abs() < 1e-5, "{shown}");
        }
    }
}
