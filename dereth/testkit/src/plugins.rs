//! The plugin conformance driver: a plugin host over a replayed recording or a scripted world,
//! with no data file and no device.
//!
//! The spec's conformance suite (`docs/plugins/conformance/`) is a set of test plugins, each with
//! an `expect.toml` naming its scenario and what it must produce. Any host runs them through five
//! calls, and this is this client's implementation of the five:
//!
//! | call | here |
//! |---|---|
//! | load a plugin | [`PluginRun::load`] |
//! | feed a scenario | [`PluginRun::login`] then [`PluginRun::advance`] through a recording, or [`PluginRun::scripted_world`] |
//! | advance time | [`PluginRun::advance`] (frames at 30 per second) |
//! | act on a UI node | [`PluginRun::click`], [`PluginRun::set`], [`PluginRun::type_line`] for a command, and [`PluginRun::map_click`] for a press on the game's map |
//! | collect what it emitted | [`PluginRun::console`], [`PluginRun::printed`], [`PluginRun::hidden`], [`PluginRun::ui_dump`], [`PluginRun::sent`] |
//!
//! The model is the one the `cpu` tier's scenarios use: server messages go through the real
//! session, object stream, HUD model and interaction, and the host is stepped with the same
//! [`HookFrame`] the runtime hands it. What the plugins ask for goes through the interaction step
//! as the interface's own requests do, and the messages it would send are collected
//! ([`PluginRun::sent`]).
//!
//! A recording is replayed at its own pace, so a timer and a rate read the recording's clock.
//! Nothing of a run turns on how fast the machine runs it: the time a plugin takes in its VM is
//! read from a clock on which an entry takes none (`NoVmTime`), so a plugin's events never wait
//! for a later frame nor is it suspended for its share of one, and an entry may run for
//! [`UNHURRIED_BUDGET_MS`] before its VM stops it. Only the cases about that budget itself run at
//! the host's own ([`crate::conformance::BUDGET_CASES`]), and a case about how much work a plugin
//! does in one entry runs its VMs on a work clock instead ([`PluginRun::on_a_work_clock`]).
//!
//! A **scripted world** is a character with the objects a case lists and a server that answers the
//! client's requests the way a server does ([`Scripted`]): an appraisal with the object's
//! properties, a move with the item's new place, a use with its acknowledgement (and a
//! container's contents when the object is one, or a vendor's wares), a cast with its
//! acknowledgement, a sale or a purchase at a vendor with the items and pyreals changing hands, a
//! salvage with the bags it makes, and a merge with the stacks it changes.
//!
//! In a scripted world the character and the objects have places. The character's movements are
//! carried out the way the client's body would carry them out, simplified: a turn to a heading
//! turns at [`TURN_RATE`], and while the run lock is on the character runs straight ahead at
//! [`RUN_SPEED`] (walks at [`WALK_SPEED`] with the walk key, as the game's run lock does). A movement control a hook holds moves it too: forward at [`RUN_SPEED`] (at
//! [`WALK_SPEED`] with the walk key), back and sideways at [`WALK_SPEED`], turns at [`TURN_RATE`];
//! while a jump charges the character stands, and when it is let go the character leaps
//! [`leap_distance`] the way the controls held say (straight up when none). A **scripted pre-game** is an account's character list; entering the world as
//! one of them enters the scripted world as that character, unless the case says the character's
//! last session is still in the world, in which case the first attempt is refused as the server
//! refuses it (`Character_CharacterError` `0x0D`). The plugins' HTTPS requests are answered from a
//! table ([`TableNet`]), and two runs can share a bus between clients ([`LocalBus`]).
//!
//! [`TableNet`]: dereth_plugin_host::TableNet
//! [`LocalBus`]: dereth_plugin_host::LocalBus

use std::collections::VecDeque;
use std::path::Path;

use dereth_client_contract::chat::interface::ChatMessage;
use dereth_client_model::{Request, Weenie};
use dereth_client_net::client_session::testing::capture::{peer, Datagram};
use dereth_client_net::client_session::{SessionEvent, SessionState};
use dereth_client_runtime::frame_hook::{
    claim_line, outcomes_of, ExtensionCommand, HookFrame, NavKey, NavRequest, Outcome, Places,
    ScreenFacts, SessionFacts, SessionPhase, SessionRequest, StreamPlaces, WireMessage, WorldLight,
};
use dereth_client_runtime::hud::Hud;
use dereth_client_runtime::interaction::Interaction;
use dereth_client_runtime::net::ClientNetwork;
use dereth_client_runtime::objects::ObjectStream;
use dereth_client_runtime::teleport::Teleport;
use dereth_plugin_api::{HostCapability, Value};
use dereth_plugin_host::{
    HostConfig, MemoryStorage, Package, PluginHost, StaticSource, UiInput, VmClock,
};
use dereth_primitives::{LocalTime, ObjectId, Position, ServerTime};
use dereth_protocol::Message;

use crate::replay::{recorded_endpoint, records};

/// Host frames per second.
pub const FRAME_RATE: f64 = 30.0;

/// One entry of a recorded client into the world.
#[derive(Debug, Clone, Copy)]
struct Entry {
    /// When it asked to enter (`Login_SendEnterWorldRequest`, `0xF7C8`).
    asked: f64,
    /// When it entered (`Login_SendEnterWorld`, `0xF657`).
    entered: f64,
    /// As which character.
    character: ObjectId,
}

/// Each time a recorded client entered the world, in order.
fn entries(records: &[Datagram]) -> Vec<Entry> {
    use dereth_protocol::login::{LoginSendEnterWorld, LoginSendEnterWorldRequest};
    let mut out = Vec::new();
    let mut asked = None;
    for r in records.iter().filter(|r| r.c2s) {
        let Ok(packet) = dereth_transport::ParsedPacket::parse_from_client(&r.raw) else {
            continue;
        };
        for f in &packet.fragments {
            let Some((opcode, body)) = f.payload.split_at_checked(4) else {
                continue;
            };
            if opcode == LoginSendEnterWorldRequest::OPCODE.0.to_le_bytes() {
                asked = Some(r.t);
            } else if opcode == LoginSendEnterWorld::OPCODE.0.to_le_bytes() {
                let mut reader = dereth_protocol::archive::Reader::new(body);
                if let (Some(t), Ok(m)) = (asked.take(), LoginSendEnterWorld::read(&mut reader)) {
                    out.push(Entry {
                        asked: t,
                        entered: r.t,
                        character: m.character,
                    });
                }
            }
        }
    }
    out
}

/// How long one entry into a plugin's VM may run in a run before the VM stops it, in milliseconds:
/// far past what any entry of a test plugin's or a sample's takes on a machine however loaded. A
/// run is given it unless its configuration says otherwise, as the cases about the budget itself
/// do ([`crate::conformance::BUDGET_CASES`]).
pub const UNHURRIED_BUDGET_MS: f64 = 10_000.0;

/// The clock a run reads the plugins' time in their VMs from: an entry takes none, so a plugin's
/// share of a frame is never used up. The shares themselves are the plugin host's own tests'.
#[derive(Debug)]
struct NoVmTime;

impl VmClock for NoVmTime {
    fn now(&self) -> std::time::Duration {
        std::time::Duration::ZERO
    }
}

/// What each interrupt of a Lua VM takes on a run's work clock ([`PluginRun::on_a_work_clock`]):
/// a VM reads its clock once at each loop and call, so an entry's time there is the work its
/// script did, the same on any machine however fast or loaded.
pub const WORK_STEP: std::time::Duration = std::time::Duration::from_nanos(100);

/// A Lua VM's work clock: each reading is [`WORK_STEP`] past the one before.
#[derive(Debug, Default)]
struct WorkClock(std::cell::Cell<std::time::Duration>);

impl VmClock for WorkClock {
    fn now(&self) -> std::time::Duration {
        let t = self.0.get() + WORK_STEP;
        self.0.set(t);
        t
    }
}

/// The Luau engine with Dereth's bindings, each VM on a [`WorkClock`] of its own.
#[derive(Debug)]
struct WorkLuau;

impl dereth_plugin_api::engine::ScriptEngine for WorkLuau {
    fn name(&self) -> &'static str {
        "luau"
    }

    fn instantiate(
        &self,
        limits: dereth_plugin_api::Limits,
    ) -> Result<
        Box<dyn dereth_plugin_api::engine::ScriptInstance>,
        dereth_plugin_api::engine::ScriptError,
    > {
        dereth_plugin_lua::LuauInstance::with_clock(
            dereth_plugin_lua::DERETH,
            limits,
            std::rc::Rc::new(WorkClock::default()),
        )
        .map(|vm| Box::new(vm) as Box<dyn dereth_plugin_api::engine::ScriptInstance>)
        .map_err(|e| {
            dereth_plugin_api::engine::ScriptError::new(
                dereth_plugin_api::ScriptErrorKind::Runtime,
                e.to_string(),
            )
        })
    }
}

/// Fail the test when an event a run delivered, or a result an operation answered, since the last
/// check is not the shape the schema declares ([`dereth_plugin_api::checked`]).
pub use dereth_plugin_api::checked::assert_shapes;
/// An engine whose plugins' events and answers are held to the schema; every engine a run builds is
/// one of these.
pub use dereth_plugin_api::checked::Checked;

/// How long the scripted server takes to answer, in seconds.
pub const SCRIPTED_LATENCY: f64 = 0.1;

/// How long the scripted server takes to answer an attack: the swing, in seconds.
pub const SCRIPTED_SWING: f64 = 1.0;

/// How long the scripted character takes to stoop for an item in the world at peace, and as long
/// again to rise, in seconds, where the run plays pickups ([`PluginRun::with_pickup_motion`]):
/// about the character's own pickup. The server holds the character this long after the item
/// arrives, whatever the stance.
pub const SCRIPTED_PICKUP: f64 = 0.75;

/// How long the scripted character takes to stoop for an item, and to rise, in any stance but
/// peace, in seconds: longer than at peace, as the character's own pickup in the magic stance is.
pub const SCRIPTED_PICKUP_IN_STANCE: f64 = 1.3;

/// How long the scripted character's body plays a change of stance, in seconds, where the run
/// plays it ([`PluginRun::with_stance_motion`]): about the character's own change from peace to
/// the magic stance.
pub const SCRIPTED_STANCE: f64 = 0.8;

/// The scripted world's character's object id.
pub const SCRIPTED_PLAYER: u32 = 0x5000_0001;

/// `YoureTooBusy`: the server's refusal of what it cannot do while it holds the character busy.
const TOO_BUSY: u32 = 0x001D;

/// The name of the world a run reports to the host.
pub const WORLD_NAME: &str = "Conformance";

/// How fast the scripted character runs, in metres a second.
pub const RUN_SPEED: f64 = 4.0;

/// How fast the scripted character turns, in degrees a second.
pub const TURN_RATE: f64 = 180.0;

/// How fast the scripted character walks, backs up and steps sideways, in metres a second.
pub const WALK_SPEED: f64 = 1.25;

/// How far the scripted character leaps on a jump charged `charge` seconds (at most one): a
/// metre, and three more at full charge.
#[must_use]
pub fn leap_distance(charge: f64) -> f64 {
    1.0 + 3.0 * charge.clamp(0.0, 1.0)
}

/// Where the scripted character stands when a case names no place: Holtburg's first cell.
pub const START_NS: f64 = 42.2;
pub const START_EW: f64 = 33.8;

/// The scripted world's places: the character's, with its heading and run lock, and the objects'.
#[derive(Debug, Clone, Default)]
pub struct ScriptedPlaces {
    pub player: Option<Position>,
    pub objects: std::collections::BTreeMap<u32, Position>,
    pub autorun: bool,
    /// The heading the character is turning to.
    pub turning_to: Option<f64>,
    /// The movement controls a hook holds.
    pub held: std::collections::BTreeSet<NavKey>,
    /// When the jump being charged began.
    pub charging: Option<f64>,
    /// The doors that stand closed, by id: where each stands. A closed door stops the character
    /// running into it.
    pub closed_doors: std::collections::BTreeMap<u32, Position>,
    /// Those of them that are locked, by id: a journey that would go through one stops at it.
    pub locked_doors: std::collections::BTreeSet<u32>,
    /// The creatures that let nobody by, by id, with their names: a journey stops at one that
    /// stands on its only way.
    pub blockers: std::collections::BTreeMap<u32, String>,
    /// The doors that were closed and have opened, by id. As on the desktop, a door's opening
    /// makes the body the client simulates for it ethereal and leaves the state the server
    /// described as it was: the server tells it by the door's motion alone.
    pub opened_doors: std::collections::BTreeSet<u32>,
    /// The walls, each a straight stretch between two places on the ground. A wall stops the
    /// character running into it and blocks a line of sight across it.
    pub walls: Vec<(Position, Position)>,
    /// What cuts a line of sight and nothing else, each a straight stretch on the ground: the
    /// character walks across it and walking routes go straight over it, as over the edge of a
    /// ramp that hides what stands below it.
    pub screens: Vec<(Position, Position)>,
    /// The ledges, each a straight stretch on the ground and how high it stands: the character
    /// steps off one, moving across it, but no walking route takes it, and a journey that only a
    /// drop off it would carry on fails, naming the drop.
    pub ledges: Vec<(Position, Position, f64)>,
    /// The ceilings, each a level rectangle between two corners on the ground, at a height: a
    /// ray or a shot meets one, and nothing else does.
    pub ceilings: Vec<(Position, Position, f64)>,
    /// The rooms: what `nav.rooms` answers.
    pub rooms: Vec<ScriptedRoom>,
    /// The objects out of the world: held by id, but standing in no cell, so not drawn.
    pub out_of_world: std::collections::BTreeSet<u32>,
    /// The objects that are creatures: a line of sight asked to stop at creatures stops at each,
    /// within [`CREATURE_RADIUS`] of it.
    pub creatures: std::collections::BTreeSet<u32>,
    /// The landblocks the world has loaded, where it says (`None`: all of them). A line of sight
    /// with an end off them cannot be told, and a walking route to a place off them ends on them.
    pub loaded: Option<std::collections::BTreeSet<u16>>,
}

/// How near a creature's middle a line of sight asked to stop at creatures comes before it is
/// blocked, metres.
pub const CREATURE_RADIUS: f64 = 0.5;

/// The item-type bit of a creature.
const CREATURE_TYPE: u32 = dereth_rules::weenie::item_type::CREATURE;

/// How near a closed door's middle the character comes before it stops the character, metres.
pub const DOOR_RADIUS: f64 = 1.0;

/// How near a wall the character comes before it stops the character, metres.
pub const WALL_REACH: f64 = 0.4;

/// A place's ground point in metres from the world's corner.
fn flat(p: &Position) -> (f64, f64) {
    let (x, y, _) = dereth_plugin_host::places::global(p);
    (x, y)
}

/// How high a wall of the scripted world stands, from either end: `None` for one as high as
/// anything (its ends on the ground).
fn wall_top(end: &Position) -> Option<f64> {
    let top = f64::from(end.frame.origin.z);
    (top > 0.0).then_some(top)
}

/// Whether a line at height `z` where it crosses the wall ending at `end` meets it, a sphere of
/// radius `r` about it: under its top, or any height for a wall with none.
fn under_top(end: &Position, z: f64, r: f64) -> bool {
    wall_top(end).is_none_or(|top| z < top + r)
}

/// A room of the scripted world: a rectangle on the ground between two corners, its floor's
/// height, and the cell it is, where the case names one.
#[derive(Debug, Clone, PartialEq)]
pub struct ScriptedRoom {
    pub from: Position,
    pub to: Position,
    pub floor: f64,
    pub cell: Option<u32>,
}

/// The distance from the point `p` to the segment `a`–`b`, on the ground.
#[must_use]
pub fn point_segment_distance(p: (f64, f64), a: (f64, f64), b: (f64, f64)) -> f64 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let len2 = dx * dx + dy * dy;
    let t = if len2 <= f64::EPSILON {
        0.0
    } else {
        (((p.0 - a.0) * dx + (p.1 - a.1) * dy) / len2).clamp(0.0, 1.0)
    };
    let (x, y) = (a.0 + t * dx, a.1 + t * dy);
    ((p.0 - x).powi(2) + (p.1 - y).powi(2)).sqrt()
}

/// Whether the segments `a`–`b` and `c`–`d` cross, on the ground.
#[must_use]
pub fn segments_cross(a: (f64, f64), b: (f64, f64), c: (f64, f64), d: (f64, f64)) -> bool {
    let side = |p: (f64, f64), q: (f64, f64), r: (f64, f64)| {
        (q.0 - p.0) * (r.1 - p.1) - (q.1 - p.1) * (r.0 - p.0)
    };
    let (d1, d2) = (side(c, d, a), side(c, d, b));
    let (d3, d4) = (side(a, b, c), side(a, b, d));
    ((d1 > 0.0 && d2 < 0.0) || (d1 < 0.0 && d2 > 0.0))
        && ((d3 > 0.0 && d4 < 0.0) || (d3 < 0.0 && d4 > 0.0))
}

/// The distance between the segments `a`–`b` and `c`–`d`, on the ground: 0 where they cross.
#[must_use]
pub fn segment_distance(a: (f64, f64), b: (f64, f64), c: (f64, f64), d: (f64, f64)) -> f64 {
    if segments_cross(a, b, c, d) {
        return 0.0;
    }
    point_segment_distance(a, c, d)
        .min(point_segment_distance(b, c, d))
        .min(point_segment_distance(c, a, b))
        .min(point_segment_distance(d, a, b))
}

impl Places for ScriptedPlaces {
    fn player(&self) -> Option<Position> {
        self.player
    }

    fn object(&self, id: ObjectId) -> Option<Position> {
        self.objects.get(&id.0).copied()
    }

    fn out_of_world(&self, id: ObjectId) -> bool {
        self.out_of_world.contains(&id.0)
    }

    fn autorun(&self) -> bool {
        self.autorun
    }

    fn ethereal(&self, id: ObjectId) -> Option<bool> {
        if self.opened_doors.contains(&id.0) {
            Some(true)
        } else if self.closed_doors.contains_key(&id.0) {
            Some(false)
        } else {
            None
        }
    }

    fn sight(&self, from: &Position, to: &Position) -> Option<bool> {
        if !self.is_loaded(from) || !self.is_loaded(to) {
            return None;
        }
        let (a, b) = (flat(from), flat(to));
        let (za, zb) = (f64::from(from.frame.origin.z), f64::from(to.frame.origin.z));
        let walled = self
            .walls
            .iter()
            .chain(&self.screens)
            .any(|(c, d)| match wall_top(c) {
                None => segments_cross(a, b, flat(c), flat(d)),
                Some(_) => crossing_along(a, b, flat(c), flat(d))
                    .is_some_and(|t| under_top(c, za + (zb - za) * t, 0.0)),
            });
        let door = self
            .doors_between(from, to)
            .any(|(_, d)| point_segment_distance(flat(d), a, b) < DOOR_RADIUS);
        Some(!walled && !door)
    }

    fn sight_detail(
        &self,
        from: &Position,
        to: &Position,
        ask: &dereth_client_runtime::frame_hook::SightAsk,
    ) -> Option<dereth_client_runtime::frame_hook::SightSeen> {
        if !self.is_loaded(from) || !self.is_loaded(to) {
            return None;
        }
        let (a, b) = (flat(from), flat(to));
        let margin = f64::from(ask.margin);
        // How far along the line (0 to 1) it comes nearest `p`.
        let along = |p: (f64, f64)| {
            let (dx, dy) = (b.0 - a.0, b.1 - a.1);
            let len2 = (dx * dx + dy * dy).max(f64::EPSILON);
            (((p.0 - a.0) * dx + (p.1 - a.1) * dy) / len2).clamp(0.0, 1.0)
        };
        let (za, zb) = (f64::from(from.frame.origin.z), f64::from(to.frame.origin.z));
        let mut first: Option<(f64, Option<u32>)> = None;
        let mut take = |t: f64, object: Option<u32>| {
            if first.is_none_or(|(f, _)| t < f) {
                first = Some((t, object));
            }
        };
        for (wc, wd) in self.walls.iter().chain(&self.screens) {
            let (c, d) = (flat(wc), flat(wd));
            if let Some(t) = crossing_along(a, b, c, d) {
                if under_top(wc, za + (zb - za) * t, margin) {
                    take(t, None);
                }
            } else if wall_top(wc).is_some() {
                // A low wall's ends a line passes beside are under it or over it: nothing kept.
            } else if margin > 0.0 && segment_distance(a, b, c, d) < margin {
                // Past the wall's end, within the margin: blocked at its nearer end.
                let end = if point_segment_distance(c, a, b) <= point_segment_distance(d, a, b) {
                    c
                } else {
                    d
                };
                take(along(end), None);
            }
        }
        let except = |id: &u32| ask.except.contains(&ObjectId(*id));
        for (id, d) in self.doors_between(from, to) {
            let d = flat(d);
            if !except(id) && point_segment_distance(d, a, b) < DOOR_RADIUS + margin {
                take(along(d), Some(*id));
            }
        }
        if ask.creatures {
            for id in self.creatures.iter().filter(|id| !except(id)) {
                let Some(p) = self.objects.get(id).map(flat) else {
                    continue;
                };
                if point_segment_distance(p, a, b) < CREATURE_RADIUS + margin {
                    take(along(p), Some(*id));
                }
            }
        }
        let Some((t, object)) = first else {
            return Some(dereth_client_runtime::frame_hook::SightSeen {
                clear: true,
                at: None,
                object: None,
            });
        };
        let (x, y) = (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t);
        let at = {
            use dereth_plugin_host::places::{from_coords, ORIGIN, UNIT};
            from_coords(
                y / UNIT - ORIGIN,
                x / UNIT - ORIGIN,
                f64::from(from.frame.origin.z),
            )
        };
        Some(dereth_client_runtime::frame_hook::SightSeen {
            clear: false,
            at,
            object: object.map(ObjectId),
        })
    }

    fn ray(
        &self,
        from: &Position,
        to: &Position,
        radius: f32,
    ) -> Option<Option<dereth_client_runtime::frame_hook::RayHit>> {
        use dereth_client_runtime::frame_hook::{RayHit, RayWhat};
        use dereth_primitives::Vec3;
        if !self.is_loaded(from) || !self.is_loaded(to) {
            return None;
        }
        let (a, b) = (flat(from), flat(to));
        let (za, zb) = (f64::from(from.frame.origin.z), f64::from(to.frame.origin.z));
        let r = f64::from(radius);
        let back = |p: (f64, f64)| {
            let (dx, dy) = (a.0 - p.0, a.1 - p.1);
            let len = dereth_primitives::num::math::hypot(dx, dy).max(f64::EPSILON);
            #[allow(clippy::cast_possible_truncation)] // LINT-OK: a unit vector
            Vec3::new((dx / len) as f32, (dy / len) as f32, 0.0)
        };
        let along = |p: (f64, f64)| {
            let (dx, dy) = (b.0 - a.0, b.1 - a.1);
            let len2 = (dx * dx + dy * dy).max(f64::EPSILON);
            (((p.0 - a.0) * dx + (p.1 - a.1) * dy) / len2).clamp(0.0, 1.0)
        };
        let mut first: Option<(f64, RayWhat, Vec3)> = None;
        let mut take = |t: f64, what: RayWhat, normal: Vec3| {
            if first.is_none_or(|(f, ..)| t < f) {
                first = Some((t, what, normal));
            }
        };
        for (wc, wd) in self.walls.iter().chain(&self.screens) {
            let (c, d) = (flat(wc), flat(wd));
            if let Some(t) =
                crossing_along(a, b, c, d).filter(|t| under_top(wc, za + (zb - za) * t, r))
            {
                // The wall's face toward the ray's start.
                let (wx, wy) = (d.0 - c.0, d.1 - c.1);
                let len = dereth_primitives::num::math::hypot(wx, wy).max(f64::EPSILON);
                let (mut nx, mut ny) = (-wy / len, wx / len);
                if nx * (a.0 - c.0) + ny * (a.1 - c.1) < 0.0 {
                    (nx, ny) = (-nx, -ny);
                }
                #[allow(clippy::cast_possible_truncation)] // LINT-OK: a unit vector
                take(t, RayWhat::Wall, Vec3::new(nx as f32, ny as f32, 0.0));
            }
        }
        for (id, d) in self.doors_between(from, to) {
            let d = flat(d);
            if point_segment_distance(d, a, b) < DOOR_RADIUS + r {
                take(along(d), RayWhat::Object(ObjectId(*id)), back(d));
            }
        }
        if za >= 0.0 && zb < 0.0 {
            take(za / (za - zb), RayWhat::Ground, Vec3::new(0.0, 0.0, 1.0));
        }
        // A ceiling: the sphere's top meets it rising, or its bottom coming down onto it.
        for (c, d, height) in &self.ceilings {
            let (c, d) = (flat(c), flat(d));
            let inside = |t: f64| {
                let (x, y) = (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t);
                (c.0.min(d.0)..=c.0.max(d.0)).contains(&x)
                    && (c.1.min(d.1)..=c.1.max(d.1)).contains(&y)
            };
            let under = height - r;
            let over = height + r;
            if za < under && zb >= under {
                let t = (under - za) / (zb - za);
                if inside(t) {
                    take(t, RayWhat::Wall, Vec3::new(0.0, 0.0, -1.0));
                }
            } else if za > over && zb <= over {
                let t = (za - over) / (za - zb);
                if inside(t) {
                    take(t, RayWhat::Wall, Vec3::new(0.0, 0.0, 1.0));
                }
            }
        }
        let Some((t, what, normal)) = first else {
            return Some(None);
        };
        let at = Self::place_at(
            a.0 + (b.0 - a.0) * t,
            a.1 + (b.1 - a.1) * t,
            za + (zb - za) * t,
        )?;
        Some(Some(RayHit {
            at,
            what,
            normal: Some(normal),
        }))
    }

