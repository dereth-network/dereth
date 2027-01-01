//! How high the land lies.

use dereth_dat::RetailDatStore;
use dereth_primitives::Vec3;
use dereth_terrain::land::mesh::ground_height;
use glam::DVec2;
use lyceum_stage::{world, Stage};

use crate::game::{self, Game};
use crate::{last, older};

fn heights(stage: &Stage, store: &'static RetailDatStore) {
    let game = Game::new(store);
    let mut n = 0;
    for block in (0..=u16::MAX).step_by(331) {
        let corner = world(u32::from(block) << 16, Vec3::ZERO).truncate();
        let land = game.land(block);
        for i in 0..40_u16 {
            let (x, y) = (f32::from(i * 37 % 191) + 0.4, f32::from(i * 71 % 191) + 0.7);
            let there = stage.ground(corner + DVec2::new(x.into(), y.into()));
            let height = land
                .as_ref()
                .map(|l| ground_height(l, &game.region, block, x, y));
            match (there, height) {
                (Some((height, normal)), Some(game)) => {
                    assert!((height - game).abs() < 2e-3, "{block:04X} {x} {y}");
                    assert!(normal.z > 0.0);
                    n += 1;
                }
                (there, height) => assert_eq!((there, height), (None, None)),
            }
        }
    }
    assert!(n > 5_000, "{n}");
}

#[test]
fn the_ground_is_as_high_as_the_game_has_it() {
    heights(&last(), game::last());
    heights(&older(), game::older());
}
