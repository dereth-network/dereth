//! The land has no gaps, however large the picture is and however near it is looked at.

use dereth_primitives::Vec3;
use lyceum_stage::{world, Camera, Look, Own, Side};

use crate::bench::Bench;
use crate::game;

/// How many points of a picture of nothing but land show what lies behind it.
fn holes(bench: &mut Bench, look: &Look, size: [u32; 2]) -> usize {
    let nothing = Look {
        own: Own {
            land: false,
            ..look.own
        },
        ..look.clone()
    };
    bench.settle_at(look, size);
    let with = bench.read_back_at(size);
    bench.settle_at(&nothing, size);
    let without = bench.read_back_at(size);
    let behind = without[0];
    assert!(
        without.iter().all(|c| *c == behind),
        "nothing else is shown"
    );
    with.iter().filter(|c| **c == behind).count()
}

/// Seen from above, from most of the world down to a few steps of ground, in a small window and in
/// one that fills a large screen.
#[test]
fn the_land_has_no_gaps_at_any_size_or_nearness() {
    let mut bench = Bench::of(game::last().clone());
    let mut wrong = Vec::new();
    for (size, density) in [([928, 700], 1.0), ([3700, 1800], 2.0)] {
        for (cell, z) in [(0xA9B4_0000_u32, 94.0), (0x7D64_0000, 12.0)] {
            let mut height = 9_000.0_f64;
            while height > 2.9 {
                let look = Look {
                    camera: Camera::Flat {
                        side: Side::Top,
                        turns: 0,
                        center: world(cell, Vec3::new(100.0, 90.0, z)),
                        height,
                    },
                    density,
                    own: Own {
                        land: true,
                        buildings: false,
                        objects: false,
                        growth: false,
                    },
                    ..Look::default()
                };
                let n = holes(&mut bench, &look, size);
                if n > 0 {
                    wrong.push(format!("{cell:08X} {size:?} {height:.1} m: {n} points"));
                }
                height /= 1.7;
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}
