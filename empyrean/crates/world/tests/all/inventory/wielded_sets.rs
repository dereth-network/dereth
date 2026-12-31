//! Divergence: V-wielded-sets
//! How a creature's wielded-treasure table is rolled: what is one choice, and what is a roll of its
//! own.
//! Fixture: hand-made tables of the shapes the world's have, a seeded roll, isolated world state.

use std::collections::BTreeMap;

use empyrean_common::thread_safe_random::ThreadSafeRandom;
use empyrean_content::models::world::treasure_wielded::TreasureWielded;
use empyrean_world::world_objects::world_object_equipment::generate_wielded_treasure_sets;

use super::containers::{world, ARROW, BOW, COAT, COIN, HELM, PANTS, RING, SHIELD, SHIRT, SWORD};

/// An item of a table, given `share` of the time.
fn item(weenie_class_id: u32, share: f32) -> TreasureWielded {
    TreasureWielded {
        weenie_class_id,
        probability: share,
        ..Default::default()
    }
}

/// The first item of a set.
fn first(weenie_class_id: u32, share: f32) -> TreasureWielded {
    TreasureWielded {
        set_start: true,
        ..item(weenie_class_id, share)
    }
}

/// `it` with a set nested under it, which starts at the row after it.
fn brings(it: TreasureWielded) -> TreasureWielded {
    TreasureWielded {
        has_sub_set: true,
        ..it
    }
}

/// `it` continuing the set before the nested one.
fn or(it: TreasureWielded) -> TreasureWielded {
    TreasureWielded {
        set_start: true,
        continues_previous_set: true,
        ..it
    }
}

/// How often each outcome came up in `times` rolls of `table`, the classes given in order.
fn rolls(table: &[TreasureWielded], times: u32) -> BTreeMap<Vec<u32>, u32> {
    let mut w = world();
    ThreadSafeRandom::seed(2171);
    let mut out = BTreeMap::new();
    for _ in 0..times {
        let given = generate_wielded_treasure_sets(&mut w, table).unwrap_or_default();
        let given = given.iter().map(|o| o.biota.weenie_class_id).collect();
        *out.entry(given).or_insert(0) += 1;
    }
    out
}

/// The share of `outcomes` that `which` holds for.
fn share(outcomes: &BTreeMap<Vec<u32>, u32>, which: impl Fn(&[u32]) -> bool) -> f64 {
    let all: u32 = outcomes.values().sum();
    let some: u32 = outcomes
        .iter()
        .filter(|(given, _)| which(given))
        .map(|(_, n)| n)
        .sum();
    f64::from(some) / f64::from(all)
}

fn near(found: f64, expected: f64) {
    assert!(
        (found - expected).abs() < 0.02,
        "{found}, expected {expected}"
    );
}

/// Four bows at a quarter each, each with its own ammunition: every creature has exactly one, and
/// the ammunition that goes with it.
#[test]
fn items_that_continue_a_set_are_one_choice_with_it() {
    let table = [
        brings(first(BOW, 0.25)),
        first(ARROW, 1.0),
        brings(or(item(SWORD, 0.25))),
        first(COIN, 1.0),
        brings(or(item(COAT, 0.25))),
        first(ARROW, 1.0),
        brings(or(item(HELM, 0.25))),
        first(RING, 1.0),
    ];
    let outcomes = rolls(&table, 10_000);
    let one_each = [
        vec![BOW, ARROW],
        vec![SWORD, COIN],
        vec![COAT, ARROW],
        vec![HELM, RING],
    ];
    assert_eq!(outcomes.len(), 4, "one bow each: {outcomes:?}");
    for one in &one_each {
        near(share(&outcomes, |given| given == one), 0.25);
    }
}

