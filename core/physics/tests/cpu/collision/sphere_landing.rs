//! A body dropped onto round objects: on the middle, on the side, near the edge, between two of
//! them, onto a creature, and onto a rock made of three spheres.
//! Fixture: synthetic geometry on flat ground, the client's own human body.

use std::sync::Arc;

use dereth_physics::geom::Sphere;
use dereth_physics::obj::WeenieRestrictions;
use dereth_physics::{PhysHandle, PhysicsWorld, ScriptedMotion, SetupGeometry, V3};
use dereth_primitives::{CellId, Frame, LandblockId, LocalTime, ObjectId, Position, Quat, Vec3};

use crate::common::client_steps::human;
use crate::common::physics_fixture::flat_world;

/// The height of the flat ground.
const GROUND: f32 = 20.0;
/// A round rock: its radius, and its center 1 m above the ground.
const ROCK_R: f32 = 1.5;
const ROCK_AT: Vec3 = Vec3::new(100.0, 100.0, GROUND + 1.0);
/// The human body's lower sphere: its radius and how far its center is above the feet.
const FEET_R: f32 = 0.48;
const FEET_Z: f32 = 0.475;
/// Center to center when the body just touches the rock.
const REACH: f32 = ROCK_R + FEET_R;

fn cell_at(p: Vec3) -> CellId {
    let mut cell = LandblockId(0xA9B4).cell(1);
    let mut origin = p;
    assert!(dereth_physics::landdefs::adjust_to_outside(
        &mut cell,
        &mut origin
    ));
    cell
}

/// An object made only of `spheres`, placed at `at`.
fn round_object(w: &mut PhysicsWorld, id: u32, at: Vec3, spheres: &[Sphere]) -> PhysHandle {
    let reach = spheres
        .iter()
        .map(|s| s.center.mag2().sqrt() + s.radius)
        .fold(0.0_f32, f32::max);
    let geometry = Arc::new(SetupGeometry {
        spheres: spheres.to_vec(),
        sorting_sphere: Sphere::new(Vec3::ZERO, reach),
        radius: reach,
        height: reach,
        ..SetupGeometry::default()
    });
    let h = w.create(ObjectId(id), geometry, false);
    let cell = cell_at(at);
    w.enter_cell(h, cell);
    if let Some(o) = w.get_mut(h) {
        let frame = Frame::new(at, Quat::IDENTITY);
        o.set_frame(frame);
        o.position = Position::new(cell, frame);
    }
    w.calc_cross_cells(h, true);
    h
}

fn rock(w: &mut PhysicsWorld, id: u32, at: Vec3) -> PhysHandle {
    round_object(w, id, at, &[Sphere::new(Vec3::ZERO, ROCK_R)])
}

/// A human let go at `at`.
fn drop_human(w: &mut PhysicsWorld, at: Vec3) -> PhysHandle {
    let h = w.create(ObjectId(0x5000_0001), human(), true);
    let cell = cell_at(at);
    w.enter_cell(h, cell);
    if let Some(o) = w.get_mut(h) {
        o.position = Position::new(cell, Frame::new(at, Quat::IDENTITY));
        o.set_motion(Box::new(ScriptedMotion::new(Vec::new(), true)));
        o.transient_state.set_active_bit(true);
        o.calc_acceleration();
        o.elasticity = 0.05;
        o.friction = 0.95;
        o.update_time = 0.0;
    }
    w.calc_cross_cells(h, false);
    w.set_player(h);
    h
}

/// Run the world for the ticks `from..to`, 30 to the second.
fn run(w: &mut PhysicsWorld, from: u32, to: u32) {
    for i in from..to {
        w.use_time(LocalTime(f64::from(i + 1) / 30.0), false);
    }
}

fn feet(w: &PhysicsWorld, h: PhysHandle) -> Vec3 {
    w.get(h).expect("live").position.frame.origin
}

/// From the center of the sphere at `center` to the body's lower sphere's center.
fn from_center(feet: Vec3, center: Vec3) -> Vec3 {
    feet.add(Vec3::new(0.0, 0.0, FEET_Z)).sub(center)
}

/// Where a human dropped `off` meters from the middle of the rock is ten seconds later.
fn dropped_on_the_rock(off: f32) -> Vec3 {
    let mut w = flat_world();
    rock(&mut w, 9, ROCK_AT);
    let h = drop_human(&mut w, Vec3::new(100.0 + off, 100.0, 28.0));
    run(&mut w, 0, 300);
    let o = w.get(h).expect("live");
    assert!(
        o.transient_state.on_walkable(),
        "off {off}: it comes to rest"
    );
    feet(&w, h)
}

/// Behaviour: physics.landing.a-body-landing-on-the-side-of-a-round-object-slides-off-it
#[test]
fn a_body_landing_on_the_side_of_a_round_rock_slides_off_it() {
    for off in [0.8_f32, 1.2, 1.5, 1.7, 1.9, 1.95] {
        let at = dropped_on_the_rock(off);
        assert!(
            (at.z - GROUND).abs() < 0.01,
            "off {off}: it ends on the ground, not on the rock: {at:?}"
        );
        assert!(
            from_center(at, ROCK_AT).mag2().sqrt() >= REACH - 1e-3,
            "off {off}: outside the rock: {at:?}"
        );
    }
}

