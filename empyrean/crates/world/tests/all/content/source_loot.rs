//! Divergence: V466
//! Six-group source loot selection, mutations and typed consumer dispatch.
//! Fixture: original synthetic loot policy, templates, spells and isolated world.

use crate::support::treasure_world::H;
use crate::support::treasure_world::*;
use dereth_assets::ClothingTable;
use empyrean_common::era::{EraExt, EraId};
use empyrean_content::loot::{
    GroupedTreasureDeath, Look, MaterialLooks, SlotGroup, SourceLootPolicy,
};
use empyrean_entity::enums::ItemType;
use empyrean_world::source_loot::{
    self,
    rng::{self, Favor, LootRng},
};
use std::collections::BTreeMap;
use std::collections::VecDeque;

fn policy() -> SourceLootPolicy {
    SourceLootPolicy::from_json(include_bytes!(
        "../../../../../fixtures/source-loot/synthetic.json"
    ))
    .unwrap()
}
fn row() -> GroupedTreasureDeath {
    GroupedTreasureDeath {
        id: 1,
        treasure_type: 99,
        tier: 1,
        quality: 0.0,
        groups: [SlotGroup {
            chance: 100,
            min: 1,
            max: 1,
        }; 6],
    }
}
#[derive(Debug)]
struct Low;
impl LootRng for Low {
    fn unit(&mut self) -> f64 {
        0.0
    }
}
#[derive(Debug)]
struct Script(VecDeque<i32>);
impl LootRng for Script {
    fn unit(&mut self) -> f64 {
        panic!("unexpected real draw")
    }
    fn integer(&mut self, lo: i32, hi: i32) -> i32 {
        let v = self.0.pop_front().expect("unexpected integer draw");
        assert!((lo..=hi).contains(&v), "{v} outside {lo}..{hi}");
        v
    }
}

fn harness(p: &SourceLootPolicy) -> H {
    harness_with(p, None)
}

/// [`harness`], the synthetic sword (8001) given a defense modifier of its own, `defense`.
fn harness_with(p: &SourceLootPolicy, defense: Option<f64>) -> H {
    harness_of(p, defense, content())
}

/// [`harness_with`], over rows of the world's own.
fn harness_of(p: &SourceLootPolicy, defense: Option<f64>, rows: MemContent) -> H {
    let mut h = H::new();
    h.w.era = EraId::Launch.rules();
    let mut content = rows
        .era(EraId::Launch)
        .source_loot_policy(p.clone())
        .grouped_treasure(row());
    for id in 8001..=8018 {
        let (ty, kind) = match id {
            8001 => (ItemType::MeleeWeapon, WeenieType::MeleeWeapon),
            8002 => (ItemType::MissileWeapon, WeenieType::MissileLauncher),
            8017 => (ItemType::MissileWeapon, WeenieType::Missile),
            8003 => (ItemType::Armor, WeenieType::Clothing),
            8004 => (ItemType::Clothing, WeenieType::Clothing),
            8005 => (ItemType::Jewelry, WeenieType::Generic),
            8006 => (ItemType::Gem, WeenieType::Gem),
            8007 => (ItemType::Caster, WeenieType::Caster),
            8008 => (ItemType::Misc, WeenieType::Scroll),
            8009 => (ItemType::SpellComponents, WeenieType::SpellComponent),
            _ => (ItemType::Misc, WeenieType::Generic),
        };
        let template = setup_weenie(id, &format!("synthetic-{id}"), kind, "Synthetic")
            .with_int(PropertyInt::ItemType, ty.0 as i32)
            .with_int(PropertyInt::Value, 100)
            .with_int(PropertyInt::Damage, 10)
            .with_int(PropertyInt::WeaponTime, 50)
            .with_int(PropertyInt::ArmorLevel, 20)
            .with_int(PropertyInt::EncumbranceVal, 100)
            .with_int(PropertyInt::ValidLocations, EquipMask::ChestArmor.0 as i32)
            .with_int(PropertyInt::WeaponSkill, Skill::Sword.0)
            .with_int(PropertyInt::MaxStackSize, 100)
            .with_int(PropertyInt::StackUnitEncumbrance, 1)
            .with_int(PropertyInt::StackUnitValue, 100)
            .with_int(PropertyInt::TsysMutationData, 0x10000)
            .with_int(
                PropertyInt::DamageType,
                if id == 8002 {
                    DamageType::Acid.0
                } else {
                    DamageType::Slash.0
                },
            )
            .with_int(
                PropertyInt::DefaultCombatStyle,
                if id == 8017 { 0x80 } else { 1 },
            )
            .with_float(PropertyFloat::DamageVariance, 0.4)
            .with_float(PropertyFloat::DamageMod, 1.5)
            .with_float(PropertyFloat::ArmorModVsAcid, 1.2);
        let template = match (id, defense) {
            (8001, Some(d)) => template.with_float(PropertyFloat::WeaponDefense, d),
            _ => template,
        };
        let template = if matches!(id, 8001 | 8018) {
            template.with_did(PropertyDataId::ClothingBase, CLOTHING)
        } else {
            template
        };
        content = content.weenie(template);
    }
    content = content.weenie(generator(
        8099,
        WeeniePropertiesGenerator {
            probability: -1.0,
            weenie_class_id: 99,
            init_create: 1,
            max_create: 1,
            where_create: RegenLocationType::Treasure.0,
            ..Default::default()
        },
    ));
    h.w.content = Arc::new(content);
    h
}
#[test]
fn counts_precede_independent_slot_chances_and_disabled_groups_consume_no_draws() {
    let p = policy();
    let mut h = harness(&p);
    let mut row = row();
    row.groups = [SlotGroup::default(); 6];
    row.groups[4] = SlotGroup {
        chance: 50,
        min: 2,
        max: 2,
    };
    let mut r = Script([2, 49, 0, 0, 0, 50].into());
    let made = source_loot::generate_with(&mut h.w, &row, &p, &mut r);
    assert_eq!(made.len(), 1);
    assert_eq!(made[0].biota.weenie_class_id, 8011);
    assert!(r.0.is_empty());
    row.groups[4] = SlotGroup::default();
    assert!(source_loot::generate_with(&mut h.w, &row, &p, &mut r).is_empty());
}
#[test]
fn weighted_integer_boundaries_and_zero_weight_fallback_are_explicit() {
    assert_eq!(rng::weighted(&mut Script([2].into()), &[3, 2]), 0);
    assert_eq!(rng::weighted(&mut Script([3].into()), &[3, 2]), 1);
    assert_eq!(rng::weighted(&mut Script([1].into()), &[0, 0]), 1);
    assert_eq!(rng::favored(&mut Low, 3, 6, Favor::Mid, 2.0, 0.0), 3);
    assert_eq!(rng::real(&mut Low, 0.75, 1.0, None, 0.0, 0.0), 0.75);
    assert_eq!(rng::modifier_round(1.1234), 1.123);
}

