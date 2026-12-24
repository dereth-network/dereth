//! Divergence: V-loot-heritage
//! A world whose rules ask for it makes some of its magic loot for one heritage: how often, by kind
//! of item, and whose are the world's rows'. Such an item asks for a quarter of its spellcraft less
//! Arcane Lore, and names its heritage as the first clients read it and as the later ones do; or,
//! under the rule for loot from April 2010 on, it asks for as much less and names none. A world
//! without the rule rolls nothing for it.
//! Fixture: small worlds of synthetic weenies, pools, spells and rows, with no land.

use std::collections::BTreeMap;
use std::sync::Arc;

use dereth_client_model::appraisal_model::inq;
use empyrean_common::era::{EraExt, EraId, EraRules, LootHeritage as Rule};
use empyrean_common::thread_safe_random::ThreadSafeRandom;
use empyrean_content::loot_pools::{
    HeritageDraw, LootHeritage, LootPool, LootSpells, PoolEntry, SpellFamily,
};
use empyrean_content::models::world::{Spell as DbSpell, TreasureDeath, Weenie};
use empyrean_content::MemContent;
use empyrean_dat::FakeDats;
use empyrean_entity::enums::{PropertyInt, PropertyString, Skill, WeenieType};
use empyrean_tables::enums::{TreasureHeritageGroup, TreasureItemCategory, TreasureItemType};
use empyrean_world::factories::loot_generation_factory as lgf;
use empyrean_world::loot_pools::{ForHeritage, WorldHeritages};
use empyrean_world::network::structure::appraise_info;
use empyrean_world::world_objects::world_object::WorldObject;
use empyrean_world::World;

use crate::support::treasure_world::{spell_table, H, PLAYER};

const MACE: u32 = 1_000_001;
const WAND: u32 = 1_000_002;
const COAT: u32 = 1_000_003;
const SHIRT: u32 = 1_000_004;
const RING: u32 = 1_000_005;
const BOWL: u32 = 1_000_006;
const GEM: u32 = 1_000_007;
const SHO_MACE: u32 = 1_000_008;
/// The one spell the synthetic loot is enchanted with, of power 200.
const SPELL: u32 = 40;

const DRAWN: [&str; 3] = ["Aluvian", "Gharu'ndim", "Sho"];

fn row(kind: &str, chance: u32) -> LootHeritage {
    LootHeritage {
        kind: kind.into(),
        chance,
        draws: ["Aluvian", "Gharundim", "Sho"]
            .map(|heritage| HeritageDraw {
                heritage: heritage.into(),
                weight: 1,
            })
            .into(),
    }
}

/// Every kind's row, at `chance`.
fn every_kind(chance: u32) -> Vec<LootHeritage> {
    [
        "Weapon",
        "Caster",
        "Armor",
        "Clothing",
        "Jewelry",
        "ArtObject",
    ]
    .map(|k| row(k, chance))
    .into()
}

