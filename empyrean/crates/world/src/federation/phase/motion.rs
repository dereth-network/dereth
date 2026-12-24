//! How a phantom moves here, as its client moves it: the speed a motion carries a body at, the arc a
//! turn carries it on, how it goes to a new place ([`step`]), and the places all of that is
//! measured in. Nothing here reads the world.

use dereth_network_protocol::phase::{
    is_cell, is_outdoors, moving_every_secs, Motion, PhaseState as State,
};
use dereth_primitives::num::math;
use dereth_primitives::space::{Frame, Quat, Vec3};
use dereth_primitives::{CellId, Position as PPosition};
use empyrean_entity::enums::MotionCommand;

/// The length of a block's side, in meters, and of an outdoor cell's.
pub(super) const BLOCK_LENGTH: f64 = 192.0;
/// See [`BLOCK_LENGTH`].
pub(super) const CELL_LENGTH: f64 = 24.0;

/// How fast a body in the air falls faster, in meters a second each second, as the game has it.
const FALL_ACCELERATION: f64 = 9.8;

/// Where a character stands, as a state gives it: its cell, its place in the block and the way it
/// faces.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Place {
    pub cell: u32,
    pub at: Vec3,
    pub rotation: Quat,
}

impl Place {
    /// A place the game gives; an outdoor one in the cell its spot falls in, whatever cell it was
    /// given with. None when it is no place: a cell the game does not number, or an outdoor spot
    /// outside its block.
    pub fn new(cell: u32, at: Vec3, rotation: Quat) -> Option<Self> {
        if !is_cell(cell) || ![at.x, at.y, at.z].iter().all(|v| v.is_finite()) {
            return None;
        }
        let cell = if is_outdoors(cell) {
            outdoor_cell(cell, f64::from(at.x), f64::from(at.y))?
        } else {
            cell
        };
        Some(Self { cell, at, rotation })
    }

    /// Where a state says its character stands; none when that is no place.
    #[allow(clippy::cast_possible_truncation)] // meters, within the state's bounds
    pub fn of(state: &State) -> Option<Self> {
        Self::new(
            state.cell,
            Vec3::new(state.x as f32, state.y as f32, state.z as f32),
            rotation_of(state.heading),
        )
    }

    /// Where `p` is, in the block and the cell its spot falls in, however far past its own block's
    /// edge a motion carried it; none past the map's edge.
    #[allow(clippy::cast_possible_truncation)] // meters within a block
    pub fn at(p: &PPosition) -> Option<Self> {
        let (at, rotation) = (p.frame.origin, p.frame.rotation);
        if !is_outdoors(p.cell.0) {
            return Self::new(p.cell.0, at, rotation);
        }
        let (x, y, _) = global(p);
        let (cell, x, y) = on_map(x, y)?;
        Self::new(cell, Vec3::new(x as f32, y as f32, at.z), rotation)
    }

    /// The same place as the physics has it.
    pub fn position(&self) -> PPosition {
        PPosition::new(CellId(self.cell), Frame::new(self.at, self.rotation))
    }
}

/// The outdoor cell of `cell`'s block that `(x, y)` meters from its corner fall in; none outside
/// the block.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // checked within the block
pub(super) fn outdoor_cell(cell: u32, x: f64, y: f64) -> Option<u32> {
    let block = 0.0..BLOCK_LENGTH;
    (block.contains(&x) && block.contains(&y)).then(|| {
        (cell & 0xFFFF_0000) | ((x / CELL_LENGTH) as u32 * 8 + (y / CELL_LENGTH) as u32 + 1)
    })
}

/// The game's heading of a rotation, in degrees clockwise from north, at least 0 and below 360.
#[must_use]
pub fn heading_of(rotation: Quat) -> f64 {
    let h = f64::from(dereth_primitives::frame::get_heading(&Frame::new(
        Vec3::default(),
        rotation,
    )));
    if (0.0..360.0).contains(&h) {
        h
    } else {
        0.0
    }
}

/// The rotation that faces the game's heading `degrees`, standing upright.
#[must_use]
pub fn rotation_of(degrees: f64) -> Quat {
    let mut f = Frame::new(Vec3::default(), Quat::IDENTITY);
    #[allow(clippy::cast_possible_truncation)]
    dereth_primitives::frame::set_heading(&mut f, degrees as f32);
    f.rotation
}

/// How long a body that leaves the ground going up at `up` meters a second is in the air before it
/// comes down `below` meters under where it left, in seconds; none when it never rises that high
/// (`below` nothing).
pub(super) fn flight_secs(up: f64, below: f64) -> Option<f64> {
    let rises = up * up + 2.0 * FALL_ACCELERATION * below;
    (rises >= 0.0).then(|| ((up + rises.sqrt()) / FALL_ACCELERATION).max(0.0))
}

/// Where a jump that left from `from` at `velocity` comes down, `secs` later: its place carried on
/// by its velocity across, at the height it left; in a cell of the same block outdoors, in the
/// same cell indoors. None where it leaves the block.
#[allow(clippy::cast_possible_truncation)] // a jump's few meters
pub(super) fn ballistic(from: Place, velocity: [f64; 3], secs: f64) -> Option<Place> {
    let x = (f64::from(from.at.x) + velocity[0] * secs) as f32;
    let y = (f64::from(from.at.y) + velocity[1] * secs) as f32;
    Place::new(from.cell, Vec3::new(x, y, from.at.z), from.rotation)
}

/// The outdoor cell `x` meters east and `y` north of the map's corner, and that spot in its block;
/// none past the map's edge.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // checked within the map
fn on_map(x: f64, y: f64) -> Option<(u32, f64, f64)> {
    let edge = 256.0 * BLOCK_LENGTH;
    if !(0.0..edge).contains(&x) || !(0.0..edge).contains(&y) {
        return None;
    }
    let (bx, by) = ((x / BLOCK_LENGTH) as u32, (y / BLOCK_LENGTH) as u32);
    let (lx, ly) = (
        x - f64::from(bx) * BLOCK_LENGTH,
        y - f64::from(by) * BLOCK_LENGTH,
    );
    let index = ((lx / CELL_LENGTH) as u32).min(7) * 8 + ((ly / CELL_LENGTH) as u32).min(7) + 1;
    Some(((bx << 24) | (by << 16) | index, lx, ly))
}