#[test]
fn chance_boundaries_preserve_source_float_percentages_before_quality() {
    assert!(rng::chance(&mut Script([30].into()), 0.3, 0.0));
    assert!(!rng::chance(&mut Script([31].into()), 0.3, 0.0));
    assert!(rng::chance(&mut Script([14].into()), 0.1, 0.25));
    assert!(!rng::chance(&mut Script([15].into()), 0.1, 0.25));
}
#[test]
fn all_six_groups_and_each_pool_family_create_items() {
    let p = policy();
    let mut h = harness(&p);
    let all = source_loot::generate_with(&mut h.w, &row(), &p, &mut Low);
    assert_eq!(all.len(), 6);
    for kind in [
        "melee-weapons",
        "missile-weapons",
        "armor",
        "clothing",
        "jewelry",
        "gems",
        "casters",
        "scrolls",
        "components",
        "manaStones",
        "healingKits",
        "potions",
        "food",
        "coins",
        "lockpicks",
        "parchment",
    ] {
        let tier = if matches!(kind, "manaStones" | "potions") {
            2
        } else {
            1
        };
        assert!(
            source_loot::generate_kind(&mut h.w, &p, &p.tiers[&tier], kind, 0.0, &mut Low)
                .is_some(),
            "{kind}"
        );
    }
}
#[test]
fn direct_launcher_armor_and_mundane_mutations_do_not_use_ace_scripts() {
    let p = policy();
    let mut h = harness(&p);
    let melee =
        source_loot::generate_kind(&mut h.w, &p, &p.tiers[&1], "melee-weapons", 0.0, &mut Low)
            .unwrap();
    assert_eq!(melee.get_property(PropertyInt::Damage), Some(12));
    assert_eq!(melee.get_property(PropertyInt::WeaponTime), Some(25));
    assert_eq!(melee.get_property(PropertyFloat::DamageVariance), Some(0.4));
    let bow =
        source_loot::generate_kind(&mut h.w, &p, &p.tiers[&1], "missile-weapons", 0.0, &mut Low)
            .unwrap();
    assert_eq!(bow.get_property(PropertyFloat::DamageMod), Some(1.8));
    assert_eq!(bow.get_property(PropertyInt::Damage), Some(10));
    let armor =
        source_loot::generate_kind(&mut h.w, &p, &p.tiers[&1], "armor", 0.0, &mut Low).unwrap();
    assert_eq!(armor.get_property(PropertyInt::ArmorLevel), Some(30));
    assert_eq!(armor.get_property(PropertyInt::EncumbranceVal), Some(80));
    assert_eq!(
        armor.get_property(PropertyFloat::ArmorModVsAcid),
        Some(1.2),
        "source integer increment is zero"
    );
    let food =
        source_loot::generate_kind(&mut h.w, &p, &p.tiers[&1], "food", 0.0, &mut Low).unwrap();
    assert_eq!(food.get_property(PropertyInt::Value), Some(100));
    assert_eq!(food.get_property(PropertyInt::ResistItemAppraisal), None);
}
#[test]
fn gems_are_single_cast_and_clothing_is_single_spell() {
    let mut p = policy();
    p.tiers.get_mut(&1).unwrap().chance_of_spells = 1.0;
    let mut h = harness(&p);
    let gem =
        source_loot::generate_kind(&mut h.w, &p, &p.tiers[&1], "gems", 0.0, &mut Low).unwrap();
    assert_eq!(gem.biota.properties_spell_book.as_ref().unwrap().len(), 1);
    assert_eq!(gem.get_property(PropertyDataId::Spell), Some(1));
    assert_eq!(gem.get_property(PropertyInt::ItemDifficulty), Some(0));
    assert_eq!(
        gem.get_property(PropertyInt::ItemCurMana),
        gem.get_property(PropertyInt::ItemManaCost)
    );
    assert_eq!(
        gem.get_property(PropertyInt::ItemCurMana),
        Some(1),
        "synthetic base mana zero floors to one"
    );
    let clothing =
        source_loot::generate_kind(&mut h.w, &p, &p.tiers[&1], "clothing", 0.0, &mut Low).unwrap();
    assert_eq!(
        clothing.biota.properties_spell_book.as_ref().unwrap().len(),
        1
    );
    assert_eq!(
        clothing.get_property(PropertyInt::HeritageGroup),
        Some(1),
        "Aluvian is not the invalid enum value"
    );
    assert_eq!(
        clothing.get_property(PropertyInt::ItemAllegianceRankLimit),
        Some(2)
    );
}
/// The least of every roll, counted.
#[derive(Debug, Default)]
struct Counted(usize);
impl LootRng for Counted {
    fn unit(&mut self) -> f64 {
        self.0 += 1;
        0.0
    }
}
/// Launch's magic loot of every kind but gems may be for a heritage, by the same rolls whether or
/// not the world has rows for it. In a world whose rules ask for its rows, a kind without one never
/// is, and one with a row draws its heritage from it; an entry with a heritage of its own keeps it.
/// Divergence: V-loot-heritage
#[test]
fn a_world_can_say_which_of_launchs_loot_is_for_a_heritage() {
    use empyrean_common::era::LootHeritage as Rule;
    use empyrean_content::loot_pools::{HeritageDraw, LootHeritage};
    const KINDS: [&str; 5] = [
        "melee-weapons",
        "missile-weapons",
        "armor",
        "clothing",
        "jewelry",
    ];
    let mut p = policy();
    p.tiers.get_mut(&1).unwrap().chance_of_spells = 1.0;
    p.pools.get_mut("armor").unwrap()[0].entries[0].heritage = Some("Gharu'ndim".into());
    let rows = ["Weapon", "Armor", "Clothing"]
        .into_iter()
        .fold(content(), |c, kind| {
            c.loot_heritage(LootHeritage {
                kind: kind.into(),
                chance: 25,
                draws: vec![HeritageDraw {
                    heritage: "Sho".into(),
                    weight: 1,
                }],
            })
        });
    let whose = |h: &mut H, kind: &str| {
        let mut r = Counted::default();
        let o = source_loot::generate_kind(&mut h.w, &p, &p.tiers[&1], kind, 0.0, &mut r).unwrap();
        (o.get_property(PropertyInt::HeritageGroup), r.0)
    };
    let mut with = harness_of(&p, None, rows);
    let mut without = harness(&p);
    for kind in KINDS {
        let launch = whose(&mut with, kind);
        assert_eq!(launch, whose(&mut without, kind), "{kind}");
        let its = if kind == "armor" { 2 } else { 1 };
        assert_eq!(launch.0, Some(its), "{kind}");
    }
    let mut rules = *EraId::Launch.rules();
    rules.loot_heritage = Rule::Requirement;
    with.w.era = Box::leak(Box::new(rules));
    let got = KINDS.map(|kind| whose(&mut with, kind).0);
    assert_eq!(got, [Some(3), Some(3), Some(2), Some(3), None]);
}
#[test]
fn caster_use_spell_is_separate_and_has_source_spellcraft_floor() {
    let p = policy();
    let mut h = harness(&p);
    let caster =
        source_loot::generate_kind(&mut h.w, &p, &p.tiers[&1], "casters", 0.0, &mut Low).unwrap();
    assert_eq!(caster.get_property(PropertyDataId::Spell), Some(1));
    assert!(caster
        .biota
        .properties_spell_book
        .as_ref()
        .is_none_or(|b| b.is_empty()));
    assert_eq!(caster.get_property(PropertyInt::ItemSpellcraft), Some(25));
    assert_eq!(caster.get_property(PropertyDataId::ItemSkillLimit), None);
}
#[test]
fn typed_dispatch_works_and_launch_does_not_fall_back_to_ace() {
    let p = policy();
    let mut h = harness(&p);
    let profile = lgf::death_loot_profile(&h.w, 99, None).unwrap();
    assert_eq!(lgf::create_death_loot(&mut h.w, &profile).len(), 6);
    assert!(lgf::death_loot_profile(&h.w, PYREALS_DID, None).is_none());
    h.creature(Class::Creature, MONSTER, "Loot creature");
    h.o_mut(MONSTER)
        .set_property(PropertyInt::ItemsCapacity, 100);
    h.o_mut(MONSTER)
        .set_property(PropertyDataId::DeathTreasureType, 99);
    assert_eq!(
        creature_death::death_treasure(&h.w, MONSTER)
            .unwrap()
            .tier(),
        1
    );
    h.o_mut(MONSTER)
        .set_property(PropertyDataId::InventoryTreasureType, 99);
    creature_equipment::generate_inventory_treasure(&mut h.w, MONSTER);
    assert_eq!(
        empyrean_world::world_objects::container::inventory(h.o(MONSTER)).len(),
        6
    );
}

