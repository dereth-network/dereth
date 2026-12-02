//! Behaviour: none (a check over a world's own data files, which no test tier holds)
//!
//! Places of the world that converts Asheron's Call 2's land, as its overlay folder (the land the
//! world's converter builds from the player's own installs) holds them:
//!
//! * the Esper Vault Dungeon, where from where its entrance sets a character down to its vestibule
//!   portal at the bottom of its pit the way on is only drops off ledges, every one too high for a
//!   new character to land from unhurt; of the ways down, the one by two smaller drops costs it
//!   less than the one by a single big one;
//! * the hollow round the Deep Darkenfowl Roosts' portal, whose way out runs past a square of land
//!   too steep to stand on.
//!
//! Run with `--ignored`, the overlay folder in `DERETH_TEST_WORLD_OVERLAY`.

use std::sync::Arc;

use dereth_navigation::{
    fall_damage, plan_journey_or_drop, CharacterState, JourneyConfig, Leg, NavConfig, NavPath,
    NoPath, Realm, Region,
};
use dereth_primitives::{CellId, Frame, Position, Quat, Vec3};

use crate::common::*;

/// A new character: a full-power jump leaving the ground at 6 metres a second (a Jump skill of
/// about 114), and 40 points of health.
const NEW_JUMP: f32 = 6.0;
const NEW_HEALTH: u32 = 40;

fn at(cell: u32, x: f32, y: f32, z: f32) -> Position {
    Position::new(CellId(cell), Frame::new(Vec3::new(x, y, z), Quat::IDENTITY))
}

/// The data files with the world's overlay folder over them.
fn world_store() -> Arc<dereth_dat::RetailDatStore> {
    let ac1 = dereth_dat::testing::dat_dir();
    let folder = std::env::var_os("DERETH_TEST_WORLD_OVERLAY")
        .expect("DERETH_TEST_WORLD_OVERLAY names the world's overlay folder");
    let dir = dereth_dat::overlay::OverlayDir::new(std::path::Path::new(&folder))
        .expect("an overlay folder");
    Arc::new(
        dereth_dat::RetailDatStore::open_dir(&ac1)
            .expect("the data files")
            .with_overlay(&dir, None)
            .expect("the world's overlay"),
    )
}