/// Where a state says its character stands, in meters east and north of the map's corner.
pub(super) fn east_north(state: &State) -> (f64, f64) {
    let block = state.cell >> 16;
    (
        f64::from(block >> 8) * BLOCK_LENGTH + state.x,
        f64::from(block & 0xFF) * BLOCK_LENGTH + state.y,
    )
}

/// `state` carried `de` meters east and `dn` north, outdoors: into the block and the outdoor cell
/// that falls in; none past the map's edge.
pub(super) fn carried(state: &State, de: f64, dn: f64) -> Option<State> {
    let (east, north) = east_north(state);
    let (cell, x, y) = on_map(east + de, north + dn)?;
    Some(State {
        cell,
        x,
        y,
        ..state.clone()
    })
}

/// How the clients that hold a phantom are brought to a new place its state gives.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Step {
    /// Nothing: it stands there already, facing that way, or its motion carries it there.
    Stay,
    /// Its new place (`Movement_PositionEvent`): the client slides it there, or turns it when it
    /// only turned.
    Slide,
    /// Walked there with the game's own movement (`Movement_SetObjectMovement`, to a position),
    /// or run there at the run rate given, ending facing its character's way.
    Walk { run_rate: Option<f32> },
    /// Put there at once: its place, as of a new arrival.
    Place,
}

/// What a phantom's motion does as a new place comes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Going {
    /// Its motion moves it, at `velocity` (east and north, meters a second; none when it only
    /// turns), the way it goes turning `spin` degrees a second clockwise while a turn turns it: the
    /// client carries it along, and its places only correct it.
    Moving { velocity: (f64, f64), spin: f64 },
    /// It has just stopped, or changed its motion, or landed, within [`SETTLE_SECS`]: its stop
    /// carried it on to wherever its place says.
    Settling,
    /// It has stood still a while.
    Standing,
}

/// Nearer than this, in meters, a phantom stands where its state puts it already; and a character
/// that moved no farther since its last state sent has not moved.
pub const STAY: f64 = 0.05;
/// More than this, in degrees, a heading turned: a phantom is turned, and a character's state goes.
pub const TURN: f64 = 0.5;
/// Up to this far, in meters, a phantom standing still slides to its new place; a moving one
/// slides when its place is this far ahead of where its motion carried it.
pub const SLIDE: f64 = 1.0;
/// Up to this far, in meters, a phantom is walked to a new place ahead of it outdoors, and indoors.
pub const WALK_OUTDOORS: f64 = 10.0;
/// See [`WALK_OUTDOORS`].
pub const WALK_INDOORS: f64 = 5.0;
/// Faster than this, in meters a second, the way a phantom went is run rather than walked.
pub const WALK_SPEED: f64 = 3.5;
/// How long a phantom that stopped, changed its motion or landed is still coming to a stop, in
/// seconds: its places slide it, never walk it.
pub const SETTLE_SECS: f64 = 2.0;
/// How far behind where its motion carried it a moving phantom's place may be and send nothing, in
/// seconds of its travel: what a state is late on the way.
pub const BEHIND_SECS: f64 = 0.5;
/// The longest a place is carried on by the motion of its character, in seconds: a place its world
/// sends is up to a second old, and later again here.
pub const LAG_SECS: f64 = 1.5;
/// How far aside of its way a moving phantom's place may be and send nothing, in meters.
pub const OFF_PATH: f64 = 1.0;
/// How far a client carries another player's body on by itself before it slows it, in meters,
/// outdoors, and indoors: measured from the last position it was sent for it, however the body went
/// since; past five times that (four, indoors) it carries it nowhere at all.
pub const LEASH_OUTDOORS: f64 = 10.0;
/// See [`LEASH_OUTDOORS`].
pub const LEASH_INDOORS: f64 = 5.0;
/// How near its place a walk ends, in meters.
pub const WALK_ARRIVE: f64 = 0.3;
/// How far a walk may go past where it set out from before it gives up, beyond its own length, in
/// meters.
pub const WALK_FAIL_SPARE: f64 = 5.0;
/// The time a walk is given beyond its length at its speed, in seconds: to turn first, and to
/// spare. Once it is up with no other motion since, the walk is ended by a motion and a slide.
pub const WALK_TURN_SECS: f64 = 3.0;
/// See [`WALK_TURN_SECS`].
pub const WALK_SPARE_SECS: f64 = 1.0;
/// How high a body steps up, and down, as it walks, in meters (the human's): a new place higher or
/// lower than a step and the steepest ground it walks could bring it is put there.
pub const STEP_UP: f64 = 0.6;
/// See [`STEP_UP`].
pub const STEP_DOWN: f64 = 1.5;
/// How far over a step a place may rise or fall before it is put there, in meters.
const STEP_SPARE: f64 = 0.1;
/// The steepest ground a body walks, as height per meter across: a slope whose normal rises at
/// least 0.66417 (about 48.4 degrees).
const CLIMB: f64 = 1.1256;
/// Farther than this, in meters, from where the clients have it, a phantom leaving the ground is put
/// at the place it leaves from first.
pub const TAKE_OFF_NEAR: f64 = 1.0;
/// How long after a phantom leaves the ground a change of its motion waits, in seconds: the client
/// keeps the velocity it is given only once it has left the ground.
pub const IN_AIR_MOTION_SECS: f64 = 0.1;
/// How fast a body's motion carries it at speed 1, in meters a second: walking (the stride of the
/// walk itself, which is what moves a body), running, and stepping aside; walking backwards is a
/// share of walking.
pub(super) const WALK_ANIM: f64 = 2.6;
/// See [`WALK_ANIM`].
pub(super) const RUN_ANIM: f64 = 4.0;
const SIDESTEP_ANIM: f64 = 1.25;
const BACKWARDS: f64 = 0.65;
/// How fast a turn turns a body at speed 1, in radians a second, when its motion table does not
/// say: a player's.
pub const TURN_RATE: f64 = 1.5;