    fn walk_straight(
        &self,
        from: &Position,
        to: &Position,
    ) -> Option<dereth_client_runtime::frame_hook::WalkSeen> {
        use dereth_client_runtime::frame_hook::{WalkSeen, WalkWhy};
        if !self.is_loaded(from) || !self.is_loaded(to) {
            return None;
        }
        let (a, b) = (flat(from), flat(to));
        let len = dereth_primitives::num::math::hypot(b.0 - a.0, b.1 - a.1).max(f64::EPSILON);
        let along = |p: (f64, f64)| {
            let (dx, dy) = (b.0 - a.0, b.1 - a.1);
            (((p.0 - a.0) * dx + (p.1 - a.1) * dy) / (len * len)).clamp(0.0, 1.0)
        };
        // How far along the walk it stops: `reach` metres short of where it meets something.
        let mut first: Option<(f64, WalkWhy)> = None;
        let mut take = |t: f64, reach: f64, why: WalkWhy| {
            let t = (t - reach / len).max(0.0);
            if first.is_none_or(|(f, _)| t < f) {
                first = Some((t, why));
            }
        };
        for (c, d) in &self.walls {
            let (c, d) = (flat(c), flat(d));
            if let Some(t) = crossing_along(a, b, c, d) {
                take(t, WALL_REACH, WalkWhy::Wall);
            } else if point_segment_distance(b, c, d) < WALL_REACH {
                take(
                    1.0,
                    WALL_REACH - point_segment_distance(b, c, d),
                    WalkWhy::Wall,
                );
            }
        }
        for (id, d) in self.doors_between(from, to) {
            let d = flat(d);
            let gap = point_segment_distance(d, a, b);
            if gap < DOOR_RADIUS {
                let back = (DOOR_RADIUS * DOOR_RADIUS - gap * gap).sqrt();
                take(along(d), back, WalkWhy::Object(ObjectId(*id)));
            }
        }
        for (c, d, _) in &self.ledges {
            if let Some(t) = crossing_along(a, b, flat(c), flat(d)) {
                take(t, 0.0, WalkWhy::Drop);
            }
        }
        Some(match first {
            None => WalkSeen {
                clear: true,
                stop: None,
                why: None,
            },
            Some((t, why)) => WalkSeen {
                clear: false,
                stop: Self::place_at(
                    a.0 + (b.0 - a.0) * t,
                    a.1 + (b.1 - a.1) * t,
                    f64::from(from.frame.origin.z),
                ),
                why: Some(why),
            },
        })
    }

    fn stand(&self, at: &Position, within: f32) -> Option<Option<Position>> {
        if !self.is_loaded(at) {
            return None;
        }
        let p = flat(at);
        if self.clear_to_stand(p, at) {
            return Some(Self::place_at(p.0, p.1, 0.0));
        }
        let within = f64::from(within);
        let mut r = 0.1;
        while r <= within + 1e-9 {
            for k in 0..32_u8 {
                let (sin, cos) = dereth_primitives::num::math::sin_cos(
                    f64::from(k) * std::f64::consts::TAU / 32.0,
                );
                let q = (p.0 + r * sin, p.1 + r * cos);
                if self.clear_to_stand(q, at) {
                    return Some(Self::place_at(q.0, q.1, 0.0));
                }
            }
            r += 0.1;
        }
        Some(None)
    }
}

impl ScriptedPlaces {
    /// A door in a stacked corridor only blocks paths on its own floor.
    pub(crate) fn doors_between(
        &self,
        from: &Position,
        to: &Position,
    ) -> impl Iterator<Item = (&u32, &Position)> {
        let (a, b) = (from.frame.origin.z, to.frame.origin.z);
        self.closed_doors.iter().filter(move |(_, d)| {
            let z = d.frame.origin.z;
            z >= a.min(b) - 2.0 && z <= a.max(b) + 2.0
        })
    }

    /// The outdoor place at the point `(x, y)` (metres from the world's corner), at height `z`.
    fn place_at(x: f64, y: f64, z: f64) -> Option<Position> {
        use dereth_plugin_host::places::{from_coords, ORIGIN, UNIT};
        from_coords(y / UNIT - ORIGIN, x / UNIT - ORIGIN, z)
    }

    /// Whether a body can stand at the ground point `p`: clear of every wall's reach and every
    /// closed door's.
    fn clear_to_stand(&self, p: (f64, f64), at: &Position) -> bool {
        self.walls
            .iter()
            .all(|(c, d)| point_segment_distance(p, flat(c), flat(d)) >= WALL_REACH)
            && self.doors_between(at, at).all(|(_, d)| {
                ((flat(d).0 - p.0).powi(2) + (flat(d).1 - p.1).powi(2)).sqrt() >= DOOR_RADIUS
            })
    }
}

/// How far along `a`–`b` (0 to 1) it crosses `c`–`d`, on the ground; `None` where it does not.
#[must_use]
pub fn crossing_along(a: (f64, f64), b: (f64, f64), c: (f64, f64), d: (f64, f64)) -> Option<f64> {
    let (r, s) = ((b.0 - a.0, b.1 - a.1), (d.0 - c.0, d.1 - c.1));
    let den = r.0 * s.1 - r.1 * s.0;
    if den.abs() <= f64::EPSILON {
        return None;
    }
    let (qx, qy) = (c.0 - a.0, c.1 - a.1);
    let t = (qx * s.1 - qy * s.0) / den;
    let u = (qx * r.1 - qy * r.0) / den;
    ((0.0..=1.0).contains(&t) && (0.0..=1.0).contains(&u)).then_some(t)
}

impl ScriptedPlaces {
    /// Whether `p` stands on a landblock the world has loaded.
    #[must_use]
    pub fn is_loaded(&self, p: &Position) -> bool {
        #[allow(clippy::cast_possible_truncation)] // LINT-OK: a cell id's top half is its landblock
        let block = (p.cell.0 >> 16) as u16;
        self.loaded.as_ref().is_none_or(|l| l.contains(&block))
    }

    /// Whether a wall stops a move on the ground from `a` to `b` (metres from the world's corner):
    /// the move crosses it, or ends within [`WALL_REACH`] of it.
    fn walled(&self, a: (f64, f64), b: (f64, f64)) -> bool {
        self.walls.iter().any(|(c, d)| {
            let (c, d) = (flat(c), flat(d));
            segments_cross(a, b, c, d) || point_segment_distance(b, c, d) < WALL_REACH
        })
    }

    /// Whether a closed door stands at the global place `(gx, gy)` (metres), within
    /// [`DOOR_RADIUS`] of its middle.
    fn door_at(&self, gx: f64, gy: f64, at: &Position) -> bool {
        self.doors_between(at, at).any(|(_, d)| {
            let (dx, dy, _) = dereth_plugin_host::places::global(d);
            ((dx - gx).powi(2) + (dy - gy).powi(2)).sqrt() < DOOR_RADIUS
        })
    }

    /// Move the character `d` metres toward `bearing` degrees clockwise from north, keeping its
    /// heading; a closed door in the way stops it.
    fn shift(&mut self, bearing: f64, d: f64) {
        let Some(p) = self.player.as_ref() else {
            return;
        };
        let h = bearing.to_radians();
        let (gx, gy, z) = dereth_plugin_host::places::global(p);
        let from = flat(p);
        let (gx, gy) = (
            gx + dereth_primitives::num::math::sin(h) * d,
            gy + dereth_primitives::num::math::cos(h) * d,
        );
        if self.door_at(gx, gy, p) || self.walled(from, (gx, gy)) {
            return;
        }
        let Some(p) = self.player.as_mut() else {
            return;
        };
        // A step indoors stays in the current cell's frame. Only a scripted placement
        // changes the room or floor. Converting to map coordinates would put it outside.
        if !dereth_plugin_host::places::outdoors(p.cell) {
            #[allow(clippy::cast_possible_truncation)]
            {
                p.frame.origin.x += (gx - from.0) as f32;
                p.frame.origin.y += (gy - from.1) as f32;
            }
            return;
        }
        let ns = gy / dereth_plugin_host::places::UNIT - dereth_plugin_host::places::ORIGIN;
        let ew = gx / dereth_plugin_host::places::UNIT - dereth_plugin_host::places::ORIGIN;
        if let Some(mut moved) = dereth_plugin_host::places::from_coords(ns, ew, z) {
            moved.frame.rotation = p.frame.rotation;
            *p = moved;
        }
    }

    /// The way the held controls move the character, as a bearing off its heading, and the pace
    /// they move it at; `None` when they move it nowhere. Forward or backward with a strafe held
    /// beside it goes between the two, a diagonal, at the forward or backward pace.
    fn held_way(&self) -> Option<(f64, f64)> {
        let walk = self.held.contains(&NavKey::Walk);
        let side: Option<f64> = if self.held.contains(&NavKey::StrafeRight) {
            Some(90.0)
        } else if self.held.contains(&NavKey::StrafeLeft) {
            Some(-90.0)
        } else {
            None
        };
        // Forward (and how fast), or backward.
        let along: Option<(bool, f64)> = if self.held.contains(&NavKey::Forward) {
            Some((true, if walk { WALK_SPEED } else { RUN_SPEED }))
        } else if self.held.contains(&NavKey::Backward) {
            Some((false, WALK_SPEED))
        } else {
            None
        };
        match (along, side) {
            // Halfway between: forward and right is 45°, backward and right 135°.
            (Some((true, pace)), Some(s)) => Some(((s / 2.0).rem_euclid(360.0), pace)),
            (Some((false, pace)), Some(s)) => Some((180.0 - s / 2.0, pace)),
            (Some((true, pace)), None) => Some((0.0, pace)),
            (Some((false, pace)), None) => Some((180.0, pace)),
            (None, Some(s)) => Some((s.rem_euclid(360.0), WALK_SPEED)),
            (None, None) => None,
        }
    }

    /// A control pressed or let go at `now`: the answer names a leap, when the jump was let go.
    fn hold(&mut self, key: NavKey, down: bool, now: f64) -> Option<String> {
        if key == NavKey::Jump {
            if down {
                self.charging.get_or_insert(now);
                return None;
            }
            let charge = (now - self.charging.take()?).clamp(0.0, 1.0);
            let heading = self
                .player
                .as_ref()
                .map(dereth_plugin_host::places::heading)?;
            return Some(match self.held_way() {
                Some((off, _)) => {
                    self.shift(heading + off, leap_distance(charge));
                    let ways: Vec<&str> = [
                        NavKey::Forward,
                        NavKey::Backward,
                        NavKey::StrafeLeft,
                        NavKey::StrafeRight,
                    ]
                    .into_iter()
                    .filter(|k| self.held.contains(k))
                    .map(nav_key_name)
                    .collect();
                    let way = if ways.is_empty() {
                        "up".to_owned()
                    } else {
                        ways.join(" ")
                    };
                    format!("leap {charge:.1} s {way}")
                }
                None => format!("leap {charge:.1} s up"),
            });
        }
        if down {
            self.held.insert(key);
        } else {
            self.held.remove(&key);
        }
        None
    }

    /// Carry the character's movement on by `dt` seconds.
    fn walk(&mut self, dt: f64) {
        if self.charging.is_none() {
            let turn = if self.held.contains(&NavKey::TurnRight) {
                TURN_RATE
            } else if self.held.contains(&NavKey::TurnLeft) {
                -TURN_RATE
            } else {
                0.0
            };
            if let Some(p) = self.player.as_mut() {
                if turn != 0.0 {
                    let h = dereth_plugin_host::places::heading(p) + turn * dt;
                    #[allow(clippy::cast_possible_truncation)]
                    dereth_primitives::frame::set_heading(&mut p.frame, h.rem_euclid(360.0) as f32);
                }
            }
            if let Some((off, pace)) = self.held_way() {
                if let Some(h) = self
                    .player
                    .as_ref()
                    .map(dereth_plugin_host::places::heading)
                {
                    self.shift(h + off, pace * dt);
                }
            }
        }
        let Some(p) = self.player.as_mut() else {
            return;
        };
        if let Some(to) = self.turning_to {
            let h = dereth_plugin_host::places::heading(p);
            let turn = dereth_plugin_host::places::turn(h, to);
            let step = TURN_RATE * dt;
            let next = if turn.abs() <= step {
                self.turning_to = None;
                to
            } else {
                h + step.copysign(turn)
            };
            #[allow(clippy::cast_possible_truncation)]
            dereth_primitives::frame::set_heading(&mut p.frame, next.rem_euclid(360.0) as f32);
        }
        if self.autorun {
            let heading = dereth_plugin_host::places::heading(p);
            let pace = if self.held.contains(&NavKey::Walk) {
                WALK_SPEED
            } else {
                RUN_SPEED
            };
            self.shift(heading, pace * dt);
        }
    }
}

/// A movement control's name in a run's list of moves.
#[must_use]
pub const fn nav_key_name(key: NavKey) -> &'static str {
    match key {
        NavKey::Forward => "forward",
        NavKey::Backward => "backward",
        NavKey::StrafeLeft => "strafe_left",
        NavKey::StrafeRight => "strafe_right",
        NavKey::TurnLeft => "turn_left",
        NavKey::TurnRight => "turn_right",
        NavKey::Walk => "walk",
        NavKey::Jump => "jump",
    }
}

/// A scripted pre-game: the account's characters, and those whose last session is still in the
/// world (the first entry of each is refused).
#[derive(Debug, Clone, Default)]
pub struct ScriptedPregame {
    pub characters: Vec<(u32, String)>,
    pub still_in_world: Vec<String>,
    /// The scripted world's objects, entered with whichever character logs on.
    pub objects: Vec<ScriptedObject>,
}

/// One object of a scripted world.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ScriptedObject {
    pub id: u32,
    pub name: String,
    /// The item-type bits.
    pub obj_type: u32,
    /// The public description's flags (a corpse, a player, …).
    pub bitfield: u32,
    /// The container it is in (the player's id for the main pack), or none (on the ground).
    pub container: Option<u32>,
    pub value: u32,
    pub stack: Option<u16>,
    /// The icon effects (1: magical).
    pub effects: Option<u32>,
    /// Its icon, as its public description gives it; none: 0.
    pub icon: Option<u32>,
    /// What an appraisal tells: integer properties and spells.
    pub ints: Vec<(u32, i32)>,
    pub spells: Vec<u32>,
    /// ... and the other property tables an appraisal carries.
    pub int64s: Vec<(u32, i64)>,
    pub floats: Vec<(u32, f64)>,
    pub strings: Vec<(u32, String)>,
    pub bools: Vec<(u32, bool)>,
    pub dids: Vec<(u32, u32)>,
    /// A creature's health, `(current, max)`, which its appraisal tells.
    pub health: Option<(u32, u32)>,
    /// Armor reported by a creature's appraisal, from head to foot.
    pub armor_levels: Option<[i32; 9]>,
    /// Where it stands, for an object on the ground: map coordinates `(ns, ew)`.
    pub place: Option<(f64, f64)>,
    /// Where it may be worn or wielded (the equip mask), for an item a wield can take up.
    pub locations: Option<u32>,
    /// Worn or wielded by the scripted character from the start.
    pub worn: bool,
    /// A door: closed until it is used, then open, unless it is locked.
    pub door: Option<ScriptedDoor>,
    /// A creature that lets nobody by.
    pub blocks: bool,
    /// The most one stack of it holds, for an item that stacks.
    pub max_stack: Option<u16>,
    /// Its material (what it salvages into; a salvage bag's material).
    pub material: Option<u32>,
    /// Its workmanship (a salvage bag's: the average of what went into it).
    pub workmanship: Option<f32>,
    /// Its uses left (a salvage bag's units).
    pub structure: Option<u16>,
    /// The spell it casts when used (a wand's, a food's).
    pub spell_id: Option<u16>,
    /// How it is used (where it must be, and what it may be used on).
    pub useability: Option<u32>,
    /// The item types it may be used on (a wand's spell on a creature, a lockpick on a door).
    pub target_type: Option<u32>,
    /// A vendor: used, it shows its wares, the objects in it.
    pub vendor: Option<ScriptedVendor>,
    /// How many a vendor has of it, for an object a vendor sells; none: without end.
    pub stock: Option<i32>,
    /// Used on with an item, it is remade as the server remakes a training weapon an oil is poured
    /// on: it and the item used are gone, and a new item of this name comes into the pack.
    pub remade_as: Option<String>,
}

/// A vendor of the scripted world: used, it shows its wares (the objects in it, each sold at its
/// A contract of the scripted world's contract table, as the game's data holds one: its text, who
/// starts and ends it and where they stand, where the quest takes place, and whether it can be done
/// again and has a timer of its own.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ScriptedContract {
    pub id: u32,
    pub name: String,
    pub description: String,
    /// A step's words, `%d` the step.
    pub progress: String,
    pub start: String,
    pub finish: String,
    pub start_at: Option<dereth_primitives::Position>,
    pub finish_at: Option<dereth_primitives::Position>,
    pub area_at: Option<dereth_primitives::Position>,
    pub repeats: bool,
    pub timed: bool,
}

/// What the scripted server sends of a contract the character holds: its stage and the seconds
/// left on its own timer and before it can be done again (none running when absent), or that it
/// is taken away.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct ScriptedTracker {
    pub id: u32,
    pub stage: u32,
    pub done_in: Option<f64>,
    pub repeats_in: Option<f64>,
    pub remove: bool,
}

/// What a server sends for a timer that is not running: the least time span, in seconds.
pub const NO_CONTRACT_TIMER: f64 = -922_337_203_685.477_6;

impl ScriptedTracker {
    fn wire(self) -> dereth_protocol::social::ContractTracker {
        dereth_protocol::social::ContractTracker {
            version: 0,
            contract_id: self.id,
            contract_stage: self.stage,
            time_when_done: self.done_in.unwrap_or(NO_CONTRACT_TIMER),
            time_when_repeats: self.repeats_in.unwrap_or(NO_CONTRACT_TIMER),
        }
    }

    /// The server's message carrying this one contract.
    fn event(self) -> SessionEvent {
        ui_event(&dereth_protocol::social::SocialSendClientContractTracker {
            tracker: self.wire(),
            delete_contract: i32::from(self.remove),
            set_as_display_contract: 0,
        })
    }
}

/// The scripted world's contracts as the game's contract table holds them.
fn contract_table(contracts: &[ScriptedContract]) -> dereth_assets::tables::ContractTable {
    // No place is a zero cell, as the game's data writes one.
    let place = |p: Option<dereth_primitives::Position>| {
        p.unwrap_or_else(|| {
            dereth_primitives::Position::new(
                dereth_primitives::CellId(0),
                dereth_primitives::Frame::new(
                    dereth_primitives::Vec3::new(0.0, 0.0, 0.0),
                    dereth_primitives::Quat::IDENTITY,
                ),
            )
        })
    };
    dereth_assets::tables::ContractTable {
        id: dereth_primitives::DataId(0x0E00_001D),
        buckets: 64,
        contracts: contracts
            .iter()
            .map(|c| {
                let flag = |on: bool, what: &str| {
                    if on {
                        format!("{}_{what}", c.id)
                    } else {
                        String::new()
                    }
                };
                (
                    c.id,
                    dereth_assets::tables::Contract {
                        version: 0,
                        contract_id: c.id,
                        strings: [
                            c.name.clone(),
                            c.description.clone(),
                            c.progress.clone(),
                            c.start.clone(),
                            c.finish.clone(),
                            String::new(),
                            format!("{}_started", c.id),
                            format!("{}_finished", c.id),
                            String::new(),
                            flag(c.timed, "timer"),
                            flag(c.repeats, "repeat"),
                        ],
                        location_npc_start: place(c.start_at),
                        location_npc_end: place(c.finish_at),
                        location_quest_area: place(c.area_at),
                    },
                )
            })
            .collect(),
    }
}

/// How the scripted server answers a command it does not have.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum UnknownCommands {
    /// With a line naming it (`Unknown command: <name>`), as the reference servers do.
    Named,
    /// With a line that does not name it (`Unknown command!`).
    Bare,
    /// Not at all: the scripted server's way unless a run says otherwise.
    #[default]
    Silent,
}

/// How the scripted server answers `@myquests`: each line, and the seconds between two lines.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct QuestListAnswer {
    pub lines: Vec<String>,
    pub gap: f64,
}

/// A vendor: used, it shows its stock (the objects whose container it is, each priced at its
/// value times its rate, without end unless the object gives its stock), and it buys what its item
/// types cover, paying the item's value.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ScriptedVendor {
    /// The item types it buys.
    pub buys: u32,
    /// What it charges, as a multiple of an item's value (1 unless given).
    pub sell_rate: Option<f32>,
    /// What it pays, as a multiple of an item's value, as its profile tells (1 unless given).
    pub buy_rate: Option<f32>,
    /// The item it takes as payment instead of pyreals: its name and its kind number. What the
    /// player holds of it is the stacks of that name in the pack.
    pub currency: Option<(String, u32)>,
}

/// A salvage bag holds at most this many units.
const BAG_UNITS: u16 = 100;

/// The player's integer property of the pyreals it carries.
const COIN_VALUE: u32 = 20;

/// A door of the scripted world: it stands closed, and stops the character running into it, until
/// it is used; then it opens, unless it is locked, when it stays closed.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ScriptedDoor {
    pub locked: bool,
}

/// The public description's door flag.
const DOOR_FLAG: u32 = 0x0000_1000;

/// The integer property of a lock's resistance to picking, which a door's appraisal tells.
const RESIST_LOCKPICK: u32 = 173;

/// The scripted server: the world's objects, as it answers for them.
#[derive(Debug, Clone, Default)]
pub struct Scripted {
    pub player: u32,
    pub objects: Vec<ScriptedObject>,
}

impl Scripted {
    fn object(&self, id: ObjectId) -> Option<&ScriptedObject> {
        self.objects.iter().find(|o| o.id == id.0)
    }

    /// How many of the item named `name` the character holds: its stacks in the pack.
    fn held(&self, name: &str) -> i32 {
        self.objects
            .iter()
            .filter(|o| o.container == Some(self.player) && o.name == name)
            .map(|o| i32::from(o.stack.unwrap_or(1)))
            .sum()
    }

    /// A vendor's wares (`Vendor_VendorInfo`, `0x0062`): the objects in it, each sold without
    /// end, and what it buys. Sent when the vendor is used, and again after each sale or purchase.
    ///
    /// With a currency, it tells what the character holds of it plus `spent`, what the purchase it
    /// answers just cost, as ACE does (the client takes that purchase off itself).
    fn vendor_info(
        &self,
        vendor: ObjectId,
        v: &ScriptedVendor,
        spent: i32,
    ) -> dereth_protocol::trade::VendorInfo {
        use dereth_protocol::trade::{ItemProfile, VendorInfo, VendorProfile};
        let (trade_id, trade_num, trade_name) = v
            .currency
            .as_ref()
            .map_or((0, 0, String::new()), |(name, wcid)| {
                (*wcid, self.held(name) + spent, name.clone())
            });
        VendorInfo {
            merchant_id: vendor,
            profile: VendorProfile {
                item_types: v.buys,
                min_value: 0,
                max_value: -1,
                magic: 1,
                buy_price: v.buy_rate.unwrap_or(1.0),
                sell_price: v.sell_rate.unwrap_or(1.0),
                trade_id,
                trade_num,
                trade_name,
            },
            items: self
                .objects
                .iter()
                .filter(|o| o.container == Some(vendor.0))
                .map(|o| ItemProfile {
                    amount: o.stock.unwrap_or(-1),
                    iid: ObjectId(o.id),
                    pwd: Some(stock_pwd(o)),
                })
                .collect(),
        }
    }

