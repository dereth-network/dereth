//! A follow behind a scripted leader (and a move to it), on a scripted body, at a fixed frame
//! clock: the leader runs a course at a set pace and its place reaches the follower in updates a
//! fifth of a second apart (or as far apart as a test sets); the body runs and walks by the run
//! lock and the walk key, turns with the turn keys at a set rate, and takes a heading at once.

use std::collections::BTreeSet;

use dereth_client_model::cmd::CommandInterp;
use dereth_client_model::World;
use dereth_client_runtime::frame_hook::{HookFrame, NavKey, NavRequest, Places};
use dereth_primitives::{ObjectId, Position};

use super::{Goal, Nav};
use crate::places;

const LEADER: ObjectId = ObjectId(0x8000_0040);
const PLUGIN: &str = "test.follow";

/// A view with nothing in it: the follow reads only places.
#[derive(Debug)]
struct NoView;
impl dereth_client_contract::GameView for NoView {}

/// The middle of a landblock well inside the world, metres from its corner.
const BASE: f64 = 100.0 * places::BLOCK + 96.0;

/// The outdoor place `x` metres east and `y` metres north of [`BASE`], facing `heading`.
fn place(x: f64, y: f64, heading: f64) -> Position {
    let (gx, gy) = (BASE + x, BASE + y);
    let mut p = places::from_coords(
        gy / places::UNIT - places::ORIGIN,
        gx / places::UNIT - places::ORIGIN,
        0.0,
    )
    .expect("inside the world");
    #[allow(clippy::cast_possible_truncation)]
    dereth_primitives::frame::set_heading(&mut p.frame, heading as f32);
    p
}

fn xy(p: &Position) -> (f64, f64) {
    let (gx, gy, _) = places::global(p);
    (gx - BASE, gy - BASE)
}

/// Whether the segments `a`–`b` and `c`–`d` cross.
fn crosses(a: (f64, f64), b: (f64, f64), c: (f64, f64), d: (f64, f64)) -> bool {
    let side = |p: (f64, f64), q: (f64, f64), r: (f64, f64)| {
        (q.0 - p.0) * (r.1 - p.1) - (q.1 - p.1) * (r.0 - p.0)
    };
    let (d1, d2) = (side(c, d, a), side(c, d, b));
    let (d3, d4) = (side(a, b, c), side(a, b, d));
    d1 * d2 < 0.0 && d3 * d4 < 0.0
}

/// `n`, a count of steps held as a number, as a whole number.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn whole(n: f64) -> u32 {
    n as u32
}

/// A course the leader runs: places along it, each with how far along it lies.
struct Course {
    points: Vec<(f64, f64)>,
    along: Vec<f64>,
}

impl Course {
    fn new(points: Vec<(f64, f64)>) -> Self {
        let mut along = vec![0.0];
        for w in points.windows(2) {
            let d = ((w[1].0 - w[0].0).powi(2) + (w[1].1 - w[0].1).powi(2)).sqrt();
            along.push(along.last().copied().unwrap_or(0.0) + d);
        }
        Self { points, along }
    }

    fn length(&self) -> f64 {
        self.along.last().copied().unwrap_or(0.0)
    }

    /// The place `s` metres along, and the heading there.
    fn at(&self, s: f64) -> ((f64, f64), f64) {
        let s = s.clamp(0.0, self.length());
        let i = self
            .along
            .windows(2)
            .position(|w| s <= w[1])
            .unwrap_or(self.points.len().saturating_sub(2));
        let (a, b) = (self.points[i], self.points[i + 1]);
        let span = (self.along[i + 1] - self.along[i]).max(1e-9);
        let t = (s - self.along[i]) / span;
        let heading = dereth_primitives::num::math::atan2(b.0 - a.0, b.1 - a.1)
            .to_degrees()
            .rem_euclid(360.0);
        ((a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t), heading)
    }

    /// Straight from `from` by each leg: a heading change (degrees, clockwise) then metres.
    fn legs(from: (f64, f64), heading: f64, legs: &[(f64, f64)]) -> Self {
        let mut points = vec![from];
        let (mut x, mut y, mut h) = (from.0, from.1, heading);
        for &(turn, metres) in legs {
            h += turn;
            let steps = (metres / 0.5).ceil().max(1.0);
            let r = h.to_radians();
            for _ in 0..whole(steps) {
                x += dereth_primitives::num::math::sin(r) * metres / steps;
                y += dereth_primitives::num::math::cos(r) * metres / steps;
                points.push((x, y));
            }
        }
        Self::new(points)
    }

    /// An arc of `degrees` (clockwise when positive) of radius `radius` after the course's end,
    /// in half-metre steps.
    fn arc(mut self, radius: f64, degrees: f64) -> Self {
        let n = self.points.len();
        let (a, b) = (self.points[n - 2], self.points[n - 1]);
        let mut h = dereth_primitives::num::math::atan2(b.0 - a.0, b.1 - a.1).to_degrees();
        let steps = (radius * degrees.abs().to_radians() / 0.5).ceil().max(1.0);
        let turn = degrees / steps;
        let step = radius * degrees.abs().to_radians() / steps;
        let (mut x, mut y) = b;
        for _ in 0..whole(steps) {
            h += turn;
            let r = h.to_radians();
            x += dereth_primitives::num::math::sin(r) * step;
            y += dereth_primitives::num::math::cos(r) * step;
            self.points.push((x, y));
        }
        Self::new(self.points)
    }