/// A set after a bow's own arrows is given as often without the bow as with it.
#[test]
fn a_set_after_a_bows_arrows_does_not_hang_on_the_bow() {
    let table = [
        brings(first(BOW, 0.5)),
        first(ARROW, 1.0),
        first(SWORD, 0.5),
        item(HELM, 0.5),
        first(SHIELD, 1.0),
    ];
    let outcomes = rolls(&table, 10_000);
    let expected = [
        vec![BOW, ARROW, SWORD, SHIELD],
        vec![BOW, ARROW, HELM, SHIELD],
        vec![SWORD, SHIELD],
        vec![HELM, SHIELD],
    ];
    assert_eq!(outcomes.len(), 4, "always armed: {outcomes:?}");
    for one in &expected {
        near(share(&outcomes, |given| given == one), 0.25);
    }
}

/// Items at 100% each are all given, continuing or not: a choice that is full starts again.
#[test]
fn a_set_that_reaches_a_full_share_starts_a_new_roll_at_the_next_item() {
    let nested = [
        brings(first(COAT, 1.0)),
        brings(first(SWORD, 1.0)),
        or(item(SHIELD, 1.0)),
    ];
    let outcomes = rolls(&nested, 100);
    assert_eq!(outcomes, BTreeMap::from([(vec![COAT, SWORD, SHIELD], 100)]));

    let plain = [first(COAT, 1.0), item(SWORD, 0.5), item(HELM, 0.5)];
    let outcomes = rolls(&plain, 10_000);
    assert_eq!(outcomes.len(), 2, "{outcomes:?}");
    near(share(&outcomes, |given| given == [COAT, SWORD]), 0.5);
}

/// A bow or a crossbow six times in ten, eight melee weapons that are 96% together, a shield three
/// times in four: hardly anyone is unarmed, whichever of them they have.
#[test]
fn a_table_of_bows_blades_and_a_shield_gives_each_its_own_share() {
    let blades = [SWORD, COAT, HELM, SHIRT, PANTS];
    let table = [
        brings(first(BOW, 0.2)),
        first(ARROW, 1.0),
        brings(or(item(RING, 0.4))),
        first(COIN, 1.0),
        first(SWORD, 0.12),
        item(COAT, 0.12),
        item(HELM, 0.12),
        item(SHIRT, 0.12),
        item(PANTS, 0.12),
        item(SWORD, 0.12),
        item(COAT, 0.12),
        item(HELM, 0.12),
        first(SHIELD, 0.75),
    ];
    let outcomes = rolls(&table, 20_000);
    let bow = |given: &[u32]| given.contains(&BOW) || given.contains(&RING);
    let blade = |given: &[u32]| blades.iter().any(|b| given.contains(b));
    near(share(&outcomes, |given| given.contains(&BOW)), 0.2);
    near(share(&outcomes, |given| given.contains(&RING)), 0.4);
    near(share(&outcomes, blade), 0.96);
    near(share(&outcomes, |given| !bow(given) && blade(given)), 0.384);
    near(share(&outcomes, |given| given.contains(&SHIELD)), 0.75);
    near(
        share(&outcomes, |given| !bow(given) && !blade(given)),
        0.016,
    );
    let two_bows = |given: &[u32]| given.contains(&BOW) && given.contains(&RING);
    assert!(!outcomes.keys().any(|given| two_bows(given)));
}

/// Where nothing is nested before it, an item that continues the set is still part of the choice,
/// and so are the sets after it.
#[test]
fn items_that_continue_a_set_with_nothing_nested_before_them_are_given_too() {
    let table = [
        brings(first(BOW, 0.6)),
        first(ARROW, 1.0),
        or(item(SWORD, 0.2)),
        TreasureWielded {
            continues_previous_set: true,
            ..item(HELM, 0.2)
        },
        first(SHIELD, 1.0),
    ];
    let outcomes = rolls(&table, 10_000);
    assert_eq!(outcomes.len(), 3, "{outcomes:?}");
    near(share(&outcomes, |given| given == [BOW, ARROW, SHIELD]), 0.6);
    near(share(&outcomes, |given| given == [SWORD, SHIELD]), 0.2);
    near(share(&outcomes, |given| given == [HELM, SHIELD]), 0.2);
}
