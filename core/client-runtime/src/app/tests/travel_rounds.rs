//! Rounds of travel with the server's objects about, on a fixed clock: portal trips and walks of
//! every reach (within a block, inside the window but beyond the scenery radius, out of it), waits
//! of every length, and cells that take seconds to load on arrival, chosen by seeded draws so a
//! failing round can be run again. The server is played as Empyrean plays it: it creates an object
//! when the object comes into the player's create set and it does not already count the object
//! known, sends nothing more for one it knows, starts forgetting one when it leaves the create set
//! and forgets it 21 s later; after a trip it may still send a position naming where the player
//! was. After every step no server object stands where its block's static objects are missing,
//! every object the server counts known is still held by the client, and every one standing in
//! the world stands where the server put it; and on every frame the world is drawn, the blocks
//! round the player are built with their objects and the player's room and what it sees are held.
//! Fixture: the retail dats' Holtburg (landblock 0xA9B4) and the Holtburg Redoubt's hall
//! (landblock 0x0163) with a portal on its dais, a body built with no device.

use dereth_client_net::client_session::SessionEvent;
use dereth_primitives::{CellId, LandblockId, ObjectId, Position, Vec3};
use dereth_protocol::movement::{MovementPositionEvent, PositionPack};
use dereth_protocol::types::Origin;
use dereth_protocol::Opcode;

use super::teleport_arrival::{
    create_at, logged_in, object_step, sim_mut, teleport_coming, teleport_to,
};
use super::*;

/// The forget time of the server's create set: an object out of it this long is forgotten, and
/// created afresh when it comes back into it.
pub(super) const FORGET: f64 = 21.0;
/// How far round the player's outdoor cell the server's create set reaches, squared, in cells.
const CREATE_SET_CELLS_SQ: i32 = 13;
/// How often the server looks at the player's create set.
pub(super) const SERVER_TICK: f64 = 0.25;

/// A small seeded generator: the same seed draws the same rounds.
struct Draws(u64);

impl Draws {
    fn next(&mut self) -> u64 {
        // xorshift64*
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }

    fn seconds(&mut self, from: f64, to: f64) -> f64 {
        #[allow(clippy::cast_precision_loss)]
        // LINT-OK: a draw below 2^20, exact in an f64.
        let unit = (self.next() >> 44) as f64 / f64::from(1u32 << 20);
        from + (to - from) * unit
    }
}

/// One of the server's objects: where it put it, and whether it counts the client as having it.
struct Served {
    id: ObjectId,
    at: Position,
    known: bool,
    forget_at: Option<f64>,
    position_ts: u16,
}

/// A place the player goes, by portal or on foot.
#[derive(Clone, Copy)]
struct Place {
    at: Position,
    /// Somewhere a walk from a block near it can reach.
    walkable: bool,
}

fn outdoors(block: u16, x: f32, y: f32, z: f32) -> Position {
    let mut cell = LandblockId(block).cell(1);
    let mut origin = Vec3::new(x, y, z);
    dereth_physics::landdefs::adjust_to_outside(&mut cell, &mut origin);
    Position::new(
        cell,
        dereth_primitives::Frame::new(origin, dereth_primitives::Quat::IDENTITY),
    )
}

fn ground(app: &App<NullShell>, block: u16, x: f32, y: f32) -> f32 {
    let land = app
        .world
        .as_ref()
        .expect("a world")
        .character
        .as_ref()
        .expect("a body")
        .land();
    land.ground_height(LandblockId(block), x, y)
        .expect("the ground")
}

pub(super) fn on_ground(app: &App<NullShell>, block: u16, x: f32, y: f32) -> Position {
    outdoors(block, x, y, ground(app, block, x, y))
}

fn block_xy(cell: CellId) -> (i32, i32) {
    let [x, y] = cell.landblock().0.to_be_bytes();
    (i32::from(x), i32::from(y))
}

/// Whether the server would count `obj` in the create set of a player at `player`: an object in
/// a dungeon only from that dungeon, an outdoor one from outdoors within the round window.
pub(super) fn in_create_set(player: Position, obj: Position) -> bool {
    let inside = |p: Position| p.cell.0 & 0xFFFF >= 0x100;
    if inside(obj) || inside(player) {
        return inside(obj) && inside(player) && obj.cell.landblock() == player.cell.landblock();
    }
    let (Some((px, py)), Some((ox, oy))) = (
        dereth_physics::landdefs::get_outside_lcoord(player.cell, player.frame.origin),
        dereth_physics::landdefs::get_outside_lcoord(obj.cell, obj.frame.origin),
    ) else {
        return false;
    };
    (ox - px).pow(2) + (oy - py).pow(2) <= CREATE_SET_CELLS_SQ
}