    /// Straight on from the course's end for `metres`.
    fn straight(self, metres: f64) -> Self {
        let n = self.points.len();
        let (a, b) = (self.points[n - 2], self.points[n - 1]);
        let h = dereth_primitives::num::math::atan2(b.0 - a.0, b.1 - a.1).to_degrees();
        let mut more = Self::legs(b, h, &[(0.0, metres)]).points;
        let mut points = self.points;
        more.remove(0);
        points.extend(more);
        Self::new(points)
    }
}

/// The scripted world: the follower's body and the leader as the follower's client knows it.
struct Scene {
    me: Position,
    autorun: bool,
    held: BTreeSet<NavKey>,
    turning_to: Option<f64>,
    run_speed: f64,
    walk_speed: f64,
    turn_rate: f64,
    /// The leader's place as the follower's client last heard it, and the seconds between the
    /// updates of it.
    leader: Position,
    every: f64,
    /// Seconds over which the leader slows evenly to a stop at the course's end, rather than
    /// stopping dead.
    slowing: f64,
    /// Metres of the course's end the follower's client does not show the leader at until this
    /// many seconds after it stops (its place, corrected late).
    held_back: (f64, f64),
    /// Walls, which stop the body and cut the line of sight; and whether lines of sight are
    /// known at all.
    walls: Vec<((f64, f64), (f64, f64))>,
    sight_known: bool,
    /// Times the body ran into a wall.
    blocked: u32,
    /// Frames the client takes to set the run lock when asked, as its own control does, and the
    /// state asked and not yet set, with the frames left: a later ask takes the earlier's place.
    lock_lag: u32,
    lock_asked: Option<(u32, bool)>,
    /// Whether the leader's movement updates reach the follower's client, telling it whether the
    /// leader moves the moment it starts or stops; and what the latest said.
    motion: bool,
    leader_moving: Option<bool>,
}

impl Places for Scene {
    fn player(&self) -> Option<Position> {
        Some(self.me)
    }

    fn object(&self, id: ObjectId) -> Option<Position> {
        (id == LEADER).then_some(self.leader)
    }

    fn moving(&self, id: ObjectId) -> Option<bool> {
        self.leader_moving.filter(|_| id == LEADER)
    }

    fn autorun(&self) -> bool {
        self.autorun
    }

    fn sight(&self, from: &Position, to: &Position) -> Option<bool> {
        let (a, b) = (xy(from), xy(to));
        self.sight_known
            .then(|| !self.walls.iter().any(|&(c, d)| crosses(a, b, c, d)))
    }
}

impl Scene {
    fn new(me: (f64, f64, f64), leader: (f64, f64)) -> Self {
        Self {
            me: place(me.0, me.1, me.2),
            autorun: false,
            held: BTreeSet::new(),
            turning_to: None,
            run_speed: 8.5,
            walk_speed: 3.1,
            turn_rate: 135.0,
            leader: place(leader.0, leader.1, 0.0),
            every: 0.2,
            slowing: 0.0,
            held_back: (0.0, 0.0),
            walls: Vec::new(),
            sight_known: true,
            blocked: 0,
            lock_lag: 0,
            lock_asked: None,
            motion: false,
            leader_moving: None,
        }
    }

    /// Carry the body on by `dt` seconds.
    fn carry(&mut self, dt: f64) {
        let mut h = places::heading(&self.me);
        if self.held.contains(&NavKey::TurnRight) {
            h += self.turn_rate * dt;
        } else if self.held.contains(&NavKey::TurnLeft) {
            h -= self.turn_rate * dt;
        } else if let Some(to) = self.turning_to {
            let turn = places::turn(h, to);
            let step = self.turn_rate * dt;
            if turn.abs() <= step {
                h = to;
                self.turning_to = None;
            } else {
                h += step.copysign(turn);
            }
        }
        let (x, y) = xy(&self.me);
        let (mut nx, mut ny) = (x, y);
        if self.autorun {
            let speed = if self.held.contains(&NavKey::Walk) {
                self.walk_speed
            } else {
                self.run_speed
            };
            let r = h.to_radians();
            nx += dereth_primitives::num::math::sin(r) * speed * dt;
            ny += dereth_primitives::num::math::cos(r) * speed * dt;
        }
        if self
            .walls
            .iter()
            .any(|&(c, d)| crosses((x, y), (nx, ny), c, d))
        {
            self.blocked += 1;
            (nx, ny) = (x, y);
        }
        self.me = place(nx, ny, h.rem_euclid(360.0));
    }