#[test]
fn material_and_elemental_mutation_keep_base_identity_and_price_the_generated_material() {
    let mut p = policy();
    let c = &mut p.pools.get_mut("melee-weapons").unwrap()[0];
    c.possible_materials = vec!["metal".into()];
    c.entries[0].elemental_variants = vec![8002];
    c.mutation_bands[0].elemental_chance = 1.0;
    let mut h = harness(&p);
    let item =
        source_loot::generate_kind(&mut h.w, &p, &p.tiers[&1], "melee-weapons", 0.0, &mut Low)
            .unwrap();
    assert_eq!(item.biota.weenie_class_id, 8001);
    assert_eq!(
        item.get_property(PropertyInt::DamageType),
        Some(DamageType::Acid.0)
    );
    assert_eq!(item.get_property(PropertyInt::MaterialType), Some(61));
    assert_eq!(item.get_property(PropertyInt::Value), Some(180));
    assert_eq!(item.get_property(PropertyInt::UiEffects), Some(0x100));
}
#[test]
fn thrown_stacks_keep_mutated_damage_and_total_value() {
    let mut p = policy();
    p.pools.get_mut("missile-weapons").unwrap().remove(0);
    p.pools.get_mut("missile-weapons").unwrap()[0].entries[0].stack_size = 10;
    let mut h = harness(&p);
    let mut item =
        source_loot::generate_kind(&mut h.w, &p, &p.tiers[&1], "missile-weapons", 0.0, &mut Low)
            .unwrap();
    assert_eq!(item.get_property(PropertyInt::Damage), Some(12));
    assert_eq!(item.get_property(PropertyFloat::DamageMod), Some(1.5));
    assert_eq!(item.get_property(PropertyInt::StackSize), Some(10));
    assert_eq!(item.get_property(PropertyInt::MaxStackSize), Some(10));
    assert_eq!(item.get_property(PropertyInt::EncumbranceVal), Some(10));
    assert_eq!(item.get_property(PropertyInt::Value), Some(900));
    assert_eq!(item.get_property(PropertyInt::StackUnitValue), Some(90));
    // Stack helpers used by splitting and consumption retain the generated price and damage.
    item.set_stack_size(Some(4));
    assert_eq!(item.get_property(PropertyInt::Value), Some(360));
    assert_eq!(item.get_property(PropertyInt::Damage), Some(12));
}
#[test]
fn base_tier_fallback_never_selects_an_entry_above_the_loot_tier() {
    let mut p = policy();
    p.pools.get_mut("melee-weapons").unwrap()[0].entries[0].base_tier = 2;
    let mut h = harness(&p);
    assert!(
        source_loot::generate_kind(&mut h.w, &p, &p.tiers[&1], "melee-weapons", 0.0, &mut Low)
            .is_none()
    );
    assert!(
        source_loot::generate_kind(&mut h.w, &p, &p.tiers[&2], "melee-weapons", 0.0, &mut Low)
            .is_some()
    );
    p.pools.get_mut("melee-weapons").unwrap()[0].entries[0].base_tier = 0;
    assert!(
        source_loot::generate_kind(&mut h.w, &p, &p.tiers[&1], "melee-weapons", 0.0, &mut Low)
            .is_some()
    );
}
#[test]
fn local_dependency_validation_rejects_missing_templates_and_spells() {
    let p = policy();
    let h = harness(&p);
    source_loot::validate_local_inputs(&h.w, &p).unwrap();
    let mut bad = p.clone();
    bad.pools.get_mut("gems").unwrap()[0].entries[0].wcid = 999999;
    assert!(source_loot::validate_local_inputs(&h.w, &bad).is_err());
    let mut bad = p;
    for families in bad.spells.values_mut() {
        families[0].spells[0] = 999999;
    }
    assert!(source_loot::validate_local_inputs(&h.w, &bad).is_err());
}

