//! Divergence: V588
//! A world's own spell selections and cantrips stand in for ACE's where it has them: an item's
//! enchantments for a selection code the world holds are its families', each as likely as its
//! weight; a family's spell at each level is the world's; the world's cantrips for a kind of item
//! are drawn by weight; a pool entry's spell code goes with what drops from it. A code the world
//! leaves out is ACE's, draw for draw.
//! Fixture: small worlds of synthetic spell families, with no land.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

use empyrean_common::clock::ClockSnapshot;
use empyrean_common::dotnet::datetime::DotNetDateTime;
use empyrean_common::thread_safe_random::ThreadSafeRandom;
use empyrean_common::time::Time;
use empyrean_content::loot_pools::{LootCantrips, LootPool, LootSpells, PoolEntry, SpellFamily};
use empyrean_content::models::world::TreasureDeath;
use empyrean_content::MemContent;
use empyrean_dat::FakeDats;
use empyrean_entity::enums::SpellId;
use empyrean_tables::enums::TreasureItemType;
use empyrean_testkit::EmptyShard;
use empyrean_world::factories::loot_generation_factory_spells::{
    roll_spell_selection, spell_levels,
};
use empyrean_world::loot_pools::{CantripKind, WorldPools, WorldSpells};
use empyrean_world::managers::property_manager::default_property_manager as dpm;
use empyrean_world::World;

fn world(content: MemContent) -> World {
    let utc = DotNetDateTime::new_hms(2026, 9, 22, 12, 0, 0);
    let mut w = World::new(
        ClockSnapshot {
            portal_year_ticks: 0.0,
            unix_time: Time::get_unix_time_at(utc),
            utc,
            monotonic: Duration::ZERO,
        },
        FakeDats::new().build().expect("empty fake dats"),
    );
    dpm::load_default_properties(&w.property_manager);
    w.content = Arc::new(content);
    empyrean_world::managers::guid_manager::initialize(&mut w, &mut EmptyShard);
    w
}

/// A family of `n` levels whose spells are `first`, `first + 1`, ...
fn family(first: u32, n: u32, weight: u32) -> SpellFamily {
    SpellFamily {
        levels: (first..first + n).collect(),
        weight,
    }
}

/// The world's own selection for code 6: a common family and a rare one.
const COMMON: u32 = 90_000;
const RARE: u32 = 90_100;

fn own_spells() -> MemContent {
    MemContent::new()
        .loot_spells(LootSpells {
            code: 6,
            entries: vec![family(COMMON, 8, 3), family(RARE, 8, 1)],
        })
        .loot_cantrips(LootCantrips {
            kind: "Melee".into(),
            entries: vec![family(91_000, 4, 1)],
        })
}

/// An item whose spell selection code is the world's own draws its enchantments from the world's
/// families, each as likely as its weight beside the other's: over 400 draws both come, the one
/// weighing 3 about three times as often, and only their first spells.
#[test]
fn a_worlds_own_spell_selection_is_what_its_code_enchants_with_by_weight() {
    let w = world(own_spells());
    let mut got: BTreeMap<u32, u32> = BTreeMap::new();
    for seed in 0..400 {
        ThreadSafeRandom::seed(seed);
        *got.entry(roll_spell_selection(&w, 6).0).or_insert(0) += 1;
    }
    assert_eq!(got.keys().copied().collect::<Vec<_>>(), [COMMON, RARE]);
    assert!((250..=350).contains(&got[&COMMON]), "{got:?}");
}

/// A code the world holds no selection for is ACE's, draw for draw: the same spell as a world
/// without spells of its own rolls under the same seed.
#[test]
fn a_code_the_world_leaves_out_is_aces_draw_for_draw() {
    let own = world(own_spells());
    let ace = world(MemContent::new());
    for seed in 0..50 {
        ThreadSafeRandom::seed(seed);
        let a = roll_spell_selection(&ace, 5);
        ThreadSafeRandom::seed(seed);
        let b = roll_spell_selection(&own, 5);
        assert_eq!(a, b, "seed {seed}");
        assert_ne!(a, SpellId::Undef);
    }
}

/// A family's spell at each level is the world's family's, found from any of its levels; a spell
/// in no family of the world's keeps ACE's levels.
#[test]
fn a_worlds_own_families_set_their_spells_levels() {
    let w = world(own_spells());
    let levels: Vec<u32> = (RARE..RARE + 8).collect();
    for spell in [RARE, RARE + 5] {
        let got: Vec<u32> = spell_levels(&w, SpellId(spell))
            .expect("the world's family")
            .iter()
            .map(|s| s.0)
            .collect();
        assert_eq!(got, levels);
    }
    let cantrip: Vec<u32> = spell_levels(&w, SpellId(91_002))
        .expect("the world's cantrip")
        .iter()
        .map(|s| s.0)
        .collect();
    assert_eq!(cantrip, [91_000, 91_001, 91_002, 91_003]);
    let ace = world(MemContent::new());
    assert_eq!(
        spell_levels(&w, SpellId::CANTRIPLIGHTWEAPONSAPTITUDE1),
        spell_levels(&ace, SpellId::CANTRIPLIGHTWEAPONSAPTITUDE1)
    );
}

/// The world's cantrips for a kind of item are drawn from its families; a kind it holds none for
/// is left to ACE's tables.
#[test]
fn a_worlds_own_cantrips_are_drawn_for_their_kind_and_no_other() {
    let w = world(own_spells());
    let spells = WorldSpells::of(&w).expect("the world's own spells");
    assert_eq!(
        spells.roll_cantrip(CantripKind::Melee),
        Some(SpellId(91_000))
    );
    assert_eq!(spells.roll_cantrip(CantripKind::Armor), None);
    assert!(WorldSpells::of(&world(MemContent::new())).is_none());
}

/// What drops from a pool entry that names a spell selection code takes that code; from one that
/// names none, the code ACE works out.
#[test]
fn a_pool_entrys_spell_code_goes_with_what_drops_from_it() {
    let pool = LootPool {
        kind: "Jewelry".into(),
        tier: 2,
        entries: vec![PoolEntry {
            class: 7,
            weight: 1,
            heritage: None,
            weapon_type: None,
            armor_type: None,
            spell_code: Some(6),
        }],
    };
    let pools = WorldPools::of_rows(&[pool], &[]);
    let p = TreasureDeath {
        tier: 2,
        ..TreasureDeath::default()
    };
    let roll = pools.roll(&p, TreasureItemType::Jewelry).expect("a roll");
    assert_eq!(roll.spell_code, Some(6));
    let roll = WorldPools::of_rows(
        &[LootPool {
            kind: "Gem".into(),
            tier: 2,
            entries: vec![PoolEntry {
                class: 8,
                weight: 1,
                heritage: None,
                weapon_type: None,
                armor_type: None,
                spell_code: None,
            }],
        }],
        &[],
    )
    .roll(&p, TreasureItemType::Gem)
    .expect("a roll");
    assert_eq!(roll.spell_code, None);
}