    /// Set the run lock asked, once it is due.
    fn set_lock(&mut self, log: &mut Log, now: f64) {
        if let Some((0, on)) = self.lock_asked {
            self.lock_asked = None;
            if self.autorun && !on {
                log.stops.push(now);
            }
            self.autorun = on;
        }
    }

    /// A frame gone by for the run lock asked.
    fn lock_frame(&mut self, log: &mut Log, now: f64) {
        if let Some((f, _)) = self.lock_asked.as_mut() {
            *f = f.saturating_sub(1);
        }
        self.set_lock(log, now);
    }

    /// What the follow asked of the body this frame.
    fn apply(&mut self, nav: &[NavRequest], log: &mut Log, now: f64) {
        for r in nav {
            match *r {
                NavRequest::Face(h) => {
                    log.faces += 1;
                    self.turning_to = Some(f64::from(h));
                }
                NavRequest::Sit(_) => {
                    panic!("following should never change the character's stance")
                }
                NavRequest::Heading(h) => {
                    let (x, y) = xy(&self.me);
                    self.me = place(x, y, f64::from(h));
                }
                NavRequest::Autorun(on) => {
                    // The client sets its run lock to the state asked a few frames later, the
                    // latest ask winning.
                    let lag = self.lock_asked.map_or(self.lock_lag, |(f, _)| f);
                    self.lock_asked = Some((lag, on));
                    self.set_lock(log, now);
                }
                NavRequest::Hold(key, down) => {
                    if down {
                        if key == NavKey::Walk {
                            log.walks += 1;
                        }
                        self.held.insert(key);
                    } else {
                        self.held.remove(&key);
                    }
                }
                NavRequest::CancelJump => {}
            }
        }
    }
}

/// What a follow did, frame by frame.
#[derive(Debug, Default)]
struct Log {
    /// When the run lock was let go.
    stops: Vec<f64>,
    /// Turns asked of the client's turn-to-heading.
    faces: u32,
    /// Presses of the walk key.
    walks: u32,
    /// Per frame: the time, the gap to the leader's true place, whether the leader was moving,
    /// and whether the body ran.
    frames: Vec<(f64, f64, bool, bool)>,
    /// Per frame: where the body was, metres east and north.
    at: Vec<(f64, f64)>,
}

impl Log {
    /// The stops made while the leader was moving, after `from` seconds.
    fn stops_while_moving(&self, from: f64) -> Vec<f64> {
        self.stops
            .iter()
            .copied()
            .filter(|&t| t >= from && self.frames.iter().find(|f| f.0 >= t).is_some_and(|f| f.2))
            .collect()
    }

    /// The least and the most gap over frames between `from` and `to` seconds.
    fn gap(&self, from: f64, to: f64) -> (f64, f64) {
        self.frames
            .iter()
            .filter(|f| f.0 >= from && f.0 <= to)
            .fold((f64::MAX, f64::MIN), |(lo, hi), f| {
                (lo.min(f.1), hi.max(f.1))
            })
    }
}

/// Follow `course`, run from `start` seconds at `pace` metres a second, within `range`, for
/// `secs` seconds at `fps` frames a second: the leader's place reaches the follower every
/// [`Scene::every`] seconds.
fn follow(
    scene: &mut Scene,
    course: &Course,
    start: f64,
    pace: f64,
    range: f64,
    secs: f64,
    fps: f64,
) -> Log {
    let view = NoView;
    let world = World::new();
    let table = CommandInterp::new();
    let mut nav = Nav::default();
    let mut log = Log::default();
    let dt = 1.0 / fps;
    let mut now = 0.0;
    let mut heard = f64::MIN;
    assert!(nav
        .start(
            PLUGIN,
            1,
            Goal::Follow {
                object: LEADER,
                range,
            },
            now
        )
        .is_none());
    let (length, slowing) = (course.length(), scene.slowing);
    // At the pace until the slowing down, then slower evenly to a stop at the end.
    let cruise = (length - pace * slowing / 2.0) / pace;
    let along = |t: f64| {
        let t = (t - start).max(0.0);
        if t <= cruise || slowing <= 0.0 {
            (t * pace).min(length)
        } else {
            let into = (t - cruise).min(slowing);
            (cruise * pace + pace * into - pace * into * into / (2.0 * slowing)).min(length)
        }
    };
    let stopped = start + cruise + slowing;
    let (held, held_for) = scene.held_back;
    while now < secs {
        now += dt;
        scene.lock_frame(&mut log, now);
        scene.carry(dt);
        let s = along(now);
        let ((lx, ly), lh) = course.at(s);
        let moving = now > start && s < course.length();
        if now - heard >= scene.every - 1e-9 {
            // Put right over two frames.
            let short = if now < stopped + held_for {
                held
            } else if now < stopped + held_for + 1.5 * dt {
                held / 3.0
            } else {
                0.0
            };
            scene.leader = if s > length - short {
                let ((hx, hy), hh) = course.at(length - short);
                place(hx, hy, hh)
            } else {
                place(lx, ly, lh)
            };
            heard = now;
        }
        if scene.motion {
            scene.leader_moving = Some(moving);
        }
        let truth = place(lx, ly, lh);
        let mut frame =
            HookFrame::new(&view, &world, &table, now, now, &[], &[]).with_places(&*scene);
        let ended = nav.step(&mut frame);
        assert!(ended.is_none(), "a follow never ends by itself: {ended:?}");
        let out = frame.into_output();
        scene.apply(&out.nav, &mut log, now);
        log.frames.push((
            now,
            places::ground_distance(&scene.me, &truth),
            moving,
            scene.autorun,
        ));
        log.at.push(xy(&scene.me));
    }
    log
}