#[test]
fn grouped_loot_reaches_corpses_and_treasure_generators() {
    let p = policy();
    let mut h = harness(&p);
    h.load_landblock();
    let generator = h.place_new(8099, GEN);
    h.regenerate(generator);
    assert_eq!(h.spawned(generator).len(), 6);
    h.creature(Class::Creature, MONSTER, "Creature");
    h.o_mut(MONSTER)
        .set_property(PropertyDataId::DeathTreasureType, 99);
    assert!(lm::add_object(&mut h.w, MONSTER, false));
    creature_death::create_corpse(&mut h.w, MONSTER, None, false);
    let corpse = (0x80000000..0x80000100)
        .map(ObjectGuid::new)
        .find(|g| h.w.objects.get(*g).is_some_and(WorldObject::is_corpse))
        .unwrap();
    assert_eq!(creature_death::container_inventory(&h.w, corpse).len(), 6);
}

#[derive(Debug)]
struct High;
impl LootRng for High {
    fn unit(&mut self) -> f64 {
        0.999999
    }
}

#[test]
fn highest_tier_uses_its_mutation_band_and_sixth_spell_level_with_bounded_value() {
    let mut p = policy();
    let t = p.tiers.get_mut(&5).unwrap();
    t.chance_of_spells = 1.0;
    t.min_spell_level = 6;
    t.max_spell_level = 6;
    t.preferred_spell_level = 6;
    p.profile.spell_properties.spell_power = vec![20, 40, 60, 80, 100, 120];
    p.profile.spell_properties.spell_mana = vec![10, 20, 30, 40, 50, 60];
    let band = &mut p.pools.get_mut("melee-weapons").unwrap()[0].mutation_bands[4];
    band.min_damage_bonus = 20;
    band.max_damage_bonus = 20;
    let mut h = harness(&p);
    let item =
        source_loot::generate_kind(&mut h.w, &p, &p.tiers[&5], "melee-weapons", 0.0, &mut High)
            .unwrap();
    assert_eq!(item.get_property(PropertyInt::Damage), Some(30));
    assert_eq!(item.get_property(PropertyInt::ItemMaxMana), Some(60));
    assert_eq!(item.get_property(PropertyInt::ItemSpellcraft), Some(132));
    assert_eq!(item.get_property(PropertyInt::Value), Some(1430));
    assert_eq!(
        item.get_property(PropertyInt::ResistItemAppraisal),
        Some(225)
    );
}
#[test]
fn spell_count_cap_is_total_and_single_spell_kinds_ignore_the_rolled_extra_count() {
    let mut p = policy();
    p.tiers.get_mut(&1).unwrap().chance_of_spells = 1.0;
    for name in ["armor-item", "clothing-item"] {
        let pool = p.spells.get_mut(name).unwrap();
        for n in 0..2 {
            let mut family = pool[0].clone();
            family.spell_name = format!("Extra {n}");
            pool.push(family);
        }
    }
    let mut h = harness(&p);
    let armor =
        source_loot::generate_kind(&mut h.w, &p, &p.tiers[&1], "armor", 0.0, &mut High).unwrap();
    assert_eq!(armor.get_property(PropertyInt::ItemMaxMana), Some(90));
    let clothing =
        source_loot::generate_kind(&mut h.w, &p, &p.tiers[&1], "clothing", 0.0, &mut High).unwrap();
    assert_eq!(clothing.get_property(PropertyInt::ItemMaxMana), Some(30));
}
#[test]
fn source_item_rank_gate_is_enforced_without_changing_eor() {
    let p = policy();
    let mut h = harness(&p);
    h.creature(Class::Player, PLAYER, "Player");
    let mut session = empyrean_world::sessions::SessionData::default();
    session.set_player(Some(PLAYER));
    h.w.sessions.insert(
        empyrean_net::SessionId {
            client_id: 1,
            generation: 1,
        },
        session,
    );
    h.o_mut(PLAYER).set_property(PropertyInt::AllegianceRank, 1);
    let guid = ObjectGuid::new(0x80001000);
    let mut item = WorldObject::allocate(Class::WorldObject);
    item.guid = guid;
    item.biota.id = guid.full();
    item.set_property(PropertyInt::ItemAllegianceRankLimit, 2);
    h.w.objects.insert(item).unwrap();
    use empyrean_world::world_objects::world_object_use::world_object_check_use_requirements as check;
    assert!(!check(&mut h.w, guid, PLAYER).success);
    h.o_mut(PLAYER).set_property(PropertyInt::AllegianceRank, 2);
    assert!(check(&mut h.w, guid, PLAYER).success);
    h.o_mut(PLAYER).set_property(PropertyInt::AllegianceRank, 1);
    h.w.era = EraId::Eor.rules();
    assert!(check(&mut h.w, guid, PLAYER).success);
}

