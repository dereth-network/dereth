//! What a plugin's search of the world's objects reads, frame by frame, against what the frame
//! before drew: the client's object table, and whether each object is out of the world. A frame
//! hook runs before the frame's object sync, so it reads what the last frame drew. Three portals
//! stand round the player at Holtburg; the server is played as Empyrean plays it, creating an
//! object when it comes into the player's create set and forgetting one 21 s after it leaves. The
//! player arrives by portal while Holtburg's cells are still loading, then walks two blocks away
//! and back three times: back within the server's forget time, back after it (the server sends
//! the portals again while the client still holds them), and back after the client's own 25 s
//! (it has destroyed them, and the server creates them afresh).
//! Fixture: the retail dats' Holtburg (landblock 0xA9B4), a body built with no device.

use std::cell::RefCell;
use std::collections::BTreeSet;
use std::rc::Rc;

use dereth_primitives::{ObjectId, Position, Vec3};

use super::teleport_arrival::{
    create_at, logged_in, object_step, sim_mut, teleport_coming, teleport_to, HOME,
};
use super::travel_rounds::{in_create_set, on_ground, FORGET, SERVER_TICK};
use super::*;
use crate::frame_hook::{FrameHook, HookFrame};

/// The portals, standing within 60 m of where the player stands at Holtburg.
const PORTALS: [ObjectId; 3] = [
    ObjectId(0x7000_0201),
    ObjectId(0x7000_0202),
    ObjectId(0x7000_0203),
];

/// Where the portal trip goes: a block well outside Holtburg's window.
const AWAY: u16 = 0xC6A9;

/// `dz` metres above `p`, in its block.
fn above(p: &Position, dz: f32) -> Vec3 {
    let o = p.frame.origin;
    Vec3::new(o.x, o.y, o.z + dz)
}

/// Each frame, the portals a search of the world's objects would answer: the ones in the object
/// table that are not out of the world.
#[derive(Debug, Default)]
struct Searcher {
    found: Rc<RefCell<Option<BTreeSet<ObjectId>>>>,
}

impl FrameHook for Searcher {
    fn step(&mut self, frame: &mut HookFrame<'_>) {
        let found = PORTALS
            .into_iter()
            .filter(|id| frame.world.weenie(*id).is_some() && !frame.places.out_of_world(*id))
            .collect();
        *self.found.borrow_mut() = Some(found);
    }

    fn as_any(&self) -> &dyn std::any::Any {
        self
    }

    fn as_any_mut(&mut self) -> &mut dyn std::any::Any {
        self
    }
}

/// One of the server's portals, and whether it counts the client as having it.
struct Served {
    id: ObjectId,
    at: Position,
    known: bool,
    forget_at: Option<f64>,
}

/// What the run went through, so the test can show it reached every case.
#[derive(Debug, Default)]
struct Seen {
    /// Frames with a portal held by the client and not drawn.
    held_undrawn: u32,
    /// Frames with a portal drawn.
    drawn: u32,
    /// Creates the server sent for a portal the client still held.
    creates_of_held: usize,
    /// Creates the server sent for a portal the client did not hold.
    creates_afresh: usize,
}

struct Run {
    app: App<NullShell>,
    shell: NullShell,
    served: Vec<Served>,
    found: Rc<RefCell<Option<BTreeSet<ObjectId>>>>,
    /// What the last frame drew of the portals.
    drawn: BTreeSet<ObjectId>,
    next_tick: f64,
    seen: Seen,
    frames: u32,
}

impl Run {
    fn now(&self) -> f64 {
        self.app.timer.cur_time
    }

    fn player(&self) -> Position {
        self.app
            .world
            .as_ref()
            .expect("a world")
            .character
            .as_ref()
            .expect("a body")
            .position()
    }

    /// The portals the frame just run drew: each whose draw finds a cell for it.
    fn drawn(&self) -> BTreeSet<ObjectId> {
        let ws = self.app.world.as_ref().expect("a world");
        PORTALS
            .into_iter()
            .filter(|id| {
                ws.objects
                    .get(id)
                    .and_then(|o| ws.object_draw_cell(o))
                    .is_some()
            })
            .collect()
    }

    /// The server's look at the create set.
    fn serve(&mut self) {
        let (now, player) = (self.now(), self.player());
        let mut creates = Vec::new();
        for s in &mut self.served {
            if s.forget_at.is_some_and(|t| t <= now) {
                s.known = false;
                s.forget_at = None;
            }
            if in_create_set(player, s.at) {
                s.forget_at = None;
                if !s.known {
                    s.known = true;
                    creates.push((s.id, s.at));
                }
            } else if s.known && s.forget_at.is_none() {
                s.forget_at = Some(now + FORGET);
            }
        }
        for (id, at) in creates {
            if self.app.objects.presence(id).is_some() {
                self.seen.creates_of_held += 1;
            } else {
                self.seen.creates_afresh += 1;
            }
            let create = create_at(id, 0x0200_01B3, 0x0C0C, at.cell.0, at.frame.origin);
            object_step(&mut self.app, &mut self.shell, &create);
        }
    }