/// An open-ground loop: two long straights joined by two half circles, run to the right.
fn open_loop() -> Course {
    Course::legs((0.0, 0.0), 0.0, &[(0.0, 60.0)])
        .arc(15.0, 180.0)
        .straight(60.0)
        .arc(15.0, 180.0)
        .straight(30.0)
}

/// Behaviour: plugins.nav.a-follow-steers-while-running-and-keeps-pace
#[test]
fn a_follower_runs_a_loop_behind_its_leader_without_stopping_or_falling_behind() {
    for fps in [30.0, 10.0] {
        // The leader sets off 8 m ahead at the follower's own pace.
        let mut scene = Scene::new((0.0, -8.0, 0.0), (0.0, 0.0));
        let course = open_loop();
        let secs = course.length() / 8.5;
        let log = follow(&mut scene, &course, 0.5, 8.5, 3.0, secs, fps);
        assert_eq!(
            log.faces, 0,
            "at {fps} fps it never turns standing by the turn-to-heading"
        );
        assert!(
            log.stops_while_moving(1.0).is_empty(),
            "at {fps} fps it never stops while the leader runs: stops at {:?}",
            log.stops
        );
        let (_, worst) = log.gap(2.0, secs);
        assert!(
            worst <= 14.0,
            "at {fps} fps it keeps up through the bends at the same pace: worst gap {worst:.1} m"
        );
    }
}

/// Behaviour: plugins.nav.a-follow-steers-while-running-and-keeps-pace
#[test]
fn a_follower_turns_through_a_bend_under_45_degrees_without_stopping() {
    for (bend, sight) in [(40.0, true), (-40.0, true), (40.0, false), (30.0, false)] {
        let mut scene = Scene::new((0.0, -6.0, 0.0), (0.0, 0.0));
        scene.sight_known = sight;
        let course = Course::legs((0.0, 0.0), 0.0, &[(0.0, 40.0), (bend, 40.0), (-bend, 30.0)]);
        let secs = course.length() / 8.0 + 0.5;
        let log = follow(&mut scene, &course, 0.5, 8.0, 3.0, secs, 30.0);
        assert!(
            log.stops_while_moving(1.0).is_empty(),
            "a {bend}° bend (lines of sight known: {sight}) is turned through running: stops at {:?}",
            log.stops
        );
        assert_eq!(log.faces, 0);
    }
}

/// Behaviour: plugins.nav.a-follow-steers-while-running-and-keeps-pace
#[test]
fn a_faster_follower_holds_its_gap_near_the_range_by_walking_without_stopping() {
    let mut scene = Scene::new((0.0, -20.0, 0.0), (0.0, 0.0));
    scene.run_speed = 9.5;
    let course = Course::legs((0.0, 0.0), 0.0, &[(0.0, 400.0)]);
    let log = follow(&mut scene, &course, 0.5, 8.5, 3.0, 40.0, 30.0);
    assert!(
        log.stops_while_moving(1.0).is_empty(),
        "stops at {:?}",
        log.stops
    );
    let (least, most) = log.gap(25.0, 40.0);
    assert!(
        least >= 2.0 && most <= 5.5,
        "the gap holds about the range once caught up: {least:.1}..{most:.1} m"
    );
    assert!(log.walks > 0, "it eases off to a walk near the range");
}

/// Behaviour: plugins.nav.a-follow-steers-while-running-and-keeps-pace
#[test]
fn a_follower_stands_within_range_when_its_leader_stands() {
    let mut scene = Scene::new((0.0, -10.0, 0.0), (0.0, 0.0));
    let course = Course::legs((0.0, 0.0), 0.0, &[(0.0, 30.0), (60.0, 20.0)]);
    let stop = 0.5 + course.length() / 8.5;
    let log = follow(&mut scene, &course, 0.5, 8.5, 3.0, stop + 6.0, 30.0);
    let at_stop = log
        .frames
        .iter()
        .filter(|f| f.0 > stop + 3.0)
        .map(|f| (f.1, f.3))
        .collect::<Vec<_>>();
    assert!(
        at_stop
            .iter()
            .all(|&(gap, ran)| (1.0..=3.5).contains(&gap) && !ran),
        "it stands within range once the leader stands: {:?}",
        at_stop.first()
    );
    assert!(
        log.stops_while_moving(1.0).is_empty(),
        "stops at {:?}",
        log.stops
    );
    assert!(scene.held.is_empty(), "nothing is held while it stands");
}

