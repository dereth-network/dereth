//! Divergence: V588
//! A world's own spell selections and cantrips stand in for ACE's where it has them: an item's
//! enchantments for a selection code the world holds are its families', each as likely as its
//! weight; a family's spell at each level is the world's; the world's cantrips for a kind of item
//! are drawn by weight; a pool entry's spell code goes with what drops from it; a mutation script
//! of the world's is read in place of ACE's of its name. A code the world leaves out is ACE's,
//! draw for draw.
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
            script: None,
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
                script: None,
            }],
        }],
        &[],
    )
    .roll(&p, TreasureItemType::Gem)
    .expect("a roll");
    assert_eq!(roll.spell_code, None);
}

/// How often each spell came out of `roll` over 4000 seeds from `first_seed`.
fn shares(first_seed: u64, mut roll: impl FnMut() -> SpellId) -> BTreeMap<u32, f64> {
    let mut n: BTreeMap<u32, u32> = BTreeMap::new();
    for seed in first_seed..first_seed + 4000 {
        ThreadSafeRandom::seed(seed);
        *n.entry(roll().0).or_insert(0) += 1;
    }
    n.into_iter()
        .map(|(k, c)| (k, f64::from(c) / 4000.0))
        .collect()
}

/// Whether two samples look like one distribution: every spell either side gives at least 2% of
/// the time is within four standard errors of the other's share.
fn alike(ace: &BTreeMap<u32, f64>, rows: &BTreeMap<u32, f64>) -> Result<(), String> {
    for k in ace.keys().chain(rows.keys()) {
        let a = ace.get(k).copied().unwrap_or(0.0);
        let r = rows.get(k).copied().unwrap_or(0.0);
        let p = f64::midpoint(a, r);
        let se = (2.0 * p * (1.0 - p) / 4000.0).sqrt();
        if p >= 0.02 && (a - r).abs() > 4.0 * se {
            return Err(format!("spell {k}: ACE {a:.4}, rows {r:.4}"));
        }
    }
    Ok(())
}

/// ACE's spell selections and cantrips written out as rows draw what ACE's tables draw: every spell
/// ACE's selection of a code gives begins a family of the rows, and each comes about as often; the
/// same for each kind of item's cantrips.
#[test]
fn aces_spell_selections_and_cantrips_as_rows_draw_what_aces_tables_draw() {
    use empyrean_tables::logic::cantrips::{
        armor_cantrips, jewelry_cantrips, melee_cantrips, missile_cantrips, wand_cantrips,
    };
    use empyrean_world::ace_loot_rows::ace_spell_rows;
    let (spells, cantrips) = ace_spell_rows();
    assert_eq!(spells.len(), 20);
    assert_eq!(cantrips.len(), 5);
    let content = spells
        .iter()
        .cloned()
        .fold(MemContent::new(), MemContent::loot_spells);
    let content = cantrips
        .iter()
        .cloned()
        .fold(content, MemContent::loot_cantrips);
    let own = world(content);
    let ace = world(MemContent::new());
    for code in [1, 2, 6, 8, 12, 17, 19] {
        let a = shares(0, || roll_spell_selection(&ace, code));
        let r = shares(1_000_000, || roll_spell_selection(&own, code));
        let firsts: Vec<u32> = spells[usize::try_from(code - 1).unwrap()]
            .entries
            .iter()
            .map(|f| f.levels[0])
            .collect();
        for spell in a.keys() {
            assert!(
                firsts.contains(spell),
                "code {code}: ACE gave {spell}, which no family begins"
            );
        }
        if let Err(why) = alike(&a, &r) {
            panic!("code {code}: {why}");
        }
    }
    let rows = WorldSpells::of(&own).expect("the rows");
    let tables: [(CantripKind, fn() -> SpellId); 5] = [
        (CantripKind::Armor, armor_cantrips::roll),
        (CantripKind::Melee, melee_cantrips::roll),
        (CantripKind::Missile, missile_cantrips::roll),
        (CantripKind::Caster, wand_cantrips::roll),
        (CantripKind::Jewelry, jewelry_cantrips::roll),
    ];
    for (kind, ace_roll) in tables {
        let a = shares(0, ace_roll);
        let r = shares(1_000_000, || {
            rows.roll_cantrip(kind).expect("the kind's cantrips")
        });
        if let Err(why) = alike(&a, &r) {
            panic!("{kind:?} cantrips: {why}");
        }
    }
}

/// A world's own mutation script of a name is what loot is made with in place of ACE's of that
/// name; a world without one reads ACE's.
#[test]
fn a_worlds_own_mutation_script_stands_in_for_aces_of_its_name() {
    use empyrean_content::loot_pools::LootMutation;
    use empyrean_world::entity::mutations::mutation_cache::get_mutation;
    let one = "Caster Mutation #1:\n\nTier chances: 1, 0, 0, 0, 0, 0, 0, 0\n\n    - Chance: 100%:\n        ManaConversionMod = 0.5\n";
    let own = world(MemContent::new().loot_mutation(LootMutation {
        script: "Casters.caster.txt".into(),
        text: one.into(),
    }));
    let ace = world(MemContent::new());
    let mine = get_mutation(&own, "Casters.caster.txt").expect("the world's script");
    let aces = get_mutation(&ace, "Casters.caster.txt").expect("ACE's script");
    assert_eq!(mine.mutations.len(), 1);
    assert!(aces.mutations.len() > 1, "{}", aces.mutations.len());
}
