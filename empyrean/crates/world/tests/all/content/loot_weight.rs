//! Divergence: V-loot-weight
//! What an item of loot loses of its kind's weight goes by the tier alone: whether it
//! loses any is ACE's chance, and how much is one of five steps of a tenth, as recorded from retail.
//! Fixture: a small world of one synthetic mace, bow, coat and shield of weight 1000, with no land.

use std::sync::Arc;

use empyrean_common::thread_safe_random::ThreadSafeRandom;
use empyrean_content::loot_pools::{LootPool, PoolEntry};
use empyrean_content::models::world::{TreasureDeath, Weenie};
use empyrean_content::MemContent;
use empyrean_entity::enums::{
    CombatUse, PropertyDataId, PropertyInt, PropertyString, Skill, WeenieType,
};
use empyrean_tables::enums::{TreasureItemCategory, TreasureItemType};
use empyrean_world::factories::loot_generation_factory as lgf;

use crate::support::treasure_world::H;

const MACE: u32 = 1_000_001;
const BOW: u32 = 1_000_002;
const COAT: u32 = 1_000_003;
const SHIELD: u32 = 1_000_004;

/// The mutate filters of armor whose weight and protections vary, and of shields.
const ARMOR_VARIES: u32 = 0x0E00_0012;
const SHIELD_VARIES: u32 = 0x0E00_0013;

/// What an item weighs before it loses any.
const WHOLE: i32 = 1000;

/// A world whose loot of `tier` is all `class`.
fn world(tier: u32, class: u32) -> H {
    let pool = |kind: &str, weapon_type: Option<&str>, armor_type: Option<&str>| LootPool {
        kind: kind.into(),
        tier,
        entries: vec![PoolEntry {
            class,
            weight: 1,
            heritage: None,
            weapon_type: weapon_type.map(Into::into),
            armor_type: armor_type.map(Into::into),
            spell_code: None,
            script: None,
        }],
    };
    let thing = |class, kind, name: &str| {
        Weenie::new(class, "thing", kind)
            .with_string(PropertyString::Name, name)
            .with_int(PropertyInt::Value, 100)
            .with_int(PropertyInt::EncumbranceVal, WHOLE)
            .with_int(PropertyInt::TsysMutationData, 0x0100_0001)
    };
    let mut h = H::new();
    h.w.content = Arc::new(
        MemContent::new()
            .weenie(
                thing(MACE, WeenieType::MeleeWeapon, "Mace")
                    .with_int(PropertyInt::WeaponSkill, Skill::HeavyWeapons.0),
            )
            .weenie(
                thing(BOW, WeenieType::MissileLauncher, "Bow")
                    .with_int(PropertyInt::WeaponSkill, Skill::MissileWeapons.0),
            )
            .weenie(
                thing(COAT, WeenieType::Clothing, "Coat")
                    .with_int(PropertyInt::ArmorLevel, 100)
                    .with_did(PropertyDataId::MutateFilter, ARMOR_VARIES),
            )
            .weenie(
                thing(SHIELD, WeenieType::Generic, "Shield")
                    .with_int(PropertyInt::ArmorLevel, 100)
                    .with_int(PropertyInt::CombatUse, CombatUse::Shield.0.into())
                    .with_did(PropertyDataId::MutateFilter, SHIELD_VARIES),
            )
            .loot_pool(match class {
                MACE => pool("Weapon", Some("Mace"), None),
                BOW => pool("Weapon", Some("Bow"), None),
                _ => pool("Armor", None, Some("Leather")),
            }),
    );
    h
}

const ROLLS: u64 = 4000;

/// Of `ROLLS` items: the percentage that keep their whole weight, and of the others the percentage
/// in each step, from 5% to 15% lighter up to 45% to 55%.
fn weights(tier: u32, class: u32, quality: f32) -> (f64, [f64; 5]) {
    let mut h = world(tier, class);
    let kind = if [MACE, BOW].contains(&class) {
        TreasureItemType::Weapon
    } else {
        TreasureItemType::Armor
    };
    let p = TreasureDeath {
        tier: tier.try_into().expect("a tier"),
        loot_quality_mod: quality,
        ..TreasureDeath::default()
    };
    ThreadSafeRandom::seed(1986);
    let (mut whole, mut steps) = (0u32, [0u32; 5]);
    for _ in 0..ROLLS {
        let item = lgf::create_random_loot_objects_of_category(
            &mut h.w,
            &p,
            TreasureItemCategory::Item,
            kind,
        )
        .expect("the kind's own thing");
        let lost = WHOLE - item.encumbrance_val().expect("a weight");
        if lost == 0 {
            whole += 1;
        } else {
            assert!((50..=550).contains(&lost), "tier {tier}: {lost} lost");
            // Rounding can put a weight on the border of two steps, which counts for the first.
            let step = usize::try_from((lost - 51).max(0) / 100).expect("a step");
            steps[step] += 1;
        }
    }
    let lighter = f64::from(steps.iter().sum::<u32>());
    #[allow(clippy::cast_precision_loss)]
    let rolls = ROLLS as f64;
    (
        100.0 * f64::from(whole) / rolls,
        steps.map(|n| 100.0 * f64::from(n) / lighter),
    )
}

fn assert_near(what: &str, got: f64, want: f64) {
    let off = if want == 0.0 { 0.5 } else { 3.0 };
    assert!((got - want).abs() <= off, "{what}: {got}, not {want}");
}

/// Divergence: V-loot-weight
#[test]
fn loot_loses_weight_in_steps_that_go_by_its_tier_alone() {
    // The percentage that keeps its weight, and how the others share the steps.
    let recorded = [
        (50.0, [100.0, 0.0, 0.0, 0.0, 0.0]),
        (40.0, [100.0, 0.0, 0.0, 0.0, 0.0]),
        (30.0, [50.0, 50.0, 0.0, 0.0, 0.0]),
        (20.0, [25.0, 50.0, 25.0, 0.0, 0.0]),
        (10.0, [0.0, 25.0, 50.0, 25.0, 0.0]),
        (0.0, [0.0, 25.0, 35.0, 30.0, 10.0]),
        (0.0, [0.0, 25.0, 35.0, 30.0, 10.0]),
        (0.0, [0.0, 25.0, 35.0, 30.0, 10.0]),
    ];
    for (tier, (whole, steps)) in (1..).zip(recorded) {
        for class in [MACE, BOW, COAT, SHIELD] {
            let got = weights(tier, class, 0.0);
            assert_near(&format!("tier {tier}, {class}, whole"), got.0, whole);
            for (i, want) in steps.into_iter().enumerate() {
                assert_near(&format!("tier {tier}, {class}, step {i}"), got.1[i], want);
            }
        }
    }
}

/// Divergence: V-loot-weight
#[test]
fn better_treasure_loses_weight_more_often_and_no_more_of_it() {
    // Tier 4 keeps the weight of one in five, and a quality of 0.25 leaves none.
    let (whole, steps) = weights(4, MACE, 0.25);
    assert_near("whole", whole, 0.0);
    for (i, want) in [25.0, 50.0, 25.0, 0.0, 0.0].into_iter().enumerate() {
        assert_near(&format!("step {i}"), steps[i], want);
    }
}