    /// The server's answer to one request the client sent.
    fn answer(&self, r: &Request) -> Vec<SessionEvent> {
        use dereth_protocol::objects::{
            ItemOnViewContents, ItemServerSaysContainId, ItemSetAppraiseInfo, ItemUseDone,
        };
        use dereth_protocol::types::{AppraisalProfile, ContentProfile, PropertyTables};
        match r {
            Request::Appraise(m) => {
                let Some(o) = self.object(m.target) else {
                    return Vec::new();
                };
                use dereth_protocol::types::appraisal::flags as af;
                fn table<V: Clone>(
                    entries: &[(u32, V)],
                    flag: u32,
                    flags: &mut u32,
                ) -> Option<dereth_protocol::archive::PackedHash<u32, V>> {
                    (!entries.is_empty()).then(|| {
                        *flags |= flag;
                        dereth_protocol::archive::PackedHash {
                            table_size: 64,
                            entries: entries.to_vec(),
                        }
                    })
                }
                let mut flags = af::INT | af::SPELL_BOOK;
                let bools: Vec<(u32, i32)> =
                    o.bools.iter().map(|(k, b)| (*k, i32::from(*b))).collect();
                let tables = PropertyTables {
                    ints: Some(dereth_protocol::archive::PackedHash {
                        table_size: 64,
                        entries: o.ints.clone(),
                    }),
                    int64s: table(&o.int64s, af::INT64, &mut flags),
                    floats: table(&o.floats, af::FLOAT, &mut flags),
                    strings: table(&o.strings, af::STRING, &mut flags),
                    bools: table(&bools, af::BOOL, &mut flags),
                    dids: table(&o.dids, af::DID, &mut flags),
                    ..PropertyTables::default()
                };
                let creature_profile = o.health.map(|(health, max_health)| {
                    flags |= af::CREATURE_PROFILE;
                    dereth_protocol::types::appraisal::CreatureAppraisalProfile {
                        health,
                        max_health,
                        ..Default::default()
                    }
                });
                let base_armor = o.armor_levels.map(|values| {
                    flags |= af::BASE_ARMOR;
                    values.map(i32::cast_unsigned)
                });
                let profile = AppraisalProfile {
                    flags,
                    base_armor,
                    success_flag: 1,
                    spell_book: Some(o.spells.clone()),
                    tables,
                    creature_profile,
                    ..AppraisalProfile::default()
                };
                vec![ui_event(&ItemSetAppraiseInfo {
                    object: m.target,
                    profile,
                })]
            }
            Request::PutItemInContainer(m) => vec![ui_event(&ItemServerSaysContainId {
                item: m.item,
                container: m.container,
                slot: m.slot,
                container_properties: 0,
            })],
            // A gift to someone the world does not hold is refused, as a server refuses it: it says
            // the target is not found and that the item's move failed, and the item stays.
            Request::GiveObjectRequest(m)
                if m.target.0 != self.player && self.object(m.target).is_none() =>
            {
                vec![
                    ui_event(&dereth_protocol::comms::CommunicationTransientString {
                        text: "Target not found!".into(),
                    }),
                    ui_event(
                        &dereth_protocol::objects::CharacterServerSaysAttemptFailed {
                            object: m.item,
                            reason: 0,
                        },
                    ),
                ]
            }
            // A gift is taken: it goes into whoever it was given to.
            Request::GiveObjectRequest(m) => vec![ui_event(&ItemServerSaysContainId {
                item: m.item,
                container: m.target,
                slot: 0,
                container_properties: 0,
            })],
            Request::UseEvent(m) => {
                let mut out = Vec::new();
                if let Some(v) = self.object(m.object).and_then(|o| o.vendor.as_ref()) {
                    out.push(ui_event(&self.vendor_info(m.object, v, 0)));
                } else if self
                    .object(m.object)
                    .is_some_and(|o| o.obj_type & dereth_rules::weenie::item_type::CONTAINER != 0)
                {
                    let contents = self
                        .objects
                        .iter()
                        .filter(|o| o.container == Some(m.object.0))
                        .map(|o| ContentProfile {
                            iid: ObjectId(o.id),
                            container_properties: 0,
                        })
                        .collect();
                    out.push(ui_event(&ItemOnViewContents {
                        container: m.object,
                        contents,
                    }));
                }
                out.push(ui_event(&ItemUseDone { failure_type: 0 }));
                out
            }
            Request::CastUntargetedSpell(_)
            | Request::CastTargetedSpell(_)
            | Request::UseWithTargetEvent(_) => {
                vec![ui_event(&ItemUseDone { failure_type: 0 })]
            }
            // A wield is answered with the item worn where it was asked to go.
            Request::GetAndWieldItem(m) => {
                vec![ui_event(&dereth_protocol::objects::ItemWearItem {
                    item: m.item,
                    slot: m.slot,
                })]
            }
            _ => Vec::new(),
        }
    }
}

/// The scripted spell table: a few self buffs, a buff for another, a self heal, Revitalize and
/// Stamina to Mana, a debuff and a bolt by id and name, so that casting can be tested with no game
/// data. A heal, a restoring spell or a debuff is a Life spell, the bolt War, the rest Creature;
/// the debuff, the bolt and Strength Other I are cast on another, the rest on the caster. Every
/// spell but the debuff and the bolt is beneficial. Each is its own category but Might of the
/// Lugians, Strength Self's level 7 (its category and the shape of its description); each "… I"
/// is level 1.
pub const SCRIPTED_SPELLS: &[(u32, &str)] = &[
    (2, "Strength Other I"),
    (1, "Strength Self I"),
    (15, "Heal Self I"),
    (1133, "Armor Self I"),
    (2215, "Blade Protection Self I"),
    (23, "Imperil Other I"),
    (27, "Flame Bolt I"),
    (1177, "Revitalize Self I"),
    (1676, "Stamina to Mana Self I"),
    (2087, "Might of the Lugians"),
];

/// [`SCRIPTED_SPELLS`] as a spell table, with no components.
#[must_use]
pub fn scripted_spell_table() -> dereth_assets::tables::SpellTable {
    let spells = SCRIPTED_SPELLS
        .iter()
        .map(|(id, name)| {
            (
                *id,
                dereth_assets::tables::SpellBase {
                    name: (*name).to_owned(),
                    description: match *id {
                        1 => "Increases the caster's Strength by 10 points.".to_owned(),
                        2087 => "Increases the caster's Strength by 40 points.".to_owned(),
                        _ => String::new(),
                    },
                    school: if name.starts_with("Flame") {
                        1
                    } else if ["Heal", "Imperil", "Revitalize", "Stamina to"]
                        .iter()
                        .any(|p| name.starts_with(p))
                    {
                        2
                    } else {
                        4
                    },
                    // Each spell its own icon, so that a plugin can tell which it was given.
                    icon: 0x0600_0000 | *id,
                    // Each spell its own category (family), as no two scripted spells are of one.
                    category: if *id == 2087 { 1 } else { *id },
                    bitfield: if name.starts_with("Imperil") || name.starts_with("Flame") {
                        0
                    } else if name.ends_with("Other I") {
                        dereth_client_model::magic::spell_index::BENEFICIAL
                    } else {
                        dereth_client_model::magic::spell_index::SELF_TARGETED
                            | dereth_client_model::magic::spell_index::BENEFICIAL
                    },
                    base_mana: 10,
                    base_range_constant: 0.0,
                    base_range_mod: 0.0,
                    // Might of the Lugians, the strength buff's level 7, takes a skill of 300.
                    power: if *id == 2087 { 300 } else { 1 },
                    spell_economy_mod: 1.0,
                    formula_version: 1,
                    component_loss: 0.0,
                    meta_spell_type: 1,
                    meta_spell_id: *id,
                    duration: Some((1800.0, 0.0, 0.0)),
                    portal_lifetime: None,
                    // The power component: level 1, or level 7 for Might of the Lugians.
                    raw_comps: [if *id == 2087 { 0x70 } else { 1 }, 0, 0, 0, 0, 0, 0, 0],
                    comp_key: 0,
                    comps: Vec::new(),
                    caster_effect: 0,
                    target_effect: 0,
                    fizzle_effect: 0,
                    recovery_interval: 0.0,
                    recovery_amount: 0.0,
                    display_order: 0,
                    non_component_target_type: 0,
                    mana_mod: 0,
                },
            )
        })
        .collect();
    dereth_assets::tables::SpellTable {
        id: dereth_primitives::DataId(0x0E00_000E),
        spell_buckets: 0,
        spells,
        spellset_bucket_index: 0,
        spellsets: std::collections::BTreeMap::new(),
        spellset_order: Vec::new(),
    }
}

/// A message on the ordered event queue, as the session delivers it.
/// The session's events for one received message, as the raw message feed carries it (its type
/// first, an ordered game event's header kept): what the session told when the message arrived.
#[must_use]
pub fn received_events(blob: &[u8]) -> Vec<SessionEvent> {
    use dereth_primitives::NetQueue;
    let Some((recipient, op, body)) = dereth_plugin_host::snapshot::split(blob) else {
        return Vec::new();
    };
    let whole = &blob[blob.len() - body.len() - 4..];
    let mut out = Vec::new();
    if recipient != 0 {
        let stamp = u32::from_le_bytes([blob[8], blob[9], blob[10], blob[11]]);
        out.push(SessionEvent::OrderedEnvelope {
            iid: ObjectId(recipient),
            stamp,
        });
    }
    let opcode = dereth_protocol::Opcode(op);
    match op {
        0x0013 => {
            if let Ok(d) = dereth_protocol::read_body(body) {
                out.push(SessionEvent::PlayerDescription(Box::new(d)));
            }
        }
        0xF746 => {
            if let Some(id) = body.get(..4) {
                out.push(SessionEvent::PlayerCreated(ObjectId(u32::from_le_bytes([
                    id[0], id[1], id[2], id[3],
                ]))));
            }
        }
        _ if opcode.info().and_then(|i| i.recv_queue) == Some(NetQueue::WorldObjects) => {
            out.push(SessionEvent::WorldObject {
                opcode,
                body: body.to_vec(),
            });
        }
        _ => out.push(SessionEvent::UiEvent {
            opcode,
            blob: whole.to_vec(),
        }),
    }
    out
}

pub fn ui_event<M: Message>(m: &M) -> SessionEvent {
    let mut w = dereth_protocol::archive::Writer::new();
    w.u32(M::OPCODE.0);
    m.write(&mut w).expect("the message encodes");
    SessionEvent::UiEvent {
        opcode: M::OPCODE,
        blob: w.into_inner(),
    }
}

/// The game's skill and experience tables for a scripted character's trainable skills: each priced
/// in credits, and one rank of everything costing ten experience.
fn trainable_skill_tables(hud: &mut Hud, skills: &[(u32, String, i32)]) {
    use dereth_assets::tables::{SkillBase, SkillFormula, SkillTable, XpTable};
    let table = hud.skill_table.get_or_insert_with(|| SkillTable {
        id: dereth_primitives::DataId(0x0E00_0004),
        buckets: 0,
        skills: std::collections::BTreeMap::new(),
        order: Vec::new(),
    });
    for (id, name, credits) in skills {
        table.skills.insert(
            *id,
            SkillBase {
                description: String::new(),
                name: name.clone(),
                icon: 0,
                trained_cost: *credits,
                specialized_cost: *credits,
                category: 1,
                chargen_use: 0,
                min_level: 1,
                formula: SkillFormula {
                    w: 0,
                    x: 0,
                    y: 0,
                    z: 1,
                    attr1: 0,
                    attr2: 0,
                },
                upper_bound: 0.0,
                lower_bound: 0.0,
                learn_mod: 1.0,
            },
        );
    }
    hud.xp_table.get_or_insert_with(|| XpTable {
        id: dereth_primitives::DataId(0x0E00_0018),
        attribute_xp: vec![0, 10],
        vital_xp: vec![0, 10],
        trained_xp: vec![0, 10],
        specialized_xp: vec![0, 10],
        level_xp: vec![0, 10],
        level_credits: vec![0, 0],
    });
}

/// A request the client sent, as a line: the message's name and its fields.
#[must_use]
pub fn intent_text(r: &Request) -> String {
    match r {
        Request::Appraise(m) => format!("appraise {:#x}", m.target.0),
        Request::PutItemInContainer(m) => format!(
            "put_item_in_container {:#x} {:#x} {}",
            m.item.0, m.container.0, m.slot
        ),
        Request::UseEvent(m) => format!("use {:#x}", m.object.0),
        Request::GiveObjectRequest(m) => {
            format!("give {:#x} {:#x} {}", m.item.0, m.target.0, m.amount)
        }
        Request::UseWithTargetEvent(m) => {
            format!("use_with_target {:#x} {:#x}", m.object.0, m.target.0)
        }
        Request::GetAndWieldItem(m) => format!("wield {:#x} {:#x}", m.item.0, m.slot),
        Request::CastUntargetedSpell(m) => format!("cast {}", m.spell_id),
        Request::CastTargetedSpell(m) => format!("cast {} {:#x}", m.spell_id, m.target.0),
        Request::TargetedMeleeAttack(m) => format!("melee_attack {:#x}", m.target.0),
        Request::TargetedMissileAttack(m) => format!("missile_attack {:#x}", m.target.0),
        Request::VendorSell(m) => format!(
            "vendor_sell {:#x} {}",
            m.vendor_id.0,
            m.items
                .iter()
                .map(|i| format!("{:#x}", i.iid.0))
                .collect::<Vec<_>>()
                .join(" ")
        ),
        Request::VendorBuy(m) => format!(
            "vendor_buy {:#x} {}",
            m.vendor_id.0,
            m.items
                .iter()
                .map(|i| format!("{:#x}x{}", i.iid.0, i.amount))
                .collect::<Vec<_>>()
                .join(" ")
        ),
        Request::TradeAddToTrade(m) => format!("trade_add {:#x}", m.item.0),
        Request::TradeAcceptTrade(_) => "trade_accept".to_owned(),
        Request::Emote(m) => format!("emote {}", m.message),
        Request::TalkDirectByName(m) => format!("tell {}: {}", m.target_name, m.message),
        Request::TalkDirect(m) => format!("tell {:#x}: {}", m.target.0, m.message),
        Request::Talk(m) => format!("talk {}", m.message),
        Request::FellowshipUpdateRequest(m) => format!(
            "fellowship_updates {}",
            if m.on != 0 { "on" } else { "off" }
        ),
        Request::FellowshipCreate(m) => format!("fellowship_create {} {}", m.name, m.share_xp),
        Request::FellowshipAssignNewLeader(m) => format!("fellowship_leader {:#x}", m.target.0),
        Request::FellowshipRecruit(m) => format!("fellowship_recruit {:#x}", m.target.0),
        Request::RecipeQuery(m) => format!(
            "recipe_query {} {}",
            m.request,
            m.items
                .iter()
                .map(|i| format!("{i:#x}"))
                .collect::<Vec<_>>()
                .join(" ")
        ),
        Request::AddShortCut(m) => format!(
            "add_shortcut {} {:#x}",
            m.shortcut.index, m.shortcut.object_id.0
        ),
        Request::RemoveShortCut(m) => format!("remove_shortcut {}", m.index),
        Request::SocialAbandonContract(m) => format!("abandon_contract {}", m.contract_id),
        Request::TrainSkillAdvancementClass(m) => {
            format!("train_skill {} {}", m.skill_id, m.credits_spent)
        }
        Request::ConfirmationResponse(m) => format!(
            "confirm {} {:#x} {}",
            m.confirmation_type,
            m.context_id,
            if m.accepted != 0 { "yes" } else { "no" }
        ),
        other => message_name(other),
    }
}

/// Any other request, as its message's name without its group (`Inventory_DropItem` is
/// `DropItem`); one whose message has no name in the catalogue, by the request's own name.
fn message_name(r: &Request) -> String {
    fn opcode<M: dereth_protocol::Message>(_: &M) -> dereth_protocol::Opcode {
        M::OPCODE
    }
    macro_rules! opcode_of {
        ($($v:ident),* $(,)?) => {
            match r {
                $(Request::$v(m) => Some(opcode(m)),)*
                _ => None,
            }
        };
    }
    let op = opcode_of!(
        StackableSplitToWield,
        DropItem,
        StackableMerge,
        StackableSplitToContainer,
        StackableSplitTo3d,
        QueryItemMana,
        SetInscription,
        AbuseLog,
        BookAddPage,
        BookModifyPage,
        BookDeletePage,
        BookPageData,
        BookData,
        FinishBarber,
        CreateTinkeringTool,
        ForceObjdesc,
        AdminGetServerVersion,
        TurbineChat,
        SoulEmote,
        ChannelBroadcast,
        ChangeCombatMode,
        TargetedMissileAttack,
        CancelAttack,
        QueryHealth,
        RequestPing,
        PlayerOptionChanged,
        AllegianceUpdateRequest,
        SwearAllegiance,
        BreakAllegiance,
        AllegianceQueryName,
        AllegianceClearName,
        AllegianceSetName,
        AllegianceSetOfficer,
        AllegianceSetOfficerTitle,
        AllegianceListOfficerTitles,
        AllegianceClearOfficerTitles,
        AllegianceDoLockAction,
        AllegianceSetApprovedVassal,
        AllegianceChatGag,
        AllegianceDoHouseAction,
        AllegianceSetMotd,
        AllegianceQueryMotd,
        AllegianceClearMotd,
        AllegianceBreakAllegianceBoot,
        AllegianceInfoRequest,
        AllegianceChatBoot,
        AllegianceAddBan,
        AllegianceRemoveBan,
        AllegianceListBans,
        AllegianceRemoveOfficer,
        AllegianceListOfficers,
        AllegianceClearOfficers,
        AllegianceRecallHometown,
        FellowshipQuit,
        FellowshipDismiss,
        FellowshipChangeFellowOpenness,
        SocialAddFriend,
        SocialRemoveFriend,
        SocialClearFriends,
        SocialSendFriendsCommand,
        TestSpellFormula,
        SetDisplayCharacterTitle,
        TrainSkill,
        TrainAttribute,
        TrainAttribute2nd,
        SpellbookFilterEvent,
        AddSpellFavorite,
        RemoveSpellFavorite,
        RemoveSpell,
        OpenTradeNegotiations,
        NoLongerViewingContents,
        TradeDeclineTrade,
        TradeResetTrade,
        TradeCloseTradeNegotiations,
        SetDesiredComponentLevel,
        ModifyCharacterSquelch,
        ModifyAccountSquelch,
        CharacterOptionsEvent,
        TeleToLifestone,
        TeleToMarketplace,
        TeleToPkArena,
        TeleToPklArena,
        EnterPkLite,
        Suicide,
        QueryHouse,
        AdvocateTeleport,
        BuyHouse,
        RentHouse,
        QueryLord,
        TeleToHouse,
        TeleToMansion,
        SetOpenHouseStatus,
        SetHooksVisibility,
        BootEveryone,
        BootSpecificHouseGuest,
        AddPermanentGuest,
        RemovePermanentGuest,
        RemoveAllPermanentGuests,
        RequestFullGuestList,
        ModifyAllegianceGuestPermission,
        ModifyAllegianceStoragePermission,
        ChangeStoragePermission,
        AddAllStoragePermission,
        RemoveAllStoragePermission,
        ListAvailableHouses,
        AbandonHouse,
        QueryAge,
        QueryBirth,
        SetAfkMode,
        SetAfkMessage,
        ModifyGlobalSquelch,
        ChannelIndex,
        ChannelList,
        AddToChannel,
        RemoveFromChannel,
        DisplayPlayerConsentList,
        ClearPlayerConsentList,
        RemoveFromPlayerConsentList,
        AddPlayerPermission,
        RemovePlayerPermission,
        GameJoin,
        GameQuit,
        GameMove,
        GameMovePass,
        GameStalemate,
    );
    op.and_then(dereth_protocol::Opcode::name)
        .and_then(|n| n.split_once('_'))
        .map_or_else(
            || {
                let d = format!("{r:?}");
                d.split(['(', ' ', '{'])
                    .next()
                    .unwrap_or_default()
                    .to_owned()
            },
            |(_, name)| name.to_owned(),
        )
}

/// The screen the plugins' windows of their own drawing are kept on, in pixels, one to one with
/// theirs.
pub const IMMEDIATE_SCREEN: (f64, f64) = (800.0, 600.0);

/// Data folders shared with the test, so it can put files in and read what the plugin saved.
#[derive(Debug, Clone, Default)]
pub struct SharedFiles(std::rc::Rc<std::cell::RefCell<dereth_plugin_host::MemoryFiles>>);

impl dereth_plugin_host::PluginFiles for SharedFiles {
    fn list(&mut self, plugin: &str) -> Vec<String> {
        self.0.borrow_mut().list(plugin)
    }
    fn read(&mut self, plugin: &str, path: &str) -> Option<Vec<u8>> {
        self.0.borrow_mut().read(plugin, path)
    }
    fn write(&mut self, plugin: &str, path: &str, bytes: &[u8]) -> Result<(), String> {
        self.0.borrow_mut().write(plugin, path, bytes)
    }
}

/// A plugin host over a replayed recording or a scripted world.
pub struct PluginRun {
    host: PluginHost,
    screen_facts: Option<ScreenFacts>,
    objects: ObjectStream,
    hud: Hud,
    interaction: Interaction,
    /// The login and portal tunnel of a recorded session, as the client plays it.
    teleport: Teleport,
    net: Option<ClientNetwork>,
    /// The character a login enters the world as once the character list is up (the first
    /// listed with none), until it has.
    enter_as: Option<Option<String>>,
    /// The recorded client's entries into the world after its first: when it asked, when it
    /// entered, and as which character. The run asks at the same times.
    reentries: VecDeque<Entry>,
    /// When the recorded client entered the world on the entry the run has asked for and not yet
    /// made: what the server sent after that answers an entry the run has not made yet, so it
    /// waits until the run has entered.
    entering_at: Option<f64>,
    /// When the recorded client first entered the world.
    first_entry_at: Option<f64>,
    /// The account the recorded session's character list names.
    account: String,
    rest: VecDeque<Datagram>,
    /// The run's clock: seconds since the recording's first datagram, or since the start. In a
    /// recording, frames come a fixed step apart from its start, each showing what every datagram
    /// that arrived since the last did, as the client's frames do.
    now: f64,
    /// When the player entered the world, on the run's clock.
    entered_at: f64,
    /// Frames a second between the scripted server's answers ([`FRAME_RATE`] unless a test asks
    /// for a client behind's).
    frame_rate: f64,
    chat: Vec<ChatMessage>,
    outcomes: Vec<Outcome>,
    typed: Vec<ExtensionCommand>,
    verbs: Vec<String>,
    printed: Vec<ChatMessage>,
    /// What the host did with its plugins, as it kept it (none unless asked: [`Self::keep_notes`]).
    notes: Vec<dereth_plugin_host::Note>,
    hidden: Vec<ChatMessage>,
    sent: Vec<Request>,
    scripted: Option<Scripted>,
    replies: VecDeque<(f64, SessionEvent)>,
    places: ScriptedPlaces,
    /// The game's pages this host keeps (every page but `help`), and whether each is open: a
    /// plugin's open or close takes effect at the next frame.
    pages: std::collections::BTreeMap<String, bool>,
    /// The game object the player carries on the pointer: picked up in the host's own window, or
    /// put there by a plugin's `ui.drag`.
    dragging: Option<u32>,
    /// What the host's own drop took (let go where no plugin's window was), in order.
    host_drops: Vec<u32>,
    /// The places of the world the client has learned, as plugins read them
    /// ([`PluginRun::learn_place`]).
    world_places: dereth_navigation::PlaceStore,
    /// The places the game's data names, as the client reads them ([`PluginRun::data_places`]).
    map_places: Vec<dereth_client_contract::panels::map::MapPlace>,
    session: SessionFacts,
    pregame: Option<ScriptedPregame>,
    /// Pre-game answers due: when, and what (a character to enter as, a refusal, or the list back).
    pregame_due: VecDeque<(f64, PregameStep)>,
    /// What the character's body and the session were asked to do, as lines.
    moves: Vec<String>,
    /// The client's keys, for the plugins' `bindings`.
    keys: crate::scripted_keys::ScriptedKeys,
    /// The scripted character's object id.
    player_id: u32,
    /// The name of the world the run reports to the host.
    world_name: String,
    /// Whether the scripted character is a player killer.
    pk: bool,
    /// The codes the scripted server refuses the next attacks with, one attack each.
    attack_refusals: VecDeque<u32>,
    /// What the player asks for in the next frame's UI step, after the plugins' requests.
    player_requests: Vec<dereth_client_contract::UiRequest>,
    /// Whether the scripted server repeats attacks: a swing ends with attack-done `0` (the
    /// sequence goes on) instead of the sequence's end.
    repeat_attacks: bool,
    /// Time the scripted server takes to reach the target and finish each swing.
    swing_seconds: f64,
    /// The codes the scripted server fails the next casts with, one cast each (a fizzle is
    /// `0x0402`).
    cast_failures: VecDeque<u32>,
    /// The words the scripted server refuses the next casts with, one cast each.
    cast_refusals: VecDeque<String>,
    /// Whether a cast that ends well takes effect: a self buff's enchantment shows on the
    /// character, an item buff's on the item's appraisal.
    casts_land: bool,
    /// Item spells the scripted character knows besides [`SCRIPTED_SPELLS`]: id and name, each
    /// an Item Enchantment spell cast on an item (an aura on the character), its own category,
    /// level 1.
    item_spells: Vec<(u32, String)>,
    /// War spells the scripted character knows besides [`SCRIPTED_SPELLS`]: id and name, each cast
    /// at the selected creature, its own category, level 1.
    creature_spells: Vec<(u32, String)>,
    /// Other spells of the scripted spell table ([`PluginRun::with_spells`]): id, name, school,
    /// and whether the character knows it.
    extra_spells: Vec<(u32, String, u32, bool)>,
    /// The scripted character's untrained skills a case lists, with their names and the skill
    /// credits training each costs.
    trainable_skills: Vec<(u32, String, i32)>,
    /// The spells of [`Self::extra_spells`] that are buffs cast on another
    /// ([`PluginRun::with_buffs_for_others`]): beneficial, and aimed at the selection.
    buffs_for_others: Vec<u32>,
    /// Spell table categories given in place of each spell's own ([`PluginRun::with_categories`]).
    categories: Vec<(u32, u32)>,
    /// The player works a movement key at the next frame.
    player_moves: bool,
    /// The server takes control of the character's movement at the next frame.
    server_takes_control: bool,
    /// The frame's messages, received and sent, for the message stream.
    messages: Vec<WireMessage>,
    /// Every message received, in order, where kept ([`Self::keep_history`]).
    history: Option<Vec<Vec<u8>>>,
    /// A session the requests sent are written through, to give the stream their bytes.
    wire: dereth_client_net::client_session::Session<Discard>,
    /// The scripted world's travel: journeys over the case's portals.
    travel: crate::scripted_travel::ScriptedTravel,
    /// Doors used and opening: when each opens.
    door_openings: VecDeque<(f64, u32)>,
    /// Locked doors used since the last frame: the server's answer that they are locked.
    lock_answers: Vec<ObjectId>,
    /// The id the scripted server gives the next object it makes (a purchase, a salvage bag).
    next_object: u32,
    /// Whether the scripted server plays a pickup for an item taken from the world
    /// ([`PluginRun::with_pickup_motion`]).
    pickup_motion: bool,
    /// The last pickup played, on the run's clock.
    pickup: Option<ScriptedPickup>,
    /// Whether the scripted server plays the character's change of stance
    /// ([`PluginRun::with_stance_motion`]).
    stance_motion: bool,
    /// The last change of stance played: when it began and when it ended, on the run's clock.
    stance: Option<(f64, f64)>,
    /// Whether the client has no body for the character ([`PluginRun::without_body`]).
    no_body: bool,
    /// The scripted world's contract table ([`PluginRun::with_contracts`]).
    contracts: Vec<ScriptedContract>,
    /// What the scripted server answers `@myquests` with, when it answers ([`PluginRun::with_quest_list`]).
    quest_list: Option<QuestListAnswer>,
    /// How the scripted server answers a command it does not have.
    unknown_commands: UnknownCommands,
    /// Whether the HUD's clock is kept as the client keeps it, the run's own: a run with contracts
    /// or item cooldowns keeps it, as both are stamped with it when they arrive and aged
    /// from that stamp. The other runs leave it at the start, as they were written for.
    hud_clock: bool,
    /// The game's Unix time the plugins read (`time.unix`, `os.time()`), when a test sets it: the
    /// time it was set to and when, on the run's clock, from which it counts on with the run's
    /// clock ([`PluginRun::set_unix_time`]); else the wall clock the HUD reads.
    unix_clock: Option<(i64, f64)>,
    /// The ambient light the scripted world is drawn with, `0xRRGGBB`, when a test draws one
    /// ([`PluginRun::with_world_light`]): while the character is in the world, the plugins read it
    /// with the floor the host asked for in the frame before under it.
    world_light: Option<u32>,
    /// The floor under the world's light the host asked for at its last frame.
    light_floor: u32,
    /// The sounds the plugins played ([`PluginRun::played`]).
    played: Vec<String>,
}

