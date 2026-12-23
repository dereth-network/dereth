//! The player's body held near the position the server last gave it, on the retail dats: a stance
//! change's step and a walk as they are free, and the body stopped once it has traveled as far as
//! the hold allows.

use super::*;
use dereth_animation::motion::InterpretedMotionState;
use dereth_world_data::landblock::{load_region, DEFAULT_LANDBLOCK};

const NON_COMBAT: u32 = 0x8000_003D;
const MAGIC: u32 = 0x8000_0049;
const READY: u32 = 0x4100_0003;
const WALK_FORWARD: u32 = 0x4500_0005;
const RUN_FORWARD: u32 = 0x4400_0007;

/// A body standing still in the open, and the clock it was stepped to.
fn standing() -> (Character, f64) {
    let store = Arc::new(dereth_dat::testing::open_store().expect("retail dats"));
    let region = load_region(&store).expect("region");
    let mut c = Character::new(&store, &region, DEFAULT_LANDBLOCK, (96.0, 96.0)).expect("body");
    let now = run(&mut c, 0.0, 2.0);
    (c, now)
}

/// Step the body `secs` at thirty frames a second from `now`; answers the clock.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn run(c: &mut Character, mut now: f64, secs: f64) -> f64 {
    for _ in 0..(secs * 30.0).round() as u32 {
        now += 1.0 / 30.0;
        c.update(LocalTime(now));
    }
    now
}

fn motion(c: &mut Character, style: u32, forward: u32, speed: f32) {
    c.prepare_received_movement();
    c.apply_movement_style(MotionCommand(style));
    c.move_to_interpreted_state(&InterpretedMotionState {
        current_style: MotionCommand(style),
        forward_command: MotionCommand(forward),
        forward_speed: speed,
        ..InterpretedMotionState::default()
    });
}

/// How far the body moves over the ground in `secs` of `forward`, then standing.
fn moves(c: &mut Character, now: &mut f64, style: u32, forward: u32, speed: f32, secs: f64) -> f32 {
    let from = c.position();
    motion(c, style, forward, speed);
    *now = run(c, *now, secs);
    if forward != READY {
        motion(c, style, READY, 1.0);
        *now = run(c, *now, 1.0);
    }
    let to = c.position();
    let (dx, dy) = (
        to.frame.origin.x - from.frame.origin.x,
        to.frame.origin.y - from.frame.origin.y,
    );
    (dx * dx + dy * dy).sqrt()
}

/// Behaviour: physics.constraint.a-body-held-by-the-servers-position-stops-after-fifty-meters
#[test]
#[cfg_attr(not(feature = "retail-dats"), ignore = "reads retail data")]
fn a_held_body_steps_and_walks_freely_until_it_has_traveled_fifty_meters_then_stands() {
    // Free: the stance link's own step, and a walk.
    let (mut free, mut free_now) = standing();
    let step = moves(&mut free, &mut free_now, MAGIC, READY, 1.0, 1.0);
    assert!((step - 0.198).abs() < 0.001, "the free step: {step}");
    let walk = moves(&mut free, &mut free_now, MAGIC, WALK_FORWARD, 1.0, 1.0);

    // Held where it stands: the same step and the same walk, to the millimetre, inside 10 m.
    let (mut held, mut now) = standing();
    let start = held.position();
    held.world.constrain_to(held.handle, &start);
    let held_step = moves(&mut held, &mut now, MAGIC, READY, 1.0, 1.0);
    assert!(
        (held_step - step).abs() < 1e-4,
        "{held_step} against {step}"
    );
    let held_walk = moves(&mut held, &mut now, MAGIC, WALK_FORWARD, 1.0, 1.0);
    assert!(
        (held_walk - walk).abs() < 1e-4,
        "{held_walk} against {walk}"
    );

    // Run on with no new position: slowed past 10 m, all but stopped short of 50.
    let ran = moves(&mut held, &mut now, NON_COMBAT, RUN_FORWARD, 2.0, 40.0);
    assert!(ran > 40.0 && ran < 50.0, "ran {ran} m");
    assert!(held.world.is_fully_constrained(held.handle));
    let crawl = moves(&mut held, &mut now, NON_COMBAT, RUN_FORWARD, 2.0, 1.0);
    assert!(crawl < 0.02, "a second's run once held: {crawl} m");
    // The stance change does not step.
    let stuck_step = moves(&mut held, &mut now, MAGIC, READY, 1.0, 1.0);
    assert!(stuck_step < 0.005, "the held step: {stuck_step} m");

    // A new position from the server where it stands frees it: it steps again.
    let here = held.position();
    held.world.constrain_to(held.handle, &here);
    assert!(!held.world.is_fully_constrained(held.handle));
    let back = moves(&mut held, &mut now, NON_COMBAT, READY, 1.0, 1.0);
    assert!(back > 0.15, "the step back once freed: {back} m");

    // Run out again, from where it first stood, for the block it runs toward is not loaded; then a
    // teleport: the body is somewhere new, and walks freely.
    held.teleport(start);
    now = run(&mut held, now, 1.0);
    held.world.constrain_to(held.handle, &start);
    moves(&mut held, &mut now, NON_COMBAT, RUN_FORWARD, 2.0, 40.0);
    assert!(moves(&mut held, &mut now, NON_COMBAT, RUN_FORWARD, 2.0, 1.0) < 0.02);
    let here = held.position();
    held.teleport(here);
    now = run(&mut held, now, 1.0);
    let walked = moves(&mut held, &mut now, NON_COMBAT, WALK_FORWARD, 1.0, 1.0);
    assert!(walked > 1.0, "a second's walk after a teleport: {walked} m");
}

/// Behaviour: physics.constraint.a-body-held-by-the-servers-position-stops-after-fifty-meters
/// Positions of its own the body is not following, as a recording plays a client that walked
/// away: each holds it, and once the last is past 50 m it may not walk at all.
#[test]
#[cfg_attr(not(feature = "retail-dats"), ignore = "reads retail data")]
fn a_body_given_positions_of_its_own_it_is_not_following_is_held() {
    let (mut c, mut now) = standing();
    let start = c.position();
    for step in 1..=11_u8 {
        let mut away = start;
        away.frame.origin.y += 5.0 * f32::from(step);
        c.world.constrain_to(c.handle, &away);
        now = run(&mut c, now, 0.5);
    }
    assert!(
        c.world.is_fully_constrained(c.handle),
        "55 m from where it stands"
    );
    let walked = moves(&mut c, &mut now, NON_COMBAT, WALK_FORWARD, 1.0, 1.0);
    assert!(walked < 0.02, "a second's walk: {walked} m");
}