    /// One frame: what the hook found must be what the frame before drew.
    fn frame(&mut self) {
        assert!(self.app.frame(&mut self.shell));
        self.frames += 1;
        let found = self
            .found
            .borrow_mut()
            .take()
            .expect("the hook ran in the frame");
        assert_eq!(
            found,
            self.drawn,
            "frame {} at {:.2} s: a search found {found:?} where the frame before drew {:?}",
            self.frames,
            self.now(),
            self.drawn
        );
        self.drawn = self.drawn();
        let held = PORTALS
            .into_iter()
            .filter(|id| self.app.objects.world.weenie(*id).is_some())
            .count();
        if held > self.drawn.len() {
            self.seen.held_undrawn += 1;
        }
        if !self.drawn.is_empty() {
            self.seen.drawn += 1;
        }
        if self.now() >= self.next_tick {
            self.next_tick = self.now() + SERVER_TICK;
            self.serve();
        }
    }

    fn run(&mut self, seconds: f64) {
        let until = self.now() + seconds;
        while self.now() < until {
            self.frame();
        }
    }

    fn walk(&mut self, block: u16) {
        let to = on_ground(&self.app, block, 96.0, 96.0);
        let to = Position::new(
            to.cell,
            dereth_primitives::Frame::new(above(&to, 0.5), dereth_primitives::Quat::IDENTITY),
        );
        self.app
            .world
            .as_mut()
            .expect("a world")
            .character
            .as_mut()
            .expect("a body")
            .set_position_simple(to);
        self.run(1.0);
    }

    /// Two blocks south of Holtburg and back, standing `seconds` at the far end.
    fn away_and_back(&mut self, seconds: f64) {
        self.walk(0xA9B3);
        self.walk(0xA9B2);
        self.run(seconds);
        self.walk(0xA9B3);
        self.walk(0xA9B4);
        self.run(5.0);
    }
}

/// Behaviour: plugins.objects.a-search-finds-a-server-object-only-while-it-is-drawn
///
/// **On every frame, what a plugin's search of the world's objects reads is what the frame before
/// drew.** Three portals round the player: through a portal trip back to Holtburg while its cells
/// load, and three walks two blocks away and back (back within the server's 21 s, after it, and
/// after the client's own 25 s), a portal the client holds but does not draw (left behind with its
/// block, waiting for its block, or created and not yet standing) is never found, and one drawn is
/// always found.
#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "reads the retail dats: --features retail-dats"
)]
fn a_search_finds_a_server_object_on_every_frame_exactly_while_it_is_drawn() {
    let (mut app, shell) = logged_in();
    let found = Rc::new(RefCell::new(None));
    app.install_frame_hook(Box::new(Searcher {
        found: Rc::clone(&found),
    }));
    let served = [(70.0, 80.0), (110.0, 80.0), (90.0, 120.0)]
        .into_iter()
        .zip(PORTALS)
        .map(|((x, y), id)| Served {
            id,
            at: on_ground(&app, 0xA9B4, x, y),
            known: false,
            forget_at: None,
        })
        .collect();
    let mut r = Run {
        app,
        shell,
        served,
        found,
        drawn: BTreeSet::new(),
        next_tick: 0.0,
        seen: Seen::default(),
        frames: 0,
    };
    r.run(2.0);
    assert_eq!(
        r.drawn.len(),
        PORTALS.len(),
        "the portals stand at Holtburg"
    );

    // A portal trip away, long enough for both sides to let the portals go, and back while
    // Holtburg's cells are still loading: the server sends them as the player arrives.
    object_step(&mut r.app, &mut r.shell, &teleport_coming());
    let away = on_ground(&r.app, AWAY, 96.0, 96.0);
    object_step(
        &mut r.app,
        &mut r.shell,
        &teleport_to(away.cell.0, above(&away, 1.0), 1),
    );
    r.run(30.0);
    r.seen = Seen::default();
    sim_mut(&mut r.app).hold_streaming(true);
    object_step(&mut r.app, &mut r.shell, &teleport_coming());
    let home = on_ground(
        &r.app,
        u16::try_from(HOME >> 16).expect("a block"),
        96.0,
        96.0,
    );
    object_step(
        &mut r.app,
        &mut r.shell,
        &teleport_to(home.cell.0, above(&home, 1.0), 2),
    );
    r.run(3.0);
    sim_mut(&mut r.app).hold_streaming(false);
    r.run(8.0);
    assert_eq!(r.drawn.len(), PORTALS.len(), "the portals stand again");
    let arrival = std::mem::take(&mut r.seen);

    // Back within the server's forget time, after it, and after the client's own.
    r.away_and_back(10.0);
    let soon = std::mem::take(&mut r.seen);
    r.away_and_back(23.0);
    let later = std::mem::take(&mut r.seen);
    r.away_and_back(40.0);
    let last = std::mem::take(&mut r.seen);
    assert_eq!(r.drawn.len(), PORTALS.len(), "the portals stand at the end");

    // Each part reached what it is for.
    assert!(
        arrival.held_undrawn > 0 && arrival.creates_afresh == PORTALS.len(),
        "the arrival: {arrival:?}"
    );
    assert!(
        soon.held_undrawn > 0 && soon.creates_of_held == 0 && soon.creates_afresh == 0,
        "back within the server's forget time: {soon:?}"
    );
    assert!(
        later.held_undrawn > 0 && later.creates_of_held == PORTALS.len(),
        "back after the server forgot them, the client still holding them: {later:?}"
    );
    assert!(
        last.creates_afresh == PORTALS.len(),
        "back after the client destroyed them: {last:?}"
    );
}