/// The game's sounds a scripted world's data holds, by wave id: each a tenth of a second of a tone,
/// as a `0x0A` record of the data files.
#[derive(Debug, Clone, Default)]
pub struct GameSounds(pub Vec<u32>);

impl dereth_plugin_host::gamedata::PluginGameData for GameSounds {
    fn read_cell(&self, _id: u32) -> Option<Vec<u8>> {
        None
    }

    fn read_portal(&self, id: u32) -> Option<Vec<u8>> {
        let rate = dereth_audio::MIX_RATE;
        let tone: Vec<u8> = (0..rate / 10)
            .flat_map(|i| if i % 20 < 10 { 8_000i16 } else { -8_000 }.to_le_bytes())
            .collect();
        self.0.contains(&id).then(|| {
            dereth_audio::testing::wave_record(dereth_primitives::DataId(id), 1, 16, rate, &tone)
        })
    }
}

/// One pickup the scripted server played, on the run's clock.
#[derive(Debug, Clone, Copy)]
struct ScriptedPickup {
    /// When the character stooped.
    stoop: f64,
    /// When the item arrived and the character began to rise.
    arrive: f64,
    /// When the character stood.
    risen: f64,
    /// When the server let the character go.
    free: f64,
}

/// A transport that sends nothing anywhere: the requests' bytes are only kept.
#[derive(Debug, Default)]
struct Discard;

impl dereth_primitives::Transport for Discard {
    fn send(&mut self, _queue: dereth_primitives::NetQueue, _ordered: bool, _payload: &[u8]) {}
    fn poll(&mut self) -> Option<dereth_primitives::IncomingMessage> {
        None
    }
}

#[derive(Debug, Clone)]
enum PregameStep {
    Enter(String),
    Refuse(u32),
    List,
}

/// What the scripted server does to the world for a request: a sale to a vendor (its items, for
/// their value), a purchase (its stock rows and counts), a salvage (its items) or a merge (from,
/// to, how many).
#[derive(Debug, Clone)]
enum Deal {
    Sell(ObjectId, Vec<ObjectId>),
    Buy(ObjectId, Vec<(ObjectId, i32)>),
    Salvage(Vec<ObjectId>),
    Merge(ObjectId, ObjectId, i32),
    /// A lockpick used on a locked door whose lock can be picked: it is unlocked.
    Unlock(ObjectId),
    /// An item used on an object that is remade (the item used, then the object): both are gone,
    /// and the new one is in the pack.
    Remake(ObjectId, ObjectId),
}

impl std::fmt::Debug for PluginRun {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PluginRun")
            .field("now", &self.now)
            .finish_non_exhaustive()
    }
}

/// Read a package folder: every file under it by `/`-separated relative path.
///
/// # Panics
/// Panics when the folder cannot be read; the conformance plugins are committed to the
/// repository.
#[must_use]
pub fn read_package(dir: &Path) -> Package {
    dereth_headless::plugins::read_package(dir)
        .unwrap_or_else(|e| panic!("the test plugin at {} did not read: {e}", dir.display()))
}

/// Put scripted objects into the world's tables: each with its name, type, flags and value, in its
/// container (the main pack when it is the player's).
/// A scripted object as the world's tables keep it: its name, type, flags, value, stack, material,
/// workmanship, uses and place.
fn weenie_of(o: &ScriptedObject, player: u32) -> Weenie {
    use dereth_rules::weenie::{bitfield, item_type};
    let mut it = Weenie::new(ObjectId(o.id));
    it.pwd.name.clone_from(&o.name);
    it.pwd.obj_type = o.obj_type;
    // A vendor stands where it is: used, it shows its wares rather than being picked up.
    it.pwd.bitfield = o.bitfield
        | if o.vendor.is_some() {
            bitfield::VENDOR | bitfield::STUCK
        } else {
            0
        };
    it.pwd.value = Some(o.value);
    it.pwd.stack_size = o.stack;
    it.pwd.max_stack_size = o.max_stack;
    it.pwd.material_type = o.material;
    it.pwd.workmanship = o.workmanship;
    it.pwd.structure = o.structure;
    it.pwd.spell_id = o.spell_id;
    it.pwd.useability = o.useability;
    it.pwd.max_structure = o.structure.map(|_| BAG_UNITS);
    it.pwd.effects = o.effects;
    it.pwd.icon_id = o.icon.unwrap_or(0);
    it.pwd.container_id = o.container.map(ObjectId);
    it.pwd.valid_locations = o.locations;
    it.pwd.target_type = o.target_type;
    if o.worn {
        it.pwd.wielder_id = Some(ObjectId(player));
        // Worn where it may be worn: the slot it occupies.
        it.pwd.location = o.locations;
    }
    if o.obj_type & item_type::CONTAINER != 0 {
        it.pwd.items_capacity = Some(120);
    }
    it
}

/// A vendor's stock item as its wares show it: its description, each field it has flagged in the
/// header as the wire carries it.
fn stock_pwd(o: &ScriptedObject) -> dereth_protocol::types::PublicWeenieDesc {
    use dereth_protocol::types::weeniedesc::header as h;
    let mut d = weenie_of(o, 0).pwd;
    d.container_id = None;
    d.wielder_id = None;
    let mut header = 0;
    for (set, bit) in [
        (d.value.is_some(), h::VALUE),
        (d.effects.is_some(), h::EFFECTS),
        (d.structure.is_some(), h::STRUCTURE),
        (d.max_structure.is_some(), h::MAX_STRUCTURE),
        (d.stack_size.is_some(), h::STACK_SIZE),
        (d.max_stack_size.is_some(), h::MAX_STACK_SIZE),
        (d.valid_locations.is_some(), h::VALID_LOCATIONS),
        (d.workmanship.is_some(), h::WORKMANSHIP),
        (d.spell_id.is_some(), h::SPELL_ID),
        (d.useability.is_some(), h::USEABILITY),
        (d.target_type.is_some(), h::TARGET_TYPE),
        (d.material_type.is_some(), h::MATERIAL_TYPE),
        (d.items_capacity.is_some(), h::ITEMS_CAPACITY),
    ] {
        if set {
            header |= bit;
        }
    }
    d.header = header;
    d
}

fn insert_objects(w: &mut dereth_client_model::World, player: u32, objects: &[ScriptedObject]) {
    use dereth_rules::weenie::item_type;
    for o in objects {
        let id = ObjectId(o.id);
        let mut it = weenie_of(o, player);
        if o.door.is_some() {
            // A door stands where it is: used, it opens rather than being picked up.
            it.pwd.bitfield |= DOOR_FLAG | dereth_rules::weenie::bitfield::STUCK;
            // Closed: not ethereal.
            w.tables.physics.insert(
                id,
                dereth_client_model::objects::PhysicsPresence {
                    cell: None,
                    state: 0,
                    parent: None,
                    setup_id: 0,
                },
            );
        }
        it.valid = true;
        // A worn item is put on as the server's move puts it on: its slot taken, so the stances and
        // the paper doll know it.
        let wear = o.worn.then_some(o.locations).flatten();
        if wear.is_some() {
            it.pwd.wielder_id = None;
            it.pwd.location = None;
        }
        w.tables.weenies.insert(id, it);
        if let Some(location) = wear {
            w.server_says_move_item(
                id,
                ObjectId(0),
                0,
                ObjectId(player),
                location,
                false,
                &mut dereth_client_model::NullSink,
            );
        }
        if o.container == Some(player) {
            let pack = o.obj_type & item_type::CONTAINER != 0;
            if let Some(inv) = w.tables.inventories.get_mut(ObjectId(player)) {
                // A side pack is in the pack's list of packs, as the client keeps it; anything
                // else in its list of items.
                if pack {
                    inv.containers.push(id);
                } else {
                    inv.items.push(id);
                }
            }
            if pack {
                // The side pack's own contents, as the client knows them from its login.
                w.tables
                    .inventories
                    .insert(id, dereth_client_model::objects::ObjectInventory::new(id));
            }
        }
    }
    // A side pack and its contents may arrive in either order. Only populate
    // the character's own packs. External containers reveal their items on open.
    for o in objects {
        let Some(pack) = o.container.map(ObjectId).filter(|id| id.0 != player) else {
            continue;
        };
        if w.inventory(ObjectId(player))
            .is_some_and(|inv| inv.containers.contains(&pack))
        {
            if let Some(inv) = w.tables.inventories.get_mut(pack) {
                let id = ObjectId(o.id);
                if !inv.items.contains(&id) {
                    inv.items.push(id);
                }
            }
        }
    }
}

impl Default for PluginRun {
    fn default() -> Self {
        Self::new()
    }
}

/// The host the conformance driver runs: what the headless client offers, every capability
/// backed fully, each entry given [`UNHURRIED_BUDGET_MS`].
#[must_use]
pub fn conformance_config() -> HostConfig {
    let mut config = HostConfig::new(
        "dereth-conformance",
        vec![
            HostCapability::Core,
            HostCapability::UiWindow,
            HostCapability::UiHud,
            HostCapability::OverlayWorld,
            HostCapability::OverlayArrow,
            HostCapability::OverlayRadar,
            HostCapability::OverlayMap,
            HostCapability::MapClicks,
            HostCapability::WorldPicks,
            HostCapability::UiCamera,
            HostCapability::WorldLight,
            HostCapability::AudioPlay,
            HostCapability::NavMoveto,
            HostCapability::NavSit,
            HostCapability::NavJourney,
            HostCapability::NavPath,
            HostCapability::SessionPregame,
            HostCapability::SessionNotice,
            HostCapability::PeersLocal,
            HostCapability::NetHttp,
            HostCapability::Messages,
            HostCapability::UiIcons,
            HostCapability::GameData,
            HostCapability::CraftRecipes,
            HostCapability::Quests,
            HostCapability::QuestsFlags,
            HostCapability::Toolbar,
            HostCapability::Bindings,
            HostCapability::UiImmediate,
            HostCapability::UiImmediateText,
            HostCapability::UiDrag,
            HostCapability::Status,
        ],
    );
    config.facts.push(dereth_plugin_host::observe::DRAG_FACT);
    config.limits.call_budget_ms = UNHURRIED_BUDGET_MS;
    config
}

impl PluginRun {
    /// Supply a window state for a host configured to report screen facts.
    pub fn set_screen_facts(&mut self, facts: Option<ScreenFacts>) {
        self.screen_facts = facts;
    }

    /// A host offering what the headless client offers.
    #[must_use]
    pub fn new() -> Self {
        Self::with_config(|_| {})
    }

    /// A host offering what the headless client offers, its entries given
    /// [`UNHURRIED_BUDGET_MS`], configured by `f`.
    #[must_use]
    pub fn with_config(f: impl FnOnce(&mut HostConfig)) -> Self {
        Self::built(Box::new(dereth_plugin_lua::LuauEngine::dereth()), f)
    }

    /// A host offering what the headless client offers, whose Lua VMs read a work clock (each
    /// interrupt [`WORK_STEP`]) in place of the machine's, their entries given `budget_ms`: a
    /// budget of so much of a script's work.
    #[must_use]
    pub fn on_a_work_clock(budget_ms: f64) -> Self {
        Self::built(Box::new(WorkLuau), |c| c.limits.call_budget_ms = budget_ms)
    }

    /// A run over `host`, a product's own (the desktop client's, say), in place of the one that
    /// offers what the headless client offers.
    #[must_use]
    pub fn on_host(host: PluginHost) -> Self {
        let mut run = Self::new();
        run.host = host;
        run
    }

    /// A host offering what the headless client offers, `engine` asked first for each package (a
    /// plugin in its own process standing in for a case's Lua), configured by `f`.
    #[must_use]
    pub fn with_engine(
        engine: Box<dyn dereth_plugin_api::engine::ScriptEngine>,
        f: impl FnOnce(&mut HostConfig),
    ) -> Self {
        Self::built(engine, f)
    }

    fn built(
        engine: Box<dyn dereth_plugin_api::engine::ScriptEngine>,
        f: impl FnOnce(&mut HostConfig),
    ) -> Self {
        let mut config = conformance_config();
        f(&mut config);
        let mut run = Self {
            host: PluginHost::new(
                config,
                Box::new(Checked::new(dereth_plugin_api::Game::Dereth, engine)),
                Box::new(StaticSource::default()),
                Box::new(MemoryStorage::default()),
            )
            .with_engine(Box::new(Checked::new(
                dereth_plugin_api::Game::Dereth,
                Box::new(dereth_plugin_wasm::WasmEngine::interpreted()),
            )))
            .with_vm_clock(Box::new(NoVmTime)),
            objects: ObjectStream::new(),
            hud: Hud::new(),
            interaction: Interaction::default(),
            teleport: Teleport::new(),
            net: None,
            enter_as: None,
            reentries: VecDeque::new(),
            entering_at: None,
            first_entry_at: None,
            account: String::new(),
            rest: VecDeque::new(),
            now: 0.0,
            entered_at: 0.0,
            frame_rate: FRAME_RATE,
            chat: Vec::new(),
            outcomes: Vec::new(),
            typed: Vec::new(),
            verbs: Vec::new(),
            printed: Vec::new(),
            notes: Vec::new(),
            hidden: Vec::new(),
            sent: Vec::new(),
            scripted: None,
            replies: VecDeque::new(),
            places: ScriptedPlaces::default(),
            pages: dereth_plugin_host::calls::RETAIL_PAGES
                .iter()
                .filter(|p| **p != "help")
                .map(|p| ((*p).to_owned(), false))
                .collect(),
            dragging: None,
            host_drops: Vec::new(),
            world_places: dereth_navigation::PlaceStore::new(WORLD_NAME),
            map_places: Vec::new(),
            session: SessionFacts::default(),
            pregame: None,
            pregame_due: VecDeque::new(),
            moves: Vec::new(),
            keys: crate::scripted_keys::ScriptedKeys::default(),
            player_id: SCRIPTED_PLAYER,
            world_name: WORLD_NAME.to_owned(),
            screen_facts: None,
            pk: false,
            attack_refusals: VecDeque::new(),
            player_requests: Vec::new(),
            repeat_attacks: false,
            swing_seconds: SCRIPTED_SWING,
            cast_failures: VecDeque::new(),
            cast_refusals: VecDeque::new(),
            casts_land: false,
            item_spells: Vec::new(),
            creature_spells: Vec::new(),
            extra_spells: Vec::new(),
            trainable_skills: Vec::new(),
            buffs_for_others: Vec::new(),
            categories: Vec::new(),
            player_moves: false,
            travel: crate::scripted_travel::ScriptedTravel::default(),
            door_openings: VecDeque::new(),
            lock_answers: Vec::new(),
            next_object: 0x8800_0000,
            pickup_motion: false,
            pickup: None,
            stance_motion: false,
            stance: None,
            no_body: false,
            contracts: Vec::new(),
            quest_list: None,
            unknown_commands: UnknownCommands::Silent,
            unix_clock: None,
            hud_clock: false,
            world_light: None,
            light_floor: 0,
            played: Vec::new(),
            server_takes_control: false,
            messages: Vec::new(),
            history: None,
            wire: {
                let mut s = dereth_client_net::client_session::Session::new(Discard);
                s.keep_sent(true);
                s
            },
        };
        // The plugins' own windows are kept on a screen of this size, one pixel to one.
        run.host
            .set_immediate_screen(IMMEDIATE_SCREEN.0, IMMEDIATE_SCREEN.1, 1.0);
        run
    }

    /// The same run, its scripted world drawn with the ambient light `ambient`, `0xRRGGBB`: from
    /// each frame on, with the floor the host asked for at the frame before under it, as a client
    /// that draws the world draws the floor from the next frame.
    #[must_use]
    pub const fn with_world_light(mut self, ambient: u32) -> Self {
        self.world_light = Some(ambient);
        self
    }

    /// The floor under the world's light the host asked for at its last frame, `0xRRGGBB`; 0 for
    /// none.
    #[must_use]
    pub const fn light_floor(&self) -> u32 {
        self.light_floor
    }

    /// The sounds the plugins played, in order: `game 0x0A000001 0.5`, `file alert.wav 1`.
    #[must_use]
    pub fn played(&self) -> Vec<String> {
        self.played.clone()
    }

    /// The same run, its scripted server playing a pickup for an item taken from the world (a
    /// corpse, a chest, the ground) or put into it, as the server does: the character stoops for
    /// [`SCRIPTED_PICKUP`] seconds at peace ([`SCRIPTED_PICKUP_IN_STANCE`] in another stance)
    /// before the item arrives, then rises for as long, and the server holds it busy for
    /// [`SCRIPTED_PICKUP`] seconds after the item, whatever the stance. A cast sent meanwhile is
    /// refused as too busy (`0x001D`); a second pickup waits for the first to end.
    #[must_use]
    pub fn with_pickup_motion(mut self) -> Self {
        self.pickup_motion = true;
        self
    }

    /// The same run, its scripted server playing each change of stance the client sends: the
    /// character's body plays it for [`SCRIPTED_STANCE`] seconds from the server's answer.
    #[must_use]
    pub fn with_stance_motion(mut self) -> Self {
        self.stance_motion = true;
        self
    }

    /// The same run, the client with no body for its character (no world loaded): no motion of
    /// the character's reaches the plugins' host.
    #[must_use]
    pub fn without_body(mut self) -> Self {
        self.no_body = true;
        self
    }

    /// The scripted character's body as the client would animate it: stooping for a pickup (its
    /// length at peace told while it stoops), then rising from it, and playing a change of stance;
    /// otherwise settled. No body in a replay, nor in a run without one.
    fn scripted_body(&self) -> Option<dereth_client_runtime::frame_hook::BodyMotion> {
        self.scripted.as_ref()?;
        if self.no_body {
            return None;
        }
        let mut body = dereth_client_runtime::frame_hook::BodyMotion::default();
        if let Some(p) = self.pickup {
            body.stooping = (p.stoop..p.arrive).contains(&self.now);
            body.motions_pending = (p.arrive..p.risen).contains(&self.now);
            body.pickup_secs = body.stooping.then_some(SCRIPTED_PICKUP);
        }
        if let Some((from, to)) = self.stance {
            body.motions_pending |= (from..to).contains(&self.now);
        }
        Some(body)
    }

    /// Whether the scripted character holds `id`: in its pack or a pack in it, or on its body.
    fn holds(&self, id: ObjectId) -> bool {
        let player = ObjectId(self.player_id);
        let w = &self.objects.world;
        let mut at = Some(id);
        for _ in 0..3 {
            match at {
                Some(a) if a == player => return true,
                Some(a) => {
                    let Some(x) = w.weenie(a) else {
                        return false;
                    };
                    if x.pwd.wielder_id == Some(player) {
                        return true;
                    }
                    at = x.pwd.container_id;
                }
                None => return false,
            }
        }
        false
    }

    /// The same run, its scripted character a player killer.
    #[must_use]
    pub fn with_player_killer(mut self) -> Self {
        self.pk = true;
        self
    }

    /// Frames `rate` a second from now on, as a client behind paces itself to about ten.
    #[must_use]
    pub fn with_frame_rate(mut self, rate: f64) -> Self {
        self.frame_rate = rate;
        self
    }

    /// The same run, on the world named `name` rather than [`WORLD_NAME`].
    #[must_use]
    pub fn with_world_name(mut self, name: &str) -> Self {
        self.world_name = name.to_owned();
        self
    }

    /// The same run, its scripted character with object id `id` (two runs on one bus can then see
    /// each other's characters).
    #[must_use]
    pub fn with_player_id(mut self, id: u32) -> Self {
        self.player_id = id;
        self
    }

    /// The same run, its scripted server repeating attacks: each swing ends with the sequence going
    /// on, and the client swings again by itself until the attack is cancelled.
    #[must_use]
    pub fn with_repeating_attacks(mut self) -> Self {
        self.repeat_attacks = true;
        self
    }

    /// The server takes this long to reach the target and finish an attack.
    #[must_use]
    pub fn with_swing_seconds(mut self, seconds: f64) -> Self {
        self.swing_seconds = seconds;
        self
    }

    /// The same run, its scripted server refusing the next attacks with `codes`, one each (a
    /// `Communication_WeenieError` and the end of the attack sequence, as the server refuses one).
    #[must_use]
    pub fn with_attack_refusals(mut self, codes: impl IntoIterator<Item = u32>) -> Self {
        self.attack_refusals = codes.into_iter().collect();
        self
    }

    /// The same run, its scripted server failing the next casts with `codes`, one each (the cast
    /// ends with that failure, and nothing takes effect).
    #[must_use]
    pub fn with_cast_failures(mut self, codes: impl IntoIterator<Item = u32>) -> Self {
        self.cast_failures = codes.into_iter().collect();
        self
    }

    /// The same run, its character knowing the item spells `spells` too (id and name): Item
    /// Enchantment spells cast on an item (an "Aura of …" one on the character), each its own
    /// category, level 1.
    #[must_use]
    pub fn with_item_spells(mut self, spells: &[(u32, &str)]) -> Self {
        self.item_spells = spells
            .iter()
            .map(|(id, name)| (*id, (*name).to_owned()))
            .collect();
        self
    }

    /// The same run, its character knowing the war spells `spells` too (id and name): each cast at
    /// the selected creature, as a war bolt is, its own category, level 1.
    #[must_use]
    pub fn with_creature_spells(mut self, spells: &[(u32, &str)]) -> Self {
        self.creature_spells = spells
            .iter()
            .map(|(id, name)| (*id, (*name).to_owned()))
            .collect();
        self
    }

    /// The same run, its spell table holding `spells` too (id, name and school): a spell whose name
    /// says `Self` is cast on the character, any other on another (with the target selected, as
    /// the debuff of [`SCRIPTED_SPELLS`] is); each its own category, its level the one its name's
    /// numeral says. The character knows them when `known`.
    #[must_use]
    pub fn with_spells(mut self, spells: &[(u32, &str, u32)], known: bool) -> Self {
        self.extra_spells.extend(
            spells
                .iter()
                .map(|(id, name, school)| (*id, (*name).to_owned(), *school, known)),
        );
        self
    }