/// `Movement_PositionEvent 0xF748` about `id`, at `at`, with position stamp `ts`.
fn position_of(id: ObjectId, at: Position, ts: u16) -> SessionEvent {
    let m = MovementPositionEvent {
        id,
        position: PositionPack {
            flags: 0,
            origin: Origin {
                objcell_id: at.cell.0,
                origin: dereth_protocol::types::Vec3 {
                    x: at.frame.origin.x,
                    y: at.frame.origin.y,
                    z: at.frame.origin.z,
                },
            },
            orientation: dereth_protocol::types::Quat::default(),
            velocity: None,
            placement_id: None,
            instance_timestamp: 1,
            position_timestamp: ts,
            teleport_timestamp: 0,
            force_position_timestamp: 0,
        },
    };
    let body = dereth_protocol::write_blob(&m).expect("the position event encodes");
    SessionEvent::WorldObject {
        opcode: Opcode::MOVEMENT_POSITION_EVENT,
        body: body[4..].to_vec(),
    }
}

struct Round {
    app: App<NullShell>,
    shell: NullShell,
    served: Vec<Served>,
    next_server_tick: f64,
    teleport_ts: u16,
    /// What has happened, for the failure message.
    log: Vec<String>,
    /// How much of each kind of step the round took, so the rounds can be shown to reach them.
    tally: Tally,
}

#[derive(Debug, Default, Clone, Copy)]
struct Tally {
    trips_in_block: u32,
    trips_in_window: u32,
    trips_out_of_window: u32,
    walks: u32,
    waits: u32,
    held_arrivals: u32,
    late_positions: u32,
    creates: u32,
    creates_of_held: u32,
}

impl Round {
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

    /// The server's look at the create set: creates for what comes into it unknown, the forget
    /// clock for what leaves it, and the forgetting.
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
            self.tally.creates += 1;
            if self.app.objects.presence(id).is_some() {
                self.tally.creates_of_held += 1;
            }
            self.log.push(format!("{now:.2}: create {:#010X}", id.0));
            let create = create_at(id, 0x0200_01B3, 0x0C0C, at.cell.0, at.frame.origin);
            object_step(&mut self.app, &mut self.shell, &create);
        }
    }

    /// What the client must hold to: nothing stands where its block's statics are missing, what
    /// the server counts known is held, and what stands stands where the server put it.
    fn check(&self, seed: u64) {
        let c = self
            .app
            .world
            .as_ref()
            .expect("a world")
            .character
            .as_ref()
            .expect("a body");
        let fail = |what: String| {
            panic!(
                "seed {seed}: {what}\nlast steps:\n{}",
                self.log[self.log.len().saturating_sub(12)..].join("\n")
            )
        };
        // The local body too, once it has arrived: never in a block whose statics are missing.
        if let Some(cell) = c.world.get(c.handle).and_then(|b| b.cell) {
            if dereth_physics::LandSource::cells_loaded_ahead(c.land().as_ref(), cell.landblock()) {
                fail(format!(
                    "the player stands in {:#010X}, whose block's statics are missing",
                    cell.0
                ));
            }
        }
        for s in &self.served {
            let body = c.world.by_object_id(s.id).and_then(|h| c.world.get(h));
            if let Some(cell) = body.and_then(|b| b.cell) {
                if dereth_physics::LandSource::cells_loaded_ahead(
                    c.land().as_ref(),
                    cell.landblock(),
                ) {
                    fail(format!(
                        "{:#010X} stands in {:#010X}, whose block's statics are missing",
                        s.id.0, cell.0
                    ));
                }
                let at = body.expect("a body").position.frame.origin;
                let sent = s.at.frame.origin;
                if cell.landblock() != s.at.cell.landblock()
                    || (at.x - sent.x).abs() > 0.05
                    || (at.y - sent.y).abs() > 0.05
                    || (at.z - sent.z).abs() > 0.15
                {
                    fail(format!(
                        "{:#010X} stands at {at:?} in {:#010X}, not where the server put it, \
                         {sent:?} in {:#010X}",
                        s.id.0, cell.0, s.at.cell.0
                    ));
                }
            }
            if s.known && self.app.objects.presence(s.id).is_none() {
                fail(format!(
                    "{:#010X} is gone from the client while the server counts it known",
                    s.id.0
                ));
            }
        }
    }

    /// Run the frames for `seconds`, the server looking at its create set as it goes, and the
    /// client checked at every look.
    fn run(&mut self, seconds: f64, seed: u64) {
        let until = self.now() + seconds;
        while self.now() < until {
            assert!(self.app.frame(&mut self.shell));
            if let Err(e) = super::rooms_held::nothing_near_is_missing(&self.app) {
                panic!(
                    "seed {seed}: {e}\nlast steps:\n{}",
                    self.log[self.log.len().saturating_sub(12)..].join("\n")
                );
            }
            if self.now() >= self.next_server_tick {
                self.next_server_tick = self.now() + SERVER_TICK;
                self.serve();
                self.check(seed);
            }
        }
    }

    /// The body, sent onto something raised, stands on it once it has arrived.
    fn land_on(&self, sent: Position, seed: u64) {
        let c = self
            .app
            .world
            .as_ref()
            .expect("a world")
            .character
            .as_ref()
            .expect("a body");
        let body = c.world.get(c.handle).expect("the body");
        if body.cell.is_some() && (body.position.frame.origin.z - sent.frame.origin.z).abs() > 0.15
        {
            panic!(
                "seed {seed}: the player sent onto {:?} stands at {:?}",
                sent.frame.origin, body.position.frame.origin
            );
        }
    }

    fn teleport(&mut self, to: Position) {
        self.teleport_ts += 1;
        let ts = self.teleport_ts;
        object_step(&mut self.app, &mut self.shell, &teleport_coming());
        object_step(
            &mut self.app,
            &mut self.shell,
            &teleport_to(to.cell.0, to.frame.origin, ts),
        );
    }

    fn walk(&mut self, to: Position) {
        self.app
            .world
            .as_mut()
            .expect("a world")
            .character
            .as_mut()
            .expect("a body")
            .set_position_simple(to);
    }
}

