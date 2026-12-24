//! Divergence: V588
//! ACE's end-of-retail loot pools and kind mixes written out as a world's own rows drop what ACE's
//! tables drop: drawn from the rows, each kind at each tier gives the classes, weapon types and
//! armor types ACE's roll gives, about as often; each group's mix gives the kinds its treasure
//! profile gives. The rows are valid, and they cover every poolable kind at every tier ACE has a
//! table for, but society armor, which ACE makes by the society a profile names.
//! Fixture: none; ACE's tables, and draws under fixed seeds.

use std::collections::{BTreeMap, BTreeSet};

use empyrean_common::era::LootRules;
use empyrean_common::thread_safe_random::ThreadSafeRandom;
use empyrean_content::models::world::TreasureDeath;
use empyrean_tables::enums::{TreasureItemCategory, TreasureItemType};
use empyrean_world::ace_loot_rows::{ace_mix, ace_pool, ace_rows, era_rows, era_spell_rows};
use empyrean_world::factories::loot_generation_factory as lgf;
use empyrean_world::loot_pools::WorldPools;

/// Draws a case takes from each side.
const DRAWS: u64 = 4000;

/// What one roll gave: the class, its weapon type, its armor type and its script.
type Got = (i32, i32, i32, Option<&'static str>);

fn profile(tier: i32, heritage: i32) -> TreasureDeath {
    TreasureDeath {
        tier,
        unknown_chances: heritage,
        ..TreasureDeath::default()
    }
}

/// How often each roll came out over [`DRAWS`] seeds, from ACE's tables (`pools` `None`) or from
/// the rows.
fn shares(
    rules: LootRules,
    pools: Option<&WorldPools>,
    p: &TreasureDeath,
    category: TreasureItemCategory,
    kind: TreasureItemType,
    first_seed: u64,
) -> BTreeMap<Got, f64> {
    let mut n: BTreeMap<Got, u32> = BTreeMap::new();
    for seed in first_seed..first_seed + DRAWS {
        ThreadSafeRandom::seed(seed);
        let r = lgf::roll_wcid_with(rules, pools, p, category, kind).expect("a roll");
        let got = if kind == TreasureItemType::Undef {
            (r.item_type.0, 0, 0, None)
        } else {
            (r.wcid.0, r.weapon_type.0, r.armor_type.0, r.era_script)
        };
        *n.entry(got).or_insert(0) += 1;
    }
    #[allow(clippy::cast_precision_loss)] // a few thousand draws
    n.into_iter()
        .map(|(k, c)| (k, f64::from(c) / DRAWS as f64))
        .collect()
}

/// Whether two samples of [`DRAWS`] look like one distribution: every outcome either side gives
/// at least 2% of the time is within four standard errors of the other's share.
fn alike(ace: &BTreeMap<Got, f64>, rows: &BTreeMap<Got, f64>) -> Result<(), String> {
    let keys: BTreeSet<&Got> = ace.keys().chain(rows.keys()).collect();
    for k in keys {
        let a = ace.get(k).copied().unwrap_or(0.0);
        let r = rows.get(k).copied().unwrap_or(0.0);
        let p = f64::midpoint(a, r);
        if p < 0.02 {
            continue;
        }
        #[allow(clippy::cast_precision_loss)]
        let se = (2.0 * p * (1.0 - p) / DRAWS as f64).sqrt();
        if (a - r).abs() > 4.0 * se {
            return Err(format!("{k:?}: ACE {a:.4}, rows {r:.4}"));
        }
    }
    Ok(())
}

/// Each kind at a tier drops from the rows what it drops from ACE's tables: the same classes with
/// the same weapon and armor types, about as often; and nothing the rows lack.
#[test]
fn aces_pools_as_rows_drop_what_aces_tables_drop() {
    let (pools, mixes) = ace_rows();
    let rows = WorldPools::of_rows(&pools, &mixes);
    let cases = [
        (TreasureItemType::Weapon, 3, 4),
        (TreasureItemType::Weapon, 7, 7),
        (TreasureItemType::Armor, 5, 4),
        (TreasureItemType::Armor, 8, 6),
        (TreasureItemType::Clothing, 1, 6),
        (TreasureItemType::Gem, 2, 1),
        (TreasureItemType::Jewelry, 3, 1),
        (TreasureItemType::ArtObject, 7, 1),
        (TreasureItemType::Caster, 5, 1),
        (TreasureItemType::ManaStone, 4, 1),
        (TreasureItemType::Consumable, 2, 1),
        (TreasureItemType::HealKit, 6, 1),
        (TreasureItemType::Lockpick, 3, 1),
        (TreasureItemType::SpellComponent, 7, 1),
        (TreasureItemType::SpellComponent, 2, 1),
        (TreasureItemType::Cloak, 7, 1),
        (TreasureItemType::PetDevice, 6, 1),
        (TreasureItemType::Pyreal, 1, 1),
    ];
    for (kind, tier, heritage) in cases {
        let p = profile(tier, heritage);
        let ace = shares(
            LootRules::EndOfRetail,
            None,
            &p,
            TreasureItemCategory::Item,
            kind,
            0,
        );
        let ours = shares(
            LootRules::EndOfRetail,
            Some(&rows),
            &p,
            TreasureItemCategory::Item,
            kind,
            1_000_000,
        );
        let pool = ace_pool(kind, u32::try_from(tier).unwrap())
            .unwrap_or_else(|| panic!("{kind:?} at tier {tier}: no pool"));
        let classes: BTreeSet<i32> = pool
            .entries
            .iter()
            .map(|e| i32::try_from(e.class).unwrap())
            .collect();
        for got in ace.keys() {
            assert!(
                classes.contains(&got.0),
                "{kind:?} at tier {tier}: ACE dropped class {}, which the rows lack",
                got.0
            );
        }
        if let Err(why) = alike(&ace, &ours) {
            panic!("{kind:?} at tier {tier}, heritage profile {heritage}: {why}");
        }
    }
}

/// A group's mix as rows gives the kinds its treasure profile gives, about as often.
#[test]
fn aces_mixes_as_rows_give_the_kinds_aces_profiles_give() {
    let (pools, mixes) = ace_rows();
    let rows = WorldPools::of_rows(&pools, &mixes);
    for (group, selection) in [
        (TreasureItemCategory::Item, 1),
        (TreasureItemCategory::Item, 6),
        (TreasureItemCategory::MagicItem, 3),
        (TreasureItemCategory::MundaneItem, 2),
    ] {
        assert!(ace_mix(group, selection).is_some(), "{group:?} {selection}");
        let mut p = profile(3, 1);
        p.item_treasure_type_selection_chances = i32::try_from(selection).unwrap();
        p.magic_item_treasure_type_selection_chances = i32::try_from(selection).unwrap();
        p.mundane_item_type_selection_chances = i32::try_from(selection).unwrap();
        let ace = shares(
            LootRules::EndOfRetail,
            None,
            &p,
            group,
            TreasureItemType::Undef,
            0,
        );
        let ours = shares(
            LootRules::EndOfRetail,
            Some(&rows),
            &p,
            group,
            TreasureItemType::Undef,
            1_000_000,
        );
        if let Err(why) = alike(&ace, &ours) {
            panic!("{group:?} mix {selection}: {why}");
        }
    }
}

/// February 2005's rows drop what that era's own tables drop, each weapon with the mutation script
/// the era makes it with.
#[test]
fn the_infiltration_eras_pools_as_rows_drop_what_its_tables_drop() {
    let (pools, mixes) = era_rows();
    for p in &pools {
        p.validate().unwrap_or_else(|e| panic!("{}: {e}", p.item()));
    }
    let (spells, cantrips) = era_spell_rows();
    assert!(!spells.is_empty() && cantrips.len() == 5);
    for s in &spells {
        s.validate().unwrap_or_else(|e| panic!("{}: {e}", s.item()));
    }
    for c in &cantrips {
        c.validate().unwrap_or_else(|e| panic!("{}: {e}", c.item()));
    }
    let rows = WorldPools::of_rows(&pools, &mixes);
    for (kind, tier, heritage) in [
        (TreasureItemType::Weapon, 1, 4),
        (TreasureItemType::Weapon, 3, 1),
        (TreasureItemType::Weapon, 6, 4),
        (TreasureItemType::Armor, 2, 4),
        (TreasureItemType::Armor, 6, 4),
        (TreasureItemType::Clothing, 4, 4),
        (TreasureItemType::Jewelry, 5, 1),
        (TreasureItemType::Consumable, 3, 1),
        (TreasureItemType::Caster, 6, 1),
        (TreasureItemType::Gem, 2, 1),
    ] {
        let p = profile(tier, heritage);
        let cat = TreasureItemCategory::Item;
        let era = shares(LootRules::Infiltration, None, &p, cat, kind, 0);
        let ours = shares(
            LootRules::EndOfRetail,
            Some(&rows),
            &p,
            cat,
            kind,
            1_000_000,
        );
        if let Err(why) = alike(&era, &ours) {
            panic!("{kind:?} at tier {tier}, heritage profile {heritage}: {why}");
        }
        assert!(
            kind != TreasureItemType::Weapon || ours.keys().all(|k| k.3.is_some()),
            "{kind:?} at tier {tier}: a weapon with no script"
        );
    }
}

/// Every row is one a world may hold; every poolable kind ACE has a table for has a pool at every
/// tier; every weight is at least 1, and each pool's and mix's likeliest entry weighs the most a
/// row may.
#[test]
fn aces_rows_are_valid_and_cover_every_kind_at_every_tier() {
    let (pools, mixes) = ace_rows();
    for p in &pools {
        p.validate().unwrap_or_else(|e| panic!("{}: {e}", p.item()));
        let most = p.entries.iter().map(|e| e.weight).max().unwrap();
        assert_eq!(
            most,
            empyrean_content::loot_pools::MAX_WEIGHT,
            "{}",
            p.item()
        );
    }
    for m in &mixes {
        m.validate().unwrap_or_else(|e| panic!("{}: {e}", m.item()));
    }
    let by_kind: BTreeMap<String, usize> = pools.iter().fold(BTreeMap::new(), |mut acc, p| {
        *acc.entry(p.kind.clone()).or_insert(0) += 1;
        acc
    });
    for kind in [
        "Weapon",
        "Armor",
        "Clothing",
        "Gem",
        "Caster",
        "ManaStone",
        "SpellComponent",
        "PetDevice",
    ] {
        assert_eq!(by_kind.get(kind), Some(&8), "{kind}: {by_kind:?}");
    }
    assert!(!by_kind.contains_key("Scroll"));
    // Society armor is made for a society a profile names, which a pool can't say: it stays ACE's.
    assert!(
        !by_kind.keys().any(|k| k.starts_with("Society")),
        "{by_kind:?}"
    );
    assert!(mixes.len() >= 3, "{}", mixes.len());
}