const CLOTHING: u32 = 0x1000_0001;
fn iron() -> u32 {
    empyrean_content::loot::material_id("iron").unwrap()
}
/// The harness's dats, with a clothing table at `CLOTHING` holding these palette templates.
fn with_clothing_table(h: &mut H, templates: &[u32]) {
    let table = ClothingTable {
        id: DataId(CLOTHING),
        clothing_base_buckets: 0,
        clothing_bases: BTreeMap::new(),
        palette_template_buckets: 0,
        palette_templates: templates
            .iter()
            .map(|t| {
                (
                    *t,
                    dereth_assets::motion::PaletteTemplate {
                        icon: DataId(0),
                        subpalette_effects: Vec::new(),
                    },
                )
            })
            .collect(),
    };
    h.w.dats = empyrean_testkit::dats::with_stat_tables(FakeDats::new())
        .with_spell_table(spell_table())
        .with_portal(CLOTHING, table)
        .build()
        .expect("fake dats");
}
/// Swords made of metal, and the looks iron takes on color code 1, the synthetic items' code.
fn with_iron_looks(looks: Vec<Look>) -> SourceLootPolicy {
    let mut p = policy();
    p.pools.get_mut("melee-weapons").unwrap()[0].possible_materials = vec!["metal".into()];
    p.material_looks = vec![MaterialLooks {
        color_code: 1,
        material: iron(),
        looks,
    }];
    p.validate().unwrap();
    p
}
fn look(template: u32, weight: u32, shade: (f64, f64)) -> Look {
    Look {
        template,
        weight,
        shade_min: shade.0,
        shade_max: shade.1,
    }
}
fn sword(h: &mut H, p: &SourceLootPolicy, r: &mut impl LootRng) -> WorldObject {
    source_loot::generate_kind(&mut h.w, p, &p.tiers[&1], "melee-weapons", 0.0, r).unwrap()
}

