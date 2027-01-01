//! How a camera sees: which way is up, how large things are, and that the point a place shows at
//! looks back at the place.

use dereth_primitives::num::math;
use glam::{DVec2, DVec3};
use lyceum_stage::{Camera, Lens, Side};

const SIZE: [u32; 2] = [800, 600];
const CENTER: DVec3 = DVec3::new(32_500.0, 34_500.0, 90.0);

fn flat(side: Side, turns: u8) -> Lens {
    let camera = Camera::Flat {
        side,
        turns,
        center: CENTER,
        height: 300.0,
    };
    Lens::new(&camera, SIZE)
}

fn free(heading: f64, pitch: f64) -> Lens {
    let camera = Camera::Free {
        eye: CENTER,
        heading,
        pitch,
        fov: 60.0,
    };
    Lens::new(&camera, SIZE)
}

/// Where a place `off` from the middle of what `lens` looks at shows, from the middle of the
/// picture, right and up.
fn shows(lens: &Lens, off: DVec3) -> DVec2 {
    let at = lens.project(CENTER + off).expect("in sight") - DVec2::new(400.0, 300.0);
    DVec2::new(at.x, -at.y)
}

#[test]
fn from_above_north_is_up_and_each_turn_brings_the_next_side_up() {
    let ups = [DVec3::Y, DVec3::X, DVec3::NEG_Y, DVec3::NEG_X];
    for (turns, up) in (0..).zip(ups) {
        let lens = flat(Side::Top, turns);
        // 300 meters are 600 points.
        let at = shows(&lens, up * 10.0);
        assert!(at.distance(DVec2::new(0.0, 20.0)) < 1e-9, "{turns}: {at}");
        // What is on the right is a quarter further clockwise.
        let right = ups[(usize::from(turns) + 1) % 4];
        let at = shows(&lens, right * 10.0);
        assert!(at.distance(DVec2::new(20.0, 0.0)) < 1e-9, "{turns}: {at}");
        // How high something is makes no difference.
        assert!(shows(&lens, DVec3::Z * 50.0).length() < 1e-9);
    }
}

#[test]
fn from_a_side_up_is_up_and_the_right_is_the_viewer_s() {
    let looks = [
        (Side::Front, 0, DVec3::X),
        (Side::Front, 1, DVec3::NEG_Y),
        (Side::Front, 2, DVec3::NEG_X),
        (Side::Front, 3, DVec3::Y),
        (Side::Side, 0, DVec3::Y),
        (Side::Side, 1, DVec3::X),
        (Side::Side, 2, DVec3::NEG_Y),
        (Side::Side, 3, DVec3::NEG_X),
    ];
    for (side, turns, right) in looks {
        let lens = flat(side, turns);
        let at = shows(&lens, right * 10.0 + DVec3::Z * 5.0);
        let off = at.distance(DVec2::new(20.0, 10.0));
        assert!(off < 1e-9, "{side:?} {turns}: {at}");
    }
}

#[test]
fn an_eye_turns_clockwise_from_north_and_looks_up() {
    let straight = |heading, pitch, toward: DVec3| {
        let at = shows(&free(heading, pitch), toward * 100.0);
        assert!(at.length() < 1e-6, "{heading} {pitch}: {at}");
    };
    straight(0.0, 0.0, DVec3::Y);
    straight(90.0, 0.0, DVec3::X);
    straight(225.0, 0.0, DVec3::new(-1.0, -1.0, 0.0));
    straight(0.0, 45.0, DVec3::new(0.0, 1.0, 1.0));
    straight(90.0, -90.0, DVec3::NEG_Z);
    // Half of what it sees from top to bottom is above the middle.
    let edge = DVec3::new(0.0, 1.0, math::tan(30.0_f64.to_radians())) * 100.0;
    assert!((shows(&free(0.0, 0.0), edge).y - 300.0).abs() < 1e-6);
    assert_eq!(free(0.0, 0.0).project(CENTER - DVec3::Y), None);
}

#[test]
fn the_point_a_place_shows_at_looks_back_at_the_place() {
    let mut lenses = vec![free(0.0, 0.0), free(130.0, -35.0), free(301.0, 80.0)];
    for side in [Side::Top, Side::Front, Side::Side] {
        lenses.extend((0..4).map(|turns| flat(side, turns)));
    }
    let mut seen = 0;
    for lens in lenses {
        for i in 0..64 {
            let part = |k: i32| f64::from((i * k) % 17) - 8.0;
            let place = CENTER + DVec3::new(part(3), part(5), part(7)) * 9.0;
            let Some(at) = lens.project(place) else {
                continue;
            };
            let ray = lens.ray(at);
            let far = (place - ray.from).dot(ray.toward);
            assert!(far > 0.0 && ray.at(far).distance(place) < 1e-6, "{place}");
            // It meets the level ground under the place where it is met from above.
            if let Some(met) = ray.meets(place, DVec3::Z) {
                assert!(met.distance(place) < 1e-4, "{met} for {place}");
            }
            seen += 1;
        }
    }
    assert!(seen > 800, "{seen}");
}

#[test]
fn a_meter_covers_as_many_points_as_it_shows_with() {
    let lens = flat(Side::Top, 0);
    assert_eq!(lens.points_a_meter(CENTER + DVec3::splat(70.0)), 2.0);
    let lens = free(0.0, 0.0);
    let there = CENTER + DVec3::Y * 40.0;
    let wide = shows(&lens, DVec3::new(1.0, 40.0, 0.0)).x;
    assert!((lens.points_a_meter(there) - wide).abs() < 1e-9);
}