/// Farther than this from its player, in meters, a client moves nothing: an object there stands
/// still, whatever its motion, until it is sent a place, which puts it there.
pub const ACTIVE_RANGE: f64 = 96.0;

/// Whether a motion turns a body.
pub(super) fn turns(m: &Motion) -> bool {
    m.turn
        .is_some_and(|c| c == MotionCommand::TurnRight.0 || c == MotionCommand::TurnLeft.0)
}

/// How fast a motion turns a body whose motion table turns it at `rate` radians a second at speed 1,
/// in degrees a second clockwise: its turn's speed, a turn to the left turning it the other way.
pub(super) fn spin_of(m: &Motion, rate: f64) -> f64 {
    if !turns(m) {
        return 0.0;
    }
    let way = if m.turn == Some(MotionCommand::TurnLeft.0) {
        -1.0
    } else {
        1.0
    };
    way * m.turn_speed.unwrap_or(1.0) * rate.to_degrees()
}

/// How far apart two headings are, in degrees.
pub(super) fn between(a: f64, b: f64) -> f64 {
    let turn = (a - b).rem_euclid(360.0);
    turn.min(360.0 - turn)
}

/// Whether a motion moves a body: walking, running or walking backwards, stepping aside, or turning.
#[must_use]
pub fn moves(m: &Motion) -> bool {
    let is = |c: Option<u32>, of: &[MotionCommand]| c.is_some_and(|c| of.iter().any(|o| o.0 == c));
    is(
        m.forward,
        &[
            MotionCommand::WalkForward,
            MotionCommand::RunForward,
            MotionCommand::WalkBackwards,
        ],
    ) || is(
        m.side,
        &[MotionCommand::SideStepRight, MotionCommand::SideStepLeft],
    ) || is(m.turn, &[MotionCommand::TurnRight, MotionCommand::TurnLeft])
}

/// The velocity a motion carries a body facing `heading` at across the ground, east and north in
/// meters a second, as the client moves it: forward and aside at their speeds, the whole no faster
/// than its run (at `run_rate`, its character's when it last ran).
#[must_use]
pub fn velocity_of(m: &Motion, heading: f64, run_rate: Option<f32>) -> (f64, f64) {
    let speed = |s: Option<f64>| s.unwrap_or(1.0);
    let forward = match m.forward {
        Some(c) if c == MotionCommand::WalkForward.0 => WALK_ANIM * speed(m.forward_speed),
        Some(c) if c == MotionCommand::RunForward.0 => RUN_ANIM * speed(m.forward_speed),
        Some(c) if c == MotionCommand::WalkBackwards.0 => {
            -WALK_ANIM * BACKWARDS * speed(m.forward_speed)
        }
        _ => 0.0,
    };
    let side = match m.side {
        Some(c) if c == MotionCommand::SideStepRight.0 => SIDESTEP_ANIM * speed(m.side_speed),
        Some(c) if c == MotionCommand::SideStepLeft.0 => -SIDESTEP_ANIM * speed(m.side_speed),
        _ => 0.0,
    };
    let (mut forward, mut side) = (forward, side);
    let most = RUN_ANIM * f64::from(run_rate.unwrap_or(1.0)).max(1.0);
    let length = math::hypot(forward, side);
    if length > most {
        forward *= most / length;
        side *= most / length;
    }
    let h = heading.to_radians();
    let (sin, cos) = (math::sin(h), math::cos(h));
    (forward * sin + side * cos, forward * cos - side * sin)
}

/// The velocity across the ground, east and north in meters a second, that a motion carrying a body
/// at `velocity` over level ground carries it at over ground facing `normal` (none: level): up a
/// slope the client keeps a body on the ground by taking off the part of its step that goes into
/// the ground, so that it goes slower across; down or along a slope, as fast as on the level.
#[must_use]
pub fn on_ground(velocity: (f64, f64), normal: Option<Vec3>) -> (f64, f64) {
    let Some(n) = normal else {
        return velocity;
    };
    let (nx, ny) = (f64::from(n.x), f64::from(n.y));
    let into = velocity.0 * nx + velocity.1 * ny;
    if into >= 0.0 {
        return velocity;
    }
    (velocity.0 - nx * into, velocity.1 - ny * into)
}

/// How far across the ground two places are, in meters, across block edges.
pub(super) fn across(a: &PPosition, b: &PPosition) -> f64 {
    let (a, b) = (global(a), global(b));
    math::hypot(b.0 - a.0, b.1 - a.1)
}

/// `p` moved `(dx, dy)` meters east and north, in the same cell (its place may lie past the cell's
/// or the block's edge: it is measured, never sent).
pub(super) fn moved_by(p: &PPosition, dx: f32, dy: f32) -> PPosition {
    let mut q = *p;
    q.frame.origin.x += dx;
    q.frame.origin.y += dy;
    q
}

/// How far a body carried at `v` (east and north, meters a second) goes in `secs` (back the way it
/// came when negative), east and north in meters, while a turn turns it and the way it goes `spin`
/// degrees a second clockwise: along the arc that turn carries it on, as the client carries it.
pub(super) fn arc(v: (f64, f64), spin: f64, secs: f64) -> (f64, f64) {
    let w = spin.to_radians();
    if (w * secs).abs() < 1e-9 {
        return (v.0 * secs, v.1 * secs);
    }
    let (along, round) = (math::sin(w * secs) / w, (1.0 - math::cos(w * secs)) / w);
    (v.0 * along + v.1 * round, v.1 * along - v.0 * round)
}