/// Divergence: V466
#[test]
fn a_material_takes_only_a_look_its_clothing_table_has_with_a_shade_inside_the_band() {
    let p = with_iron_looks(vec![look(5, 10_000, (0.0, 1.0)), look(9, 1, (0.25, 0.25))]);
    let mut h = harness(&p);
    with_clothing_table(&mut h, &[2, 9]);
    let item = sword(&mut h, &p, &mut Low);
    assert_eq!(
        item.get_property(PropertyInt::MaterialType),
        Some(iron() as i32)
    );
    assert_eq!(item.get_property(PropertyInt::PaletteTemplate), Some(9));
    assert_eq!(item.get_property(PropertyFloat::Shade), Some(0.25));
    assert_eq!(
        item.get_property(PropertyFloat::Shade2),
        Some(0.0),
        "the lining's shade is drawn on its own"
    );
}

/// Divergence: V466
#[test]
fn any_stands_for_each_template_the_clothing_table_has() {
    let p = with_iron_looks(vec![look(0, 1, (0.0, 1.0))]);
    let mut h = harness(&p);
    with_clothing_table(&mut h, &[2, 9, 14]);
    let low = sword(&mut h, &p, &mut Low);
    assert_eq!(low.get_property(PropertyInt::PaletteTemplate), Some(2));
    let high = sword(&mut h, &p, &mut High);
    assert_eq!(high.get_property(PropertyInt::PaletteTemplate), Some(14));
}

/// Divergence: V466
#[test]
fn an_item_keeps_its_own_colors_without_a_row_a_clothing_table_or_a_template_it_has() {
    // A look only for another color code.
    let mut p = with_iron_looks(vec![look(9, 1, (0.0, 1.0))]);
    p.material_looks[0].color_code = 2;
    let mut h = harness(&p);
    with_clothing_table(&mut h, &[9]);
    let item = sword(&mut h, &p, &mut Low);
    assert_eq!(
        item.get_property(PropertyInt::MaterialType),
        Some(iron() as i32)
    );
    assert_eq!(item.get_property(PropertyInt::PaletteTemplate), None);
    assert_eq!(item.get_property(PropertyFloat::Shade), None);
    // The row's only template is missing from the table.
    let p = with_iron_looks(vec![look(9, 1, (0.0, 1.0))]);
    let mut h = harness(&p);
    with_clothing_table(&mut h, &[2]);
    let item = sword(&mut h, &p, &mut Low);
    assert_eq!(item.get_property(PropertyInt::PaletteTemplate), None);
    // No clothing table in the files at all.
    let mut h = harness(&p);
    let item = sword(&mut h, &p, &mut Low);
    assert_eq!(item.get_property(PropertyInt::PaletteTemplate), None);
}