fn content(rows: &[LootHeritage]) -> MemContent {
    let entry = |class, weapon_type: Option<&str>, armor_type: Option<&str>| PoolEntry {
        class,
        weight: 1,
        heritage: (class == SHO_MACE).then(|| "Sho".into()),
        weapon_type: weapon_type.map(Into::into),
        armor_type: armor_type.map(Into::into),
        spell_code: Some(90),
        script: None,
    };
    let pool = |kind: &str, entries| LootPool {
        kind: kind.into(),
        tier: 1,
        entries,
    };
    let thing = |class, kind, name: &str| {
        Weenie::new(class, "thing", kind)
            .with_string(PropertyString::Name, name)
            .with_int(PropertyInt::Value, 100)
            .with_int(PropertyInt::TsysMutationData, 0x0100_0001)
    };
    let mace = |class| {
        thing(class, WeenieType::MeleeWeapon, "Mace")
            .with_int(PropertyInt::WeaponSkill, Skill::HeavyWeapons.0)
    };
    let c = MemContent::new()
        .weenie(mace(MACE))
        .weenie(mace(SHO_MACE))
        .weenie(thing(WAND, WeenieType::Caster, "Wand"))
        .weenie(thing(COAT, WeenieType::Clothing, "Coat").with_int(PropertyInt::ArmorLevel, 100))
        .weenie(thing(SHIRT, WeenieType::Clothing, "Shirt"))
        .weenie(thing(RING, WeenieType::Generic, "Ring"))
        .weenie(thing(BOWL, WeenieType::Generic, "Bowl"))
        .weenie(thing(GEM, WeenieType::Gem, "Gem"))
        .loot_pool(pool(
            "Weapon",
            vec![
                entry(MACE, Some("Mace"), None),
                entry(SHO_MACE, Some("Mace"), None),
            ],
        ))
        .loot_pool(pool("Caster", vec![entry(WAND, None, None)]))
        .loot_pool(pool("Armor", vec![entry(COAT, None, Some("Leather"))]))
        .loot_pool(pool("Clothing", vec![entry(SHIRT, None, None)]))
        .loot_pool(pool("Jewelry", vec![entry(RING, None, None)]))
        .loot_pool(pool("ArtObject", vec![entry(BOWL, None, None)]))
        .loot_pool(pool("Gem", vec![entry(GEM, None, None)]))
        .loot_spells(LootSpells {
            code: 90,
            entries: vec![SpellFamily {
                levels: vec![SPELL; 8],
                weight: 1,
            }],
        })
        .spell(DbSpell {
            id: SPELL,
            ..DbSpell::default()
        });
    rows.iter().cloned().fold(c, MemContent::loot_heritage)
}

/// The era's rules, with `rule` for loot that is for a heritage, and no cantrips.
fn rules(era: EraId, rule: Rule) -> &'static EraRules {
    let mut r = *era.rules();
    r.loot_heritage = rule;
    r.features.cantrips = false;
    Box::leak(Box::new(r))
}

/// A world of the synthetic loot and `rows`, with a player to look at things.
fn world(rows: &[LootHeritage], rule: Rule) -> H {
    let mut h = H::new();
    let mut table = spell_table();
    let mut spell = table.spells[&1].clone();
    spell.power = 200;
    spell.base_mana = 50;
    // Every other spell ACE's tables give an item is the same.
    for id in 1..=6400 {
        table.spells.insert(id, spell.clone());
    }
    h.w.dats = FakeDats::new()
        .with_spell_table(table)
        .build()
        .expect("the spells");
    h.w.content = Arc::new(content(rows));
    h.w.era = rules(EraId::Eor, rule);
    h
}

fn drop_of(w: &mut World, kind: TreasureItemType, seed: u64) -> WorldObject {
    ThreadSafeRandom::seed(seed);
    let p = TreasureDeath {
        tier: 1,
        ..TreasureDeath::default()
    };
    lgf::create_random_loot_objects_of_category(w, &p, TreasureItemCategory::MagicItem, kind)
        .expect("the kind's own thing")
}

/// Whose an item is, as the text the first clients read and the number the later ones do.
fn whose(o: &WorldObject) -> Option<(String, i32)> {
    let text = o.get_property(PropertyString::ItemHeritageGroupRestriction);
    let number = o.get_property(PropertyInt::HeritageGroup);
    assert_eq!(text.is_some(), number.is_some(), "{text:?} {number:?}");
    text.zip(number)
}

/// What an item of one spell asks for in Arcane Lore: its spellcraft, less half of the skill it asks
/// for, less a quarter of its spellcraft when it is `for_heritage`.
fn asks(o: &WorldObject, for_heritage: bool) -> i32 {
    let craft = f64::from(o.item_spellcraft().expect("a magic item has a spellcraft"));
    let limit = f64::from(o.item_skill_level_limit().unwrap_or(0));
    let saved = if for_heritage { craft / 4.0 } else { 0.0 };
    #[allow(clippy::cast_possible_truncation)]
    let asked = (craft - limit / 2.0 - saved).max(0.0).floor() as i32;
    asked
}