/// `v` (east and north) turned `degrees` clockwise.
pub(super) fn turned_by(v: (f64, f64), degrees: f64) -> (f64, f64) {
    let a = degrees.to_radians();
    let (sin, cos) = (math::sin(a), math::cos(a));
    (v.0 * cos + v.1 * sin, v.1 * cos - v.0 * sin)
}

/// Where along the arc a body carried at `v` (east and north, meters a second) and turned `spin`
/// degrees a second takes from where it is now, behind it within [`BEHIND_SECS`] or ahead, a point
/// `d` meters east and north of it lies nearest: how far along that arc (behind it, negative), and
/// how far off it, in meters. `speed` is how fast `v` carries it.
fn on_arc(v: (f64, f64), spin: f64, d: (f64, f64), speed: f64) -> (f64, f64) {
    const STEPS: u32 = 64;
    let (lo, hi) = (-(BEHIND_SECS + 2.0 * SLIDE / speed), 2.0 * SLIDE / speed);
    let off = |secs: f64| {
        let (x, y) = arc(v, spin, secs);
        math::hypot(x - d.0, y - d.1)
    };
    let mut best = (lo, off(lo));
    let search = |a: f64, b: f64, n: u32, best: &mut (f64, f64)| {
        for i in 0..=n {
            let secs = a + (b - a) * f64::from(i) / f64::from(n);
            let e = off(secs);
            if e < best.1 {
                *best = (secs, e);
            }
        }
    };
    // Coarsely along the whole of it, then finely about the nearest found.
    search(lo, hi, STEPS, &mut best);
    let h = (hi - lo) / f64::from(STEPS);
    let (a, b) = ((best.0 - h).max(lo), (best.0 + h).min(hi));
    search(a, b, STEPS / 2, &mut best);
    (best.0 * speed, best.1)
}

/// How far a phantom at `at` may be walked: [`WALK_OUTDOORS`] outdoors, [`WALK_INDOORS`] in a
/// building or a dungeon.
pub(super) fn walk_range(at: &PPosition) -> f64 {
    if is_outdoors(at.cell.0) {
        WALK_OUTDOORS
    } else {
        WALK_INDOORS
    }
}

/// How far from its last position a client carries a phantom at `at` before it slows it:
/// [`LEASH_OUTDOORS`] outdoors, [`LEASH_INDOORS`] in a building or a dungeon.
pub(super) fn leash(at: &PPosition) -> f64 {
    if is_outdoors(at.cell.0) {
        LEASH_OUTDOORS
    } else {
        LEASH_INDOORS
    }
}

/// Whether a body walks from `from` to `to` as far as their heights go: `to` is no higher or lower
/// than a step ([`STEP_UP`], [`STEP_DOWN`]) and the steepest ground a body walks, all the way there,
/// could bring it.
pub(super) fn in_step(from: &PPosition, to: &PPosition) -> bool {
    let rise = global(to).2 - global(from).2;
    let climb = across(from, to) * CLIMB + STEP_SPARE;
    (-(STEP_DOWN + climb)..=STEP_UP + climb).contains(&rise)
}

/// How a phantom is brought to `to`, `secs` after its last state: `from` is where its last state
/// put it, `reckoned` where the clients have it (where they were last told it stands, carried on
/// by its motion since), `on_leash` how far they have carried it since the last position they were
/// sent for it, `going` what its motion does, and `run_rate` its character's when it last ran.
///
/// - A place a body could not have walked to from `from`, by its height ([`in_step`]), is put there
///   at once.
/// - **Moving**: nothing while the place is within [`OFF_PATH`] of its way (while a turn turns it,
///   the arc that turn carries it on) and between [`BEHIND_SECS`] of travel (and [`SLIDE`]) behind
///   and [`SLIDE`] ahead of where it was carried, measured along that way, so that a place a little
///   late never pulls it back; unless they carried it half as far already as they do before they
///   slow it ([`leash`]), and would slow it before its next place comes ([`moving_every_secs`]).
///   Else it slides, or is put there at once farther across than [`WALK_OUTDOORS`]
///   ([`WALK_INDOORS`] in a building or a dungeon).
/// - Otherwise a place farther across than that is put there at once.
/// - **Settling** (it stopped, changed its motion or landed within [`SETTLE_SECS`]): within
///   [`STAY`] it stays, or only turns; else it slides, never walks.
/// - **Standing**: within [`STAY`] it stays, or only turns; within [`SLIDE`] across the ground it
///   slides; ahead of it (within a quarter turn of the way it faces) it is walked to, run when it
///   went faster than [`WALK_SPEED`] (at its character's run rate, else at a rate that keeps up,
///   1 to 4.5); behind it, it is put there at once.
#[must_use]
pub fn step(
    from: &PPosition,
    reckoned: &PPosition,
    to: &PPosition,
    on_leash: f64,
    going: Going,
    secs: f64,
    run_rate: Option<f32>,
) -> Step {
    if !in_step(from, to) {
        return Step::Place;
    }
    let (r, b) = (global(reckoned), global(to));
    let (dx, dy, dz) = (b.0 - r.0, b.1 - r.1, b.2 - r.2);
    let gap = math::hypot(dx, dy);
    if let Going::Moving { velocity, spin } = going {
        let speed = math::hypot(velocity.0, velocity.1);
        let (along, off) = if speed > f64::EPSILON && spin != 0.0 {
            on_arc(velocity, spin, (dx, dy), speed)
        } else if speed > f64::EPSILON {
            let (ux, uy) = (velocity.0 / speed, velocity.1 / speed);
            (dx * ux + dy * uy, (dx * uy - dy * ux).abs())
        } else {
            (0.0, gap)
        };
        let on_its_way =
            off <= OFF_PATH && along <= SLIDE && along >= -(speed * BEHIND_SECS + SLIDE);
        let held_back = on_leash >= leash(to) / 2.0
            && on_leash + speed * moving_every_secs(to.cell.0) > leash(to);
        return if on_its_way && !held_back {
            Step::Stay
        } else if gap > walk_range(to) {
            Step::Place
        } else {
            Step::Slide
        };
    }
    if gap > walk_range(to) {
        return Step::Place;
    }
    let stay_or_turn = || {
        let turn = between(
            heading_of(reckoned.frame.rotation),
            heading_of(to.frame.rotation),
        );
        if turn > TURN {
            Step::Slide
        } else {
            Step::Stay
        }
    };
    if math::hypot(gap, dz) < STAY {
        return stay_or_turn();
    }
    if going == Going::Settling || gap <= SLIDE {
        return Step::Slide;
    }
    // Standing still a while.
    let facing = heading_of(reckoned.frame.rotation).to_radians();
    if dx * math::sin(facing) + dy * math::cos(facing) < 0.0 {
        return Step::Place;
    }
    let speed = gap / secs;
    #[allow(clippy::cast_possible_truncation)] // within 1 to 4.5
    let run_rate =
        (speed > WALK_SPEED).then(|| run_rate.unwrap_or(((speed / 4.0).clamp(1.0, 4.5)) as f32));
    Step::Walk { run_rate }
}