/// Behaviour: plugins.nav.a-follow-steers-while-running-and-keeps-pace
#[test]
fn a_follower_goes_round_the_corner_its_leader_turned_behind_a_wall() {
    // A wall east of the leader's way north, ending at y = 30; the leader runs round its end and
    // back south behind it, with the follower far enough behind that the straight line to it
    // soon crosses the wall.
    let mut scene = Scene::new((0.0, -20.0, 0.0), (0.0, 0.0));
    scene.walls.push(((3.0, -100.0), (3.0, 30.0)));
    let course = Course::legs((0.0, 0.0), 0.0, &[(0.0, 34.0), (90.0, 7.0), (90.0, 40.0)]);
    let stop = 0.5 + course.length() / 8.0;
    let log = follow(&mut scene, &course, 0.5, 8.0, 3.0, stop + 8.0, 30.0);
    assert_eq!(scene.blocked, 0, "it never runs into the wall");
    let (_, end) = log.gap(stop + 6.0, stop + 8.0);
    assert!(
        end <= 4.0,
        "it reaches the leader behind the wall: {end:.1} m"
    );
}

/// Behaviour: plugins.nav.a-follow-steers-while-running-and-keeps-pace
#[test]
fn a_follower_stops_behind_a_leader_that_stops_dead_and_never_passes_it() {
    // Heard of only every so often, a leader that stops dead is known to have stopped only once
    // an update of its place is late; meanwhile the follower closes to no nearer than half its
    // range of 3 m, less a little for its own stopping.
    const LEAST: f64 = 1.0;
    for (every, fps) in [(0.2, 30.0), (0.2, 10.0), (0.5, 30.0), (1.0, 30.0)] {
        // Courses of a few lengths, so the stop falls at different points between updates.
        for length in [50.0, 50.4, 50.8, 51.2, 51.6] {
            let mut scene = Scene::new((0.0, -8.0, 0.0), (0.0, 0.0));
            scene.every = every;
            scene.lock_lag = 1;
            let course = Course::legs((0.0, 0.0), 0.0, &[(0.0, length)]);
            let stop = 0.5 + course.length() / 8.5;
            let log = follow(&mut scene, &course, 0.5, 8.5, 3.0, stop + 5.0, fps);
            let (end, _) = course.at(course.length());
            let case = format!("updates {every} s apart at {fps} fps, {length} m");
            let (closest, _) = log.gap(stop, stop + 5.0);
            assert!(closest >= LEAST, "{case}: closest {closest:.2} m");
            for (f, &(x, y)) in log.frames.iter().zip(&log.at).filter(|(f, _)| f.0 >= stop) {
                assert!(
                    y < end.1 - LEAST && x.abs() <= 0.5,
                    "{case}: at {:.2} s it is at ({x:.2}, {y:.2}), not behind the leader on its \
                     trail to ({:.1}, {:.1})",
                    f.0,
                    end.0,
                    end.1
                );
            }
            assert!(
                log.frames
                    .iter()
                    .filter(|f| f.0 >= stop + 3.0)
                    .all(|f| !f.3),
                "{case}: it stands once the leader stands"
            );
        }
    }
}

/// Behaviour: plugins.nav.a-follow-steers-while-running-and-keeps-pace
#[test]
fn a_follower_stops_behind_a_leader_whose_stop_is_seen_short_and_corrected_late() {
    // As a client sees another character stop: its place every frame, slowing over a few frames
    // to a stop short of where it stopped, then put right a moment later over a couple of
    // frames; and the client's run lock turning over two frames after it is asked.
    const LEAST: f64 = 2.0;
    for fps in [60.0, 30.0] {
        for (held, held_for) in [(0.8, 0.6), (0.4, 0.5), (0.0, 0.0)] {
            let mut scene = Scene::new((0.0, -8.0, 0.0), (0.0, 0.0));
            scene.every = 0.0;
            scene.lock_lag = 2;
            scene.slowing = 0.4;
            scene.held_back = (held, held_for);
            let course = Course::legs((0.0, 0.0), 0.0, &[(0.0, 50.0)]);
            let stop = 0.5 + course.length() / 8.5 + 0.2;
            let log = follow(&mut scene, &course, 0.5, 8.5, 3.0, stop + 5.0, fps);
            let case = format!("at {fps} fps, the stop seen {held} m short for {held_for} s");
            let (end, _) = course.at(course.length());
            let (closest, _) = log.gap(stop - 0.4, stop + 5.0);
            let (_, last) = log.gap(stop + 4.0, stop + 5.0);
            let furthest = log
                .frames
                .iter()
                .zip(&log.at)
                .filter(|(f, _)| f.0 >= stop - 0.4)
                .map(|(_, a)| a.1)
                .fold(f64::MIN, f64::max);
            assert!(
                closest >= LEAST && furthest < end.1 - LEAST,
                "{case}: it stops short of the leader, closest {closest:.2} m, at most \
                 {furthest:.2} m along to its {:.2}",
                end.1
            );
            assert!(
                last <= 4.0
                    && log
                        .frames
                        .iter()
                        .filter(|f| f.0 >= stop + 3.0)
                        .all(|f| !f.3),
                "{case}: it stands within reach of the leader, {last:.2} m"
            );
            assert!(
                log.stops_while_moving(1.0)
                    .iter()
                    .all(|&t| t >= stop - scene.slowing),
                "{case}: it stops only once the leader slows: stops at {:?}",
                log.stops
            );
        }
    }
}