/// Whether an item has the one spell and nothing that adds to what it asks for.
fn plain(o: &WorldObject) -> bool {
    o.biota
        .properties_spell_book
        .as_ref()
        .is_some_and(|b| b.len() == 1)
}

/// An item's class and numbers.
fn properties(o: &WorldObject) -> (u32, BTreeMap<u16, i32>) {
    let ints = o.biota.properties_int.iter().flat_map(|p| p.iter());
    let ints = ints.map(|(k, v)| (k.0, *v)).collect();
    (o.weenie_class_id(), ints)
}

const KINDS: [TreasureItemType; 6] = [
    TreasureItemType::Weapon,
    TreasureItemType::Caster,
    TreasureItemType::Armor,
    TreasureItemType::Clothing,
    TreasureItemType::Jewelry,
    TreasureItemType::ArtObject,
];

/// A world without the rule rolls the same loot whether it has rows or none: the same item from the
/// same seed, and the same roll after it. No item of it is for a heritage.
#[test]
fn a_world_without_the_rule_rolls_nothing_for_a_heritage() {
    let mut with = world(&every_kind(100), Rule::None);
    let mut without = world(&[], Rule::None);
    for era in [EraId::Eor, EraId::Infiltration] {
        with.w.era = rules(era, Rule::None);
        without.w.era = rules(era, Rule::None);
        for (kind, seed) in KINDS.iter().flat_map(|k| (0..40).map(move |s| (*k, s))) {
            let a = drop_of(&mut with.w, kind, seed);
            let after_a = ThreadSafeRandom::next(0, 999_999);
            let b = drop_of(&mut without.w, kind, seed);
            let after_b = ThreadSafeRandom::next(0, 999_999);
            assert_eq!(after_a, after_b, "{kind} {seed}");
            assert_eq!(properties(&a), properties(&b), "{kind} {seed}");
            assert_eq!(whose(&a), None);
        }
    }
    assert!(WorldHeritages::of(&with.w).is_none());
}

/// A kind of item is for a heritage as often as the world's row says, whichever kind it is; a gem
/// never is, and a kind the world has no row for never is.
#[test]
fn a_kind_of_loot_is_for_a_heritage_as_often_as_its_row_says() {
    let mut w = world(&every_kind(33), Rule::Requirement);
    for kind in KINDS {
        let n = (0..600)
            .filter(|&seed| whose(&drop_of(&mut w.w, kind, seed)).is_some())
            .count();
        assert!((150..=250).contains(&n), "{kind}: {n} of 600");
    }
    for seed in 0..100 {
        let gem = drop_of(&mut w.w, TreasureItemType::Gem, seed);
        assert_eq!(whose(&gem), None);
    }
    let mut w = world(&[row("Weapon", 100)], Rule::Requirement);
    assert!(whose(&drop_of(&mut w.w, TreasureItemType::Weapon, 1)).is_some());
    for kind in &KINDS[1..] {
        assert_eq!(whose(&drop_of(&mut w.w, *kind, 1)), None, "{kind}");
    }
}

/// An item drawn from a pool's entry for a heritage is for that one; any other's is drawn from the
/// row's, each as often as the others.
#[test]
fn an_item_drawn_for_a_heritage_is_for_that_one_and_others_draw() {
    let mut w = world(&every_kind(100), Rule::Requirement);
    let mut drawn: BTreeMap<String, u32> = BTreeMap::new();
    for seed in 0..900 {
        let o = drop_of(&mut w.w, TreasureItemType::Weapon, seed);
        let (text, number) = whose(&o).expect("every weapon is for one");
        if o.weenie_class_id() == SHO_MACE {
            assert_eq!((text.as_str(), number), ("Sho", 3));
        } else {
            assert_eq!(DRAWN[usize::try_from(number - 1).unwrap()], text);
            *drawn.entry(text).or_insert(0) += 1;
        }
    }
    assert_eq!(drawn.len(), 3, "{drawn:?}");
    assert!(drawn.values().all(|n| (200..=300).contains(n)), "{drawn:?}");
}

