//! Divergence: V588
//! A world's own loot pools and kind mixes stand in for ACE's tables where it has them: what drops
//! of a kind at a tier is its pool's, the kinds a treasure type's group draws are its mix's, and
//! everything it leaves out rolls as ACE's does, draw for draw.
//! Fixture: small worlds of synthetic weenies and pools, with no land.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

use empyrean_common::clock::ClockSnapshot;
use empyrean_common::dotnet::datetime::DotNetDateTime;
use empyrean_common::thread_safe_random::ThreadSafeRandom;
use empyrean_common::time::Time;
use empyrean_content::loot_pools::{LootMix, LootPool, MixEntry, PoolEntry};
use empyrean_content::models::world::{TreasureDeath, Weenie};
use empyrean_content::MemContent;
use empyrean_dat::FakeDats;
use empyrean_entity::enums::{PropertyInt, PropertyString, Skill, WeenieType};
use empyrean_tables::enums::{
    TreasureItemCategory, TreasureItemType, TreasureWeaponType, WeenieClassName,
};
use empyrean_testkit::EmptyShard;
use empyrean_world::factories::loot_generation_factory as lgf;
use empyrean_world::loot_pools::WorldPools;
use empyrean_world::managers::property_manager::default_property_manager as dpm;
use empyrean_world::World;

fn snapshot() -> ClockSnapshot {
    let utc = DotNetDateTime::new_hms(2026, 9, 22, 12, 0, 0);
    ClockSnapshot {
        portal_year_ticks: 0.0,
        unix_time: Time::get_unix_time_at(utc),
        utc,
        monotonic: Duration::ZERO,
    }
}

/// A world of `content`, with no land and the default server properties.
fn world(content: MemContent) -> World {
    let mut w = World::new(
        snapshot(),
        FakeDats::new().build().expect("empty fake dats"),
    );
    dpm::load_default_properties(&w.property_manager);
    w.content = Arc::new(content);
    empyrean_world::managers::guid_manager::initialize(&mut w, &mut EmptyShard);
    w
}

fn thing(class: u32, weenie_type: WeenieType, name: &str) -> Weenie {
    Weenie::new(class, "thing", weenie_type).with_string(PropertyString::Name, name)
}

fn entry(class: u32, weight: u32) -> PoolEntry {
    PoolEntry {
        spell_code: None,
        script: None,
        class,
        weight,
        heritage: None,
        weapon_type: None,
        armor_type: None,
    }
}

fn pool(kind: &str, tier: u32, entries: Vec<PoolEntry>) -> LootPool {
    LootPool {
        kind: kind.into(),
        tier,
        entries,
    }
}

fn profile(tier: i32) -> TreasureDeath {
    TreasureDeath {
        tier,
        ..TreasureDeath::default()
    }
}

/// The world's own gems, at tier 1: a common one and a rare one.
const COMMON: u32 = 1_000_001;
const RARE: u32 = 1_000_002;

fn gems() -> MemContent {
    MemContent::new()
        .weenie(thing(COMMON, WeenieType::Gem, "Glowing Stone"))
        .weenie(thing(RARE, WeenieType::Gem, "Dull Stone"))
        .loot_pool(pool("Gem", 1, vec![entry(COMMON, 3), entry(RARE, 1)]))
}

/// Each class the drops of `kind` were, and how many times, over `n` seeds.
fn drops(w: &mut World, p: &TreasureDeath, kind: TreasureItemType, n: u64) -> BTreeMap<u32, u32> {
    let mut out = BTreeMap::new();
    for seed in 0..n {
        ThreadSafeRandom::seed(seed);
        let o = lgf::create_random_loot_objects_of_category(w, p, TreasureItemCategory::Item, kind)
            .expect("an item");
        *out.entry(o.weenie_class_id()).or_insert(0) += 1;
    }
    out
}