/// One frame of a chase at 30 frames a second: the follower at `me` after the leader last seen
/// at `seen`, within 3 m, with the line between clear.
fn chase_frame(chase: &mut crate::chase::Chase, frame: u32, me: (f64, f64), seen: (f64, f64)) {
    chase_frame_told(chase, frame, me, seen, None);
}

/// [`chase_frame`], with what the leader's latest movement update said of its moving.
fn chase_frame_told(
    chase: &mut crate::chase::Chase,
    frame: u32,
    me: (f64, f64),
    seen: (f64, f64),
    moving: Option<bool>,
) {
    let now = f64::from(frame) / 30.0;
    chase.step(
        &place(me.0, me.1, 0.0),
        place(seen.0, seen.1, 0.0),
        moving,
        3.0,
        now,
        |_, _| Some(true),
    );
}

/// The leader's place, heard every sixth frame, running north at 8.5 m/s from the start until
/// frame `stop` (an update frame), then standing `short` metres on: it stopped early in the
/// update.
fn heard_running(frame: u32, stop: u32, short: f64) -> (f64, f64) {
    let heard = frame - frame % 6;
    if heard < stop {
        (0.0, 8.5 * f64::from(heard) / 30.0)
    } else {
        (0.0, 8.5 * f64::from(stop - 6) / 30.0 + short)
    }
}

/// Behaviour: plugins.nav.a-follow-steers-while-running-and-keeps-pace
#[test]
fn a_leader_seen_to_slow_sharply_is_taken_to_stand_where_last_seen_at_once() {
    // Stopped a moment into an update: the update that shows it is a short step.
    let stop = 60;
    let (_, end) = heard_running(stop, stop, 0.3);
    // Within range of where it stopped, the follower stands as soon as it is seen to have.
    let mut near = crate::chase::Chase::default();
    // Out of range, it heads for that place, not past it.
    let mut far = crate::chase::Chase::default();
    // From the update that shows the stop until the next is due.
    for frame in 0..stop + 6 {
        let seen = heard_running(frame, stop, 0.3);
        chase_frame(&mut near, frame, (0.0, end - 2.5), seen);
        chase_frame(&mut far, frame, (0.0, end - 8.0), seen);
        if frame < stop {
            continue;
        }
        assert!(near.standing(), "at frame {frame} it stands within range");
        assert!(!far.standing());
        let aim = far
            .follower()
            .and_then(|f| f.path().waypoints.last())
            .map(|w| xy(&w.position))
            .expect("on its way");
        assert!(
            aim.0.abs() < 0.05 && (aim.1 - end).abs() < 0.05,
            "at frame {frame} it heads for where the leader was last seen, (0.00, {end:.2}), \
             not ({:.2}, {:.2})",
            aim.0,
            aim.1
        );
    }
}

/// Behaviour: plugins.nav.a-follow-steers-while-running-and-keeps-pace
#[test]
fn a_follower_standing_behind_a_stopped_leader_stays_put_when_its_place_is_put_right() {
    // Seen every frame: running north, stopped at frame 60, then 0.6 s later put 0.8 m on and
    // 0.1 m more the frame after.
    let at = |frame: u32| -> (f64, f64) {
        let y = 8.5 * f64::from(frame.min(60)) / 30.0;
        match frame {
            ..=77 => (0.0, y),
            78 => (0.0, y + 0.8),
            _ => (0.0, y + 0.9),
        }
    };
    let stopped = at(60).1;
    let mut chase = crate::chase::Chase::default();
    for frame in 0..=120 {
        chase_frame(&mut chase, frame, (0.0, stopped - 2.0), at(frame));
        if frame >= 70 {
            assert!(
                chase.standing(),
                "at frame {frame}, {:.1} m behind where it is seen, it stands",
                at(frame).1 - stopped + 2.0
            );
        }
    }
}

/// Behaviour: plugins.nav.a-follow-steers-while-running-and-keeps-pace
#[test]
fn a_leader_whose_movement_says_it_stopped_is_taken_to_stand_before_its_place_shows_it() {
    // Its place heard once a second, running north at 8.5 m/s; it stops at frame 75, half way
    // between two updates of its place, and its movement update says so at once. The follower
    // stands 2.5 m behind where it was last seen.
    let stop = 75;
    let seen = |frame: u32| {
        (
            0.0,
            8.5 * f64::from(frame.min(stop) - frame.min(stop) % 30) / 30.0,
        )
    };
    let me = (0.0, seen(stop).1 - 2.5);
    let mut chase = crate::chase::Chase::default();
    // Until the next update of its place would be late.
    for frame in 0..stop + 40 {
        chase_frame_told(&mut chase, frame, me, seen(frame), Some(frame < stop));
        if (61..stop).contains(&frame) {
            assert!(
                !chase.standing(),
                "at frame {frame} the leader runs away from it, and it goes on"
            );
        }
        if frame >= stop {
            assert!(
                chase.standing(),
                "at frame {frame}, told the leader stopped, it stands within range of where it \
                 was last seen"
            );
        }
    }
}