    /// The same run, its world's contract table holding `contracts`: what the game shows for each
    /// contract the server sends.
    #[must_use]
    pub fn with_contracts(mut self, contracts: Vec<ScriptedContract>) -> Self {
        self.contracts = contracts;
        self.hud_clock = true;
        self
    }

    /// The same run, its scripted server answering `@myquests` with `lines` (of the default kind,
    /// `gap` seconds apart), and any command it does not have as `unknown` says.
    #[must_use]
    pub fn with_quest_list(mut self, lines: &[&str], gap: f64, unknown: UnknownCommands) -> Self {
        self.quest_list = Some(QuestListAnswer {
            lines: lines.iter().map(|l| (*l).to_owned()).collect(),
            gap,
        });
        self.unknown_commands = unknown;
        self
    }

    /// The scripted server answers `@myquests` with `lines` from now on, as far apart as before.
    pub fn answer_quest_list(&mut self, lines: &[String]) {
        let gap = self.quest_list.as_ref().map_or(0.0, |a| a.gap);
        self.quest_list = Some(QuestListAnswer {
            lines: lines.to_vec(),
            gap,
        });
    }

    /// The same run, its scripted server answering a command it does not have as `unknown` says.
    #[must_use]
    pub fn with_unknown_commands(mut self, unknown: UnknownCommands) -> Self {
        self.unknown_commands = unknown;
        self
    }

    /// The scripted server's answer to a command typed (`@name …`): `@myquests`'s list, or the
    /// line for a command it does not have; each with its delay after the first.
    fn command_answer(&self, line: &str) -> Vec<(f64, SessionEvent)> {
        let say = |text: String, ty: u32| {
            ui_event(&dereth_protocol::comms::CommunicationTextboxString {
                text,
                text_type: ty,
            })
        };
        let name = line
            .trim_start_matches('@')
            .split_whitespace()
            .next()
            .unwrap_or_default()
            .to_lowercase();
        if name == "myquests" {
            if let Some(a) = &self.quest_list {
                return a
                    .lines
                    .iter()
                    .enumerate()
                    .map(|(i, l)| {
                        #[allow(clippy::cast_precision_loss)] // a few lines
                        let at = a.gap * i as f64;
                        (at, say(l.clone(), 0))
                    })
                    .collect();
            }
        }
        match self.unknown_commands {
            UnknownCommands::Named => vec![(0.0, say(format!("Unknown command: {name}"), 15))],
            UnknownCommands::Bare => vec![(0.0, say("Unknown command!".into(), 1))],
            UnknownCommands::Silent => Vec::new(),
        }
    }

    /// The same run, its world playing `era`'s systems (Infiltration's has no contracts, say).
    #[must_use]
    pub fn with_era(mut self, era: dereth_primitives::EraId) -> Self {
        self.hud.era.era = era;
        self
    }

    /// The scripted server sends the character's whole contract table, as it does after the
    /// character enters the world when it holds any: it arrives [`SCRIPTED_LATENCY`] from now.
    pub fn send_contract_table(&mut self, held: &[ScriptedTracker]) {
        self.hud_clock = true;
        let table = dereth_protocol::social::SocialSendClientContractTrackerTable(
            dereth_protocol::archive::PackedHash {
                table_size: 64,
                entries: held.iter().map(|t| (t.id, t.wire())).collect(),
            },
        );
        self.reply(SCRIPTED_LATENCY, ui_event(&table));
    }

    /// The scripted server sends one contract again, or takes it away; it arrives at the next
    /// frame.
    pub fn send_contract(&mut self, t: ScriptedTracker) {
        self.hud_clock = true;
        self.reply(0.0, t.event());
    }

    /// Start an item group's cooldown on the run's clock. The server
    /// keeps it until it removes the cooldown with `None`.
    pub fn set_cooldown(&mut self, group: u16, seconds: Option<f64>) {
        use dereth_protocol::types::qualities::StatMod;
        use dereth_rules::enchant::{ench_type, Enchantment};
        self.hud_clock = true;
        let id = u32::from(group) + 0x8000;
        let list = &mut self
            .objects
            .world
            .player_qualities_mut()
            .expect("player")
            .enchantments
            .cooldown_list;
        list.retain(|e| e.id != id);
        if let Some(duration) = seconds {
            list.push(Enchantment {
                id,
                spell_category: 0x8000,
                power_level: 0,
                start_time: self.now,
                duration,
                caster: ObjectId(0),
                degrade_modifier: 0.0,
                degrade_limit: 0.0,
                last_time_degraded: self.now,
                smod: StatMod {
                    kind: ench_type::COOLDOWN,
                    key: 0,
                    value: 0.0,
                },
                spell_set_id: None,
            });
        }
        self.frame();
    }

    /// The HUD's clock made the run's, as the client stamps it before each batch, where the run
    /// keeps it ([`Self::hud_clock`]).
    fn keep_hud_clock(&mut self) {
        if self.hud_clock {
            self.hud.now = LocalTime(self.now);
        }
    }

    /// The game's Unix time the plugins read is `t` now, and counts on with the run's clock, whatever
    /// the wall clock says.
    pub fn set_unix_time(&mut self, t: i64) {
        self.unix_clock = Some((t, self.now));
    }

    /// A server event due `delay` seconds from now, after any due at the same time.
    fn reply(&mut self, delay: f64, e: SessionEvent) {
        let at = self.now + delay;
        let i = self.replies.partition_point(|(t, _)| *t <= at);
        self.replies.insert(i, (at, e));
    }

    /// The same run, its character holding `skills` untrained (id, name and the skill credits
    /// training each costs, as the game's skill table prices it).
    #[must_use]
    pub fn with_trainable_skills(mut self, skills: &[(u32, &str, i32)]) -> Self {
        self.trainable_skills.extend(
            skills
                .iter()
                .map(|(id, name, credits)| (*id, (*name).to_owned(), *credits)),
        );
        self
    }

    /// The same run, its character knowing `spells` too (id, name and school) as buffs cast on
    /// another: beneficial spells aimed at the selected player, each its own category, its level
    /// the one its name's numeral says.
    #[must_use]
    pub fn with_buffs_for_others(mut self, spells: &[(u32, &str, u32)]) -> Self {
        self.buffs_for_others
            .extend(spells.iter().map(|(id, _, _)| *id));
        self.with_spells(spells, true)
    }

    /// The same run, the spells `categories` names (id and category) in those spell table
    /// categories rather than each its own: kindred spells, as the game files them.
    #[must_use]
    pub fn with_categories(mut self, categories: &[(u32, u32)]) -> Self {
        self.categories.extend_from_slice(categories);
        self
    }

    /// What the last journey a plugin asked for was allowed, as the travel was given it.
    #[must_use]
    pub fn last_journey_allow(&self) -> Option<dereth_client_runtime::travel::TravelAllow> {
        self.travel.last_allow()
    }

    /// Where the last journey a plugin asked for went, as the travel was given it.
    #[must_use]
    pub fn last_journey_target(&self) -> Option<dereth_client_runtime::travel::TravelTarget> {
        self.travel.last_target()
    }

    /// The messages the client sent for the plugins, as the requests themselves, in order.
    #[must_use]
    pub fn requests(&self) -> &[Request] {
        &self.sent
    }

    /// The scripted server fails the next casts with `codes`, one each, from now on.
    pub fn fail_casts(&mut self, codes: impl IntoIterator<Item = u32>) {
        self.cast_failures.extend(codes);
    }

    /// The scripted server refuses the next casts in `words`, one each, from now on: a transient
    /// line, then the cast acknowledged with no error, as a server that refuses in words does.
    pub fn refuse_casts(&mut self, words: impl IntoIterator<Item = String>) {
        self.cast_refusals.extend(words);
    }

    /// Whether casts that end well take effect from now on: a self buff's enchantment shows on
    /// the character (its spell table category, for half an hour), an item buff's in the item's
    /// appraised spells (its id with the high bit set, as the server lists an enchantment).
    pub fn casts_land(&mut self, land: bool) {
        self.casts_land = land;
    }

    /// A place of the world the client has learned, as it learns them: a lifestone, a portal, a
    /// shop or a person the character saw (`EdgeSource::Learned`) or the server publishes, of
    /// `kind`, named `name`, standing at map coordinates `(ns, ew)`.
    pub fn learn_place(
        &mut self,
        kind: dereth_navigation::PlaceKind,
        source: dereth_navigation::EdgeSource,
        name: &str,
        (ns, ew): (f64, f64),
    ) {
        let Some(at) = dereth_plugin_host::places::from_coords(ns, ew, 0.0) else {
            return;
        };
        self.world_places.see(dereth_navigation::KnownPlace {
            kind,
            source,
            wcid: None,
            name: name.to_owned(),
            at,
            first_seen: 0,
            last_seen: 0,
            owner: None,
            to: None,
        });
    }

    /// The character's `recall` known to land it at `(ns, ew)`, as the client learns a recall's
    /// landing.
    pub fn learn_recall(&mut self, recall: dereth_navigation::Recall, (ns, ew): (f64, f64)) {
        let w = &self.objects.world;
        let name = w
            .player
            .and_then(|p| w.weenie(p))
            .map(|me| me.pwd.name.clone())
            .unwrap_or_default();
        if let Some(at) = dereth_plugin_host::places::from_coords(ns, ew, 0.0) {
            self.travel.store.learn_recall(&name, recall, &at, 1);
        }
    }

    /// The places the game's data names (towns, landmarks, houses), as the client reads them from
    /// the data for its map: `(kind, name, (ns, ew))` each, `(ns, ew)` as the world map measures
    /// them (half a cell, 0.05, less than the radar shows).
    pub fn data_places(
        &mut self,
        places: &[(
            dereth_client_contract::panels::map::MapPlaceKind,
            &str,
            (f64, f64),
        )],
    ) {
        self.map_places = places
            .iter()
            .map(
                |&(kind, name, (ns, ew))| dereth_client_contract::panels::map::MapPlace {
                    kind,
                    name: name.to_owned(),
                    ns,
                    ew,
                },
            )
            .collect();
    }

    /// The world's portals and places as an era's package has them, in the stores' own text
    /// forms: what the client knows of the world before the character has seen any of it.
    ///
    /// # Panics
    /// When either text does not read as its store.
    pub fn era_package(&mut self, portals: &str, places: &str) {
        self.travel.store =
            dereth_navigation::PortalStore::from_text(portals).expect("the portal table reads");
        self.world_places =
            dereth_navigation::PlaceStore::from_text(places).expect("the places read");
    }

    /// The scripted world's portals and recalls, for journeys.
    pub fn scripted_portals(
        &mut self,
        portals: &[crate::scripted_travel::ScriptedPortal],
        recalls: Vec<crate::scripted_travel::ScriptedRecall>,
    ) {
        self.travel.set_world(portals, recalls);
    }

    /// A wall of the scripted world, on the ground from map coordinates `from` to `to` (each
    /// `(ns, ew)`): it stops the character and blocks a line of sight across it, and walking
    /// routes go round it.
    pub fn wall(&mut self, from: (f64, f64), to: (f64, f64)) {
        if let (Some(a), Some(b)) = (
            dereth_plugin_host::places::from_coords(from.0, from.1, 0.0),
            dereth_plugin_host::places::from_coords(to.0, to.1, 0.0),
        ) {
            self.places.walls.push((a, b));
        }
    }

    /// A wall of the scripted world `height` metres high, on the ground from map coordinates `from`
    /// to `to` (each `(ns, ew)`): as [`Self::wall`] for a body, and a line of sight, a ray or a
    /// shot passes over it.
    pub fn low_wall(&mut self, from: (f64, f64), to: (f64, f64), height: f64) {
        if let (Some(a), Some(b)) = (
            dereth_plugin_host::places::from_coords(from.0, from.1, height),
            dereth_plugin_host::places::from_coords(to.0, to.1, height),
        ) {
            self.places.walls.push((a, b));
        }
    }

    /// A ceiling of the scripted world, a level rectangle between the corners `from` and `to`
    /// (each `(ns, ew)`) `height` metres up.
    pub fn ceiling(&mut self, from: (f64, f64), to: (f64, f64), height: f64) {
        if let (Some(a), Some(b)) = (
            dereth_plugin_host::places::from_coords(from.0, from.1, 0.0),
            dereth_plugin_host::places::from_coords(to.0, to.1, 0.0),
        ) {
            self.places.ceilings.push((a, b, height));
        }
    }

    /// A room of the scripted world ([`ScriptedRoom`]).
    pub fn room(&mut self, room: ScriptedRoom) {
        self.places.rooms.push(room);
    }

    /// Something of the scripted world that cuts a line of sight and nothing else, on the ground
    /// from map coordinates `from` to `to` (each `(ns, ew)`): the character walks across it, as
    /// across the edge of a ramp that hides what stands below it.
    pub fn screen(&mut self, from: (f64, f64), to: (f64, f64)) {
        if let (Some(a), Some(b)) = (
            dereth_plugin_host::places::from_coords(from.0, from.1, 0.0),
            dereth_plugin_host::places::from_coords(to.0, to.1, 0.0),
        ) {
            self.places.screens.push((a, b));
        }
    }

    /// A ledge of the scripted world, on the ground from map coordinates `from` to `to` (each
    /// `(ns, ew)`), `height` metres high: the character steps off it, moving across it, but no
    /// walking route takes it, and a journey that only a drop off it would carry on fails, naming
    /// the drop, as the client's own journeys leave a drop to the player.
    pub fn ledge(&mut self, from: (f64, f64), to: (f64, f64), height: f64) {
        if let (Some(a), Some(b)) = (
            dereth_plugin_host::places::from_coords(from.0, from.1, 0.0),
            dereth_plugin_host::places::from_coords(to.0, to.1, 0.0),
        ) {
            self.places.ledges.push((a, b, height));
        }
    }

    /// Object `id` stands at `at`, which may be indoors (a cell and offset).
    pub fn place_object_at(&mut self, id: u32, at: dereth_primitives::Position) {
        self.places.objects.insert(id, at);
        if let Some(door) = self.places.closed_doors.get_mut(&id) {
            *door = at;
        }
        self.frame();
    }

    pub fn move_object(&mut self, id: u32, ns: f64, ew: f64) {
        if let Some(p) = dereth_plugin_host::places::from_coords(ns, ew, 0.0) {
            self.places.objects.insert(id, p);
        }
        self.frame();
    }

    /// Object `id` leaves the world while the client still holds it (its cell let go), or, with
    /// `out` false, stands in it again.
    pub fn out_of_world(&mut self, id: u32, out: bool) {
        if out {
            self.places.out_of_world.insert(id);
        } else {
            self.places.out_of_world.remove(&id);
        }
        self.frame();
    }

    /// Messages as the client received them (each as its bytes, as the raw message feed carries
    /// them), applied as a recorded session's are: through the object stream, then the HUD and
    /// interaction; then a frame runs.
    pub fn receive(&mut self, blobs: &[Vec<u8>]) {
        let events: Vec<SessionEvent> = blobs.iter().flat_map(|b| received_events(b)).collect();
        let now = LocalTime(self.now);
        for e in &events {
            let _ = self.objects.apply_event(e, now);
        }
        self.apply(&events);
        self.frame();
    }

    /// Keep every message received from now on ([`Self::history`]).
    pub fn keep_history(&mut self) {
        self.history.get_or_insert_with(Vec::new);
    }

    /// Every message received since [`Self::keep_history`], in order, as the raw feed carries it.
    #[must_use]
    pub fn history(&self) -> &[Vec<u8>] {
        self.history.as_deref().unwrap_or_default()
    }

    /// [`Self::receive`], one message a frame, as a client applies messages that arrive over a
    /// while.
    pub fn receive_each(&mut self, blobs: &[Vec<u8>]) {
        for b in blobs {
            self.receive(std::slice::from_ref(b));
        }
    }

    /// A tell from another character of the scripted world.
    pub fn receive_tell(&mut self, sender: u32, name: &str, said: &str) {
        use dereth_protocol::comms::CommunicationHearDirectSpeech;
        self.server_says(&[ui_event(&CommunicationHearDirectSpeech {
            message: said.into(),
            sender_name: name.into(),
            sender_id: ObjectId(sender),
            target_id: ObjectId(self.player_id),
            text_type: dereth_client_model::chat::text_type::SPEECH_DIRECT,
            secret_flags: 0,
        })]);
    }

    /// A scripted buff landing on the player, its spell ID also its category.
    pub fn receive_buff(&mut self, caster: u32, spell: u32, secs: f64) {
        self.server_says(&[ui_event(
            &dereth_protocol::qualities::MagicUpdateEnchantment(
                dereth_protocol::types::qualities::Enchantment {
                    id: spell,
                    category_word: spell,
                    duration: secs,
                    caster: ObjectId(caster),
                    smod: dereth_protocol::types::qualities::StatMod {
                        kind: 0x0200_8001,
                        key: 1,
                        value: 10.0,
                    },
                    ..Default::default()
                },
            ),
        )]);
    }

    /// The server sends `events` now: they are applied as a frame applies them, then a frame runs.
    pub fn server_says(&mut self, events: &[SessionEvent]) {
        self.apply(events);
        self.frame();
    }

    /// The server offers its recipe answers (`0xF7EF`), as a server that knows the extension does
    /// after the interrogation.
    pub fn offer_recipes(&mut self) {
        use dereth_client_net::client_session::DddEvent;
        self.server_says(&[SessionEvent::Ddd(DddEvent::ExtensionOffer(
            dereth_protocol::admin::ExtensionOffer {
                flags: dereth_protocol::admin::ExtensionOffer::RECIPES,
            },
        ))]);
    }

    /// The recipe queries the client sent, oldest first: each its request number and its items.
    #[must_use]
    pub fn recipe_queries(&self) -> Vec<(u32, Vec<u32>)> {
        self.requests()
            .iter()
            .filter_map(|r| match r {
                Request::RecipeQuery(m) => Some((m.request, m.items.clone())),
                _ => None,
            })
            .collect()
    }

    /// The server answers recipe query `request` with `status` and `matches` (`0xF7F1`).
    pub fn answer_recipes(
        &mut self,
        request: u32,
        status: dereth_protocol::admin::RecipeAnswerStatus,
        matches: Vec<dereth_protocol::admin::RecipeMatch>,
    ) {
        use dereth_client_net::client_session::DddEvent;
        self.server_says(&[SessionEvent::Ddd(DddEvent::RecipeAnswer(Box::new(
            dereth_protocol::admin::RecipeAnswer {
                request,
                status,
                matches,
            },
        )))]);
    }

    /// The server asks the character to confirm a craft (`0x0274` of type 5), as it does before a
    /// combine with a chance of failing when the character's craft dialog option is on.
    pub fn ask_craft(&mut self, context: u32, text: &str) {
        self.ask(5, context, text);
    }

    /// The server asks the character a question of `confirmation_type` (6 an augmentation's use,
    /// 7 a plain Yes/No): its context and text.
    pub fn ask(&mut self, confirmation_type: i32, context: u32, text: &str) {
        self.server_says(&[ui_event(
            &dereth_protocol::comms::CharacterConfirmationRequest {
                confirmation_type,
                context_id: context,
                text: text.into(),
            },
        )]);
    }

    /// The server takes back its question `context` of `confirmation_type`, unanswered, as at its
    /// timeout.
    pub fn take_back(&mut self, confirmation_type: i32, context: u32) {
        self.server_says(&[ui_event(
            &dereth_protocol::comms::CharacterConfirmationDone {
                confirmation_type,
                context_id: context,
            },
        )]);
    }

    /// The player answers question `context` put to the character in the game's box, as its Yes or
    /// No does, and a frame runs. A question not open is not answered.
    pub fn answer_question(&mut self, context: u32, yes: bool) {
        let open = self
            .objects
            .world
            .character_questions
            .get(context)
            .map(|q| q.confirmation_type);
        if let Some(confirmation_type) = open {
            self.interaction.player_answers(
                &mut self.objects.world,
                confirmation_type,
                context,
                yes,
            );
        }
        self.frame();
    }

    /// Someone speaks to the character, as the server tells it: `kind` is `tell` (a tell to the
    /// character), `say` (speech near it) or `emote`; `from` is the speaker's name and `id` its
    /// object.
    ///
    /// # Panics
    /// Panics on a kind that is none of these.
    pub fn hear(&mut self, kind: &str, from: &str, id: u32, text: &str) {
        use dereth_client_model::chat::text_type;
        use dereth_protocol::comms::{
            CommunicationHearDirectSpeech, CommunicationHearEmote, CommunicationHearSpeech,
        };
        let event = match kind {
            "tell" => ui_event(&CommunicationHearDirectSpeech {
                message: text.into(),
                sender_name: from.into(),
                sender_id: ObjectId(id),
                target_id: ObjectId(self.player_id),
                text_type: text_type::SPEECH_DIRECT,
                secret_flags: 0,
            }),
            "say" => ui_event(&CommunicationHearSpeech {
                message: text.into(),
                sender_name: from.into(),
                sender_id: ObjectId(id),
                text_type: text_type::SPEECH,
            }),
            "emote" => ui_event(&CommunicationHearEmote {
                sender: ObjectId(id),
                sender_name: from.into(),
                text: text.into(),
            }),
            other => panic!("no speech of kind {other}: tell, say or emote"),
        };
        self.server_says(&[event]);
    }

    /// The object model, for a scenario that sets up what no scripted message carries.
    pub fn world_mut(&mut self) -> &mut dereth_client_model::World {
        &mut self.objects.world
    }

    /// The same run, its world holding only the landblocks `blocks` loaded.
    #[must_use]
    pub fn with_loaded(mut self, blocks: impl IntoIterator<Item = u16>) -> Self {
        self.places.loaded = Some(blocks.into_iter().collect());
        self
    }

    /// The same run, reading the game's data through `data` for the plugins that ask.
    #[must_use]
    pub fn with_game_data(
        mut self,
        data: Box<dyn dereth_plugin_host::gamedata::PluginGameData>,
    ) -> Self {
        self.host = self.host.with_game_data(data);
        self
    }

    /// The same run, the client naming materials `(material, name)` as the game's data names them.
    #[must_use]
    pub fn with_material_names(mut self, names: &[(u32, &str)]) -> Self {
        self.hud.material_names = Some(dereth_assets::DidMapper {
            id: dereth_primitives::DataId(0),
            enum_to_id: Vec::new(),
            enum_to_name: names.iter().map(|(m, n)| (*m, (*n).to_owned())).collect(),
            enum_to_id_internal: Vec::new(),
            enum_to_name_internal: Vec::new(),
        });
        self
    }

    /// The game's pages this host keeps, and whether each is open.
    #[must_use]
    pub fn pages(&self) -> &std::collections::BTreeMap<String, bool> {
        &self.pages
    }

    /// What plugins asked of the game's own panels, a line a panel: `panel plugin hidden=… at=…`.
    #[must_use]
    pub fn retail_ui(&self) -> Vec<String> {
        self.host
            .retail_ui()
            .into_iter()
            .map(|(panel, plugin, hidden, at)| {
                format!(
                    "{panel} {plugin} hidden={} at={}",
                    hidden.map_or("-".to_owned(), |h| h.to_string()),
                    at.map_or("-".to_owned(), |(x, y)| format!("{x},{y}"))
                )
            })
            .collect()
    }

    /// The player presses one of a plugin's hotkeys, and a frame runs.
    pub fn press_hotkey(&mut self, plugin: &str, node: &str) {
        self.host
            .press_hotkey(plugin, node)
            .unwrap_or_else(|e| panic!("hotkey: {e}"));
        self.frame();
    }

    /// The player moves the pointer to `(x, y)` on the screen, and a frame runs.
    pub fn immediate_pointer(&mut self, x: f32, y: f32) {
        self.host.immediate_pointer_moved(x, y);
        self.frame();
    }

    /// The player clicks `button` at `(x, y)` on the screen (the pointer moved there, the button
    /// pressed and let go), and a frame runs.
    pub fn immediate_press(&mut self, x: f32, y: f32, button: dereth_plugin_immediate::Button) {
        self.host.immediate_pointer_moved(x, y);
        self.host.immediate_button(button, true);
        self.host.immediate_button(button, false);
        self.frame();
    }

    /// The player presses the left button at `(x, y)` and holds it, and a frame runs.
    pub fn immediate_hold(&mut self, x: f32, y: f32) {
        self.host.immediate_pointer_moved(x, y);
        self.host
            .immediate_button(dereth_plugin_immediate::Button::Left, true);
        self.frame();
    }

    /// The player picks up `object` in the host's own window (the inventory), carrying it on the
    /// pointer, and a frame runs.
    pub fn pick_up(&mut self, object: u32) {
        self.dragging = Some(object);
        self.frame();
    }