/// A gem at tier 1 is one of the world's own tier-1 gems, each as likely as its weight beside the
/// other's: over 400 drops both drop, the one weighing 3 about three times as often.
#[test]
fn a_worlds_own_pool_is_what_drops_of_its_kind_at_its_tier_by_weight() {
    let mut w = world(gems());
    let got = drops(&mut w, &profile(1), TreasureItemType::Gem, 400);
    assert_eq!(got.keys().copied().collect::<Vec<_>>(), [COMMON, RARE]);
    let (common, rare) = (got[&COMMON], got[&RARE]);
    assert!(
        (250..=350).contains(&common) && common + rare == 400,
        "{got:?}"
    );
}

/// A world with no pools has none to draw from; one whose only pool is of another tier rolls a
/// gem as ACE's tables do, the same gem and the same draws after it.
#[test]
fn a_world_without_a_pool_of_the_kind_and_tier_rolls_as_aces_tables_do() {
    assert!(WorldPools::of(&world(MemContent::new())).is_none());
    let w = world(gems());
    let pools = WorldPools::of(&w).expect("the world's pools");
    for seed in 0..50 {
        ThreadSafeRandom::seed(seed);
        let ours = lgf::roll_wcid_with(
            w.era.loot_rules,
            Some(&pools),
            &profile(2),
            TreasureItemCategory::Item,
            TreasureItemType::Gem,
        );
        let after_ours = ThreadSafeRandom::next(0, 999_999);
        ThreadSafeRandom::seed(seed);
        let aces = lgf::roll_wcid(
            &profile(2),
            TreasureItemCategory::Item,
            TreasureItemType::Gem,
        );
        let after_aces = ThreadSafeRandom::next(0, 999_999);
        assert_eq!(ours, aces, "seed {seed}");
        assert_eq!(after_ours, after_aces, "seed {seed}");
    }
}

/// A treasure type's group draws its kinds from the world's own mix under the number it names:
/// a profile naming mix 2601 for its items, which only the world holds, drops the world's gem;
/// a world without the mix finds no kind under 2601 in ACE's tables, and drops nothing.
#[test]
fn a_treasure_types_group_draws_its_kinds_from_the_worlds_own_mix() {
    let p = TreasureDeath {
        tier: 1,
        item_chance: 100,
        item_min_amount: 1,
        item_max_amount: 1,
        item_treasure_type_selection_chances: 2601,
        ..TreasureDeath::default()
    };
    let mix = LootMix {
        group: "Item".into(),
        selection: 2601,
        entries: vec![MixEntry {
            kind: "Gem".into(),
            weight: 1,
        }],
    };
    let mut w = world(
        MemContent::new()
            .weenie(thing(COMMON, WeenieType::Gem, "Glowing Stone"))
            .loot_pool(pool("Gem", 1, vec![entry(COMMON, 1)]))
            .loot_mix(mix),
    );
    for seed in 0..20 {
        ThreadSafeRandom::seed(seed);
        let loot = lgf::create_random_loot_objects(&mut w, &p);
        assert_eq!(
            loot.iter().map(|o| o.weenie_class_id()).collect::<Vec<_>>(),
            [COMMON],
            "seed {seed}"
        );
    }
    let mut w = world(
        MemContent::new()
            .weenie(thing(COMMON, WeenieType::Gem, "Glowing Stone"))
            .loot_pool(pool("Gem", 1, vec![entry(COMMON, 1)])),
    );
    ThreadSafeRandom::seed(1);
    assert!(lgf::create_random_loot_objects(&mut w, &p).is_empty());
}