/// Behaviour: plugins.nav.a-follow-steers-while-running-and-keeps-pace
#[test]
fn a_follower_told_its_leader_stopped_stands_back_before_the_leaders_place_shows_it() {
    // Heard of a second apart, a leader that stops dead is known to have stopped the moment its
    // movement update comes: the follower stands behind where it was last seen, rather than
    // closing on it until its place is late.
    const LEAST: f64 = 2.5;
    for length in [
        50.0, 50.4, 50.8, 51.2, 51.6, 52.0, 52.4, 52.8, 53.2, 53.6, 54.0,
    ] {
        let mut scene = Scene::new((0.0, -8.0, 0.0), (0.0, 0.0));
        scene.every = 1.0;
        scene.lock_lag = 1;
        scene.motion = true;
        let course = Course::legs((0.0, 0.0), 0.0, &[(0.0, length)]);
        let stop = 0.5 + course.length() / 8.5;
        let log = follow(&mut scene, &course, 0.5, 8.5, 3.0, stop + 5.0, 30.0);
        let (closest, _) = log.gap(stop, stop + 5.0);
        assert!(
            closest >= LEAST,
            "{length} m: it closes to {closest:.2} m of the leader"
        );
        assert!(
            log.frames
                .iter()
                .filter(|f| f.0 >= stop + 3.0)
                .all(|f| !f.3),
            "{length} m: it stands once the leader stands"
        );
    }
}

/// Behaviour: plugins.nav.a-move-turns-as-it-runs-and-stops-to-turn-only-when-sharp
/// A move to a creature 60° off to the side turns in place to face it and runs. The creature
/// steps 40° one way and then 40° the other, and the move turns with it as it runs, until it runs
/// 80° from where it first turned; then the creature is back at that first heading, sharp off the
/// way the character runs. The move stops and asks for the turn at once, under a second after
/// its first: the turn in place it asked before it ran is over, not one still under way toward
/// the same heading to be waited out.
#[test]
fn a_move_asks_a_second_turn_in_place_at_once_toward_the_heading_of_its_first() {
    let view = NoView;
    let world = World::new();
    let table = CommandInterp::new();
    let mut scene = Scene::new((0.0, 0.0, 0.0), (0.0, 0.0));
    // The creature 60 m from the character, `b` degrees clockwise from north.
    let at_bearing = |me: &Position, b: f64| {
        let (x, y) = xy(me);
        let r = b.to_radians();
        place(
            x + 60.0 * dereth_primitives::num::math::sin(r),
            y + 60.0 * dereth_primitives::num::math::cos(r),
            0.0,
        )
    };
    scene.leader = at_bearing(&scene.me, 60.0);
    let mut nav = Nav::default();
    let mut log = Log::default();
    let target = super::Anchor::Object(LEADER);
    assert!(nav
        .start(PLUGIN, 1, Goal::MoveTo { target, range: 2.0 }, 0.0)
        .is_none());
    let dt = 1.0 / 30.0;
    let mut now = 0.0;
    let mut faces: Vec<f64> = Vec::new();
    // The creature's steps, each at a time and to a bearing from where the character is then.
    let mut steps = vec![(0.6, 20.0), (1.0, -20.0), (1.4, 60.0)]
        .into_iter()
        .peekable();
    let mut ran_at_80 = false;
    while now < 1.9 {
        now += dt;
        scene.lock_frame(&mut log, now);
        scene.carry(dt);
        if let Some(&(_, b)) = steps.peek().filter(|(t, _)| now >= *t) {
            if b == 60.0 {
                let heading = places::heading(&scene.me);
                ran_at_80 = scene.autorun && places::turn(heading, 60.0).abs() > 75.0;
            }
            scene.leader = at_bearing(&scene.me, b);
            steps.next();
        }
        let before = log.faces;
        let mut frame =
            HookFrame::new(&view, &world, &table, now, now, &[], &[]).with_places(&scene);
        assert!(nav.step(&mut frame).is_none(), "the move goes on");
        let out = frame.into_output();
        scene.apply(&out.nav, &mut log, now);
        if log.faces > before {
            faces.push(now);
        }
    }
    assert!(
        ran_at_80,
        "the move ran 80° from its first turn as the creature stepped back"
    );
    assert!(
        faces.first().is_some_and(|t| *t < 0.1),
        "it first turned in place at once: {faces:?}"
    );
    assert!(
        faces.iter().any(|t| (1.4..1.6).contains(t)),
        "it turned in place again as soon as it stopped: {faces:?}"
    );
}

const ME: ObjectId = ObjectId(0x5000_0001);