/// Behaviour: physics.landing.a-body-landing-on-the-side-of-a-round-object-slides-off-it
#[test]
fn a_body_landing_on_top_of_a_round_rock_stands_on_it() {
    // On the very top it stays where it came down; a little off it, it slides a little way.
    for (off, end) in [(0.0_f32, 0.0_f32..=0.0), (0.3, 0.3..=1.0)] {
        let at = dropped_on_the_rock(off);
        let up = from_center(at, ROCK_AT);
        assert!(
            (up.mag2().sqrt() - REACH).abs() < 1e-3,
            "off {off}: its feet touch the rock, neither in it nor over it: {at:?}"
        );
        assert!(
            end.contains(&(at.x - 100.0)),
            "off {off}: it is still near the top: {at:?}"
        );
    }
}

/// Behaviour: physics.landing.a-body-landing-on-the-side-of-a-round-object-slides-off-it
#[test]
fn a_body_comes_down_exactly_where_it_first_touches_a_round_rock() {
    for off in [0.0_f32, 0.5, 1.0, 1.5] {
        let mut w = flat_world();
        rock(&mut w, 9, ROCK_AT);
        let h = drop_human(&mut w, Vec3::new(100.0 + off, 100.0, 28.0));
        let tick = (0..300)
            .find(|&i| {
                run(&mut w, i, i + 1);
                w.get(h).expect("live").transient_state.in_contact()
            })
            .expect("it lands");
        let o = w.get(h).expect("live");
        let up = from_center(feet(&w, h), ROCK_AT);
        assert!(
            (up.mag2().sqrt() - REACH).abs() < 1e-3,
            "off {off}, tick {tick}: the body touches the rock: {up:?}"
        );
        assert!(
            (up.x - off).abs() < 1e-3 && up.y.abs() < 1e-3,
            "off {off}: straight down from where it was let go: {up:?}"
        );
        let slope = o.contact_plane.normal;
        assert!(
            slope.sub(up.mul(1.0 / REACH)).mag2().sqrt() < 1e-3,
            "off {off}: and stands on the rock's own slope there, not on level ground: {slope:?}"
        );
    }
}

/// Behaviour: physics.landing.a-body-landing-on-the-side-of-a-round-object-slides-off-it
#[test]
fn a_body_falling_between_two_round_rocks_is_not_held_by_them() {
    // The rocks stand 3.4 m apart, center to center: too close for the body to fall through
    // between them. It comes down where both are too steep to stand on, and slides out of the gap.
    let rocks = |w: &mut PhysicsWorld| {
        rock(w, 9, ROCK_AT.sub(Vec3::new(1.7, 0.0, 0.0)));
        rock(w, 10, ROCK_AT.add(Vec3::new(1.7, 0.0, 0.0)));
    };
    for (x, y) in [(0.0_f32, 0.2_f32), (0.4, 0.1), (0.0, 0.8), (0.1, -0.5)] {
        let mut w = flat_world();
        rocks(&mut w);
        let h = drop_human(&mut w, Vec3::new(100.0 + x, 100.0 + y, 28.0));
        run(&mut w, 0, 300);
        let at = feet(&w, h);
        assert!(
            (at.z - GROUND).abs() < 0.01,
            "from ({x}, {y}): it reaches the ground: {at:?}"
        );
    }

    // Dead in the middle both rocks hold it, with no way down to slide. It can jump out.
    let mut w = flat_world();
    rocks(&mut w);
    let h = drop_human(&mut w, Vec3::new(100.0, 100.0, 28.0));
    run(&mut w, 0, 300);
    assert!(
        feet(&w, h).z > GROUND + 1.0,
        "the middle of the gap is too narrow to fall through"
    );
    let o = w.get_mut(h).expect("live");
    assert!(o.transient_state.on_walkable(), "it has its footing");
    o.set_velocity(Vec3::new(0.0, 4.0, 5.0), 10.0);
    o.set_on_walkable(false);
    run(&mut w, 300, 450);
    let at = feet(&w, h);
    assert!(
        (at.z - GROUND).abs() < 0.01 && at.y > 103.0,
        "a jump takes it clear of both: {at:?}"
    );
}

/// Behaviour: physics.landing.a-body-landing-on-the-side-of-a-round-object-slides-off-it
#[test]
fn a_body_falling_onto_a_creature_slides_off_it() {
    for off in [0.2_f32, 0.5, 0.9] {
        let mut w = flat_world();
        let creature = round_object(
            &mut w,
            9,
            Vec3::new(100.0, 100.0, GROUND + 0.5),
            &[Sphere::new(Vec3::ZERO, 0.5)],
        );
        w.get_mut(creature).expect("live").weenie = Some(WeenieRestrictions {
            is_creature: true,
            ..WeenieRestrictions::default()
        });
        let h = drop_human(&mut w, Vec3::new(100.0 + off, 100.0, 24.0));
        run(&mut w, 0, 300);
        let at = feet(&w, h);
        assert!(
            (at.z - GROUND).abs() < 0.01,
            "off {off}: it ends on the ground beside the creature: {at:?}"
        );
    }
}

/// Behaviour: physics.collision.every-sphere-of-a-round-object-stops-a-body
#[test]
fn a_rock_of_three_spheres_is_solid_in_all_three() {
    // Three round lumps in a row, 4 m apart. The body comes down on top of each.
    let lump = |x: f32| Sphere::new(Vec3::new(x, 0.0, 0.0), ROCK_R);
    for x in [-4.0_f32, 0.0, 4.0] {
        let mut w = flat_world();
        round_object(&mut w, 9, ROCK_AT, &[lump(-4.0), lump(0.0), lump(4.0)]);
        let h = drop_human(&mut w, ROCK_AT.add(Vec3::new(x, 0.0, 6.0)));
        run(&mut w, 0, 300);
        let at = feet(&w, h);
        assert!(
            (at.z - (ROCK_AT.z + REACH - FEET_Z)).abs() < 1e-3,
            "the lump at {x}: the body stands on it: {at:?}"
        );
    }
}