/// An item for a heritage asks for a quarter of its spellcraft less Arcane Lore, whether or not it
/// asks for a skill as well, and never for less than none.
#[test]
fn an_item_for_a_heritage_asks_for_a_quarter_of_its_spellcraft_less() {
    let mut all = world(&every_kind(100), Rule::Requirement);
    let mut none = world(&every_kind(100), Rule::None);
    for kind in KINDS {
        let (mut skilled, mut unskilled) = (0, 0);
        for seed in 0..60 {
            let ours = drop_of(&mut all.w, kind, seed);
            let other = drop_of(&mut none.w, kind, seed);
            assert_eq!(ours.item_spellcraft(), other.item_spellcraft());
            assert_eq!(
                ours.item_skill_level_limit(),
                other.item_skill_level_limit()
            );
            if !plain(&ours) {
                continue;
            }
            assert_eq!(ours.item_difficulty(), Some(asks(&ours, true)), "{kind}");
            assert_eq!(other.item_difficulty(), Some(asks(&other, false)), "{kind}");
            assert!(ours.item_difficulty() < other.item_difficulty());
            if ours.item_skill_level_limit().is_some() {
                skilled += 1;
            } else {
                unskilled += 1;
            }
        }
        let weapon = kind == TreasureItemType::Weapon;
        let armor = kind == TreasureItemType::Armor;
        assert_eq!(skilled > 0, weapon || armor, "{kind}");
        assert_eq!(unskilled > 0, !weapon, "{kind}");
    }
}

/// Under the rule for loot from April 2010 on, an item asks for the same quarter less as often, and
/// for no heritage.
#[test]
fn exceptional_loot_asks_for_less_and_for_no_heritage() {
    let mut w = world(&every_kind(33), Rule::Exceptional);
    let (mut less, mut n) = (0, 0);
    for seed in 0..600 {
        let o = drop_of(&mut w.w, TreasureItemType::Jewelry, seed);
        assert_eq!(whose(&o), None);
        if plain(&o) {
            n += 1;
            if o.item_difficulty() == Some(asks(&o, true)) {
                less += 1;
            } else {
                assert_eq!(o.item_difficulty(), Some(asks(&o, false)));
            }
        }
    }
    assert!(n > 300, "{n} items of one spell");
    assert!(less * 4 > n && less * 5 < n * 2, "{less} of {n}");
}

/// ACE's tables of one heritage's weapons, armor and clothing say whose the item they gave is, for
/// the end of retail and for February 2005; an item every heritage's table has may be any of
/// theirs, and one of a table for all is nobody's.
#[test]
fn aces_tables_say_whose_item_they_gave() {
    use empyrean_common::era::LootRules;
    use std::collections::BTreeSet;
    let whose = |rules, kind, class: i32| {
        let p = TreasureDeath {
            tier: 5,
            ..TreasureDeath::default()
        };
        let mut of = BTreeSet::new();
        for seed in 0..12_000 {
            ThreadSafeRandom::seed(seed);
            let magic = TreasureItemCategory::MagicItem;
            let roll = lgf::roll_wcid_with(rules, None, &p, magic, kind).expect("a roll");
            if roll.wcid.0 == class {
                of.insert(roll.drawn_for().map(|h| h.0));
            }
        }
        of.into_iter().collect::<Vec<_>>()
    };
    let (weapon, armor, clothing) = (KINDS[0], KINDS[2], KINDS[3]);
    for rules in [LootRules::EndOfRetail, LootRules::Infiltration] {
        assert_eq!(whose(rules, weapon, 363), [Some(3)], "a yumi");
        assert_eq!(whose(rules, weapon, 334), [Some(2)], "a nayin");
        assert_eq!(whose(rules, armor, 6046), [Some(2)], "an Amuli coat");
        assert_eq!(whose(rules, armor, 57), [Some(1), Some(3)], "gauntlets");
        assert_eq!(whose(rules, armor, 55), [None], "chainmail gauntlets");
        assert_eq!(whose(rules, clothing, 2589), [Some(1), Some(2)], "a smock");
    }
}

