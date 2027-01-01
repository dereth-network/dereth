//! Land finer than retail's, drawn as high as it lies and with its roads where they run.

use std::sync::Arc;

use dereth_primitives::Vec3;
use glam::{DVec2, DVec3};
use lyceum_stage::{world, Camera, Look, Own, Side};

use crate::bench::{Bench, SIZE};
use crate::toy::{Toy, HOME};

const LAND: Own = Own {
    land: true,
    buildings: false,
    objects: false,
    growth: false,
};

fn home(x: f32, y: f32, z: f32) -> DVec3 {
    world(u32::from(HOME) << 16, Vec3::new(x, y, z))
}

fn from(side: Side, center: DVec3, height: f64) -> Look {
    Look {
        camera: Camera::Flat {
            side,
            turns: 0,
            center,
            height,
        },
        own: LAND,
        ..Look::default()
    }
}

/// Seen from the south, the land's outline is the highest ground of all that is behind each other.
#[test]
fn its_outline_is_as_high_as_its_ground() {
    let mut bench = Bench::of(Arc::new(Toy::finer()));
    let look = from(Side::Front, home(60.0, 0.0, 24.0), 40.0);
    bench.settle(&look);
    let picture = bench.read_back();
    let sky = picture[0];
    let [wide, high] = SIZE.map(|s| s as usize);
    let mut seen = 0;
    for step in 0..100_u8 {
        let x = 32.0 + f32::from(step) * 0.55;
        // Two landblocks behind each other.
        let top = (0..3_839_u16)
            .filter_map(|y| {
                let at = home(x, f32::from(y) / 10.0, 0.0);
                bench.ground(DVec2::new(at.x, at.y))
            })
            .map(|(z, _)| z)
            .fold(0.0, f32::max);
        let point = bench.lens().expect("a picture").project(home(x, 0.0, top));
        let point = point.expect("in sight");
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // in the picture
        let column = point.x as usize;
        let first = (0..high).find(|y| picture[y * wide + column] != sky);
        #[allow(clippy::cast_precision_loss)] // a few hundred
        let first = first.expect("land") as f64;
        assert!(
            (first - point.y).abs() < 2.5,
            "at {x} the land begins at {first}, not {}",
            point.y
        );
        seen += 1;
    }
    assert_eq!(seen, 100);
}

/// From above, near and further off, no point of its three landblocks shows what is behind them.
#[test]
fn it_has_no_gaps() {
    let mut bench = Bench::of(Arc::new(Toy::finer()));
    for height in [20.0, 60.0, 150.0, 300.0] {
        let look = from(Side::Top, home(96.0, 192.0, 20.0), height);
        bench.settle(&look);
        for x in 0..60_u8 {
            for y in 0..40_u8 {
                let off = DVec2::new(f64::from(x) / 61.0 - 0.49, f64::from(y) / 41.0 - 0.48);
                // Within the two landblocks on top of each other, and within the picture.
                let at = home(96.0, 192.0, 20.0) + (off * height.min(180.0)).extend(0.0);
                let hit = bench.found(at);
                assert!(hit.is_some(), "nothing at {at}, {height} m high");
            }
        }
    }
}

/// The road runs along one line of vertices, 16 meters from the landblock's south.
#[test]
fn a_road_is_as_wide_as_its_world_says() {
    let mut bench = Bench::of(Arc::new(Toy::finer()));
    bench.settle(&from(Side::Top, home(96.0, 16.0, 20.0), 40.0));
    let road = bench.color(home(100.0, 16.0, 20.0));
    let ground = bench.color(home(100.0, 30.0, 20.0));
    assert!(road[1] + 20 < ground[1], "{road:?} {ground:?}");
    let near = |c: [u8; 3]| {
        let far = |to: [u8; 3]| -> u32 { (0..3).map(|i| u32::from(c[i].abs_diff(to[i]))).sum() };
        far(road) < far(ground)
    };
    for x in [82.0, 91.0, 103.0, 110.0] {
        for off in [-4.0, 0.0, 4.0] {
            assert!(near(bench.color(home(x, 16.0 + off, 20.0))), "{x} {off}");
        }
        for off in [-7.0, 7.0] {
            assert!(!near(bench.color(home(x, 16.0 + off, 20.0))), "{x} {off}");
        }
    }
}