/// A weapon drawn from a world's pool is made as its entry's weapon type; a melee weapon whose
/// weapon skill names none of ACE's melee mutations, and a class the world has no weenie of, are
/// left out of the pool, however much they weigh.
#[test]
fn a_pools_weapon_keeps_its_type_and_one_the_world_cant_make_is_left_out() {
    const SWORD: u32 = 1_000_010;
    const NO_SKILL: u32 = 1_000_011;
    const NOWHERE: u32 = 1_000_012;
    let weapon = |class: u32, weapon_type: &str, weight: u32| PoolEntry {
        spell_code: None,
        script: None,
        weapon_type: Some(weapon_type.into()),
        ..entry(class, weight)
    };
    let w = world(
        MemContent::new()
            .weenie(
                thing(SWORD, WeenieType::MeleeWeapon, "Starlit Sword")
                    .with_int(PropertyInt::WeaponSkill, Skill::HeavyWeapons.0),
            )
            .weenie(thing(NO_SKILL, WeenieType::MeleeWeapon, "Plain Sword"))
            .loot_pool(pool(
                "Weapon",
                1,
                vec![
                    weapon(SWORD, "Sword", 1),
                    weapon(NO_SKILL, "Sword", 500),
                    weapon(NOWHERE, "Bow", 500),
                ],
            )),
    );
    let pools = WorldPools::of(&w).expect("the world's pools");
    for seed in 0..50 {
        ThreadSafeRandom::seed(seed);
        let roll = pools
            .roll(&profile(1), TreasureItemType::Weapon)
            .expect("the world's weapon pool");
        assert_eq!(
            roll.wcid,
            WeenieClassName(SWORD.cast_signed()),
            "seed {seed}"
        );
        assert_eq!(roll.weapon_type, TreasureWeaponType::Sword);
        assert_eq!(roll.item_type, TreasureItemType::Weapon);
    }
}

/// A weapon whose entry names a script of the weapons before the skills of 2012 is made with it,
/// whatever its weenie's skill; one whose script has no mutation for it (a short bow that does
/// elemental damage) is left out.
#[test]
fn a_pools_weapon_is_made_with_the_script_its_entry_names() {
    const MACE: u32 = 1_000_030;
    const FIRE_BOW: u32 = 1_000_031;
    let weapon = |class: u32, weapon_type: &str, script: &str| PoolEntry {
        weapon_type: Some(weapon_type.into()),
        script: Some(script.into()),
        ..entry(class, 1)
    };
    let mut w = world(
        MemContent::new()
            .weenie(
                thing(MACE, WeenieType::MeleeWeapon, "Starlit Mace")
                    .with_int(PropertyInt::WeaponSkill, Skill::Mace.0),
            )
            .weenie(
                thing(FIRE_BOW, WeenieType::MissileLauncher, "Starlit Bow")
                    .with_int(PropertyInt::DamageType, 16),
            )
            .loot_pool(pool(
                "Weapon",
                1,
                vec![
                    weapon(MACE, "Mace", "mace"),
                    weapon(FIRE_BOW, "Bow", "bow_short"),
                ],
            )),
    );
    let pools = WorldPools::of(&w).expect("the world's pools");
    for seed in 0..50 {
        ThreadSafeRandom::seed(seed);
        let roll = pools
            .roll(&profile(1), TreasureItemType::Weapon)
            .expect("the world's weapon pool");
        assert_eq!(roll.wcid, WeenieClassName(MACE.cast_signed()), "{seed}");
        assert_eq!(roll.era_script, Some("mace"));
    }
    // Made: the end-of-retail scripts have none for the retired Mace skill, and would panic.
    ThreadSafeRandom::seed(1);
    let made = lgf::create_random_loot_objects_of_category(
        &mut w,
        &profile(1),
        TreasureItemCategory::Item,
        TreasureItemType::Weapon,
    )
    .expect("a mace");
    assert_eq!(made.weenie_class_id(), MACE);
}