/// What a roll comes to at its limits: the last number of the chance is in, the next is out, and
/// each heritage is drawn by its weight.
#[test]
fn the_roll_takes_its_chance_and_weights_to_the_last_number() {
    let mut r = row("Armor", 25);
    r.draws[2].weight = 2;
    let rows = WorldHeritages::of_rows(&[r]);
    let roll = |rule, own, numbers: &[i32]| {
        let mut left = numbers.iter();
        let got = rows.roll(rule, TreasureItemType::Armor, own, |lo, hi| {
            let n = *left.next().expect("no more rolls than these");
            assert!((lo..=hi).contains(&n), "{n} is not in {lo}..{hi}");
            n
        });
        assert_eq!(left.next(), None, "every roll is made");
        got
    };
    let one = |h| Some(ForHeritage::One(h));
    let rule = Rule::Requirement;
    assert_eq!(roll(rule, None, &[26]), None);
    assert_eq!(
        roll(rule, None, &[25, 1]),
        one(TreasureHeritageGroup::Aluvian)
    );
    assert_eq!(roll(rule, None, &[1, 3]), one(TreasureHeritageGroup::Sho));
    assert_eq!(roll(rule, None, &[1, 4]), one(TreasureHeritageGroup::Sho));
    assert_eq!(
        roll(rule, Some(TreasureHeritageGroup::Gharundim), &[25]),
        one(TreasureHeritageGroup::Gharundim)
    );
    assert_eq!(
        roll(Rule::Exceptional, None, &[25]),
        Some(ForHeritage::Anyone)
    );
    assert_eq!(roll(Rule::None, None, &[]), None);
}

/// A player who assesses an item for a heritage is told whose it is both ways: as the text the first
/// clients say it with, and as the number the later ones name it by. The item asks for the same
/// Arcane Lore in both.
#[test]
fn an_assessment_names_the_heritage_as_the_first_clients_and_the_later_ones_read_it() {
    let mut h = world(&every_kind(100), Rule::Requirement);
    let o = (0..)
        .map(|seed| drop_of(&mut h.w, TreasureItemType::Weapon, seed))
        .find(|o| whose(o).is_some_and(|(_, n)| n == 2))
        .expect("a weapon for the Gharu'ndim");
    let (id, asked) = (o.guid, o.item_difficulty());
    h.w.objects.insert(o).expect("a new object");
    let info = appraise_info::appraise_info_new(&mut h.w, id, PLAYER, true);
    let mut body = id.full().to_le_bytes().to_vec();
    appraise_info::write(&mut body, &info);
    let read: dereth_protocol::objects::ItemSetAppraiseInfo =
        dereth_protocol::read_body_padded(&body).expect("an assessment");
    let first = inq::string(&read.profile, 0x13);
    let later = inq::int(&read.profile, 0xBC);
    assert_eq!(first.as_deref(), Some("Gharu'ndim"));
    assert_eq!(later, Some(2));
    assert_eq!(inq::int(&read.profile, 0x6D), asked);
    // A world without the rule sends what ACE does: the number alone.
    h.w.era = rules(EraId::Eor, Rule::None);
    let info = appraise_info::appraise_info_new(&mut h.w, id, PLAYER, true);
    let text = PropertyString::ItemHeritageGroupRestriction;
    assert!(info
        .properties_int
        .contains_key(&PropertyInt::HeritageGroup));
    assert!(!info.properties_string.contains_key(&text));
}