/// The least distance across from any leg of `route` to the middle of a terrain place too steep
/// to stand on, and the leg.
fn steep_gap(region: &Region, route: &NavPath, spacing: f32) -> (f32, usize) {
    let mut best = (f32::INFINITY, 0);
    for (k, w) in route.waypoints.windows(2).enumerate() {
        let (a, b) = (
            region.to_region(&w[0].position),
            region.to_region(&w[1].position),
        );
        let column = |v: f32| dereth_primitives::num::floor_to_i32(v / spacing);
        for ix in column(a.x.min(b.x) - 2.0)..=column(a.x.max(b.x) + 2.0) + 1 {
            for iy in column(a.y.min(b.y) - 2.0)..=column(a.y.max(b.y) + 2.0) + 1 {
                if !region
                    .column(ix, iy)
                    .any(|i| region.place(i).ground && region.place(i).steep)
                {
                    continue;
                }
                #[allow(clippy::cast_precision_loss)]
                let (px, py) = (ix as f32 * spacing, iy as f32 * spacing);
                let (dx, dy) = (b.x - a.x, b.y - a.y);
                let along = dx * dx + dy * dy;
                let t = if along > 0.0 {
                    (((px - a.x) * dx + (py - a.y) * dy) / along).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                let gap =
                    dereth_primitives::num::math::hypotf(px - a.x - t * dx, py - a.y - t * dy);
                if gap < best.0 {
                    best = (gap, k);
                }
            }
        }
    }
    best
}

/// The way out of the hollow round the Deep Darkenfowl Roosts' portal (landblock `0x9D71`) runs
/// past a square of land too steep to stand on at the edge with `0x9C71`: the route out keeps the
/// body's radius and a quarter of a metre (how far a body steered by its keys drifts off its
/// line) from it, less the half diagonal of a column that a steep place's middle may stand in
/// from the slope's edge.
#[test]
#[ignore = "reads a world's own overlay folder from DERETH_TEST_WORLD_OVERLAY: run with --ignored"]
fn the_way_out_of_the_darkenfowl_roosts_hollow_keeps_clear_of_its_steep_square() {
    let config = NavConfig::default();
    let blocks = [
        0x9D71, 0x9C71, 0x9D70, 0x9D72, 0x9C70, 0x9C72, 0x9E71, 0x9E70, 0x9E72,
    ];
    let mut d = load_from(world_store(), &blocks, true, config.clone());
    let inside = at(0x9D71_0008, 13.33, 181.33, 49.56);
    let outside = at(0x9C71_0030, 133.33, 178.67, 49.49);
    let route = d.nav.plan(&inside, &outside).expect("a way out");
    let region = d.nav.region_between(&inside, &outside).expect("the region");
    let (gap, leg) = steep_gap(region, &route, config.spacing);
    let least = config.agent.radius + 0.25 - config.spacing * std::f32::consts::FRAC_1_SQRT_2;
    assert!(
        gap >= least,
        "leg {leg} passes {gap:.2} m from a steep place, under {least:.2}: {:?}",
        route.waypoints
    );
}

#[test]
#[ignore = "reads a world's own overlay folder from DERETH_TEST_WORLD_OVERLAY: run with --ignored"]
fn the_esper_vaults_pit_is_reached_by_a_new_character_only_by_a_drop_that_hurts() {
    let mut d = load_from(world_store(), &[0xFE06], false, NavConfig::default());
    // Where the entrance sets a character down, and where the vestibule portal stands.
    let (from, to) = {
        let region = d.nav.region(CellId(0xFE06_019C)).expect("the vault");
        let near = |p: &Position| {
            region
                .nearest_place(p, 3.0)
                .map(|i| region.position(i))
                .expect("a place to stand")
        };
        (
            near(&at(0xFE06_019C, -64.84, -69.03, -44.89)),
            near(&at(0xFE06_01C6, 60.49, 65.47, -103.82)),
        )
    };
    assert!(
        matches!(d.nav.plan(&from, &to), Err(NoPath::OnlyByDrop { .. })),
        "premise: no walk reaches the pit"
    );
    let me = CharacterState {
        jump_speed: Some(NEW_JUMP),
        health: Some(NEW_HEALTH),
        ..CharacterState::default()
    };
    let journey = |share: f32| {
        let highest = me.highest_drop(share);
        let realm =
            |p: &Position| -> Option<Realm> { d.nav.walk_set(p).or_else(|| d.nav.realm(p)) };
        let drops = || {
            [&from, &to]
                .into_iter()
                .flat_map(|p| d.nav.drops(p, highest))
                .collect()
        };
        plan_journey_or_drop(
            &from,
            &to,
            &[],
            &[],
            &[],
            drops,
            &realm,
            &JourneyConfig {
                falls: me.fall_cost(share),
                ..JourneyConfig::default()
            },
        )
    };
    assert!(
        journey(0.0).is_none(),
        "no_path while a drop may cost nothing"
    );
    let j = journey(0.25).expect("a journey at a quarter of its health");
    let costs: Vec<f32> = j
        .legs
        .iter()
        .filter_map(|l| match l {
            Leg::Drop { drop } => Some(fall_damage(drop.height, NEW_JUMP)),
            _ => None,
        })
        .collect();
    let spent: f32 = costs.iter().sum();
    assert!(
        costs.iter().any(|c| *c >= 1.0) && spent <= 10.0,
        "a drop that hurts, all within a quarter of 40: {costs:?} {:?}",
        j.legs
    );
    // The cheaper way down: a drop that does not hurt and one that costs a point or so, rather
    // than the single drop of nearly 10 metres that costs four.
    assert!(spent < 2.0, "the cheaper falls: {costs:?} {:?}", j.legs);
}