    /// The player lets go of the left button at `(x, y)`, dropping what the pointer carries there:
    /// on a plugin's window it is the plugin's, anywhere else the host's own drop takes it. A frame
    /// runs.
    pub fn drop_at(&mut self, x: f32, y: f32) {
        self.host.immediate_pointer_moved(x, y);
        self.host
            .immediate_button(dereth_plugin_immediate::Button::Left, false);
        if let Some(object) = self.dragging.take() {
            if !self.host.drop_object(object, x, y) {
                self.host_drops.push(object);
                self.host.drag_ended(object, true);
            }
        }
        self.frame();
    }

    /// The player gives up what the pointer carries (Escape), and a frame runs.
    pub fn cancel_drag(&mut self) {
        if let Some(object) = self.dragging.take() {
            self.host.drag_ended(object, false);
        }
        self.frame();
    }

    /// What the host's own drop took, in order.
    #[must_use]
    pub fn host_drops(&self) -> &[u32] {
        &self.host_drops
    }

    /// The player presses and lets go key `key` (by the name the plugins know it by), with the
    /// modifiers held, and a frame runs.
    pub fn immediate_key(&mut self, key: &str, mods: dereth_plugin_immediate::Mods) {
        self.host.immediate_key(key, true, mods);
        self.host.immediate_key(key, false, mods);
        self.frame();
    }

    /// The player types `text`, and a frame runs.
    pub fn immediate_type(&mut self, text: &str) {
        self.host.immediate_text(text);
        self.frame();
    }

    /// The player presses the paste keystroke with `text` on the clipboard: it is read only while
    /// a plugin's window takes text. A frame runs.
    pub fn immediate_paste(&mut self, text: &str) {
        if self.host.immediate_wants_paste() {
            self.host.immediate_paste(text);
        }
        self.frame();
    }

    /// The plugins' windows of their own drawing as the host keeps them, as text.
    #[must_use]
    pub fn immediate_dump(&self) -> String {
        self.host.immediate_dump()
    }

    /// What the plugins copied to the clipboard since the last call, in order.
    pub fn immediate_copies(&mut self) -> Vec<String> {
        self.host.take_immediate_copies()
    }

    /// The player presses the game's map where `click` says, and a frame runs.
    pub fn map_click(&mut self, click: &dereth_client_contract::panels::map::MapClick) {
        self.host.map_click(click);
        self.frame();
    }

    /// The player enters the world as `name` from the character list, as a click on the character
    /// screen would.
    pub fn log_on(&mut self, name: &str) {
        let gid = self
            .session
            .characters
            .iter()
            .find(|(_, n)| n == name)
            .map(|(id, _)| *id)
            .unwrap_or_else(|| panic!("no character {name} in the list"));
        self.carry_out(&[], &[SessionRequest::LogOn(gid)]);
        self.frame();
    }

    /// The same run, talking to other runs over `peers`.
    #[must_use]
    pub fn with_peers(mut self, peers: Box<dyn dereth_plugin_host::PluginPeers>) -> Self {
        self.host = self.host.with_peers(peers);
        self
    }

    /// The same run, offering `packages` as the plugins it found: listed, and off until the player
    /// ticks each.
    #[must_use]
    pub fn with_found(mut self, packages: Vec<Package>) -> Self {
        self.host = self.host.with_found(Box::new(StaticSource { packages }));
        self.host.load_all();
        self
    }

    /// The same run, with the plugins' data folders in `files`.
    #[must_use]
    pub fn with_files(mut self, files: Box<dyn dereth_plugin_host::PluginFiles>) -> Self {
        self.host = self.host.with_files(files);
        self
    }

    /// The same run, keeping the plugins' stores in `storage`: another run given the same
    /// storage opens what this one saved.
    #[must_use]
    pub fn with_storage(mut self, storage: Box<dyn dereth_plugin_host::PluginStorage>) -> Self {
        self.host = self.host.with_storage(storage);
        self
    }

    /// The same run, answering the plugins' HTTPS requests with `net`.
    #[must_use]
    pub fn with_net(mut self, net: Box<dyn dereth_plugin_host::PluginNet>) -> Self {
        self.host = self.host.with_net(net);
        self
    }

    /// Put up a scripted pre-game: the account's character list, as after connecting.
    pub fn scripted_pregame(&mut self, pregame: ScriptedPregame) {
        self.session = SessionFacts {
            phase: SessionPhase::CharacterSelect,
            characters: pregame
                .characters
                .iter()
                .map(|(id, n)| (ObjectId(*id), n.clone()))
                .collect(),
            portal_space: false,
            creating_character: false,
        };
        self.pregame = Some(pregame);
        self.frame();
    }

    /// The scripted character's place, as map coordinates and heading.
    #[must_use]
    pub fn player_place(&self) -> Option<(f64, f64, f64)> {
        let p = self.places.player.as_ref()?;
        let (ns, ew) = dereth_plugin_host::places::coords(p)?;
        Some((ns, ew, dereth_plugin_host::places::heading(p)))
    }

    /// Where the scripted character stands, indoors or out.
    #[must_use]
    pub fn player_position(&self) -> Option<dereth_primitives::Position> {
        self.places.player
    }

    /// Move the scripted character to `at`, indoors or out, as a teleport would.
    pub fn place_player_at(&mut self, at: dereth_primitives::Position) {
        self.places.player = Some(at);
        self.frame();
    }

    /// Move the scripted character to map coordinates `(ns, ew)`, as a teleport would.
    pub fn place_player(&mut self, ns: f64, ew: f64) {
        self.places.player = dereth_plugin_host::places::from_coords(ns, ew, 0.0);
        self.frame();
    }

    /// The scripted character's health, stamina and mana, each `(current, maximum)`, and a frame
    /// run. (A vital's maximum is its stored level here: the scripted world's vitals formula adds
    /// nothing.)
    pub fn set_vitals(&mut self, health: (u32, u32), stamina: (u32, u32), mana: (u32, u32)) {
        use dereth_protocol::types::qualities::{Attribute, AttributeCache, SecondaryAttribute};
        let zero = dereth_assets::tables::SkillFormula {
            w: 0,
            x: 0,
            y: 0,
            z: 1,
            attr1: 0,
            attr2: 0,
        };
        if self.hud.vitals_table.is_none() {
            self.hud.vitals_table = Some(dereth_assets::tables::Attribute2ndTable {
                id: dereth_primitives::DataId(0x0E00_0003),
                health: zero,
                stamina: zero,
                mana: zero,
            });
        }
        let w = &mut self.objects.world;
        let mut desc = w.player_qualities().cloned().unwrap_or_default();
        let v = |(cur, max): (u32, u32)| {
            Some(SecondaryAttribute {
                attribute: Attribute {
                    level_from_cp: 0,
                    init_level: max,
                    cp_spent: 0,
                },
                current_level: cur,
            })
        };
        let mut cache = desc.attributes.unwrap_or(AttributeCache {
            flags: 0,
            strength: None,
            endurance: None,
            quickness: None,
            coordination: None,
            focus: None,
            self_: None,
            health: None,
            stamina: None,
            mana: None,
        });
        cache.health = v(health);
        cache.stamina = v(stamina);
        cache.mana = v(mana);
        desc.attributes = Some(cache);
        w.set_player_desc(desc);
        self.hud.player_desc_received = true;
        self.frame();
    }

    /// The scripted character's skill `name`, trained, at `current` (its base and buffed value
    /// alike), and a frame run.
    pub fn set_skill(&mut self, name: &str, current: i32) {
        use dereth_client_contract::view::SkillEntry;
        let skills = &mut self.hud.skills;
        if let Some(s) = skills.iter_mut().find(|s| s.name == name) {
            s.level = current;
            s.effective = current;
        } else {
            let id = u32::try_from(skills.len()).unwrap_or(0) + 1;
            skills.push(SkillEntry {
                id,
                name: name.to_owned(),
                icon: None,
                min_level: 0,
                sac: 2,
                level: current,
                effective: current,
                vitae: 0,
            });
        }
        self.frame();
    }

    /// The scripted character's specialized skill, including its current value.
    pub fn specialize_skill(&mut self, name: &str, current: i32) {
        self.set_skill(name, current);
        if let Some(skill) = self.hud.skills.iter_mut().find(|s| s.name == name) {
            skill.sac = 3;
        }
        self.frame();
    }

    /// The skill `name` untrained (set with [`Self::set_skill`] first, or added untrained).
    pub fn untrain_skill(&mut self, name: &str) {
        self.set_skill(name, 0);
        if let Some(s) = self.hud.skills.iter_mut().find(|s| s.name == name) {
            s.sac = 1;
        }
        self.frame();
    }

    /// A teleport of the scripted character: a second in portal space, then placed at map
    /// coordinates `(ns, ew)`.
    pub fn teleport(&mut self, ns: f64, ew: f64) {
        self.session.portal_space = true;
        self.advance(1.0);
        self.places.player = dereth_plugin_host::places::from_coords(ns, ew, 0.0);
        self.session.portal_space = false;
        self.frame();
    }

    /// A teleport of the scripted character: a second in portal space, then placed at `at`,
    /// indoors or out.
    pub fn teleport_to(&mut self, at: dereth_primitives::Position) {
        self.session.portal_space = true;
        self.advance(1.0);
        self.places.player = Some(at);
        self.session.portal_space = false;
        self.frame();
    }

    /// The player works a movement key (the hook hears it at the next frame), and the frame runs.
    pub fn player_moves(&mut self) {
        self.player_moves = true;
        self.frame();
    }

    /// The server takes control of the character's movement (to walk it to something used, say),
    /// and the frame runs.
    pub fn server_takes_control(&mut self) {
        self.server_takes_control = true;
        self.frame();
    }

    /// Unload plugin `id` (the player's `/plugin unload`), and run the frame that does it.
    pub fn unload(&mut self, id: &str) {
        self.host.request_unload(id);
        self.frame();
    }

    /// The scripted character dies: its count of deaths (integer property 43) rises, as the
    /// server raises it.
    pub fn die(&mut self) {
        if let Some(q) = self.objects.world.player_qualities_mut() {
            let ints = q.ints.get_or_insert_with(Default::default);
            *ints.entry(43).or_insert(0) += 1;
        }
        self.frame();
    }

    /// Every marker the plugins keep, as the host lists them, then each plugin's batch of world
    /// drawing.
    #[must_use]
    pub fn overlays(&self) -> String {
        self.host.overlays_text()
    }

    /// The client's keys, for the plugins' `bindings`: each action's keys by name, and the actions
    /// whose keys the player may not take.
    pub fn set_keys(
        &mut self,
        actions: std::collections::BTreeMap<String, Vec<String>>,
        kept: std::collections::BTreeSet<String>,
    ) {
        self.keys.on = true;
        self.keys.actions = actions;
        self.keys.kept = kept;
        self.keys.serve(&mut self.host);
    }

    /// The player presses `key` in the host's prompt for a key (`Esc` cancels it), and a frame
    /// runs.
    pub fn key_for(&mut self, key: &str) {
        self.keys.key_for(&mut self.host, key);
        self.frame();
    }

    /// The player presses `key`: a plugin command key that has it runs its command; a frame runs.
    pub fn press_key(&mut self, key: &str) {
        self.keys.press(&mut self.host, key);
        self.frame();
    }

    /// What was done with the client's keys, in order.
    #[must_use]
    pub fn keys_log(&self) -> Vec<String> {
        self.keys.log.clone()
    }

    /// What the character's body and the session were asked to do, as lines, in order: `face
    /// <heading>`, `autorun on|off`, `log_on <name>`, `log_off`, `quit`.
    #[must_use]
    pub fn moves(&self) -> Vec<String> {
        self.moves.clone()
    }

    /// The session's phase.
    #[must_use]
    pub fn phase(&self) -> SessionPhase {
        self.session.phase
    }

    /// The host, for what the five calls do not cover.
    pub fn host(&mut self) -> &mut PluginHost {
        &mut self.host
    }

    /// The host itself, to install elsewhere or to ask as a frame hook.
    #[must_use]
    pub fn into_host(self) -> PluginHost {
        self.host
    }

    /// Load a package; it runs at the next frame.
    pub fn load(&mut self, package: Package) {
        self.host.request_load(package);
        self.frame();
    }

    /// Replay `session`'s login up to the world, selecting `character` (the first when `None`).
    ///
    /// # Panics
    /// Panics when the recording never reaches the world.
    pub fn login(&mut self, session: &str, character: Option<&str>) {
        let recs = records(session);
        self.net = Some(recorded_endpoint(&recs));
        let mut entries: VecDeque<Entry> = entries(&recs).into();
        self.first_entry_at = entries.pop_front().map(|e| e.entered);
        self.reentries = entries;
        self.rest = recs.into_iter().filter(|r| !r.c2s).collect();
        self.enter_as = Some(character.map(str::to_owned));
        // The vitals bar reads the vital formulas from the game's data; a run without it reads
        // the ones the game ships.
        if self.hud.vitals_table.is_none() {
            self.hud.vitals_table = Some(dereth_client_runtime::hud::shipped_vital_formulas());
        }
        // The login ends at the first frame that finds the session in the world.
        let dt = 1.0 / self.frame_rate;
        while !self.in_world() && !self.rest.is_empty() {
            self.next_frame(dt);
        }
        if !self.in_world() {
            // The recording ended first: the next frame takes its last datagrams.
            self.next_frame(dt);
        }
        assert!(self.in_world(), "{session} never reached the world");
        self.entered_at = self.now;
    }

    /// Whether the recorded session is in the world.
    fn in_world(&self) -> bool {
        self.net
            .as_ref()
            .is_some_and(|n| n.session_state() == SessionState::Playable)
    }

    /// Enter a scripted world: a character named `character` holding a main pack, and `objects`
    /// wherever each says. The scripted server answers the client from then on.
    pub fn scripted_world(&mut self, character: &str, objects: Vec<ScriptedObject>) {
        self.enter_scripted(character, objects);
        self.frame();
    }

    /// Install the world's spell definitions in the HUD and simulation after entering a scripted world.
    pub fn set_spell_table(&mut self, table: std::sync::Arc<dereth_assets::tables::SpellTable>) {
        self.hud.spell_table = Some(std::sync::Arc::clone(&table));
        self.objects.world.magic.spell_table = Some(table);
    }

    /// Give a scripted spell a fixed range in meters, in the HUD and simulation alike.
    pub fn set_spell_range(&mut self, spell: u32, range: f32) {
        let table = self.hud.spell_table.as_mut().expect("scripted world");
        let table = std::sync::Arc::make_mut(table);
        let base = table.spells.get_mut(&spell).expect("scripted spell");
        base.base_range_constant = range;
        base.base_range_mod = 0.0;
        self.objects.world.magic.spell_table = Some(std::sync::Arc::new(table.clone()));
    }

    /// Give a scripted spell its base mana cost in the HUD and simulation.
    pub fn set_spell_mana(&mut self, spell: u32, cost: i32) {
        let table = self.hud.spell_table.as_mut().expect("scripted world");
        let table = std::sync::Arc::make_mut(table);
        table
            .spells
            .get_mut(&spell)
            .expect("scripted spell")
            .base_mana = cost;
        self.objects.world.magic.spell_table = Some(std::sync::Arc::new(table.clone()));
    }

    /// Return to the character list. The client clears the player before plugins hear context.end.
    pub fn scripted_logout(&mut self) {
        self.pregame_due.push_back((self.now, PregameStep::List));
        self.frame();
    }

    fn enter_scripted(&mut self, character: &str, objects: Vec<ScriptedObject>) {
        use dereth_client_model::objects::ObjectInventory;
        use dereth_rules::weenie::{bitfield, item_type};
        let player = self.player_id;
        let w = &mut self.objects.world;
        let mut me = Weenie::new(ObjectId(player));
        me.pwd.name = character.to_owned();
        me.pwd.bitfield = bitfield::PLAYER | if self.pk { bitfield::PLAYER_KILLER } else { 0 };
        me.pwd.obj_type = item_type::CREATURE;
        me.pwd.items_capacity = Some(102);
        me.pwd.containers_capacity = Some(7);
        me.valid = true;
        w.tables.weenies.insert(ObjectId(player), me);
        w.player = Some(ObjectId(player));
        w.tables
            .inventories
            .insert(ObjectId(player), ObjectInventory::new(ObjectId(player)));
        insert_objects(w, player, &objects);
        // The character's description: a combat table, so it can fight (the value is any id; the
        // scripted world reads no data).
        let mut desc = dereth_client_model::Qualities::new();
        // It knows every scripted spell.
        desc.spell_book = Some(
            SCRIPTED_SPELLS
                .iter()
                .map(|(id, _)| *id)
                .chain(self.item_spells.iter().map(|(id, _)| *id))
                .chain(self.creature_spells.iter().map(|(id, _)| *id))
                .chain(
                    self.extra_spells
                        .iter()
                        .filter(|s| s.3)
                        .map(|(id, _, _, _)| *id),
                )
                .map(|id| {
                    (
                        id,
                        dereth_protocol::types::qualities::SpellBookPage::default(),
                    )
                })
                .collect(),
        );
        desc.dids = Some(
            [(
                dereth_client_model::combat::COMBAT_TABLE_DID,
                dereth_primitives::DataId(0x3000_0000),
            )]
            .into_iter()
            .collect(),
        );
        for (id, _, _) in &self.trainable_skills {
            desc.set_skill(
                *id,
                dereth_protocol::types::qualities::Skill {
                    sac: 1,
                    ..Default::default()
                },
            );
        }
        w.set_player_desc(desc);
        // The description counts as received: what reads it (the enchantments among them) does.
        self.hud.player_desc_received = true;
        if !self.trainable_skills.is_empty() {
            trainable_skill_tables(&mut self.hud, &self.trainable_skills);
        }
        // The character stands in the world, so what is said and told to it is drawn.
        self.hud.player = Some(ObjectId(player));
        self.hud.player_body = true;
        let mut table = scripted_spell_table();
        // The item spells and the war spells: Strength Self I's row, renamed, cast on an item or a
        // creature.
        if let Some(base) = table.spells.get(&1).cloned() {
            for (id, name) in &self.item_spells {
                let mut b = base.clone();
                b.name.clone_from(name);
                b.description = String::new();
                b.school = 3;
                b.category = *id;
                if name.starts_with("Aura of") {
                    // An aura: cast on the character, for whatever it holds.
                    b.bitfield = dereth_client_model::magic::spell_index::SELF_TARGETED;
                } else {
                    b.bitfield = 0;
                    // A complete formula, level 1, whose target component (0x39) aims it at
                    // an enchantable item.
                    b.raw_comps = [1, 1, 1, 1, 0x39, 0, 0, 0];
                }
                b.meta_spell_id = *id;
                table.spells.insert(*id, b);
            }
            for (id, name) in &self.creature_spells {
                let mut b = base.clone();
                b.name.clone_from(name);
                b.description = String::new();
                b.school = 1;
                b.category = *id;
                b.bitfield = 0;
                // A complete formula, level 1, whose target component (0x31) aims it at a
                // creature.
                b.raw_comps = [1, 1, 1, 1, 0x31, 0, 0, 0];
                b.meta_spell_id = *id;
                table.spells.insert(*id, b);
            }
            for (id, name, school, _) in &self.extra_spells {
                let mut b = base.clone();
                b.name.clone_from(name);
                b.description = String::new();
                b.school = *school;
                b.icon = 0x0600_0000 | *id;
                b.category = *id;
                b.bitfield = if name.contains(" Self") {
                    dereth_client_model::magic::spell_index::SELF_TARGETED
                } else if self.buffs_for_others.contains(id) {
                    dereth_client_model::magic::spell_index::BENEFICIAL
                } else {
                    0
                };
                b.meta_spell_id = *id;
                table.spells.insert(*id, b);
            }
        }
        for (id, category) in &self.categories {
            if let Some(b) = table.spells.get_mut(id) {
                b.category = *category;
            }
        }
        let table = std::sync::Arc::new(table);
        w.magic.spell_table = Some(std::sync::Arc::clone(&table));
        self.hud.spell_table = Some(table);
        self.hud.contract_table = Some(contract_table(&self.contracts));
        self.places.player = dereth_plugin_host::places::from_coords(START_NS, START_EW, 0.0);
        self.places.objects = objects
            .iter()
            .filter_map(|o| {
                let (ns, ew) = o.place?;
                Some((o.id, dereth_plugin_host::places::from_coords(ns, ew, 0.0)?))
            })
            .collect();
        self.places.creatures = objects
            .iter()
            .filter(|o| o.obj_type & CREATURE_TYPE != 0 && o.place.is_some())
            .map(|o| o.id)
            .collect();
        self.places.closed_doors = objects
            .iter()
            .filter(|o| o.door.is_some())
            .filter_map(|o| Some((o.id, *self.places.objects.get(&o.id)?)))
            .collect();
        self.places.locked_doors = objects
            .iter()
            .filter(|o| o.door.is_some_and(|d| d.locked))
            .map(|o| o.id)
            .collect();
        self.places.blockers = objects
            .iter()
            .filter(|o| o.blocks)
            .map(|o| (o.id, o.name.clone()))
            .collect();
        self.scripted = Some(Scripted { player, objects });
        self.session.phase = SessionPhase::InWorld;
        self.entered_at = self.now;
    }

    /// More objects come into the scripted world (a corpse where a monster fell, say), each where
    /// it says.
    pub fn spawn(&mut self, objects: Vec<ScriptedObject>) {
        let player = self.player_id;
        insert_objects(&mut self.objects.world, player, &objects);
        for o in &objects {
            if let Some((ns, ew)) = o.place {
                if let Some(p) = dereth_plugin_host::places::from_coords(ns, ew, 0.0) {
                    self.places.objects.insert(o.id, p);
                    if o.obj_type & CREATURE_TYPE != 0 {
                        self.places.creatures.insert(o.id);
                    }
                    if o.door.is_some() {
                        self.places.closed_doors.insert(o.id, p);
                    }
                    if o.door.is_some_and(|d| d.locked) {
                        self.places.locked_doors.insert(o.id);
                    }
                }
            }
        }
        if let Some(s) = self.scripted.as_mut() {
            s.objects.extend(objects);
        }
    }

    /// An object leaves the scripted world (a monster that died, say). A selection of it is
    /// cleared, as the client clears one when its object is removed.
    pub fn remove(&mut self, id: u32) {
        if self.objects.world.selected == Some(ObjectId(id)) {
            self.objects
                .world
                .set_selected_object(None, false, &mut dereth_client_model::NullSink);
        }
        self.objects.world.tables.weenies.remove(ObjectId(id));
        self.places.objects.remove(&id);
        if let Some(s) = self.scripted.as_mut() {
            s.objects.retain(|o| o.id != id);
        }
    }

    /// Carry on for `secs` seconds, frames at [`FRAME_RATE`] between recorded datagrams and the
    /// scripted server's answers.
    pub fn advance(&mut self, secs: f64) {
        self.run_until(self.now + secs);
    }

    /// Carry on until `secs` seconds after the player entered the world.
    pub fn advance_to(&mut self, secs: f64) {
        self.run_until(self.entered_at + secs);
    }

    /// Frames a fixed step apart until run time `until`, the recording's datagrams arriving at
    /// their recorded times meanwhile: what those after the last frame did, the next shows.
    fn run_until(&mut self, until: f64) {
        let dt = 1.0 / self.frame_rate;
        while self.now + dt <= until {
            self.next_frame(dt);
        }
        self.take_arrived(|t| t <= until);
    }

    /// The next frame, a step on, after every recorded datagram that arrived before it, as the
    /// client's frame shows every one that arrived since the frame before.
    fn next_frame(&mut self, dt: f64) {
        let at = self.now + dt;
        self.take_arrived(|t| t < at);
        self.now = at;
        self.places.walk(dt);
        self.frame();
    }

    /// The recorded datagrams that have arrived by `arrived`, into the session for the next frame
    /// to take; and, in their place among them, the recorded client's requests to enter the world
    /// again.
    fn take_arrived(&mut self, arrived: impl Fn(f64) -> bool) {
        let Some(net) = self.net.as_mut() else {
            return;
        };
        loop {
            let waits = |t: f64| self.entering_at.is_some_and(|e| t > e);
            let datagram = self
                .rest
                .front()
                .map(|r| r.t)
                .filter(|&t| arrived(t) && !waits(t));
            let entry = self
                .reentries
                .front()
                .map(|e| e.asked)
                .filter(|&t| arrived(t) && self.entering_at.is_none());
            match (datagram, entry) {
                (None, None) => break,
                (d, Some(e)) if d.is_none_or(|d| e <= d) => {
                    let entry = self.reentries.pop_front().expect("front exists");
                    net.enter_world(entry.character, &self.account);
                    self.entering_at = Some(entry.entered);
                }
                _ => {
                    let r = self.rest.pop_front().expect("front exists");
                    net.feed(&r.raw, peer(r.pair), LocalTime(r.t));
                }
            }
        }
    }

    /// What a mirror plugin that joins now is sent: the host's snapshot, with the messages the
    /// client has received since the last frame, which the next frame gives the plugins first.
    #[must_use]
    pub fn joining_snapshot(&self) -> dereth_plugin_host::snapshot::Snapshot {
        let mut snapshot = self.host.snapshot().clone();
        for m in &self.messages {
            if m.dir == dereth_protocol::codecs::Dir::S2c {
                snapshot.take(&m.blob);
            }
        }
        snapshot
    }