/// In a world older than the skills of 2012, end-of-retail loot gives a mace the Mace aptitude
/// where its cantrip is its own skill's, at a level that cantrip has; ACE gives such a weapon
/// none.
#[test]
fn a_retired_skills_weapon_takes_its_own_skills_aptitude_in_an_older_world() {
    use empyrean_common::era::{EraExt as _, EraId, EraRules, LootRules};
    use empyrean_content::loot_pools::{LootCantrips, SpellFamily};
    use empyrean_content::models::world::Spell;
    use empyrean_entity::enums::SpellId;

    const MACE: u32 = 1_000_030;
    let own = [
        SpellId::CANTRIPMACEAPTITUDE1.0,
        SpellId::CANTRIPMACEAPTITUDE2.0,
        SpellId::CANTRIPMACEAPTITUDE3.0,
    ];
    let mut table = crate::support::treasure_world::spell_table();
    let mut content = MemContent::new()
        .weenie(
            thing(MACE, WeenieType::MeleeWeapon, "Starlit Mace")
                .with_int(PropertyInt::WeaponSkill, Skill::Mace.0),
        )
        .loot_pool(pool(
            "Weapon",
            7,
            vec![PoolEntry {
                weapon_type: Some("Mace".into()),
                script: Some("mace".into()),
                ..entry(MACE, 1)
            }],
        ))
        .loot_cantrips(LootCantrips {
            kind: "Melee".into(),
            entries: vec![SpellFamily {
                levels: vec![SpellId::CANTRIPLIGHTWEAPONSAPTITUDE1.0, 2, 3, 4],
                weight: 1,
            }],
        });
    for id in own {
        table.spells.insert(id, table.spells[&1].clone());
        content = content.spell(Spell {
            id,
            ..Spell::default()
        });
    }
    let mut w = world(content);
    w.dats = FakeDats::new()
        .with_spell_table(table)
        .build()
        .expect("the mace cantrips");
    w.era = Box::leak(Box::new(EraRules {
        loot_rules: LootRules::EndOfRetail,
        ..*EraId::Infiltration.rules()
    }));
    let mut seen = std::collections::BTreeSet::new();
    for seed in 0..400 {
        ThreadSafeRandom::seed(seed);
        let mace = lgf::create_random_loot_objects_of_category(
            &mut w,
            &profile(7),
            TreasureItemCategory::MagicItem,
            TreasureItemType::Weapon,
        )
        .expect("a mace");
        if let Some(book) = &mace.biota.properties_spell_book {
            seen.extend(book.keys().copied());
        }
    }
    assert!(!seen.is_empty());
    assert!(
        seen.iter().all(|&s| own.contains(&s.cast_unsigned())),
        "{seen:?}"
    );
}