/// A world with the player's character in it, which the server hides.
fn with_a_hidden_character() -> World {
    let mut world = World::new();
    world.set_player(ME);
    world
        .create_or_merge_with_dispatch_and_requests(
            &dereth_protocol::objects::ObjectCreatePayload {
                id: ME,
                ..Default::default()
            },
            dereth_primitives::ServerTime(0.0),
            &mut |_, _| {},
            &mut dereth_client_model::NullRequests,
        )
        .expect("the character is made");
    assert!(world.set_physics_state(ME, dereth_protocol::objects::physics_state::HIDDEN_PS));
    world
}

/// Behaviour: plugins.nav.a-held-motion-presses-a-movement-control-for-the-time-asked
/// A walk of a quarter second asked for while the server hides the character, as it does after a
/// teleport, presses nothing until the character is shown, then holds its control for the whole
/// time; a jump waits the same way; and a turn's three seconds are counted from then. A walk
/// with no time is pressed at once, as a player's key is.
#[test]
fn a_control_asked_for_while_the_character_is_hidden_is_held_once_it_is_shown() {
    let view = NoView;
    let table = CommandInterp::new();
    let scene = Scene::new((0.0, 0.0, 0.0), (5.0, 0.0));
    let walk = |secs| Goal::Motion {
        key: NavKey::Forward,
        also: None,
        secs,
        walk: true,
    };
    let jump = Goal::Jump {
        heading: None,
        hold: 0.25,
        walk: false,
        direction: None,
    };
    let turn = Goal::Face {
        heading: 90.0,
        at_once: false,
    };
    // Each goal, the control it presses, when it is pressed and when it ends, in seconds; the
    // character is shown at 5 s.
    for (goal, key, pressed, ended) in [
        (walk(Some(0.25)), Some(NavKey::Forward), Some(5.0), 5.25),
        (jump, Some(NavKey::Jump), Some(5.0), 5.375),
        (walk(None), Some(NavKey::Forward), Some(0.0), f64::MAX),
        (turn, None, None, 8.0),
    ] {
        let name = format!("{goal:?}");
        let mut world = with_a_hidden_character();
        let mut nav = Nav::default();
        assert!(nav.start(PLUGIN, 1, goal, 0.0).is_none());
        let (mut first, mut end) = (None, f64::MAX);
        // An eighth of a second a frame, which a time in seconds holds exactly.
        for frame in 0..80 {
            let now = f64::from(frame) / 8.0;
            if frame == 40 {
                world.set_physics_state(ME, 0);
            }
            let mut frame =
                HookFrame::new(&view, &world, &table, now, now, &[], &[]).with_places(&scene);
            let settled = nav.step(&mut frame);
            let out = frame.into_output();
            if first.is_none()
                && out
                    .nav
                    .iter()
                    .any(|r| matches!(r, NavRequest::Hold(k, true) if Some(*k) == key))
            {
                first = Some(now);
            }
            if settled.is_some() {
                end = now;
                break;
            }
        }
        assert_eq!(first, pressed, "{name}: when its control is pressed");
        assert!((end - ended).abs() <= 0.125, "{name}: ended at {end}");
    }
}

/// Behaviour: plugins.nav.a-held-motion-presses-a-movement-control-for-the-time-asked
/// A character the server never shows doesn't keep a plugin waiting for ever: a walk for a time
/// and a jump fail with `hidden` after half a minute, having pressed nothing, and a turn times
/// out three seconds after that.
#[test]
fn a_control_asked_for_while_the_character_stays_hidden_fails_after_half_a_minute() {
    let view = NoView;
    let table = CommandInterp::new();
    let scene = Scene::new((0.0, 0.0, 0.0), (5.0, 0.0));
    let world = with_a_hidden_character();
    let walk = Goal::Motion {
        key: NavKey::Forward,
        also: None,
        secs: Some(0.25),
        walk: false,
    };
    let jump = Goal::Jump {
        heading: Some(90.0),
        hold: 0.25,
        walk: false,
        direction: None,
    };
    let turn = Goal::Face {
        heading: 90.0,
        at_once: false,
    };
    for (goal, ended, why) in [
        (walk, 30.0, "hidden"),
        (jump, 30.0, "hidden"),
        (turn, 33.0, "timeout"),
    ] {
        let mut nav = Nav::default();
        assert!(nav.start(PLUGIN, 1, goal, 0.0).is_none());
        let end = (0..400).find_map(|frame| {
            let now = f64::from(frame) / 8.0;
            let mut frame =
                HookFrame::new(&view, &world, &table, now, now, &[], &[]).with_places(&scene);
            let settled = nav.step(&mut frame);
            let out = frame.into_output();
            assert!(
                !out.nav
                    .iter()
                    .any(|r| matches!(r, NavRequest::Hold(_, true))),
                "nothing is pressed"
            );
            settled.map(|s| (now, s.result))
        });
        let (at, result) = end.expect("it ends");
        assert_eq!(result.expect_err("it fails"), why);
        assert!((at - ended).abs() <= 0.25, "{why} at {at}");
    }
}