    /// Seconds of run time since the player entered the world.
    #[must_use]
    pub fn since_entry(&self) -> f64 {
        self.now - self.entered_at
    }

    /// Server events through the HUD and interaction, as a frame applies them: one at a time, as
    /// the client delivers them, so what one leaves for the chat is shown before the next's.
    fn apply(&mut self, events: &[SessionEvent]) {
        self.apply_each(events);
        self.messages.extend(WireMessage::all_received(events));
    }

    /// [`Self::apply`] without the messages, for a caller that hands them over itself.
    fn apply_each(&mut self, events: &[SessionEvent]) {
        for event in events {
            let one = std::slice::from_ref(event);
            self.keep_hud_clock();
            // The server's word on the combat mode is taken as the client takes it, targeting
            // automatically as the mode changes, with no body to measure from.
            let phys = dereth_client_runtime::selection_geometry::SceneSelectionPhysics::new(
                None,
                &self.objects,
            );
            let radius = dereth_client_contract::radar::radar_range(false);
            let (interaction, now) = (&mut self.interaction, LocalTime(self.now));
            let chat = self.hud.apply_events_with_combat_mode_handler(
                one,
                &mut self.objects.world,
                &mut dereth_client_runtime::hud::NoPanels,
                None,
                &mut |world, mode| {
                    interaction.on_combat_mode_quality_changed(world, mode, &phys, radius, now);
                },
            );
            dereth_client_runtime::interaction::apply_events(
                &mut self.interaction,
                one,
                &mut self.objects.world,
            );
            // A strike's attacker is targeted as its notice is applied.
            self.interaction
                .dispatch_ui_selection_notices(None, &mut self.objects, now);
            self.chat.extend(chat);
        }
        self.outcomes.extend(outcomes_of(events));
    }

    /// The start of a frame's work on the recorded session, in the client's order: the interface
    /// queue's messages, which earlier frames received; then the datagrams that arrived since the
    /// last frame, with the login and data queues' messages among them. Each message is
    /// delivered in turn ([`Self::deliver`]).
    fn network_step(&mut self) {
        let Some(mut net) = self.net.take() else {
            return;
        };
        let now = LocalTime(self.now);
        self.deliver(&mut net);
        while net.session.process_next_ui(now) {
            self.deliver(&mut net);
        }
        net.receive_use_time(now);
        net.packet_controller_use_time(now);
        let _ = net.take_outgoing();
        self.deliver(&mut net);
        while net.session.process_next_logon() {
            self.deliver(&mut net);
        }
        while net.session.process_next_cache() {
            self.deliver(&mut net);
        }
        self.net = Some(net);
    }

    /// The end of a frame's work on the recorded session: the objects the received datagrams
    /// create or change, admitted after the frame's plugins have run, as the client admits them.
    fn world_objects_step(&mut self) {
        let Some(mut net) = self.net.take() else {
            return;
        };
        let now = LocalTime(self.now);
        while net.session.process_next_world_object(now) {
            self.deliver(&mut net);
        }
        self.net = Some(net);
    }

    /// Each event the session has raised, as the client delivers it: through the object stream,
    /// then the HUD, the interaction and the tunnel; a created object's waiting messages after
    /// it; and once the character list is up, the character a login asked for entered.
    fn deliver(&mut self, net: &mut ClientNetwork) {
        let now = LocalTime(self.now);
        let events = net.drain_events();
        // The messages go to the plugins as the run the session drained: an ordered event's
        // header is an event of its own just before it, and the message keeps it only so.
        self.messages.extend(WireMessage::all_received(&events));
        for event in events {
            let phys = dereth_client_runtime::selection_geometry::SceneSelectionPhysics::new(
                None,
                &self.objects,
            );
            let radius = dereth_client_contract::radar::radar_range(false);
            let interaction = &mut self.interaction;
            let arrived =
                self.objects
                    .apply_event_with_dispatch(&event, now, &mut |world, notice| {
                        interaction.dispatch_object_notice(world, notice, &phys, radius, now);
                    });
            self.objects.drain_pending_requests(Some(&mut net.session));
            self.objects
                .retire_session_instances(Some(&mut net.session));
            // In the world, as the client says, from the moment the session is playable.
            if net.session_state() == SessionState::Playable {
                self.session.phase = SessionPhase::InWorld;
            }
            let one = std::slice::from_ref(&event);
            self.apply_each(one);
            self.teleport.apply_events(one);
            for state in self.objects.take_player_states() {
                self.teleport.player_state_set(state);
            }
            if let SessionEvent::CharacterSet(set) = &event {
                self.account.clone_from(&set.account);
                if let Some(want) = self.enter_as.take() {
                    let c = want
                        .as_deref()
                        .and_then(|want| set.characters.iter().find(|c| c.name == want))
                        .or_else(|| set.characters.first())
                        .expect("the recording's character set is empty");
                    net.enter_world(c.gid, &set.account);
                    self.entering_at = self.first_entry_at;
                }
            }
            // The run has entered: what the server sent after the recorded entry may come.
            if matches!(event, SessionEvent::WorldReset) {
                self.entering_at = None;
            }
            for (id, instance) in arrived {
                if self.objects.world.weenie(id).is_some() {
                    net.session.begin_weenie_arrival(id);
                }
                if self.objects.world.physics(id).is_none() {
                    continue;
                }
                net.session.begin_object_arrival(id, instance);
                while net.session.process_next_object_ui(id, now) {
                    self.deliver(net);
                }
                for blob in net.session.take_object_message(id) {
                    net.session.process_object_message(&blob, now);
                    self.deliver(net);
                }
            }
        }
    }

    /// The pre-game's due answers.
    fn pregame_step(&mut self) {
        while self
            .pregame_due
            .front()
            .is_some_and(|(t, _)| *t <= self.now)
        {
            let Some((_, step)) = self.pregame_due.pop_front() else {
                break;
            };
            match step {
                PregameStep::Refuse(code) => {
                    self.outcomes.push(Outcome::LoginFailed { code });
                }
                PregameStep::Enter(name) => {
                    let objects = self
                        .pregame
                        .as_ref()
                        .map(|p| p.objects.clone())
                        .unwrap_or_default();
                    self.enter_scripted(&name, objects);
                }
                PregameStep::List => {
                    self.objects = ObjectStream::new();
                    self.hud = Hud::new();
                    self.scripted = None;
                    self.places = ScriptedPlaces::default();
                    self.session.phase = SessionPhase::CharacterSelect;
                }
            }
        }
    }

    /// What the frame asked of the character's body and of the session.
    fn carry_out(&mut self, nav: &[NavRequest], session: &[SessionRequest]) {
        for n in nav {
            match *n {
                NavRequest::Face(h) => {
                    self.moves.push(format!("face {h:.0}"));
                    self.places.turning_to = Some(f64::from(h));
                }
                NavRequest::Heading(h) => {
                    // A frame's part of steering: the body's at once, and no move of its own.
                    self.places.turning_to = None;
                    if let Some(p) = self.places.player.as_mut() {
                        dereth_primitives::frame::set_heading(&mut p.frame, h);
                    }
                }
                NavRequest::Autorun(on) => {
                    self.moves
                        .push(format!("autorun {}", if on { "on" } else { "off" }));
                    self.places.autorun = on;
                }
                NavRequest::Sit(sit) => self
                    .moves
                    .push(if sit { "sit" } else { "stand" }.to_owned()),
                NavRequest::Hold(key, down) => {
                    self.moves.push(format!(
                        "{} {}",
                        if down { "hold" } else { "let go" },
                        nav_key_name(key)
                    ));
                    if let Some(leap) = self.places.hold(key, down, self.now) {
                        self.moves.push(leap);
                    }
                }
                NavRequest::CancelJump => {
                    self.moves.push("put down jump".into());
                    self.places.charging = None;
                }
            }
        }
        for s in session {
            match *s {
                SessionRequest::LogOn(gid) => {
                    let name = self
                        .session
                        .characters
                        .iter()
                        .find(|(id, _)| *id == gid)
                        .map(|(_, n)| n.clone())
                        .unwrap_or_default();
                    self.moves.push(format!("log_on {name}"));
                    self.session.phase = SessionPhase::Entering;
                    let still = self
                        .pregame
                        .as_mut()
                        .and_then(|p| {
                            let i = p.still_in_world.iter().position(|n| *n == name)?;
                            Some(p.still_in_world.remove(i))
                        })
                        .is_some();
                    let at = self.now + SCRIPTED_LATENCY;
                    if still {
                        self.pregame_due.push_back((at, PregameStep::Refuse(0x0D)));
                        self.pregame_due.push_back((at, PregameStep::List));
                    } else {
                        self.pregame_due.push_back((at, PregameStep::Enter(name)));
                    }
                }
                SessionRequest::LogOff => {
                    self.moves.push("log_off".into());
                    self.pregame_due
                        .push_back((self.now + SCRIPTED_LATENCY, PregameStep::List));
                }
                SessionRequest::Quit => self.moves.push("quit".into()),
            }
        }
    }

    /// One host frame at the current time: the scripted server's due answers, the host's step,
    /// then the interaction step for what it asked.
    pub fn frame(&mut self) {
        self.network_step();
        let mut due = Vec::new();
        while self.replies.front().is_some_and(|(t, _)| *t <= self.now) {
            due.push(self.replies.pop_front().expect("front exists").1);
        }
        if !due.is_empty() {
            self.apply(&due);
        }
        // As the client's frame does, once a frame with or without the server's messages: the
        // lines the client printed itself since the last frame (a request's refusal, a spell's
        // Casting line) are shown, and reach the plugins, in this one.
        self.keep_hud_clock();
        let lines = self.hud.apply_events_with_combat_mode_handler(
            &[],
            &mut self.objects.world,
            &mut dereth_client_runtime::hud::NoPanels,
            None,
            &mut |_, _| {},
        );
        self.chat.extend(lines);
        // Doors used a moment ago open: their bodies ethereal, and walked through. The server
        // says so by the door's motion alone, so the state it described stays as it was.
        while self
            .door_openings
            .front()
            .is_some_and(|(t, _)| *t <= self.now)
        {
            let Some((_, door)) = self.door_openings.pop_front() else {
                break;
            };
            self.places.closed_doors.remove(&door);
            self.places.opened_doors.insert(door);
        }
        self.pregame_step();
        let chat = std::mem::take(&mut self.chat);
        let outcomes = std::mem::take(&mut self.outcomes);
        let typed = std::mem::take(&mut self.typed);
        let messages = std::mem::take(&mut self.messages);
        if let Some(h) = self.history.as_mut() {
            h.extend(
                messages
                    .iter()
                    .filter(|m| m.dir == dereth_protocol::codecs::Dir::S2c)
                    .map(|m| m.blob.clone()),
            );
        }
        let locked = std::mem::take(&mut self.lock_answers);
        let body = self.scripted_body();
        let light = self
            .world_light
            .filter(|_| self.scripted.is_some())
            .map(|own| WorldLight::floored(own, self.light_floor));
        if let Some((t, at)) = self.unix_clock {
            #[allow(clippy::cast_possible_truncation)] // a test's seconds
            let since = (self.now - at).floor() as i64;
            self.objects.world.scroll.now_unix = t + since;
        }
        let mut out = {
            let view = self.hud.view(&self.objects);
            let frame = HookFrame::new(
                &view,
                &self.objects.world,
                self.interaction.command_table(),
                self.now,
                self.now,
                &chat,
                &typed,
            )
            .with_outcomes(&outcomes)
            .with_locked(&locked)
            .with_messages(&messages)
            .with_screen(self.screen_facts.as_ref())
            .with_session(Some(&self.world_name), None)
            .with_pregame(&self.session)
            .with_attack_ready(self.interaction.ready_for_attack(&self.objects.world))
            .with_body(body)
            .with_light(light);
            let stream = StreamPlaces {
                player: None,
                objects: &self.objects,
                autorun: false,
                sight: None,
            };
            let places: &dyn Places = if self.scripted.is_some() {
                &self.places
            } else {
                &stream
            };
            let mut frame = frame
                .with_places(places)
                .with_control(self.player_moves, self.server_takes_control)
                .with_travel(&self.travel.status, Some(&self.travel.store))
                .with_world_places(
                    (!self.world_places.places().is_empty()).then_some(&self.world_places),
                )
                .with_map_places(
                    (!self.map_places.is_empty()).then_some(self.map_places.as_slice()),
                );
            self.host.set_retail_pages(self.pages.clone());
            self.host.set_dragging(self.dragging);
            self.host.step(&mut frame);
            frame.into_output()
        };
        let requests = out.take_marked_requests();
        for (_, object) in self.host.take_drag_requests() {
            self.dragging = Some(object);
        }
        for (page, open) in self.host.take_page_requests() {
            if let Some(o) = self.pages.get_mut(&page) {
                *o = open;
            }
        }
        self.keys.serve(&mut self.host);
        self.server_takes_control = false;
        self.light_floor = out.light_floor;
        for sound in &out.sounds {
            use dereth_client_runtime::frame_hook::SoundSource;
            let what = match &sound.source {
                SoundSource::Game(id) => format!("game {:#010X}", id.0),
                SoundSource::File(path) => format!("file {path}"),
            };
            self.played.push(format!("{what} {}", sound.volume));
        }
        self.carry_out(&out.nav, &out.session);
        if let Some(notice) = &out.logout_notice {
            self.moves
                .push(format!("notice {}: {}", notice.plugin, notice.text));
        }
        for &(key, down) in &out.camera {
            self.moves.push(format!(
                "{} camera {}",
                if down { "press" } else { "let go" },
                key.name()
            ));
        }
        for r in out.travel {
            self.travel.request(r);
        }
        if self.scripted.is_some() {
            self.travel.step(
                self.now,
                1.0 / self.frame_rate,
                &mut self.places,
                std::mem::take(&mut self.player_moves),
            );
            self.moves.append(&mut self.travel.moves);
        } else {
            self.player_moves = false;
        }
        self.hidden
            .extend(out.hidden.iter().map(|&i| chat[i].clone()));
        self.printed.extend(out.printed);
        self.notes.append(&mut self.host.take_notes());
        if let Some(v) = out.verbs {
            // As the client does: the claimed verbs are the interaction's, for the lines that
            // reach it from now on.
            self.interaction.set_extension_verbs(v.clone());
            self.verbs = v;
        }
        // The client's frame runs its UI requests every frame, which keeps the craft questions'
        // clock; here they run only when there are some, so the clock is kept as the frame's.
        self.interaction.craft_clock = self.now;
        // The corpse or chest the host asked to close this frame: the use that closes it is
        // answered as a server answers a use of the container one is looking into.
        let closing: Vec<ObjectId> = requests
            .iter()
            .filter_map(|(r, _)| match r {
                dereth_client_contract::UiRequest::CloseExternalContainer(id) => Some(*id),
                _ => None,
            })
            .collect();
        // As the client's frame does: the plugins' requests, then what the player asked for in
        // the UI step, carried out together.
        let player = std::mem::take(&mut self.player_requests);
        if !requests.is_empty() || !player.is_empty() {
            self.interaction.queue_marked(requests);
            self.interaction.queue(Vec::new(), player);
            let _ = self.interaction.run_ui_requests(
                &mut self.objects.world,
                true,
                ServerTime(self.now),
            );
        }
        // A line the client took for an extension's command reaches the plugins at the next frame.
        self.typed
            .extend(self.interaction.take_extension_commands());
        if self.scripted.is_none() {
            // The rest of the client's frame after its plugins: the tunnel's step, whose lines
            // reach the chat at the next frame.
            let view =
                dereth_client_contract::teleport::TeleportInputs::default().game_view_distance;
            self.teleport.use_time(self.now, false, view);
            for (channel, text) in self.teleport.take_notices() {
                self.objects
                    .world
                    .scroll
                    .on_display_string_info(channel, &text);
            }
            self.world_objects_step();
        }
        if self.scripted.is_some() {
            // The frame's combat step: the power bar that turns a click into a swing, and a combat
            // toggle asked for (with no scene there is nothing to target automatically). The
            // scripted body is always settled: no motions pending.
            let world = &mut self.objects.world;
            let attack_ready = world.ready_position_mode_arm(true, false);
            self.interaction
                .run_power_bar(world, attack_ready, LocalTime(self.now));
            let ready = world.ready_position_mode_arm(false, false);
            let phys = dereth_client_runtime::selection_geometry::SceneSelectionPhysics::new(
                None,
                &self.objects,
            );
            self.interaction.run_combat_mode_toggle(
                &mut self.objects.world,
                ready,
                &phys,
                25.0,
                LocalTime(self.now),
            );
        }
        {
            let sent = self.interaction.take_pending_requests();
            // Item buffs that took effect: the item's appraised spells gain them.
            let mut on_items: Vec<(u32, u32)> = Vec::new();
            // Doors used: each opens a moment later, unless it is locked.
            let mut opening: Vec<u32> = Vec::new();
            // Sales, purchases, salvages and merges: what each does to the world.
            let mut deals: Vec<Deal> = Vec::new();
            if let Some(s) = &self.scripted {
                for r in &sent {
                    match r {
                        Request::VendorSell(m) => deals.push(Deal::Sell(
                            m.vendor_id,
                            m.items.iter().map(|i| i.iid).collect(),
                        )),
                        Request::VendorBuy(m) => deals.push(Deal::Buy(
                            m.vendor_id,
                            m.items.iter().map(|i| (i.iid, i.amount)).collect(),
                        )),
                        Request::CreateTinkeringTool(m) => {
                            deals.push(Deal::Salvage(m.items.clone()));
                        }
                        Request::StackableMerge(m) => {
                            deals.push(Deal::Merge(m.merge_from, m.merge_to, m.amount));
                        }
                        // A lockpick used on a locked door whose appraisal tells its lock's
                        // resistance (a lock that can be picked) unlocks it.
                        Request::UseWithTargetEvent(m)
                            if s.object(m.object).is_some_and(|o| {
                                o.obj_type & dereth_rules::weenie::item_type::KEY != 0
                            }) && s.object(m.target).is_some_and(|o| {
                                o.door.is_some_and(|d| d.locked)
                                    && o.ints.iter().any(|(k, _)| *k == RESIST_LOCKPICK)
                            }) =>
                        {
                            deals.push(Deal::Unlock(m.target));
                        }
                        Request::UseWithTargetEvent(m)
                            if s.object(m.target).is_some_and(|o| o.remade_as.is_some()) =>
                        {
                            deals.push(Deal::Remake(m.object, m.target));
                        }
                        _ => {}
                    }
                    if let Request::UseEvent(m) = r {
                        match s.object(m.object).and_then(|o| o.door) {
                            Some(d) if !d.locked => opening.push(m.object.0),
                            Some(_) => self.lock_answers.push(m.object),
                            None => {}
                        }
                    }
                    // A change of stance, where the run plays them: the body plays it from the
                    // server's answer.
                    if let Request::ChangeCombatMode(_) = r {
                        if self.stance_motion {
                            let from = self.now + SCRIPTED_LATENCY;
                            self.stance = Some((from, from + SCRIPTED_STANCE));
                        }
                    }
                    let mut answers: Vec<(f64, SessionEvent)> = Vec::new();
                    let mut failed = false;
                    let delay = match r {
                        // As the server answers an attack with repeating attacks off: nothing
                        // until the swing ends, then the end of the attack sequence
                        // (`ActionCancelled`); a refused one, the refusal and that end at once.
                        Request::TargetedMeleeAttack(_) | Request::TargetedMissileAttack(_) => {
                            use dereth_protocol::combat::CombatHandleAttackDoneEvent;
                            let end = ui_event(&CombatHandleAttackDoneEvent {
                                error: if self.repeat_attacks { 0 } else { 0x0036 },
                            });
                            if let Some(code) = self.attack_refusals.pop_front() {
                                answers.push((
                                    SCRIPTED_LATENCY,
                                    ui_event(&dereth_protocol::comms::CommunicationWeenieError {
                                        error_type: code,
                                    }),
                                ));
                                answers.push((SCRIPTED_LATENCY, end));
                            } else {
                                answers.push((self.swing_seconds, end));
                            }
                            SCRIPTED_LATENCY
                        }
                        // A pickup from the world, or a put into it, where the run plays them: the
                        // character stoops, the item arrives, and the character rises; one asked
                        // for while the last is still played waits for it to end.
                        Request::PutItemInContainer(_) | Request::GetAndWieldItem(_)
                            if self.pickup_motion && {
                                let (item, into) = match r {
                                    Request::PutItemInContainer(m) => (m.item, Some(m.container)),
                                    Request::GetAndWieldItem(m) => (m.item, None),
                                    _ => unreachable!(),
                                };
                                self.holds(item) != into.is_none_or(|c| self.holds(c))
                            } =>
                        {
                            let start = self
                                .pickup
                                .map_or(self.now, |p| self.now.max(p.free - SCRIPTED_LATENCY));
                            let at_peace = self.objects.world.combat.combat_mode
                                == dereth_client_model::combat::CombatMode::NonCombat;
                            let length = if at_peace {
                                SCRIPTED_PICKUP
                            } else {
                                SCRIPTED_PICKUP_IN_STANCE
                            };
                            let stoop = start + SCRIPTED_LATENCY;
                            let arrive = stoop + length;
                            self.pickup = Some(ScriptedPickup {
                                stoop,
                                arrive,
                                risen: arrive + length,
                                free: arrive + SCRIPTED_PICKUP,
                            });
                            arrive - self.now
                        }
                        Request::CastUntargetedSpell(_) | Request::CastTargetedSpell(_) => {
                            let (spell, target) = match r {
                                Request::CastTargetedSpell(m) => (m.spell_id, m.target.0),
                                Request::CastUntargetedSpell(m) => (m.spell_id, s.player),
                                _ => unreachable!(),
                            };
                            // The server holds the character busy until a pickup's motion ends.
                            let busy = self.pickup.is_some_and(|p| self.now < p.free);
                            if busy {
                                answers.push((
                                    SCRIPTED_LATENCY,
                                    ui_event(&dereth_protocol::objects::ItemUseDone {
                                        failure_type: TOO_BUSY,
                                    }),
                                ));
                                failed = true;
                            } else if let Some(code) = self.cast_failures.pop_front() {
                                answers.push((
                                    SCRIPTED_LATENCY,
                                    ui_event(&dereth_protocol::objects::ItemUseDone {
                                        failure_type: code,
                                    }),
                                ));
                                failed = true;
                            } else if let Some(text) = self.cast_refusals.pop_front() {
                                answers.push((
                                    SCRIPTED_LATENCY,
                                    ui_event(
                                        &dereth_protocol::comms::CommunicationTransientString {
                                            text,
                                        },
                                    ),
                                ));
                            } else if self.casts_land && target == s.player {
                                let category = self
                                    .hud
                                    .spell_table
                                    .as_ref()
                                    .and_then(|t| t.spells.get(&spell))
                                    .map_or(0, |b| b.category);
                                answers.push((
                                    SCRIPTED_LATENCY,
                                    ui_event(&dereth_protocol::qualities::MagicUpdateEnchantment(
                                        dereth_protocol::types::qualities::Enchantment {
                                            id: spell,
                                            category_word: category,
                                            duration: 1800.0,
                                            caster: ObjectId(s.player),
                                            // An additive, beneficial raise of an attribute.
                                            smod: dereth_protocol::types::qualities::StatMod {
                                                kind: 0x0200_8001,
                                                key: 1,
                                                value: 10.0,
                                            },
                                            ..Default::default()
                                        },
                                    )),
                                ));
                            } else if self.casts_land {
                                on_items.push((target, spell));
                            }
                            SCRIPTED_LATENCY
                        }
                        _ => SCRIPTED_LATENCY,
                    };
                    // A command typed: the server answers in the order the commands came, each
                    // whole before the next (a later one's lines after the last of an earlier's).
                    if let Request::Talk(m) = r {
                        if m.message.starts_with('@') {
                            let after = self
                                .replies
                                .back()
                                .map_or(0.0, |(t, _)| (t - self.now - delay).max(0.0));
                            for (at, e) in self.command_answer(&m.message) {
                                answers.push((delay + after + at, e));
                            }
                        }
                    }
                    match r {
                        // An abandon of a contract the character holds: the server takes it away.
                        Request::SocialAbandonContract(m)
                            if self
                                .objects
                                .world
                                .contract_trackers()
                                .contains_key(&m.contract_id) =>
                        {
                            answers.push((
                                delay,
                                ScriptedTracker {
                                    id: m.contract_id,
                                    remove: true,
                                    ..ScriptedTracker::default()
                                }
                                .event(),
                            ));
                        }
                        Request::UseEvent(m) if closing.contains(&m.object) => {
                            answers.push((
                                delay,
                                ui_event(
                                    &dereth_protocol::objects::ItemStopViewingObjectContents {
                                        object: m.object,
                                    },
                                ),
                            ));
                            answers.push((
                                delay,
                                ui_event(&dereth_protocol::objects::ItemUseDone {
                                    failure_type: 0,
                                }),
                            ));
                        }
                        _ if !failed => {
                            answers.extend(s.answer(r).into_iter().map(|e| (delay, e)));
                        }
                        _ => {}
                    }
                    for (delay, e) in answers {
                        // In time order, after any answer due at the same time.
                        let at = self.now + delay;
                        let i = self.replies.partition_point(|(t, _)| *t <= at);
                        self.replies.insert(i, (at, e));
                    }
                }
            }
            for door in opening {
                self.door_openings
                    .push_back((self.now + SCRIPTED_LATENCY, door));
            }
            for d in deals {
                self.deal(d);
            }
            if let Some(s) = &mut self.scripted {
                for (item, spell) in on_items {
                    if let Some(o) = s.objects.iter_mut().find(|o| o.id == item) {
                        o.spells.push(spell | 0x8000_0000);
                    }
                }
            }
            for r in &sent {
                dereth_client_runtime::requests::send_request(&mut self.wire, r);
            }
            self.messages
                .extend(self.wire.take_sent().into_iter().map(WireMessage::sent));
            self.sent.extend(sent);
        }
        assert_shapes();
    }