fn round(seed: u64, steps: usize) -> Round {
    let (app, shell) = logged_in();
    let redoubt = |cell: u32, x: f32, y: f32, z: f32| {
        Position::new(
            CellId(cell),
            dereth_primitives::Frame::new(Vec3::new(x, y, z), dereth_primitives::Quat::IDENTITY),
        )
    };
    // The portal on the Redoubt's dais, and portals on dry ground round Holtburg: in its block,
    // two blocks west, and three north.
    let objects = vec![
        redoubt(0x0163_0137, 47.0, -25.75, -11.08),
        on_ground(&app, 0xA9B4, 60.0, 60.0),
        on_ground(&app, 0xA7B4, 60.0, 60.0),
        on_ground(&app, 0xA9B7, 50.0, 140.0),
    ];
    let raised = |block: u16, x: f32, y: f32| Place {
        at: outdoors(block, x, y, ground(&app, block, x, y) + 1.0),
        walkable: true,
    };
    let mut places = vec![
        raised(0xA9B4, 96.0, 96.0),
        raised(0xA9B4, 30.0, 170.0),
        raised(0xAAB4, 96.0, 96.0),
        raised(0xABB4, 60.0, 60.0),
        raised(0xA9B7, 96.0, 96.0),
        raised(0xACB4, 96.0, 96.0),
        raised(0xA7B4, 96.0, 96.0),
        Place {
            at: redoubt(0x0163_0136, 48.75, -23.0, -12.0),
            walkable: true,
        },
        // On top of the dais.
        Place {
            at: redoubt(0x0163_0137, 47.0, -25.75, -11.08),
            walkable: false,
        },
        raised(0x0263, 96.0, 96.0),
        raised(0x0363, 96.0, 96.0),
    ];
    places.push(Place {
        walkable: false,
        ..raised(0xC6A9, 96.0, 96.0)
    });
    round_with(app, shell, &objects, &places, seed, steps)
}