/// A misc `dinnerware` kind made of metal, which the valuables slot rolls beside components alone.
fn with_dinnerware() -> SourceLootPolicy {
    let mut p = policy();
    let misc = p.pools.get_mut("misc").unwrap();
    misc.retain(|c| !matches!(c.category.as_str(), "coins" | "lockpicks" | "parchment"));
    let mut dinnerware = misc[0].clone();
    dinnerware.category = "dinnerware".into();
    dinnerware.entries.truncate(1);
    dinnerware.entries[0].wcid = 8018;
    dinnerware.entries[0].base_tier = 1;
    dinnerware.entries[0].possible_materials = vec!["metal".into()];
    misc.push(dinnerware);
    p.validate().unwrap();
    p
}
fn valuable(h: &mut H, p: &SourceLootPolicy) -> WorldObject {
    let mut row = row();
    row.groups = [SlotGroup::default(); 6];
    row.groups[5] = SlotGroup {
        chance: 100,
        min: 1,
        max: 1,
    };
    let mut made = source_loot::generate_with(&mut h.w, &row, p, &mut Low);
    assert_eq!(made.len(), 1);
    made.remove(0)
}

/// Divergence: V466
#[test]
fn dinnerware_drops_as_a_valuable_in_a_material_that_prices_it() {
    let p = with_dinnerware();
    let mut h = harness(&p);
    let item = valuable(&mut h, &p);
    assert_eq!(item.biota.weenie_class_id, 8018);
    assert_eq!(
        item.get_property(PropertyInt::MaterialType),
        Some(iron() as i32)
    );
    assert_eq!(
        item.get_property(PropertyInt::Value),
        Some(200),
        "iron doubles the synthetic value"
    );
}

/// Divergence: V466
#[test]
fn a_world_on_the_first_port_gives_mundane_items_no_material() {
    let mut p = with_dinnerware();
    p.algorithm = empyrean_content::loot::ALGORITHM_V1.into();
    p.algorithm_revision = empyrean_content::loot::SOURCE_REVISION_V1.into();
    p.validate().unwrap();
    let mut h = harness(&p);
    let item = valuable(&mut h, &p);
    assert_eq!(item.biota.weenie_class_id, 8018);
    assert_eq!(item.get_property(PropertyInt::MaterialType), None);
    assert_eq!(item.get_property(PropertyInt::Value), Some(100));
}

/// The slot group each synthetic item comes from: weapon, armor, item, magic item, consumable,
/// valuable.
fn group_of(wcid: u32) -> usize {
    match wcid {
        8001 | 8002 | 8017 => 0,
        8003 | 8004 => 1,
        8005 | 8006 => 2,
        8007 | 8008 | 8010 => 3,
        8011..=8013 => 4,
        _ => 5,
    }
}

/// Divergence: V552
#[test]
fn an_ac1999_corpse_lists_its_loot_in_the_order_it_was_made() {
    let p = policy();
    let mut h = harness(&p);
    h.load_landblock();
    h.creature(Class::Creature, MONSTER, "Creature");
    h.o_mut(MONSTER)
        .set_property(PropertyDataId::DeathTreasureType, 99);
    assert!(lm::add_object(&mut h.w, MONSTER, false));
    creature_death::create_corpse(&mut h.w, MONSTER, None, false);
    let corpse = (0x80000000..0x80000100)
        .map(ObjectGuid::new)
        .find(|g| h.w.objects.get(*g).is_some_and(WorldObject::is_corpse))
        .unwrap();
    let mut items: Vec<_> = creature_death::container_inventory(&h.w, corpse)
        .into_iter()
        .map(|g| {
            let o = h.o(g);
            (o.placement_position(), group_of(o.biota.weenie_class_id))
        })
        .collect();
    items.sort_by_key(|(placement, _)| *placement);
    let groups: Vec<_> = items.into_iter().map(|(_, group)| group).collect();
    assert_eq!(groups, [0, 1, 2, 3, 4, 5], "weapons first, valuables last");
}

/// Divergence: V552
#[test]
fn a_container_is_given_ac1999_loot_last_first() {
    let p = policy();
    let mut h = harness(&p);
    let profile = lgf::death_loot_profile(&h.w, 99, None).unwrap();
    let made: Vec<_> = lgf::create_death_loot(&mut h.w, &profile)
        .iter()
        .map(|o| group_of(o.biota.weenie_class_id))
        .collect();
    assert_eq!(made, [0, 1, 2, 3, 4, 5]);
    let into_container: Vec<_> = lgf::create_container_loot(&mut h.w, &profile)
        .iter()
        .map(|o| group_of(o.biota.weenie_class_id))
        .collect();
    assert_eq!(into_container, [5, 4, 3, 2, 1, 0]);
}