    /// The pyreals the scripted character carries.
    #[must_use]
    pub fn coins(&self) -> i32 {
        self.objects
            .world
            .player_qualities()
            .map_or(0, |q| q.inq_int(COIN_VALUE))
    }

    /// The scripted character carries `n` pyreals.
    pub fn set_coins(&mut self, n: i32) {
        self.set_player_int(COIN_VALUE, n);
    }

    /// The scripted character's integer property `key` (a game property number) made `n`: its
    /// level, say.
    pub fn set_player_int(&mut self, key: u32, n: i32) {
        use dereth_client_model::{StatKey, StatType, StatValue};
        if let Some(q) = self.objects.world.player_qualities_mut() {
            q.set(StatKey::new(StatType::Int, key), StatValue::Int(n));
        }
    }

    /// The scripted character's boolean property `key` (a game property number) made `on`: the
    /// administrator flag, say.
    pub fn set_player_bool(&mut self, key: u32, on: bool) {
        use dereth_client_model::{StatKey, StatType, StatValue};
        if let Some(q) = self.objects.world.player_qualities_mut() {
            q.set(StatKey::new(StatType::Bool, key), StatValue::Bool(on));
        }
    }

    /// A new object of the scripted world's, in the character's pack.
    fn make(&mut self, mut o: ScriptedObject) -> u32 {
        o.id = self.next_object;
        self.next_object += 1;
        o.container = Some(self.player_id);
        o.place = None;
        let player = self.player_id;
        insert_objects(&mut self.objects.world, player, std::slice::from_ref(&o));
        let id = o.id;
        if let Some(s) = self.scripted.as_mut() {
            s.objects.push(o);
        }
        id
    }

    /// An object of the scripted world's gone (sold, salvaged, merged away).
    fn unmake(&mut self, id: ObjectId) {
        self.objects.world.server_says_remove(
            id,
            ServerTime(self.now),
            &mut dereth_client_model::NullSink,
        );
        if let Some(s) = self.scripted.as_mut() {
            s.objects.retain(|o| o.id != id.0);
        }
    }

    /// A scripted object's description changed: the world's copy takes it.
    fn remake(&mut self, o: &ScriptedObject) {
        let player = self.player_id;
        let fresh = weenie_of(o, player).pwd;
        if let Some(w) = self.objects.world.tables.weenies.get_mut(ObjectId(o.id)) {
            w.pwd.name = fresh.name;
            w.pwd.stack_size = fresh.stack_size;
            w.pwd.value = fresh.value;
            w.pwd.workmanship = fresh.workmanship;
            w.pwd.structure = fresh.structure;
        }
        if let Some(s) = self.scripted.as_mut() {
            if let Some(x) = s.objects.iter_mut().find(|x| x.id == o.id) {
                *x = o.clone();
            }
        }
    }

    fn scripted_object(&self, id: ObjectId) -> Option<ScriptedObject> {
        self.scripted.as_ref()?.object(id).cloned()
    }

    /// The character pays `cost` of the item named `name` from its stacks in the pack, when it
    /// holds that many: emptied stacks are gone.
    fn spend(&mut self, name: &str, cost: i64) -> bool {
        let Some(s) = self.scripted.as_ref() else {
            return false;
        };
        if i64::from(s.held(name)) < cost {
            return false;
        }
        let player = self.player_id;
        let stacks: Vec<ScriptedObject> = s
            .objects
            .iter()
            .filter(|o| o.container == Some(player) && o.name == name)
            .cloned()
            .collect();
        let mut owed = cost;
        for mut o in stacks {
            if owed == 0 {
                break;
            }
            let have = i64::from(o.stack.unwrap_or(1));
            if have <= owed {
                owed -= have;
                self.unmake(ObjectId(o.id));
            } else {
                o.stack = u16::try_from(have - owed).ok();
                owed = 0;
                self.remake(&o);
            }
        }
        true
    }

    /// The scripted server's answer to a sale, a purchase, a salvage or a merge, in the world: the
    /// items and pyreals change hands (and the vendor shows its wares again, which ends the
    /// client's request), the salvaged items become bags of their materials, stacks merge.
    fn deal(&mut self, d: Deal) {
        use dereth_rules::weenie::item_type;
        match d {
            Deal::Remake(item, target) => {
                if let Some(o) = self.scripted_object(target) {
                    self.unmake(item);
                    // Gone at once, as the server deletes it: out of its slot, and nothing of it
                    // left to read.
                    self.unmake(target);
                    self.remove(target.0);
                    self.make(ScriptedObject {
                        name: o.remade_as.clone().unwrap_or_default(),
                        worn: false,
                        remade_as: None,
                        ..o
                    });
                }
            }
            Deal::Unlock(door) => {
                self.places.locked_doors.remove(&door.0);
                if let Some(s) = self.scripted.as_mut() {
                    if let Some(d) = s
                        .objects
                        .iter_mut()
                        .find(|o| o.id == door.0)
                        .and_then(|o| o.door.as_mut())
                    {
                        d.locked = false;
                    }
                }
            }
            Deal::Sell(vendor, items) => {
                let mut paid = 0i64;
                for it in items {
                    if let Some(w) = self.objects.world.weenie(it) {
                        paid += i64::from(w.pwd.value.unwrap_or(0));
                        self.unmake(it);
                    }
                }
                let coins = i64::from(self.coins()) + paid;
                self.set_coins(i32::try_from(coins).unwrap_or(i32::MAX));
                self.vendor_answers(vendor, 0);
            }
            Deal::Buy(vendor, rows) => {
                let wanted: Vec<(ScriptedObject, i32)> = rows
                    .into_iter()
                    .filter_map(|(id, n)| Some((self.scripted_object(id)?, n)))
                    .filter(|(o, n)| o.stock.is_none_or(|left| left >= *n))
                    .collect();
                let terms = self
                    .scripted_object(vendor)
                    .and_then(|o| o.vendor)
                    .unwrap_or_default();
                // Each row at the vendor's price, as the client prices it.
                let cost: i64 = wanted
                    .iter()
                    .map(|(o, n)| {
                        let unit = i32::try_from(o.value).unwrap_or(i32::MAX);
                        i64::from(dereth_rules::vendor::sell_price(
                            unit,
                            o.obj_type,
                            terms.sell_rate.unwrap_or(1.0),
                            *n,
                        ))
                    })
                    .sum();
                let spent = if terms.currency.is_some() {
                    i32::try_from(cost).unwrap_or(i32::MAX)
                } else {
                    0
                };
                let paid = match &terms.currency {
                    None if cost <= i64::from(self.coins()) => {
                        let left = i64::from(self.coins()) - cost;
                        self.set_coins(i32::try_from(left).unwrap_or(0));
                        true
                    }
                    Some((name, _)) => self.spend(name, cost),
                    None => false,
                };
                if paid {
                    if let Some(s) = self.scripted.as_mut() {
                        for (o, n) in &wanted {
                            if let Some(x) = s.objects.iter_mut().find(|x| x.id == o.id) {
                                x.stock = x.stock.map(|left| left - n);
                            }
                        }
                    }
                    for (o, n) in wanted {
                        let stacks = o.max_stack.is_some_and(|m| m > 1);
                        let unit = o.value;
                        let copies = if stacks { 1 } else { n.max(0) };
                        for _ in 0..copies {
                            let mut item = o.clone();
                            if stacks {
                                item.stack = u16::try_from(n).ok();
                                item.value = unit * u32::try_from(n).unwrap_or(0);
                            }
                            item.stock = None;
                            self.make(item);
                        }
                    }
                }
                self.vendor_answers(vendor, if paid { spent } else { 0 });
            }
            Deal::Salvage(items) => {
                // Each salvage makes bags of its own, a material's units filling one before the
                // next, as the server makes them.
                let mut made = Vec::new();
                for it in items {
                    let Some(o) = self.scripted_object(it) else {
                        continue;
                    };
                    self.unmake(it);
                    let work = o.workmanship.unwrap_or(1.0);
                    let units = if o.obj_type & item_type::TINKERING_MATERIAL != 0 {
                        o.structure.unwrap_or(0)
                    } else {
                        // As many units as its workmanship, at least one.
                        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                        let u = work.round().max(1.0) as u16;
                        u
                    };
                    self.add_salvage(o.material.unwrap_or(0), units, work, &mut made);
                }
            }
            Deal::Merge(from, to, amount) => {
                if let (Some(mut a), Some(mut b)) =
                    (self.scripted_object(from), self.scripted_object(to))
                {
                    let room =
                        i32::from(b.max_stack.unwrap_or(1)) - i32::from(b.stack.unwrap_or(1));
                    let moved = amount.min(room).min(i32::from(a.stack.unwrap_or(1))).max(0);
                    let unit = a.value / u32::from(a.stack.unwrap_or(1)).max(1);
                    let moved = u16::try_from(moved).unwrap_or(0);
                    b.stack = Some(b.stack.unwrap_or(1) + moved);
                    b.value += unit * u32::from(moved);
                    self.remake(&b);
                    let left = a.stack.unwrap_or(1).saturating_sub(moved);
                    if left == 0 {
                        self.unmake(from);
                    } else {
                        a.stack = Some(left);
                        a.value = unit * u32::from(left);
                        self.remake(&a);
                    }
                }
                self.objects.world.request_lock.clear();
            }
        }
    }

    /// `units` of salvage of `material` at workmanship `work` into the pack: into the first bag
    /// of that material with room of those this salvage `made`, the rest into a new bag, a bag
    /// holding at most [`BAG_UNITS`]; a bag's workmanship is the average of its units'.
    fn add_salvage(&mut self, material: u32, mut units: u16, work: f32, made: &mut Vec<u32>) {
        use dereth_rules::weenie::item_type;
        while units > 0 {
            let bag = self.scripted.as_ref().and_then(|s| {
                s.objects
                    .iter()
                    .find(|o| {
                        made.contains(&o.id)
                            && o.material == Some(material)
                            && o.structure.unwrap_or(0) < BAG_UNITS
                    })
                    .cloned()
            });
            let mut bag = bag.unwrap_or_else(|| ScriptedObject {
                name: "Salvage".into(),
                obj_type: item_type::TINKERING_MATERIAL,
                material: Some(material),
                workmanship: Some(work),
                structure: Some(0),
                ..ScriptedObject::default()
            });
            let had = bag.structure.unwrap_or(0);
            let put = units.min(BAG_UNITS - had);
            let total = had + put;
            bag.workmanship = Some(
                (bag.workmanship.unwrap_or(work) * f32::from(had) + work * f32::from(put))
                    / f32::from(total.max(1)),
            );
            bag.structure = Some(total);
            bag.value = u32::from(total) * 10;
            bag.name = format!("Salvage ({total})");
            if bag.id == 0 {
                made.push(self.make(bag));
            } else {
                self.remake(&bag);
            }
            units -= put;
        }
    }

    /// The vendor shows its wares again, a moment later, then the use is acknowledged: the
    /// server's answer to a sale or a purchase, which ends the client's request.
    fn vendor_answers(&mut self, vendor: ObjectId, spent: i32) {
        let Some(s) = &self.scripted else {
            return;
        };
        let Some(v) = s.object(vendor).and_then(|o| o.vendor.as_ref()) else {
            return;
        };
        let at = self.now + SCRIPTED_LATENCY;
        for e in [
            ui_event(&s.vendor_info(vendor, v, spent)),
            ui_event(&dereth_protocol::objects::ItemUseDone { failure_type: 0 }),
        ] {
            let i = self.replies.partition_point(|(t, _)| *t <= at);
            self.replies.insert(i, (at, e));
        }
    }

    /// The player types `line` into the chat bar: a claimed command reaches the plugin at the next
    /// frame; anything else is ignored here.
    pub fn type_line(&mut self, line: &str) {
        if let Some(c) = claim_line(line, &self.verbs, self.interaction.command_table()) {
            self.typed.push(c);
        } else if line.starts_with('@') {
            // A server's command goes to the server as the chat window's Send sends it.
            self.interaction.queue(
                Vec::new(),
                vec![dereth_client_contract::UiRequest::ChatLine {
                    text: line.to_owned(),
                    window: 0,
                }],
            );
            let _ = self.interaction.run_ui_requests(
                &mut self.objects.world,
                true,
                ServerTime(self.now),
            );
        }
        self.frame();
    }

    fn input(&mut self, plugin: &str, path: &str, input: impl FnOnce(String) -> UiInput) {
        let (window, node) = path
            .split_once('.')
            .unwrap_or_else(|| panic!("{path}: want window.node"));
        self.host
            .ui_input(plugin, window, input(node.to_owned()))
            .unwrap_or_else(|e| panic!("{plugin} {path}: {e}"));
        self.frame();
    }

    /// A click on a window node, `window.node`.
    ///
    /// # Panics
    /// Panics when there is no such window or node.
    pub fn click(&mut self, plugin: &str, path: &str) {
        self.input(plugin, path, |node| UiInput::Click { node });
    }

    /// A toggle or other input changed to `value`, `window.node`.
    ///
    /// # Panics
    /// Panics when there is no such window or node.
    pub fn set(&mut self, plugin: &str, path: &str, value: Value) {
        self.input(plugin, path, |node| UiInput::Change { node, value });
    }

    /// The player chooses rows of a list (from 1), or a tab of a `tabs` node, `window.node`.
    pub fn choose(&mut self, plugin: &str, path: &str, rows: Vec<i64>) {
        self.input(plugin, path, |node| UiInput::Select {
            node,
            rows,
            column: None,
        });
    }

    /// The player clicks row `row` of a list in its column `column` (both from 1), `window.node`.
    pub fn click_cell(&mut self, plugin: &str, path: &str, row: i64, column: i64) {
        self.input(plugin, path, |node| UiInput::Select {
            node,
            rows: vec![row],
            column: Some(column),
        });
    }

    /// The player answers the host's question, by its id: `yes` or no, with the line `pick`
    /// picked.
    ///
    /// # Panics
    /// Panics when no question is up, or the host refuses the answer.
    pub fn answer(&mut self, yes: bool, pick: Option<&str>) {
        let q = self.host.question().expect("a question is up");
        let reply = dereth_client_runtime::dialogs::HostReply {
            id: q.id,
            yes,
            picked: pick.and_then(|p| q.picks.iter().position(|l| l == p)),
        };
        self.host
            .reply(&reply)
            .unwrap_or_else(|e| panic!("the answer to {:?}: {e}", q.title));
        self.frame();
    }

    /// A plugin's console lines.
    #[must_use]
    pub fn console(&self, plugin: &str) -> Vec<String> {
        self.host.console(plugin).unwrap_or_default()
    }

    /// The local lines the plugins printed, in order.
    #[must_use]
    pub fn printed(&self) -> Vec<String> {
        self.printed.iter().map(|m| m.body.clone()).collect()
    }

    /// Keep a record of what the host does with its plugins from now on ([`Self::notes`]).
    pub fn keep_notes(&mut self) {
        self.host.keep_notes();
    }

    /// What the host did with its plugins, in order, since [`Self::keep_notes`].
    pub fn notes(&mut self) -> &[dereth_plugin_host::Note] {
        self.notes.append(&mut self.host.take_notes());
        &self.notes
    }

    /// The incoming lines the plugins hid, in order.
    #[must_use]
    pub fn hidden(&self) -> Vec<String> {
        self.hidden.iter().map(|m| m.body.clone()).collect()
    }

    /// The messages the client sent for the plugins, as [`intent_text`] lines, in order.
    #[must_use]
    pub fn sent(&self) -> Vec<String> {
        self.sent.iter().map(intent_text).collect()
    }

    /// Every window of every plugin, as the host keeps it: `window <plugin> <id> open=<bool>`, the
    /// size the player gave it (`size=<w>x<h>`) and `minimized=true` when the player rolled it up,
    /// and then the tree.
    #[must_use]
    pub fn ui_dump(&self) -> String {
        self.host.windows_text()
    }

    /// Every open window laid out as a host with no display lays it out (each character a cell), at
    /// the size its plugin keeps for it or else its natural size: `window <plugin> <window>`, then
    /// its nodes' places and sizes (`dereth_plugin_api::layout::dump`).
    #[must_use]
    pub fn layout_dump(&self) -> String {
        self.host.layout_text()
    }

    /// The plugin bar, `id\tstate\topen|closed` each.
    #[must_use]
    pub fn bar(&self) -> Vec<String> {
        self.host.bar_lines()
    }

    /// The player clicks `plugin`'s button on the plugin bar, and a frame runs.
    pub fn bar_click(&mut self, plugin: &str) {
        if let Err(e) = self.host.toggle_window(plugin) {
            panic!("the bar click went nowhere: {e}");
        }
        self.frame();
    }

    /// The player resizes `plugin`'s `window` to `width` cells by `height` lines, and a frame runs.
    pub fn resize(&mut self, plugin: &str, window: &str, width: i64, height: i64) {
        if let Err(e) = self.host.ui_input(
            plugin,
            window,
            dereth_plugin_host::UiInput::Resize { width, height },
        ) {
            panic!("the resize went nowhere: {e}");
        }
        self.frame();
    }

    /// The player presses the minimize button of `plugin`'s `window`: it rolls up to its title
    /// bar, or, rolled up, is shown whole again; and a frame runs.
    pub fn minimize(&mut self, plugin: &str, window: &str) {
        let rolled_up = self
            .host
            .window(plugin, window)
            .is_some_and(|w| w.minimized);
        let input = if rolled_up {
            dereth_plugin_host::UiInput::Restore
        } else {
            dereth_plugin_host::UiInput::Minimize
        };
        if let Err(e) = self.host.ui_input(plugin, window, input) {
            panic!("the minimize went nowhere: {e}");
        }
        self.frame();
    }

    /// The player turns the wheel over the canvas `at` (`window.node`) of `plugin`, or drags
    /// across it: `[x, y, wheel, dx, dy]` in the canvas's own pixels; then a frame runs.
    pub fn canvas(&mut self, plugin: &str, at: &str, v: [f64; 5]) {
        let (window, node) = at.split_once('.').expect("window.node");
        if let Err(e) = self.host.ui_input(
            plugin,
            window,
            dereth_plugin_host::UiInput::Canvas {
                node: node.to_owned(),
                x: v[0],
                y: v[1],
                wheel: v[2],
                dx: v[3],
                dy: v[4],
            },
        ) {
            panic!("the canvas input went nowhere: {e}");
        }
        self.frame();
    }

    /// A plugin's status word, or `absent`.
    #[must_use]
    pub fn status(&self, plugin: &str) -> String {
        self.host
            .plugins()
            .into_iter()
            .find(|p| p.id == plugin)
            .map_or_else(|| "absent".to_owned(), |p| p.status)
    }

    /// The player uses object `id` (opens a corpse or a chest, say), as a double click on it does:
    /// the request goes to the scripted server, which answers it, and a frame runs.
    pub fn player_uses(&mut self, id: u32) {
        self.interaction.queue(
            Vec::new(),
            vec![dereth_client_contract::UiRequest::Use(ObjectId(id))],
        );
        let _ =
            self.interaction
                .run_ui_requests(&mut self.objects.world, true, ServerTime(self.now));
        self.frame();
    }

    /// The player casts `spell` from the spell bar at what is selected, as a click on its Cast
    /// button does: the bar's request is carried out as the client carries it out, then a frame
    /// runs.
    pub fn player_casts(&mut self, spell: u32) {
        self.interaction.queue(
            Vec::new(),
            vec![dereth_client_contract::UiRequest::CastSpell { spell_id: spell }],
        );
        let _ =
            self.interaction
                .run_ui_requests(&mut self.objects.world, true, ServerTime(self.now));
        self.frame();
    }

    /// The player asks for `request` in the next frame, as a click in its UI step does: it is
    /// carried out after the requests the plugins make in that frame, in the same step.
    pub fn player_asks_next_frame(&mut self, request: dereth_client_contract::UiRequest) {
        self.player_requests.push(request);
    }

    /// Select object `id`, as a click in the world does.
    pub fn select(&mut self, id: u32) {
        self.objects.world.selected = Some(ObjectId(id));
        self.objects.world.selection_source =
            dereth_client_model::selection::SelectionSource::Mouse;
        self.frame();
    }

    /// The player presses the game's key for `action` (a selection key, say): the actions step
    /// carries it out as the client does, then a frame runs.
    pub fn player_presses(&mut self, action: dereth_client_contract::actions::ActionId) {
        let phys = dereth_client_runtime::selection_geometry::SceneSelectionPhysics::new(
            None,
            &self.objects,
        );
        let ready = self.objects.world.ready_position_mode_arm(true, false);
        let _ = self.interaction.run_actions(
            vec![dereth_client_contract::actions::Action::begin(action)],
            &mut self.objects.world,
            &phys,
            25.0,
            ready,
            LocalTime(self.now),
        );
        self.frame();
    }

    /// `request` is asked for by someone who does not say who (a script driving the client, say),
    /// as a client's embedder asks: it is carried out, then a frame runs.
    pub fn asked_without_saying_who(&mut self, request: dereth_client_contract::UiRequest) {
        self.interaction.queue_from(
            [request],
            dereth_client_model::selection::SelectionSource::Unknown,
        );
        let _ =
            self.interaction
                .run_ui_requests(&mut self.objects.world, true, ServerTime(self.now));
        self.frame();
    }

    /// The player picks object `id` in the world for the plugins, with the host's key for it, and
    /// a frame runs: the selection stays as it is.
    pub fn world_pick(&mut self, id: u32) {
        self.host.world_pick(ObjectId(id));
        self.frame();
    }

    /// The items the scripted character holds, in the order its packs show them (the main pack,
    /// then each side pack): id, name and stack.
    #[must_use]
    pub fn held_items(&self) -> Vec<(u32, String, u32)> {
        let w = &self.objects.world;
        let Some(player) = w.player else {
            return Vec::new();
        };
        let mut packs = vec![player];
        let mut out = Vec::new();
        if let Some(inv) = w.tables.inventories.get(player) {
            packs.extend(inv.containers.iter().copied());
        }
        for p in packs {
            let Some(inv) = w.tables.inventories.get(p) else {
                continue;
            };
            for id in &inv.items {
                if let Some(x) = w.weenie(*id) {
                    out.push((
                        id.0,
                        x.pwd.name.clone(),
                        u32::from(x.pwd.stack_size.unwrap_or(1)),
                    ));
                }
            }
        }
        out
    }

    /// The salvage bags the scripted character holds: id, units and workmanship.
    #[must_use]
    pub fn salvage_bags(&self) -> Vec<(u32, u32, f64)> {
        let w = &self.objects.world;
        self.held_items()
            .into_iter()
            .filter_map(|(id, _, _)| {
                let x = w.weenie(ObjectId(id))?;
                (x.pwd.obj_type & dereth_rules::weenie::item_type::TINKERING_MATERIAL != 0).then(
                    || {
                        (
                            id,
                            u32::from(x.pwd.structure.unwrap_or(0)),
                            f64::from(x.pwd.workmanship.unwrap_or(0.0)),
                        )
                    },
                )
            })
            .collect()
    }

    /// Where the scripted world's item `id` is now: its container, or nil.
    #[must_use]
    pub fn container_of(&self, id: u32) -> Option<u32> {
        self.objects
            .world
            .weenie(ObjectId(id))
            .and_then(|w| w.pwd.container_id)
            .map(|c| c.0)
    }
}

#[cfg(test)]
mod tests {
    use dereth_client_model::Request;
    use dereth_primitives::ObjectId;
    use dereth_protocol::items::InventoryDropItem;
    use dereth_protocol::social::{AllegianceSetMotd, FellowshipQuitRequest, SocialAddFriend};

    #[test]
    fn a_message_without_a_line_of_its_own_is_written_as_its_name_without_its_group() {
        let lines = [
            Request::DropItem(InventoryDropItem {
                item: ObjectId(0x8000_0011),
            }),
            Request::AllegianceSetMotd(AllegianceSetMotd {
                motd: "hello".into(),
            }),
            Request::FellowshipQuit(FellowshipQuitRequest { disband: 0 }),
            Request::SocialAddFriend(SocialAddFriend { name: "Bob".into() }),
        ]
        .map(|r| super::intent_text(&r));
        assert_eq!(lines, ["DropItem", "SetMotd", "Quit", "AddFriend"]);
    }
}