/// A place in meters from the map's corner, east, north and up.
pub(super) fn global(p: &PPosition) -> (f64, f64, f64) {
    let [bx, by] = p.cell.landblock().0.to_be_bytes();
    (
        f64::from(bx) * BLOCK_LENGTH + f64::from(p.frame.origin.x),
        f64::from(by) * BLOCK_LENGTH + f64::from(p.frame.origin.y),
        f64::from(p.frame.origin.z),
    )
}

/// The squared distance between two places, across block edges.
pub(super) fn distance_sq(a: &PPosition, b: &PPosition) -> f64 {
    let (a, b) = (global(a), global(b));
    (a.0 - b.0).powi(2) + (a.1 - b.1).powi(2) + (a.2 - b.2).powi(2)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Divergence: V-phasing
    ///
    /// The heading a state carries is the game's, degrees clockwise from north, and turns into the
    /// rotation that faces it and back.
    #[test]
    fn a_heading_turns_into_its_rotation_and_back() {
        for h in [0.0, 45.0, 90.0, 180.0, 270.0, 359.0] {
            let back = heading_of(rotation_of(h));
            let d = (back - h).abs();
            assert!(d.min(360.0 - d) < 0.01, "{h} came back as {back}");
            assert!((0.0..360.0).contains(&back));
        }
        let east = rotation_of(90.0);
        assert!(
            east.z < 0.0,
            "a positive turn about +Z is counter-clockwise, east is clockwise"
        );
    }

    /// Divergence: V-phasing
    ///
    /// A place is one the game has: in a cell it numbers, at finite heights, an outdoor one in the
    /// cell its spot falls in, within its block. A place carried past its block's edge is in the
    /// next block's, none past the map's edge; an indoor one stays in its room.
    #[test]
    fn a_place_is_one_the_game_has() {
        let v = |x: f32, y: f32, z: f32| Vec3::new(x, y, z);
        let new = |cell: u32, at: Vec3| Place::new(cell, at, Quat::IDENTITY).map(|p| p.cell);
        assert_eq!(new(0xA9B4_0001, v(70.0, 110.0, 20.0)), Some(0xA9B4_0015));
        assert_eq!(new(0xA9B4_0150, v(300.0, -5.0, 20.0)), Some(0xA9B4_0150));
        for (cell, at) in [
            (0xA9B4_0000, v(70.0, 110.0, 20.0)),
            (0xA9B4_0041, v(70.0, 110.0, 20.0)),
            (0xA9B4_0001, v(70.0, 110.0, f32::NAN)),
            (0xA9B4_0001, v(f32::INFINITY, 110.0, 20.0)),
            (0xA9B4_0001, v(192.0, 110.0, 20.0)),
            (0xA9B4_0001, v(70.0, -0.5, 20.0)),
        ] {
            assert_eq!(new(cell, at), None, "{cell:08X} {at:?}");
        }
        let past = |cell: u32, at: Vec3| {
            let p = PPosition::new(CellId(cell), Frame::new(at, Quat::IDENTITY));
            Place::at(&p).map(|p| (p.cell, p.at.x, p.at.y))
        };
        assert_eq!(
            past(0xA9B4_0039, v(193.0, -1.0, 20.0)),
            Some((0xAAB3_0008, 1.0, 191.0)),
            "into the next block, and the one south of it"
        );
        assert_eq!(
            past(0xA9B4_0150, v(193.0, -1.0, 20.0)),
            Some((0xA9B4_0150, 193.0, -1.0)),
            "indoors"
        );
        for (cell, at) in [
            (0x0000_0001, v(-1.0, 5.0, 0.0)),
            (0x0000_0001, v(5.0, -1.0, 0.0)),
            (0xFFFF_0001, v(193.0, 5.0, 0.0)),
            (0xFFFF_0001, v(5.0, 193.0, 0.0)),
        ] {
            assert_eq!(past(cell, at), None, "past the map's edge: {at:?}");
        }
    }

    /// Where a phantom stands, `(x, y)` of the block's outdoor ground (or of an indoor cell when
    /// `indoors`), facing `heading`.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    fn at(x: f32, y: f32, heading: f64, indoors: bool) -> PPosition {
        let cell = if indoors {
            0xA9B4_0150
        } else {
            0xA9B4_0000 | ((x / 24.0) as u32 * 8 + (y / 24.0) as u32 + 1)
        };
        PPosition::new(
            CellId(cell),
            Frame::new(Vec3::new(x, y, 20.0), rotation_of(heading)),
        )
    }

    /// `at`, `z` meters up.
    fn up(mut p: PPosition, z: f32) -> PPosition {
        p.frame.origin.z = z;
        p
    }

    /// Divergence: V-phasing
    ///
    /// A phantom's new place is measured from where the clients have it. Standing still a while,
    /// it stays when it is there, turns when only its heading changed, slides up to a meter, is
    /// walked to a place up to ten meters ahead of it outdoors (five indoors), run when it went
    /// faster than a walk (at its character's run rate, else one that keeps up), and is put at once
    /// where the place is behind it or farther.
    #[test]
    fn a_standing_phantom_stays_slides_walks_or_is_put_by_how_far_and_which_way() {
        let east = at(50.0, 50.0, 90.0, false);
        let go =
            |to: PPosition, secs: f64| step(&east, &east, &to, 0.0, Going::Standing, secs, None);
        assert_eq!(go(at(50.01, 50.0, 90.0, false), 1.0), Step::Stay);
        assert_eq!(go(at(50.0, 50.0, 180.0, false), 1.0), Step::Slide, "a turn");
        assert_eq!(go(at(50.8, 50.0, 90.0, false), 1.0), Step::Slide);
        assert_eq!(
            go(at(53.0, 50.0, 90.0, false), 2.0),
            Step::Walk { run_rate: None },
            "1.5 m a second: a walk"
        );
        assert_eq!(
            go(at(59.5, 50.0, 90.0, false), 1.0),
            Step::Walk {
                run_rate: Some(2.375)
            },
            "9.5 m a second: a run that keeps up"
        );
        assert_eq!(
            step(
                &east,
                &east,
                &at(59.5, 50.0, 90.0, false),
                0.0,
                Going::Standing,
                1.0,
                Some(2.9)
            ),
            Step::Walk {
                run_rate: Some(2.9)
            },
            "at its character's run rate"
        );
        assert_eq!(go(at(61.0, 50.0, 90.0, false), 5.0), Step::Place, "too far");
        assert_eq!(go(at(47.0, 50.0, 90.0, false), 2.0), Step::Place, "behind");
        assert_eq!(
            go(at(51.0, 53.0, 90.0, false), 2.0),
            Step::Walk { run_rate: None },
            "well aside is still ahead"
        );
        assert_eq!(
            go(at(49.0, 53.0, 90.0, false), 2.0),
            Step::Place,
            "past a quarter turn is behind"
        );
        let inside = at(50.0, 50.0, 90.0, true);
        assert_eq!(
            step(
                &inside,
                &inside,
                &at(56.0, 50.0, 90.0, true),
                0.0,
                Going::Standing,
                5.0,
                None
            ),
            Step::Place,
            "indoors, five meters at most"
        );
    }

    /// Divergence: V-phasing
    ///
    /// A phantom that has just stopped (or changed its motion, or landed) is never walked: within
    /// a few centimeters it stays, or only turns, and anywhere within a walk it slides, its stop
    /// having carried it on; beyond a walk it is put there.
    #[test]
    fn a_phantom_that_has_just_stopped_slides_and_is_never_walked() {
        let east = at(50.0, 50.0, 90.0, false);
        let go = |to: PPosition| step(&east, &east, &to, 0.0, Going::Settling, 1.0, None);
        assert_eq!(go(at(53.0, 50.0, 90.0, false)), Step::Slide, "ahead");
        assert_eq!(go(at(47.0, 50.0, 90.0, false)), Step::Slide, "behind");
        assert_eq!(go(at(50.01, 50.0, 90.0, false)), Step::Stay);
        assert_eq!(go(at(50.0, 50.0, 95.0, false)), Step::Slide, "a turn");
        assert_eq!(
            go(at(61.0, 50.0, 90.0, false)),
            Step::Place,
            "beyond a walk"
        );
    }

    /// Divergence: V-phasing
    ///
    /// A moving phantom is measured from where its motion carried it: a place within a meter of
    /// its way, up to a meter ahead or a meter and half a second of its travel behind, sends
    /// nothing, so that a place that comes a little late never pulls it back; one farther ahead,
    /// aside or behind slides it. One that only turns is left to turn, unless it is a meter off.
    #[test]
    fn a_place_a_little_late_never_pulls_a_moving_phantom_back() {
        let east = at(50.0, 50.0, 90.0, false);
        // Running east at 4 m a second, carried 4 m in the second since.
        let run = Going::Moving {
            velocity: (4.0, 0.0),
            spin: 0.0,
        };
        let carried = at(54.0, 50.0, 90.0, false);
        let go = |to: PPosition| step(&east, &carried, &to, 0.0, run, 1.0, None);
        assert_eq!(go(at(52.0, 50.0, 90.0, false)), Step::Stay, "half a second");
        assert_eq!(go(at(51.1, 50.0, 90.0, false)), Step::Stay, "2.9 m behind");
        assert_eq!(go(at(50.9, 50.0, 90.0, false)), Step::Slide, "3.1 m behind");
        assert_eq!(go(at(54.5, 50.8, 90.0, false)), Step::Stay, "near its way");
        assert_eq!(go(at(55.5, 50.0, 90.0, false)), Step::Slide, "ahead of it");
        assert_eq!(go(at(54.0, 51.5, 90.0, false)), Step::Slide, "off its way");
        let turning = Going::Moving {
            velocity: (0.0, 0.0),
            spin: 0.0,
        };
        assert_eq!(
            step(
                &east,
                &east,
                &at(50.0, 50.0, 180.0, false),
                0.0,
                turning,
                1.0,
                None
            ),
            Step::Stay,
            "turning, its heading is the client's to turn"
        );
        assert_eq!(
            step(
                &east,
                &east,
                &at(51.5, 50.0, 90.0, false),
                0.0,
                turning,
                1.0,
                None
            ),
            Step::Slide
        );
        // Running at 8 m a second: a place 4.9 m behind is late, not far; one past the late window
        // slides it back, or puts it there farther off than a walk; one well aside slides it.
        let fast = Going::Moving {
            velocity: (8.0, 0.0),
            spin: 0.0,
        };
        let carried = at(70.0, 50.0, 90.0, false);
        let go = |to: PPosition| step(&east, &carried, &to, 0.0, fast, 1.0, None);
        assert_eq!(go(at(65.1, 50.0, 90.0, false)), Step::Stay, "4.9 m behind");
        assert_eq!(go(at(64.9, 50.0, 90.0, false)), Step::Slide, "5.1 m behind");
        assert_eq!(go(at(59.0, 50.0, 90.0, false)), Step::Place, "11 m behind");
        assert_eq!(go(at(66.0, 55.0, 90.0, false)), Step::Slide, "5 m aside");
    }

    /// Divergence: V-phasing
    ///
    /// A client carries a body on by itself only so far from the last position it was sent for it,
    /// and slows it past that. So a phantom on its way is sent its place all the same once it went
    /// half that far and would be slowed before its next place comes, a second later: one that runs
    /// every second or two, one that walks every three, each sooner in a building or a dungeon.
    /// Spec: world behaviour: its motion moving it: a place on its way goes all the same before a
    /// client would slow the phantom: past 10 meters from the last position it was sent for it
    /// outdoors, 5 in a building or a dungeon.
    #[test]
    fn a_phantom_on_its_way_is_sent_its_place_before_its_clients_slow_it() {
        let go = |speed: f64, on_leash: f64, indoors: bool| {
            let here = at(50.0, 50.0, 90.0, indoors);
            let going = Going::Moving {
                velocity: (speed, 0.0),
                spin: 0.0,
            };
            step(&here, &here, &here, on_leash, going, 1.0, None)
        };
        // How many seconds pass before one going at `speed` is sent its place.
        let each = |speed: f64, indoors: bool| {
            (1..20)
                .find(|n| go(speed, speed * f64::from(*n), indoors) == Step::Slide)
                .expect("sent its place in the end")
        };
        assert_eq!(
            [each(6.6, false), each(4.0, false), each(2.6, false)],
            [1, 2, 3]
        );
        // Indoors the next place comes half a second later.
        assert_eq!([each(6.6, true), each(2.6, true)], [1, 2]);
        assert_eq!(
            [go(4.0, 5.9, false), go(4.0, 6.1, false)],
            [Step::Stay, Step::Slide]
        );
        assert_eq!(
            [go(2.0, 3.9, true), go(2.0, 4.1, true)],
            [Step::Stay, Step::Slide]
        );
        assert_eq!(go(18.0, 4.9, false), Step::Stay, "just sent one");
        assert_eq!(go(0.0, 9.0, false), Step::Stay, "it only turns");
    }

    /// Divergence: V-phasing
    ///
    /// A jump is in the air until it comes down to the height it is asked for: back to where it
    /// left, sooner to a place above that, later to one below, and never to one it does not rise to.
    #[test]
    fn a_flight_ends_at_the_height_it_comes_down_to() {
        let secs = |up: f64, below: f64| flight_secs(up, below).map(|s| (s * 1000.0).round());
        assert_eq!(secs(4.9, 0.0), Some(1000.0));
        assert_eq!(secs(4.9, 1.0), Some(1174.0));
        assert_eq!(secs(4.9, -1.0), Some(714.0));
        assert_eq!(secs(4.9, -1.3), None, "it rises 1.225 m");
        assert_eq!(secs(0.0, 4.9), Some(1000.0), "a fall");
        assert_eq!(secs(-1.0, 0.0), Some(0.0), "down already");
    }

    /// Divergence: V-phasing
    ///
    /// A turn turns a running body and the way it goes together, so the client carries it along an
    /// arc: running east at 4 m a second and turning right a quarter turn a second, a quarter circle
    /// of radius 4/(pi/2) a second, ending south-east and facing south, and a whole circle in four;
    /// back along the same arc for a time before; and straight on without a turn.
    /// Spec: world behaviour: where it goes: a turn in its motion turns the way it goes as the client
    /// turns it, so that it goes along an arc.
    #[test]
    fn a_turn_carries_a_running_phantom_along_an_arc() {
        let close = |(x, y): (f64, f64), (ex, ey): (f64, f64)| {
            assert!((x - ex).abs() < 1e-9 && (y - ey).abs() < 1e-9, "{x},{y}");
        };
        let r = 4.0 / std::f64::consts::FRAC_PI_2;
        close(arc((4.0, 0.0), 90.0, 1.0), (r, -r));
        close(arc((4.0, 0.0), 90.0, 4.0), (0.0, 0.0));
        close(arc((4.0, 0.0), 90.0, -1.0), (-r, -r));
        close(arc((4.0, 0.0), -90.0, 1.0), (r, r));
        close(arc((4.0, 0.0), 0.0, 2.0), (8.0, 0.0));
        close(turned_by((4.0, 0.0), 90.0), (0.0, -4.0));
    }

    /// Divergence: V-phasing
    ///
    /// A running phantom whose turn turns it is measured against the arc its turn carries it on:
    /// a place on that arc less than half a second behind sends nothing, as a place a little late
    /// never pulls it back; one on the straight way it faced, which the arc has left behind, slides
    /// it; one well ahead along the arc slides it too.
    /// Spec: world behaviour: its motion moving it: a place within a meter of its way (while its
    /// motion turns it, the arc it goes along), measured along it, sends nothing.
    #[test]
    fn a_turning_phantom_is_measured_against_its_arc() {
        let spin = -1.5 * TURN_RATE.to_degrees();
        let turning = Going::Moving {
            velocity: (18.0, 0.0),
            spin,
        };
        let east = at(50.0, 50.0, 90.0, false);
        let near = |secs: f64| {
            let (e, n) = arc((18.0, 0.0), spin, secs);
            #[allow(clippy::cast_possible_truncation)]
            at(50.0 + e as f32, 50.0 + n as f32, 90.0, false)
        };
        let go = |to: PPosition| step(&east, &east, &to, 0.0, turning, 1.0, None);
        assert_eq!(go(near(-0.45)), Step::Stay, "8.1 m behind along its arc");
        assert_eq!(go(near(0.03)), Step::Stay, "half a meter ahead");
        assert_eq!(
            go(at(59.0, 50.0, 90.0, false)),
            Step::Slide,
            "half a second on the way it faced"
        );
        assert_eq!(go(near(0.2)), Step::Slide, "3.6 m ahead along it");
        let in_place = Going::Moving {
            velocity: (0.0, 0.0),
            spin,
        };
        assert_eq!(
            step(&east, &east, &near(0.03), 0.0, in_place, 1.0, None),
            Step::Stay,
            "turning where it stands, half a meter off"
        );
        assert_eq!(
            step(
                &east,
                &east,
                &at(59.0, 50.0, 90.0, false),
                0.0,
                Going::Moving {
                    velocity: (18.0, 0.0),
                    spin: 0.0
                },
                1.0,
                None
            ),
            Step::Slide,
            "not turning, nine meters ahead"
        );
    }

    /// Divergence: V-phasing
    ///
    /// Up a slope a motion carries a body slower across the ground, as the client keeps a body on
    /// the ground by taking off the part of its step that goes into it: straight up, by the square
    /// of how much the slope's face points up; down a slope, along it, or on the level, as fast as
    /// on the level.
    #[test]
    fn up_a_slope_a_motion_carries_a_phantom_slower_across() {
        let close = |(x, y): (f64, f64), (ex, ey): (f64, f64)| {
            assert!((x - ex).abs() < 1e-5 && (y - ey).abs() < 1e-5, "{x},{y}");
        };
        // Rising east, half a meter a meter: its face points up 0.894 and west 0.447.
        let k = 1.25_f32.sqrt();
        let n = Vec3::new(-0.5 / k, 0.0, 1.0 / k);
        close(on_ground((4.0, 0.0), Some(n)), (3.2, 0.0));
        close(on_ground((-4.0, 0.0), Some(n)), (-4.0, 0.0));
        close(on_ground((0.0, 4.0), Some(n)), (0.0, 4.0));
        close(
            on_ground((4.0, 0.0), Some(Vec3::new(0.0, 0.0, 1.0))),
            (4.0, 0.0),
        );
        close(on_ground((4.0, 0.0), None), (4.0, 0.0));
    }

    /// Divergence: V-phasing
    ///
    /// A place higher or lower than a body steps, beyond what the steepest walkable ground rises
    /// across from the place last sent, is put at once: a body that walks there by itself would
    /// never get there. Up or down a walkable slope, it is measured as any place.
    #[test]
    fn a_place_up_or_down_more_than_a_step_and_a_slope_is_put_at_once() {
        let east = at(50.0, 50.0, 90.0, false);
        let settling = |to: PPosition| step(&east, &east, &to, 0.0, Going::Settling, 1.0, None);
        assert_eq!(settling(up(at(50.0, 50.0, 90.0, false), 21.0)), Step::Place);
        assert_eq!(settling(up(at(50.3, 50.0, 90.0, false), 20.5)), Step::Slide);
        assert_eq!(
            settling(up(at(51.0, 50.0, 90.0, false), 23.0)),
            Step::Place,
            "3 m up a meter across: a cliff"
        );
        assert_eq!(
            settling(up(at(51.0, 50.0, 90.0, false), 18.0)),
            Step::Slide,
            "2 m down a meter across: a step and a slope"
        );
        assert_eq!(
            settling(up(at(51.0, 50.0, 90.0, false), 17.0)),
            Step::Place,
            "3 m down a meter across: off a ledge"
        );
        let run = Going::Moving {
            velocity: (4.0, 0.0),
            spin: 0.0,
        };
        let carried = at(54.0, 50.0, 90.0, false);
        assert_eq!(
            step(
                &east,
                &carried,
                &up(at(54.0, 50.0, 90.0, false), 23.0),
                0.0,
                run,
                1.0,
                None
            ),
            Step::Stay,
            "3 m up a slope 4 m across: carried there"
        );
    }

    /// Divergence: V-phasing
    ///
    /// A motion's velocity across the ground is the client's: walking 2.6 m a second (the walk's
    /// own stride), running 4 times its speed, backwards 0.65 of a walk, aside 1.25, in the way it
    /// faces, and all together no faster than its character's run; none when it only turns; and
    /// turning counts as moving, a gesture does not.
    #[test]
    fn a_motion_carries_a_phantom_at_the_clients_speeds() {
        let close = |(x, y): (f64, f64), (ex, ey): (f64, f64)| {
            assert!((x - ex).abs() < 1e-6 && (y - ey).abs() < 1e-6, "{x},{y}");
        };
        let m = |forward: MotionCommand, speed: Option<f64>| Motion {
            forward: Some(forward.0),
            forward_speed: speed,
            ..Motion::standing()
        };
        close(
            velocity_of(&m(MotionCommand::WalkForward, None), 0.0, None),
            (0.0, 2.6),
        );
        close(
            velocity_of(&m(MotionCommand::RunForward, Some(2.0)), 90.0, Some(2.0)),
            (8.0, 0.0),
        );
        close(
            velocity_of(&m(MotionCommand::WalkBackwards, None), 0.0, None),
            (0.0, -1.69),
        );
        let aside = Motion {
            side: Some(MotionCommand::SideStepRight.0),
            ..Motion::standing()
        };
        close(velocity_of(&aside, 0.0, None), (1.25, 0.0));
        let running_aside = |speed: f64| Motion {
            side: Some(MotionCommand::SideStepLeft.0),
            side_speed: Some(speed),
            ..m(MotionCommand::RunForward, Some(1.0))
        };
        close(
            velocity_of(&running_aside(2.4), 0.0, Some(2.0)),
            (-3.0, 4.0),
        );
        close(
            velocity_of(&running_aside(2.4), 0.0, Some(1.0)),
            (-2.4, 3.2),
        );
        let turning = Motion {
            turn: Some(MotionCommand::TurnRight.0),
            ..Motion::standing()
        };
        close(velocity_of(&turning, 0.0, None), (0.0, 0.0));
        assert!(moves(&turning));
        assert!(!moves(&m(MotionCommand::MagicHeal, None)), "a gesture");
        assert!(!moves(&Motion::standing()));
    }
}