/// `p`'s weapons, each band rolling attack and defense bonuses of `lo` to `hi` percent, each at
/// `chance`.
fn with_weapon_bonuses(mut p: SourceLootPolicy, lo: f64, hi: f64, chance: f64) -> SourceLootPolicy {
    for kind in ["melee-weapons", "missile-weapons"] {
        for c in p.pools.get_mut(kind).unwrap() {
            for b in &mut c.mutation_bands {
                b.min_melee_defense_bonus = lo;
                b.max_melee_defense_bonus = hi;
                b.melee_defense_bonus_chance = chance;
                b.min_attack_skill_bonus = lo;
                b.max_attack_skill_bonus = hi;
                b.attack_skill_bonus_chance = chance;
            }
        }
    }
    p.validate().unwrap();
    p
}

/// `p` as the second port wrote it.
fn second_port(mut p: SourceLootPolicy) -> SourceLootPolicy {
    p.algorithm = empyrean_content::loot::ALGORITHM_V2.into();
    p.algorithm_revision = empyrean_content::loot::SOURCE_REVISION_V2.into();
    p.validate().unwrap();
    p
}

/// Under the third port a rolled defense bonus adds to the weapon's own: a Jitte's +4% and a
/// rolled +3% make +7%. Under the second it took the weapon's own place.
/// Divergence: V466
#[test]
fn a_rolled_defense_bonus_adds_to_the_weapons_own_under_the_third_port() {
    let p = with_weapon_bonuses(policy(), 3.0, 3.0, 1.0);
    let mut h = harness_with(&p, Some(1.04));
    let item = sword(&mut h, &p, &mut Low);
    assert_eq!(item.biota.weenie_class_id, 8001);
    assert_eq!(item.get_property(PropertyFloat::WeaponDefense), Some(1.07));
    assert_eq!(
        item.get_property(PropertyFloat::WeaponOffense),
        Some(1.03),
        "an attack bonus over a weapon of none"
    );
    let p2 = second_port(p);
    let mut h = harness_with(&p2, Some(1.04));
    let item = sword(&mut h, &p2, &mut Low);
    assert_eq!(item.get_property(PropertyFloat::WeaponDefense), Some(1.03));
}

/// A seeded stream of draws.
#[derive(Debug)]
struct Seeded(u64);
impl LootRng for Seeded {
    fn unit(&mut self) -> f64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        #[allow(clippy::cast_precision_loss)]
        let v = (self.0 >> 11) as f64 / (1u64 << 53) as f64;
        v
    }
}

/// An item's class and properties, in the order they were set.
fn properties(o: &WorldObject) -> String {
    let b = &o.biota;
    format!(
        "{} {:?} {:?} {:?} {:?} {:?}",
        b.weenie_class_id,
        b.properties_int
            .as_ref()
            .map(|d| d.iter().collect::<Vec<_>>()),
        b.properties_float
            .as_ref()
            .map(|d| d.iter().collect::<Vec<_>>()),
        b.properties_did
            .as_ref()
            .map(|d| d.iter().collect::<Vec<_>>()),
        b.properties_string
            .as_ref()
            .map(|d| d.iter().collect::<Vec<_>>()),
        b.properties_bool
            .as_ref()
            .map(|d| d.iter().collect::<Vec<_>>()),
    )
}

/// With no attack or defense modifier of a weapon's own (as no pool weapon of a world converted
/// before the third port has), the third port makes the second's loot from the same draws, but for
/// a rolled bonus, which it keeps to hundredths where the second kept thousandths. A world keeps
/// the port it was converted with, so its loot doesn't move.
/// Divergence: V466
#[test]
fn with_no_modifier_of_a_weapons_own_the_third_port_keeps_the_seconds_bonus_to_hundredths() {
    let p3 = with_weapon_bonuses(policy(), 0.0, 10.0, 0.5);
    let p2 = second_port(p3.clone());
    let (mut bonuses, mut moved) = (0, 0);
    let props = [PropertyFloat::WeaponDefense, PropertyFloat::WeaponOffense];
    for kind in ["melee-weapons", "missile-weapons"] {
        let (mut h3, mut h2) = (harness(&p3), harness(&p2));
        for seed in 0..200 {
            let mut a = source_loot::generate_kind(
                &mut h3.w,
                &p3,
                &p3.tiers[&1],
                kind,
                0.0,
                &mut Seeded(seed),
            )
            .unwrap();
            let mut b = source_loot::generate_kind(
                &mut h2.w,
                &p2,
                &p2.tiers[&1],
                kind,
                0.0,
                &mut Seeded(seed),
            )
            .unwrap();
            for f in props {
                let (third, second) = (a.get_property(f), b.get_property(f));
                assert_eq!(
                    third,
                    second.map(|v: f64| (v * 100.0).round() / 100.0),
                    "{kind} seed {seed} {f:?}"
                );
                bonuses += usize::from(third.is_some());
                moved += usize::from(third != second);
                a.remove_property(f);
                b.remove_property(f);
            }
            assert_eq!(
                properties(&a),
                properties(&b),
                "{kind} seed {seed}: all else alike"
            );
        }
    }
    assert!(
        bonuses > 100 && moved > 0,
        "bonuses {bonuses}, moved {moved}"
    );
}