/// A round from `app`, logged in, with the server's objects at `objects` and the player going
/// among `places`.
fn round_with(
    app: App<NullShell>,
    shell: NullShell,
    objects: &[Position],
    places: &[Place],
    seed: u64,
    steps: usize,
) -> Round {
    let mut draws = Draws(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
    let mut r = Round {
        app,
        shell,
        served: Vec::new(),
        next_server_tick: 0.0,
        teleport_ts: 0,
        log: Vec::new(),
        tally: Tally::default(),
    };
    for (i, at) in objects.iter().enumerate() {
        r.served.push(Served {
            id: ObjectId(0x7000_0100 + u32::try_from(i).expect("a few")),
            at: *at,
            known: false,
            forget_at: None,
            position_ts: 0,
        });
    }
    r.run(2.0, seed);
    for step in 0..steps {
        let here = block_xy(r.player().cell);
        match draws.below(20) {
            // A portal trip, anywhere, the cells there sometimes taking seconds to load.
            0..=7 => {
                let to = places[usize::try_from(draws.below(places.len() as u64)).expect("small")];
                let origin = r.player();
                r.log.push(format!(
                    "{:.2}: step {step}: portal to {:#010X}",
                    r.now(),
                    to.at.cell.0
                ));
                let d = {
                    let (x, y) = block_xy(to.at.cell);
                    (x - here.0).abs().max((y - here.1).abs())
                };
                match d {
                    0 => r.tally.trips_in_block += 1,
                    1..=3 => r.tally.trips_in_window += 1,
                    _ => r.tally.trips_out_of_window += 1,
                }
                let hold = draws.below(5) < 2;
                r.tally.held_arrivals += u32::from(hold);
                if hold {
                    sim_mut(&mut r.app).hold_streaming(true);
                }
                r.teleport(to.at);
                // A position the server sends after the move, naming where the player was.
                if draws.below(2) == 0 {
                    let now = r.now();
                    if let Some(s) = r
                        .served
                        .iter_mut()
                        .find(|s| s.known && in_create_set(origin, s.at))
                    {
                        s.position_ts += 1;
                        let late = position_of(s.id, s.at, s.position_ts);
                        r.log
                            .push(format!("{now:.2}: late position for {:#010X}", s.id.0));
                        r.tally.late_positions += 1;
                        object_step(&mut r.app, &mut r.shell, &late);
                    }
                }
                if hold {
                    let seconds = draws.seconds(1.0, 12.0);
                    r.log
                        .push(format!("{:.2}: cells loading for {seconds:.1} s", r.now()));
                    r.run(seconds, seed);
                    sim_mut(&mut r.app).hold_streaming(false);
                }
                r.run(1.0, seed);
                // A trip onto something raised, such as the dais, lands on it, never under it.
                if !to.walkable && to.at.cell.0 & 0xFFFF >= 0x100 {
                    r.land_on(to.at, seed);
                }
            }
            // A walk to a place one or two blocks off.
            8..=12 => {
                let near: Vec<Place> = places
                    .iter()
                    .copied()
                    .filter(|p| {
                        let (x, y) = block_xy(p.at.cell);
                        let d = (x - here.0).abs().max((y - here.1).abs());
                        p.walkable && (1..=2).contains(&d)
                    })
                    .collect();
                if let Some(to) = (!near.is_empty())
                    .then(|| near[usize::try_from(draws.below(near.len() as u64)).expect("small")])
                {
                    r.log.push(format!(
                        "{:.2}: step {step}: walk to {:#010X}",
                        r.now(),
                        to.at.cell.0
                    ));
                    r.walk(to.at);
                    r.tally.walks += 1;
                }
                r.run(0.5, seed);
            }
            // A wait.
            _ => {
                let seconds = draws.seconds(0.5, 30.0);
                r.log
                    .push(format!("{:.2}: step {step}: wait {seconds:.1} s", r.now()));
                r.tally.waits += 1;
                r.run(seconds, seed);
            }
        }
    }
    r
}

/// The seeds the rounds run with. A failure names its seed; add it here to keep it.
const SEEDS: [u64; 8] = [1, 2, 3, 5, 8, 13, 21, 34];

/// Behaviour: world.landblock-arrival.an-object-sent-before-the-block-is-whole-waits-and-stands-on-its-statics
///
/// **Through rounds of portal trips, walks and waits of every reach, no server object stands
/// where its block's static objects are missing, the client still holds every object the server
/// counts it as having, and every one standing in the world stands where the server put it.**
/// Eight seeded rounds of sixty steps each.
#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "reads the retail dats: --features retail-dats"
)]
fn through_rounds_of_travel_every_object_stands_where_the_server_put_it_or_waits() {
    let mut all = Tally::default();
    for seed in SEEDS {
        let t = round(seed, 60).tally;
        all.trips_in_block += t.trips_in_block;
        all.trips_in_window += t.trips_in_window;
        all.trips_out_of_window += t.trips_out_of_window;
        all.walks += t.walks;
        all.waits += t.waits;
        all.held_arrivals += t.held_arrivals;
        all.late_positions += t.late_positions;
        all.creates += t.creates;
        all.creates_of_held += t.creates_of_held;
    }
    // The rounds reach every kind of step they are for.
    assert!(
        all.trips_in_block > 0
            && all.trips_in_window > 0
            && all.trips_out_of_window > 0
            && all.walks > 0
            && all.waits > 0
            && all.held_arrivals > 0
            && all.late_positions > 0
            && all.creates_of_held > 0,
        "the rounds missed a kind of step: {all:?}"
    );
}