/// Every weapon of an earlier era, melee, missile or caster, has a small chance of a missile and
/// of a magic defense bonus, 2.5% at most, even at the highest tier. A world that turns the
/// bonuses off has none, nor melee defense on its casters, with those scripts or the end of
/// retail's.
/// Divergence: V412
#[test]
fn a_world_says_whether_its_weapons_have_missile_and_magic_defense() {
    use empyrean_common::era::{EraExt as _, EraId, EraRules, LootRules};
    use empyrean_entity::enums::PropertyFloat;

    const WEAPON: u32 = 1_000_040;
    let made = |kind: &str, script: Option<&str>, on: bool| {
        let (weenie_type, skill) = match kind {
            "Mace" => (WeenieType::MeleeWeapon, Skill::HeavyWeapons),
            "Bow" => (WeenieType::MissileLauncher, Skill::MissileWeapons),
            _ => (WeenieType::Caster, Skill::WarMagic),
        };
        let caster = kind == "Caster";
        let mut w = world(
            MemContent::new()
                .weenie(
                    thing(WEAPON, weenie_type, "Starlit Thing")
                        .with_int(PropertyInt::WeaponSkill, skill.0),
                )
                .loot_pool(pool(
                    if caster { "Caster" } else { "Weapon" },
                    7,
                    vec![PoolEntry {
                        weapon_type: (!caster).then(|| kind.into()),
                        script: script.map(str::to_owned),
                        ..entry(WEAPON, 1)
                    }],
                )),
        );
        w.era = Box::leak(Box::new(EraRules {
            loot_rules: LootRules::EndOfRetail,
            weapon_defense_bonuses: on,
            ..*EraId::Infiltration.rules()
        }));
        let item_type = if caster {
            TreasureItemType::Caster
        } else {
            TreasureItemType::Weapon
        };
        let mut found = [(0, 0.0_f64); 3];
        for seed in 0..600 {
            ThreadSafeRandom::seed(seed);
            let it = lgf::create_random_loot_objects_of_category(
                &mut w,
                &profile(7),
                TreasureItemCategory::Item,
                item_type,
            )
            .expect("a weapon");
            for (f, p) in found.iter_mut().zip([
                PropertyFloat::WeaponMissileDefense,
                PropertyFloat::WeaponMagicDefense,
                PropertyFloat::WeaponDefense,
            ]) {
                if let Some(v) = it.get_property(p) {
                    *f = (f.0 + 1, f.1.max(v));
                }
            }
        }
        found
    };
    for (kind, script) in [("Bow", "bow"), ("Caster", "caster")] {
        let [missile, magic, _] = made(kind, Some(script), true);
        for (n, most) in [missile, magic] {
            assert!((20..=120).contains(&n), "{kind}: {n} of 600");
            assert!((1.024..1.026).contains(&most), "{kind}: {most}");
        }
    }
    for (kind, script) in [
        ("Mace", Some("mace")),
        ("Mace", None),
        ("Bow", Some("bow")),
        ("Bow", None),
        ("Caster", Some("caster")),
        ("Caster", None),
    ] {
        let [missile, magic, melee] = made(kind, script, false);
        assert_eq!((missile.0, magic.0), (0, 0), "{kind} {script:?}");
        assert!(kind != "Caster" || melee.0 == 0, "{script:?}: {melee:?}");
    }
    let [_, _, melee] = made("Caster", Some("caster"), true);
    assert!(melee.0 > 0, "a caster's melee defense");
}

/// An entry for a heritage drops only when the item's heritage, rolled from the treasure type's
/// heritage chances, is that one; an entry for none drops whatever the heritage.
#[test]
fn an_entry_for_a_heritage_drops_only_for_that_heritage() {
    const ALUVIAN: u32 = 1_000_020;
    const SHO: u32 = 1_000_021;
    const ANY: u32 = 1_000_022;
    let of = |class: u32, heritage: Option<&str>| PoolEntry {
        spell_code: None,
        script: None,
        heritage: heritage.map(str::to_owned),
        ..entry(class, 1)
    };
    let w = world(
        MemContent::new()
            .weenie(thing(ALUVIAN, WeenieType::Clothing, "Tunic"))
            .weenie(thing(SHO, WeenieType::Clothing, "Jerkin"))
            .weenie(thing(ANY, WeenieType::Clothing, "Shirt"))
            .loot_pool(pool(
                "Clothing",
                1,
                vec![
                    of(ALUVIAN, Some("Aluvian")),
                    of(SHO, Some("Sho")),
                    of(ANY, None),
                ],
            )),
    );
    let pools = WorldPools::of(&w).expect("the world's pools");
    // ACE's heritage chances 1 and 3: always Aluvian, always Sho.
    for (chances, want) in [(1, [ALUVIAN, ANY]), (3, [SHO, ANY])] {
        let p = TreasureDeath {
            unknown_chances: chances,
            ..profile(1)
        };
        let mut seen = std::collections::BTreeSet::new();
        for seed in 0..60 {
            ThreadSafeRandom::seed(seed);
            let roll = pools
                .roll(&p, TreasureItemType::Clothing)
                .expect("the world's clothing pool");
            seen.insert(roll.wcid.0.cast_unsigned());
        }
        assert_eq!(
            seen.into_iter().collect::<Vec<_>>(),
            want,
            "heritage chances {chances}"
        );
    }
}
