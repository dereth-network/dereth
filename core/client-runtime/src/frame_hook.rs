//! The frame's one extension point: a step the product installs, run once per frame after the
//! frame's inbound messages have been applied and before the UI step.
//!
//! The runtime names nothing that plugs in here. A product installs a [`FrameHook`](crate::frame_hook::FrameHook)
//! ([`crate::app::App::install_frame_hook`]); each frame the hook is handed a [`HookFrame`](crate::frame_hook::HookFrame): the
//! game view and the object model as they stand, the chat lines this frame's messages produced
//! (not yet shown), and the extension commands the player typed since the last step. It answers
//! through the same frame: lines to hide or to print, requests for the interaction step (the same
//! requests the UI makes), and the command words it claims.
//!
//! Running here means the hook always sees a model consistent with the lines it is handed, what
//! it prints and hides is settled before the chat windows take the frame's lines, and what it asks
//! for is acted on in this frame's interaction step, as a click in the UI step would be.
//!
//! The hook also answers the server's plugin audit, `Admin_QueryPluginList` (`0x02AE`) and
//! `Admin_QueryPlugin` (`0x02B1`). With no hook installed, or a hook that declines, the client
//! answers as retail does when no third-party interface is running.

use std::any::Any;

use dereth_client_contract::chat::interface::ChatMessage;
use dereth_client_contract::feedback::RequestTag;
use dereth_client_contract::pregame::PluginNotice;
use dereth_client_contract::{GameView, UiRequest};
use dereth_client_model::cmd::CommandInterp;

/// A command line the player typed whose verb an installed hook claims.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExtensionCommand {
    /// The verb, as the hook registered it (lowercase).
    pub verb: String,
    /// Everything after the verb, with the player's own spacing, trimmed.
    pub args: String,
    /// The arguments split into words on spaces and tabs.
    pub words: Vec<String>,
}

/// The answer to one `Admin_QueryPlugin` (`0x02B1`): `Admin_QueryPluginResponse` (`0x02B2`)'s
/// fields after its context.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PluginQueryAnswer {
    pub success: bool,
    pub name: String,
    pub author: String,
    pub email: String,
    pub webpage: String,
}

/// The list answer when no third-party interface is running.
pub const PLUGIN_LIST_NOT_IN_USE: &str = "3rd party API not in use.";

/// What a single plugin query leaves in a field it has nothing for.
pub const PLUGIN_QUERY_UNKNOWN: &str = "Unknown";

impl PluginQueryAnswer {
    /// The answer when no third-party interface is running: failure, the asked name, and
    /// `Unknown` in the other three fields.
    #[must_use]
    pub fn not_in_use(asked: &str) -> Self {
        Self {
            success: false,
            name: asked.to_owned(),
            author: PLUGIN_QUERY_UNKNOWN.to_owned(),
            email: PLUGIN_QUERY_UNKNOWN.to_owned(),
            webpage: PLUGIN_QUERY_UNKNOWN.to_owned(),
        }
    }
}

/// A step run once per frame (see the module documentation).
pub trait FrameHook: std::fmt::Debug {
    /// This frame's step.
    fn step(&mut self, frame: &mut HookFrame<'_>);

    /// The `Admin_QueryPluginListResponse` (`0x02AF`) text, or `None` to answer as a client with
    /// no third-party interface.
    fn plugin_list(&self) -> Option<String> {
        None
    }

    /// The answer to `Admin_QueryPlugin` (`0x02B1`) for `asked`, or `None` to answer as a client
    /// with no third-party interface.
    fn plugin_query(&self, asked: &str) -> Option<PluginQueryAnswer> {
        let _ = asked;
        None
    }

    /// Whether the hook reads the frame's messages ([`HookFrame::messages`]): while it does not,
    /// the client keeps no copy of them.
    fn wants_messages(&self) -> bool {
        false
    }

    /// Whether the hook wants frames at the tick's pace even where the window's limit draws
    /// fewer ([`dereth_client_contract::options::frame_rate::PLUGIN_TICK_SPACING_US`]): while
    /// it does, the frames between the drawn ones run everything but the drawing.
    fn wants_ticks(&self) -> bool {
        false
    }

    /// The hook as `Any`, so that the product that installed it can reach its own type again.
    fn as_any(&self) -> &dyn Any;

    /// The hook as `Any`, mutably.
    fn as_any_mut(&mut self) -> &mut dyn Any;
}

/// One frame, as the hook sees it and answers it.
pub struct HookFrame<'a> {
    /// The read-only view the retail UI reads.
    pub view: &'a dyn GameView,
    /// The object model.
    pub world: &'a dereth_client_model::World,
    /// The client's command table, to tell the client's own commands from extension ones.
    pub commands_table: &'a CommandInterp,
    /// The world clock this frame, in seconds (the server's time once synchronized).
    pub server_time: f64,
    /// The frame clock this frame, in seconds since the client started: simulated in a
    /// fixed-step run, so the same frame of a replay always reads the same time.
    pub local_time: f64,
    /// The chat lines this frame's messages produced, in order, not yet shown.
    pub chat: &'a [ChatMessage],
    /// The extension commands typed since the last step, in order.
    pub typed: &'a [ExtensionCommand],
    /// What the server said this frame about the player's own requests, in order.
    pub outcomes: &'a [Outcome],
    /// The world's name, as the server gave it at login, once known.
    pub world_name: Option<&'a str>,
    /// The account logged in, once known.
    pub account: Option<&'a str>,
    /// The session as the pre-game screens see it: its phase and the character list.
    pub session: &'a SessionFacts,
    /// Where the player and the objects are.
    pub places: &'a dyn Places,
    /// Whether the player moved the character themselves this frame (a movement key or button,
    /// pressed or released): the player's own movement takes precedence over a hook's.
    pub player_input: bool,
    /// Whether the server took control of the character's movement since the hook last ran (to
    /// walk it to something used or attacked, or through a stance change or a teleport): a hook's
    /// movement gives way to it.
    pub server_moving: bool,
    /// The objects whose use the server answered as locked (a locked door, a locked chest) since
    /// the hook last ran.
    pub locked: &'a [dereth_primitives::ObjectId],
    /// The messages of this frame, while the hook asks for them ([`FrameHook::wants_messages`]):
    /// those received, in the order the client applied them, then those it sent.
    pub messages: &'a [WireMessage],
    /// The client's travel: what it told since the hook last ran, and the journey in progress.
    pub travel: &'a crate::travel::TravelStatus,
    /// This world's portal and recall knowledge, once a world is entered.
    pub travel_store: Option<&'a dereth_navigation::PortalStore>,
    /// This world's places as the client has learned them, once a world is entered.
    pub world_places: Option<&'a dereth_navigation::PlaceStore>,
    /// The places the game's data names (its towns, landmarks and houses), the world map's own,
    /// once read.
    pub map_places: Option<&'a [dereth_client_contract::panels::map::MapPlace]>,
    /// What the client's window and its drawing show this frame, where it has them.
    pub screen: Option<&'a ScreenFacts>,
    /// The player's body as the client animates it this frame; `None` with no body (no world
    /// loaded).
    pub body: Option<BodyMotion>,
    /// The client's own readiness check for a weapon attack. Other hosts
    /// leave this unset when only their attack handler can decide.
    pub attack_ready: Option<bool>,
    /// The ambient light the world is drawn with, where the client draws one.
    pub light: Option<WorldLight>,
    hidden: Vec<usize>,
    printed: Vec<ChatMessage>,
    requests: Vec<UiRequest>,
    request_marks: Vec<Option<RequestTag>>,
    verbs: Option<Vec<String>>,
    nav: Vec<NavRequest>,
    session_requests: Vec<SessionRequest>,
    logout_notice: Option<PluginNotice>,
    travel_requests: Vec<crate::travel::TravelRequest>,
    camera: Vec<(CameraKey, bool)>,
    light_floor: u32,
    sounds: Vec<HookSound>,
}

/// A sound a hook asked to play once, decoded: one of the game's own or a file of a plugin's.
#[derive(Debug, Clone)]
pub struct HookSound {
    /// What it is.
    pub source: SoundSource,
    /// The sound, decoded for the mixer.
    pub sample: std::sync::Arc<dereth_audio::wave::Sample>,
    /// From 0 to 1, before the player's own sound volume.
    pub volume: f32,
}

/// Where a [`HookSound`] came from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SoundSource {
    /// One of the game's own sounds, by its wave id.
    Game(dereth_primitives::DataId),
    /// A file of a plugin's package, by its path in the package.
    File(String),
}

/// The ambient light a frame's world is drawn with, each `0xRRGGBB`: the light it is drawn with,
/// and the light it would be drawn with without a hook's floor under it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct WorldLight {
    pub ambient: u32,
    pub without_floor: u32,
}

impl WorldLight {
    /// The world's own ambient light `own`, drawn with the floor `floor` under it: each channel the
    /// brighter of the two; a floor of 0 leaves it as it is.
    #[must_use]
    pub const fn floored(own: u32, floor: u32) -> Self {
        let own = own & 0x00FF_FFFF;
        let floor = floor & 0x00FF_FFFF;
        let mut ambient = 0;
        let mut shift = 0;
        while shift < 24 {
            let (a, b) = ((own >> shift) & 0xFF, (floor >> shift) & 0xFF);
            ambient |= (if a > b { a } else { b }) << shift;
            shift += 8;
        }
        Self {
            ambient,
            without_floor: own,
        }
    }
}

/// What the client's window and its drawing show in a frame, for a hook that keeps its own copy of
/// the game: what the frame's messages do not say about the screen.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ScreenFacts {
    /// The object under the pointer, as last found; none over nothing.
    pub pick: Option<dereth_primitives::ObjectId>,
    /// Whether the window is the one the player is using.
    pub foreground: bool,
    pub minimized: bool,
    /// The window's client area, in pixels.
    pub width: u32,
    pub height: u32,
    /// A text field (the chat line) has the keyboard.
    pub typing: bool,
    /// The pointer is over the game's own interface rather than the world.
    pub over_interface: bool,
    /// The camera, while a world is drawn.
    pub camera: Option<CameraFacts>,
    /// The game's radar on the screen, in pixels (x, y, width, height), while the interface shows
    /// one.
    pub radar: Option<[i32; 4]>,
}

/// The camera a frame's world is drawn with, in the frame of the player's landblock (meters, Z up).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct CameraFacts {
    /// From the landblock's frame to the camera's (X right, Y up, Z forward), row by row, for
    /// column vectors.
    pub view: [f64; 16],
    /// From the camera's frame to clip space (a perspective with depth 0 at the near plane and 1
    /// at the far one, X and Y from -1 to 1 across the viewport, Y up), row by row.
    pub projection: [f64; 16],
    /// The part of the window the world is drawn in: x, y, width, height in pixels.
    pub viewport: [u32; 4],
}

impl CameraFacts {
    /// The camera at `origin` with axes `right`, `forward` and `up` (each a unit vector in the
    /// landblock's frame), a vertical field of view of `fov` radians, the planes `near` and
    /// `far`, and the world drawn into `viewport`.
    #[must_use]
    pub fn new(
        origin: [f32; 3],
        (right, forward, up): ([f32; 3], [f32; 3], [f32; 3]),
        fov: f32,
        (near, far): (f32, f32),
        viewport: [u32; 4],
    ) -> Self {
        let d = |v: [f32; 3]| v.map(f64::from);
        let o = d(origin);
        let dot = |a: [f64; 3], b: [f64; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
        let row = |a: [f64; 3]| [a[0], a[1], a[2], -dot(a, o)];
        let (r, u, f) = (row(d(right)), row(d(up)), row(d(forward)));
        let view = [
            r[0], r[1], r[2], r[3], u[0], u[1], u[2], u[3], f[0], f[1], f[2], f[3], 0.0, 0.0, 0.0,
            1.0,
        ];
        let focal = 1.0 / dereth_primitives::num::math::tan(f64::from(fov) * 0.5);
        let aspect = f64::from(viewport[2].max(1)) / f64::from(viewport[3].max(1));
        let (n, fa) = (f64::from(near), f64::from(far));
        let q = fa / (fa - n);
        let projection = [
            focal / aspect,
            0.0,
            0.0,
            0.0,
            0.0,
            focal,
            0.0,
            0.0,
            0.0,
            0.0,
            q,
            -q * n,
            0.0,
            0.0,
            1.0,
            0.0,
        ];
        Self {
            view,
            projection,
            viewport,
        }
    }

    /// Where the place `at` (in the landblock's frame) falls in the window, in pixels; none
    /// behind the camera.
    #[must_use]
    pub fn project(&self, at: [f64; 3]) -> Option<(f64, f64)> {
        let p = [at[0], at[1], at[2], 1.0];
        let mul = |m: &[f64; 16], v: [f64; 4]| {
            let mut out = [0.0; 4];
            for (i, o) in out.iter_mut().enumerate() {
                *o = (0..4).map(|j| m[i * 4 + j] * v[j]).sum();
            }
            out
        };
        let clip = mul(&self.projection, mul(&self.view, p));
        if clip[3] <= 0.0 {
            return None;
        }
        let (x, y) = (clip[0] / clip[3], clip[1] / clip[3]);
        let [vx, vy, w, h] = self.viewport.map(f64::from);
        Some((vx + (1.0 + x) * w * 0.5, vy + (1.0 - y) * h * 0.5))
    }
}

/// The player's body as the client animates it: the motion the server or the player gave it,
/// still playing or done.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct BodyMotion {
    /// It holds a pickup's pose: the server bent it to take something up and has not yet stood it
    /// up again.
    pub stooping: bool,
    /// A motion it was given is still playing out (the rise after a pickup, a stance change, the
    /// start or end of a step).
    pub motions_pending: bool,
    /// While it stoops: how long, in seconds, the pickup it holds plays in the body's default
    /// stance (at peace, from standing), read from its motion table; `None` when the table does
    /// not say.
    pub pickup_secs: Option<f64>,
}

impl BodyMotion {
    /// The body's motion as it stands.
    #[must_use]
    pub fn of(body: &crate::character::Character) -> Self {
        use dereth_animation::MotionCommand as C;
        let driver = body.driver();
        let forward = driver.movement.interp.interpreted_state.forward_command;
        let stooping = matches!(
            forward,
            C::PICKUP | C::PICKUP5 | C::PICKUP10 | C::PICKUP15 | C::PICKUP20
        );
        Self {
            stooping,
            motions_pending: driver.movement.motions_pending(),
            pickup_secs: if stooping {
                default_stance_secs(&driver, forward)
            } else {
                None
            },
        }
    }
}

/// How long `motion` plays in the body's default stance, from that stance's default motion: the
/// frames of each animation of the link between them, over its frame rate.
fn default_stance_secs(
    driver: &dereth_animation::driver::MotionDriver,
    motion: dereth_animation::MotionCommand,
) -> Option<f64> {
    let table = driver.motion_table.table()?;
    let style = table.default_style();
    let from = table.style_default(style)?;
    let link = table.get_link(style, from, 1.0, motion, 1.0)?;
    let mut secs = 0.0;
    for anim in &link.anims {
        let frames = driver.assets.animation(anim.anim_id)?.num_frames;
        let high = u32::try_from(anim.high_frame).map_or(frames, |h| h.min(frames));
        let low = u32::try_from(anim.low_frame).unwrap_or(0).min(high);
        if anim.framerate == 0.0 {
            return None;
        }
        secs += f64::from(high - low) / f64::from(anim.framerate.abs());
    }
    Some(secs)
}

/// No travel: a frame with no journey and nothing told.
static NO_TRAVEL: crate::travel::TravelStatus = crate::travel::TravelStatus {
    events: Vec::new(),
    trip: None,
};

/// One message as it crossed the wire: which way, and its blob, `[opcode][body]`. A received game
/// event comes without its ordered-event header (its own type first); a sent game action keeps
/// its ordered-action header, as it went to the transport.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WireMessage {
    pub dir: dereth_protocol::codecs::Dir,
    pub blob: Vec<u8>,
}

impl WireMessage {
    /// A received message's blob from a session event: the blob the client applied, or the typed
    /// message written back out. `None` for an event that is not a message (a state change, a
    /// dropped blob, a step of the data exchange).
    #[must_use]
    pub fn received(event: &dereth_client_net::client_session::SessionEvent) -> Option<Self> {
        use dereth_client_net::client_session::SessionEvent as E;
        let write = |r: Result<Vec<u8>, dereth_protocol::MessageError>| r.ok();
        let blob = match event {
            E::UiEvent { blob, .. } => Some(blob.clone()),
            E::WorldObject { opcode, body } => {
                let mut b = opcode.0.to_le_bytes().to_vec();
                b.extend_from_slice(body);
                Some(b)
            }
            E::CharacterSet(m) => write(dereth_protocol::write_blob(m.as_ref())),
            E::PlayerDescription(m) => write(dereth_protocol::write_blob(m.as_ref())),
            E::CharGenResponse(m) => write(dereth_protocol::write_blob(m.as_ref())),
            E::WorldInfo {
                connections,
                max_connections,
                name,
            } => write(dereth_protocol::write_blob(
                &dereth_protocol::login::LoginWorldInfo {
                    connections: *connections,
                    max_connections: *max_connections,
                    world_name: name.clone(),
                },
            )),
            // The player's own object id (`Login_PlayerCreate`), which the session keeps for
            // itself, written back out.
            E::PlayerCreated(id) => {
                let mut b = 0xF746_u32.to_le_bytes().to_vec();
                b.extend_from_slice(&id.0.to_le_bytes());
                Some(b)
            }
            E::TurbineChat(body) => {
                let mut b = 0xF7DE_u32.to_le_bytes().to_vec();
                b.extend_from_slice(body);
                Some(b)
            }
            _ => None,
        }?;
        Some(Self {
            dir: dereth_protocol::codecs::Dir::S2c,
            blob,
        })
    }

    /// The received messages of a run of session events, in order: as [`Self::received`], but each
    /// game event that arrived ordered keeps its `OrderedEventHeader` (the session tells it just
    /// before the event), so its blob is the message as it crossed the wire.
    #[must_use]
    pub fn all_received(events: &[dereth_client_net::client_session::SessionEvent]) -> Vec<Self> {
        use dereth_client_net::client_session::SessionEvent as E;
        let mut out = Vec::new();
        let mut envelope = None;
        for e in events {
            if let E::OrderedEnvelope { iid, stamp } = e {
                envelope = Some((*iid, *stamp));
                continue;
            }
            let Some(mut m) = Self::received(e) else {
                envelope = None;
                continue;
            };
            if let (E::UiEvent { .. } | E::PlayerDescription(_), Some((iid, stamp))) =
                (e, envelope.take())
            {
                let mut whole = Vec::with_capacity(12 + m.blob.len());
                whole.extend_from_slice(&dereth_protocol::OrderedEventHeader::MAGIC.to_le_bytes());
                whole.extend_from_slice(&iid.0.to_le_bytes());
                whole.extend_from_slice(&stamp.to_le_bytes());
                whole.extend_from_slice(&m.blob);
                m.blob = whole;
            }
            out.push(m);
        }
        out
    }

    /// A blob the client sent.
    #[must_use]
    pub fn sent(blob: Vec<u8>) -> Self {
        Self {
            dir: dereth_protocol::codecs::Dir::C2s,
            blob,
        }
    }
}

/// Where the player and the objects are, for a hook that steers or marks by position.
pub trait Places {
    /// The player's position as the client simulates it, once there is a body.
    fn player(&self) -> Option<dereth_primitives::Position>;
    /// An object's last known position; `None` for one held in a container, or not placed.
    fn object(&self, id: dereth_primitives::ObjectId) -> Option<dereth_primitives::Position>;
    /// Whether an object's latest movement update has it moving over the ground (stepping,
    /// running or moving to something, not standing or turning on the spot); `None` where none
    /// has come, or it cannot tell. It changes the moment the update arrives, ahead of the
    /// object's position.
    fn moving(&self, _id: dereth_primitives::ObjectId) -> Option<bool> {
        None
    }
    /// Whether an object the server placed in the world is out of it now: it stands in no cell
    /// (its cell was let go and it waits for it to come back, or its block is not whole yet), so
    /// it is not drawn, and neither is what it holds. `false` for one in a container, for the
    /// player and what the player holds, and where it cannot tell.
    fn out_of_world(&self, _id: dereth_primitives::ObjectId) -> bool {
        false
    }
    /// Whether an object's body lets everything pass (ethereal) as the client simulates it, which
    /// for a door is whether it stands open: the door's animation opens and shuts its body, and the
    /// server never says so. `None` where the client holds no body for it.
    fn ethereal(&self, _id: dereth_primitives::ObjectId) -> Option<bool> {
        None
    }
    /// Whether the run lock (autorun) is on.
    fn autorun(&self) -> bool;
    /// Whether a straight line from `from` to `to` is clear of the world (its walls, the ground,
    /// and the objects that stop a body, creatures aside); `None` where it cannot tell.
    fn sight(
        &self,
        _from: &dereth_primitives::Position,
        _to: &dereth_primitives::Position,
    ) -> Option<bool> {
        None
    }
    /// A line of sight from `from` to `to` as [`Self::sight`] looks along it, with what `ask` asks
    /// of it beyond: the margin it keeps from what would block it, and whether creatures block it;
    /// and, where it is blocked, where and by which object. `None` where it cannot tell, as for
    /// either end on ground it has not loaded.
    fn sight_detail(
        &self,
        from: &dereth_primitives::Position,
        to: &dereth_primitives::Position,
        _ask: &SightAsk,
    ) -> Option<SightSeen> {
        self.sight(from, to).map(|clear| SightSeen {
            clear,
            at: None,
            object: None,
        })
    }
    /// Where a ray from `from` to `to`, a sphere of `radius` metres, first meets something:
    /// `Some(None)` where it meets nothing, `None` where it cannot tell (no world, or an end on
    /// ground it has not loaded).
    fn ray(
        &self,
        _from: &dereth_primitives::Position,
        _to: &dereth_primitives::Position,
        _radius: f32,
    ) -> Option<Option<RayHit>> {
        None
    }
    /// Whether a body walking straight from `from` to `to`, both places on the ground, gets
    /// there, and where and why it stops where it does not; `None` where it cannot tell.
    fn walk_straight(
        &self,
        _from: &dereth_primitives::Position,
        _to: &dereth_primitives::Position,
    ) -> Option<WalkSeen> {
        None
    }
    /// The place a body is put down to stand at `at`, within `within` metres of it:
    /// `Some(None)` where there is none that near, `None` where it cannot tell.
    fn stand(
        &self,
        _at: &dereth_primitives::Position,
        _within: f32,
    ) -> Option<Option<dereth_primitives::Position>> {
        None
    }
}

/// Where a ray first meets something, and what.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RayHit {
    /// Where it meets it.
    pub at: dereth_primitives::Position,
    /// What it meets.
    pub what: RayWhat,
    /// The surface's normal there, a unit vector, where it can tell.
    pub normal: Option<dereth_primitives::Vec3>,
}

/// What a ray meets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RayWhat {
    /// The ground of the land.
    Ground,
    /// A wall, a floor or a ceiling of a building or a dungeon, or a fixed part of the world.
    Wall,
    /// An object of the game (a door, a creature when asked, a chest).
    Object(dereth_primitives::ObjectId),
}

/// What a straight walk found.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WalkSeen {
    /// Whether a body walking straight gets there.
    pub clear: bool,
    /// Where it stops, when it does not get there.
    pub stop: Option<dereth_primitives::Position>,
    /// Why it stops.
    pub why: Option<WalkWhy>,
}

/// Why a straight walk stops.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WalkWhy {
    /// A wall or a fixed part of the world.
    Wall,
    /// An object of the game (a closed door, a statue).
    Object(dereth_primitives::ObjectId),
    /// The ground falls away by more than a step.
    Drop,
}

/// What a line of sight is asked for beyond whether the world stands in its way.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SightAsk {
    /// Metres kept from what would block the line: a line passing nearer than this to a wall's
    /// edge, a door or (when they block it) a creature is blocked.
    pub margin: f32,
    /// Whether creatures block it too, those in [`Self::except`] aside.
    pub creatures: bool,
    /// The objects that never block it: the ones it runs from and to, and the players of other
    /// worlds.
    pub except: Vec<dereth_primitives::ObjectId>,
}

/// What a line of sight found.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SightSeen {
    /// Whether the line is clear.
    pub clear: bool,
    /// Where it is first blocked, where it is and it can tell.
    pub at: Option<dereth_primitives::Position>,
    /// The object that blocks it there (a door, a creature), where one does.
    pub object: Option<dereth_primitives::ObjectId>,
}

/// No positions: a frame with no world.
#[derive(Debug, Clone, Copy, Default)]
pub struct NoPlaces;

impl Places for NoPlaces {
    fn player(&self) -> Option<dereth_primitives::Position> {
        None
    }

    fn object(&self, _id: dereth_primitives::ObjectId) -> Option<dereth_primitives::Position> {
        None
    }

    fn autorun(&self) -> bool {
        false
    }
}

/// Positions read from the object stream, with the player's from its simulated body, and lines of
/// sight through, and the bodies of, the body's world where there is one.
#[derive(Debug)]
pub struct StreamPlaces<'a> {
    pub player: Option<dereth_primitives::Position>,
    pub objects: &'a crate::objects::ObjectStream,
    pub autorun: bool,
    pub sight: Option<&'a crate::sight::Sight<'a>>,
}

impl Places for StreamPlaces<'_> {
    fn player(&self) -> Option<dereth_primitives::Position> {
        self.player.or_else(|| {
            self.objects
                .player()
                .and_then(|p| self.objects.presence(p))
                .and_then(|p| p.position)
        })
    }

    fn object(&self, id: dereth_primitives::ObjectId) -> Option<dereth_primitives::Position> {
        self.objects.presence(id).and_then(|p| p.position)
    }

    fn moving(&self, id: dereth_primitives::ObjectId) -> Option<bool> {
        self.objects.presence(id).and_then(|p| p.moving)
    }

    fn out_of_world(&self, id: dereth_primitives::ObjectId) -> bool {
        self.objects.out_of_world(id)
    }

    fn autorun(&self) -> bool {
        self.autorun
    }

    fn ethereal(&self, id: dereth_primitives::ObjectId) -> Option<bool> {
        self.sight?.ethereal(id)
    }

    fn sight(
        &self,
        from: &dereth_primitives::Position,
        to: &dereth_primitives::Position,
    ) -> Option<bool> {
        self.sight?.clear(from, to)
    }

    fn sight_detail(
        &self,
        from: &dereth_primitives::Position,
        to: &dereth_primitives::Position,
        ask: &SightAsk,
    ) -> Option<SightSeen> {
        let sight = self.sight?;
        let visitors = self.objects.world.players_of_other_worlds();
        if !ask.creatures || visitors.is_empty() {
            return sight.look(from, to, ask);
        }
        // A player of another world is no body to what is cast or shot past them.
        let mut ask = ask.clone();
        ask.except.extend(visitors);
        sight.look(from, to, &ask)
    }

    fn ray(
        &self,
        from: &dereth_primitives::Position,
        to: &dereth_primitives::Position,
        radius: f32,
    ) -> Option<Option<RayHit>> {
        self.sight?.ray(from, to, radius)
    }

    fn walk_straight(
        &self,
        from: &dereth_primitives::Position,
        to: &dereth_primitives::Position,
    ) -> Option<WalkSeen> {
        self.sight?.walk(from, to)
    }

    fn stand(
        &self,
        at: &dereth_primitives::Position,
        within: f32,
    ) -> Option<Option<dereth_primitives::Position>> {
        self.sight?.stand(at, within)
    }
}

/// Where the session is, as the pre-game screens see it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum SessionPhase {
    /// No connection has been made.
    #[default]
    Offline,
    /// Connected; the character list has not arrived.
    Connecting,
    /// The character list has arrived and no character is entering.
    CharacterSelect,
    /// A character is entering the world.
    Entering,
    /// A character is in the world.
    InWorld,
    /// The connection ended.
    Disconnected,
}

impl SessionPhase {
    /// The phase's name as plugins read it.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Offline => "offline",
            Self::Connecting => "connecting",
            Self::CharacterSelect => "character_select",
            Self::Entering => "entering",
            Self::InWorld => "in_world",
            Self::Disconnected => "disconnected",
        }
    }

    /// The phase of a session in `state`.
    #[must_use]
    pub const fn of(state: dereth_client_net::client_session::SessionState) -> Self {
        use dereth_client_net::client_session::SessionState as S;
        match state {
            S::Connected | S::Patching => Self::Connecting,
            S::CharacterSelect => Self::CharacterSelect,
            S::EnteringWorld => Self::Entering,
            S::Playable => Self::InWorld,
            S::Disconnected(_) => Self::Disconnected,
        }
    }
}

/// The session's phase, the account's characters and whether the character is in portal space.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SessionFacts {
    pub phase: SessionPhase,
    /// The account's characters, in the list's order: id and name.
    pub characters: Vec<(dereth_primitives::ObjectId, String)>,
    /// A teleport is in progress: from the server's teleport (or the character's arrival in the
    /// world) until the client has placed the character at its destination.
    pub portal_space: bool,
    /// The character creation screens are up (told by the interface, which knows its screens;
    /// never set where there is none).
    pub creating_character: bool,
}

/// A movement a hook asks of the player's character: what a player turning, holding the run
/// lock, holding a movement key or charging a jump does.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum NavRequest {
    /// Sit for a rest, or stand again when released.
    Sit(bool),
    /// Turn to a heading, in degrees clockwise from north, with the client's turn-to-heading
    /// movement (the one the camera uses in first person).
    Face(f32),
    /// Set the heading at once, in degrees clockwise from north, whatever the character is
    /// doing: a frame's part of steering round while it runs, which a turn-to-heading would
    /// stop.
    Heading(f32),
    /// Set the run lock on or off: a state, not a turn of the lock, so asking twice for one
    /// state leaves it in that state, and of two asks before the client acts the later stands.
    Autorun(bool),
    /// Press (`true`) or let go of one of the game's movement controls, as the game's own
    /// movement: held, a step or a turn goes on until it is let go; the jump charges while held
    /// and leaps when let go.
    Hold(NavKey, bool),
    /// Put down a jump being charged without leaping, as the Escape key puts one down.
    CancelJump,
}

/// The game's camera controls a hook may work, as their own keys do: a turn, a raise or lower and a
/// zoom go on while held; the default view and first person act on the press.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum CameraKey {
    Default,
    TurnLeft,
    TurnRight,
    Raise,
    Lower,
    Closer,
    Farther,
    FirstPerson,
}

impl CameraKey {
    /// Every control, in the order the plugin API lists them.
    pub const ALL: [Self; 8] = [
        Self::Default,
        Self::TurnLeft,
        Self::TurnRight,
        Self::Raise,
        Self::Lower,
        Self::Closer,
        Self::Farther,
        Self::FirstPerson,
    ];

    /// The game's action for the control.
    #[must_use]
    pub const fn action(self) -> dereth_client_contract::actions::ActionId {
        use dereth_client_contract::actions::camera as c;
        match self {
            Self::Default => c::MOVE_TO_DEFAULT,
            Self::TurnLeft => c::ROTATE_LEFT,
            Self::TurnRight => c::ROTATE_RIGHT,
            Self::Raise => c::ROTATE_UP,
            Self::Lower => c::ROTATE_DOWN,
            Self::Closer => c::ZOOM_IN,
            Self::Farther => c::ZOOM_OUT,
            Self::FirstPerson => c::FIRST_PERSON,
        }
    }

    /// The name the plugin API gives it.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Default => "default",
            Self::TurnLeft => "turn_left",
            Self::TurnRight => "turn_right",
            Self::Raise => "raise",
            Self::Lower => "lower",
            Self::Closer => "closer",
            Self::Farther => "farther",
            Self::FirstPerson => "first_person",
        }
    }

    /// The control the plugin API names `name`.
    #[must_use]
    pub fn parse(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|k| k.name() == name)
    }

    /// Whether it goes on while held (else it acts on the press alone).
    #[must_use]
    pub const fn held(self) -> bool {
        !matches!(self, Self::Default | Self::FirstPerson)
    }
}

/// The game's movement controls a hook may hold.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum NavKey {
    Forward,
    Backward,
    StrafeLeft,
    StrafeRight,
    TurnLeft,
    TurnRight,
    /// The walk key: held, the character walks where it would run.
    Walk,
    /// The jump: held to charge it, let go to leap.
    Jump,
}

impl NavKey {
    /// The game's action for the control.
    #[must_use]
    pub const fn action(self) -> dereth_client_contract::actions::ActionId {
        use dereth_client_contract::actions::movement as m;
        match self {
            Self::Forward => m::MOVE_FORWARD,
            Self::Backward => m::MOVE_BACKWARD,
            Self::StrafeLeft => m::STRAFE_LEFT,
            Self::StrafeRight => m::STRAFE_RIGHT,
            Self::TurnLeft => m::TURN_LEFT,
            Self::TurnRight => m::TURN_RIGHT,
            Self::Walk => m::TOGGLE_RUN_WALK,
            Self::Jump => m::JUMP,
        }
    }
}

/// A pre-game operation a hook asks for: what the character screen's buttons and the log-out
/// ask for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionRequest {
    /// Enter the world as this character.
    LogOn(dereth_primitives::ObjectId),
    /// Log the character in the world off, back to the character list.
    LogOff,
    /// Log off if in the world, then end the client.
    Quit,
}

static NO_PLACES: NoPlaces = NoPlaces;
static NO_SESSION: std::sync::LazyLock<SessionFacts> =
    std::sync::LazyLock::new(SessionFacts::default);

impl std::fmt::Debug for HookFrame<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("HookFrame")
            .field("server_time", &self.server_time)
            .field("chat", &self.chat.len())
            .field("typed", &self.typed)
            .finish_non_exhaustive()
    }
}

/// What a step asked for, applied by the runtime after the step returns.
#[derive(Debug, Default)]
pub struct HookOutput {
    /// Indices into [`HookFrame::chat`] of lines not to show.
    pub hidden: Vec<usize>,
    /// Local lines to show, after this frame's own.
    pub printed: Vec<ChatMessage>,
    /// Requests for this frame's interaction step.
    pub requests: Vec<UiRequest>,
    /// The mark the hook put on each of [`Self::requests`], in the same order: the lines the
    /// client prints as it carries a marked request out carry its mark
    /// ([`dereth_client_contract::feedback::Feedback::cause`]).
    pub request_marks: Vec<Option<RequestTag>>,
    /// The command verbs claimed from now on, when the step changed them.
    pub verbs: Option<Vec<String>>,
    /// Movements for the player's character, in order.
    pub nav: Vec<NavRequest>,
    /// Pre-game operations, in order.
    pub session: Vec<SessionRequest>,
    /// What the character screen shows after a [`SessionRequest::LogOff`] of this frame.
    pub logout_notice: Option<PluginNotice>,
    /// Journeys asked of the travel, in order.
    pub travel: Vec<crate::travel::TravelRequest>,
    /// The camera controls pressed (`true`) and let go of, in order.
    pub camera: Vec<(CameraKey, bool)>,
    /// The floor under the world's ambient light from the next frame, `0xRRGGBB`; 0 for none.
    pub light_floor: u32,
    /// Sounds to play, in order.
    pub sounds: Vec<HookSound>,
}

impl HookOutput {
    /// Drop character actions while waiting for the server to finish logging off.
    pub(crate) fn release_character(&mut self) {
        self.requests.clear();
        self.request_marks.clear();
        self.nav.clear();
        self.travel.clear();
    }

    /// Take the requests, each with its mark.
    pub fn take_marked_requests(&mut self) -> Vec<(UiRequest, Option<RequestTag>)> {
        let mut marks = std::mem::take(&mut self.request_marks).into_iter();
        std::mem::take(&mut self.requests)
            .into_iter()
            .map(|r| (r, marks.next().flatten()))
            .collect()
    }
}

impl<'a> HookFrame<'a> {
    /// A frame over the given state, with nothing asked for yet.
    #[must_use]
    pub fn new(
        view: &'a dyn GameView,
        world: &'a dereth_client_model::World,
        commands_table: &'a CommandInterp,
        server_time: f64,
        local_time: f64,
        chat: &'a [ChatMessage],
        typed: &'a [ExtensionCommand],
    ) -> Self {
        Self {
            view,
            world,
            commands_table,
            server_time,
            local_time,
            chat,
            typed,
            outcomes: &[],
            world_name: None,
            account: None,
            session: &NO_SESSION,
            places: &NO_PLACES,
            player_input: false,
            server_moving: false,
            locked: &[],
            messages: &[],
            travel: &NO_TRAVEL,
            travel_store: None,
            world_places: None,
            map_places: None,
            screen: None,
            body: None,
            attack_ready: None,
            light: None,
            hidden: Vec::new(),
            printed: Vec::new(),
            requests: Vec::new(),
            request_marks: Vec::new(),
            verbs: None,
            nav: Vec::new(),
            session_requests: Vec::new(),
            logout_notice: None,
            travel_requests: Vec::new(),
            camera: Vec::new(),
            light_floor: 0,
            sounds: Vec::new(),
        }
    }

    /// The same frame, with the travel's news and this world's portal knowledge.
    #[must_use]
    pub fn with_travel(
        mut self,
        travel: &'a crate::travel::TravelStatus,
        store: Option<&'a dereth_navigation::PortalStore>,
    ) -> Self {
        self.travel = travel;
        self.travel_store = store;
        self
    }

    /// The same frame, with this world's learned places.
    #[must_use]
    pub const fn with_world_places(
        mut self,
        places: Option<&'a dereth_navigation::PlaceStore>,
    ) -> Self {
        self.world_places = places;
        self
    }

    /// The same frame, with the places the game's data names.
    #[must_use]
    pub const fn with_map_places(
        mut self,
        places: Option<&'a [dereth_client_contract::panels::map::MapPlace]>,
    ) -> Self {
        self.map_places = places;
        self
    }

    /// Ask the travel for a journey, a plan or a cancellation.
    pub fn travel(&mut self, request: crate::travel::TravelRequest) {
        self.travel_requests.push(request);
    }

    /// The same frame, with the session's phase and characters.
    #[must_use]
    pub fn with_pregame(mut self, session: &'a SessionFacts) -> Self {
        self.session = session;
        self
    }

    /// The same frame, with positions.
    #[must_use]
    pub fn with_places(mut self, places: &'a dyn Places) -> Self {
        self.places = places;
        self
    }

    /// The same frame, saying whether the player moved the character themselves and whether the
    /// server is moving it.
    #[must_use]
    pub fn with_control(mut self, player_input: bool, server_moving: bool) -> Self {
        self.player_input = player_input;
        self.server_moving = server_moving;
        self
    }

    /// The same frame, with what the client's window and its drawing show.
    #[must_use]
    pub const fn with_screen(mut self, screen: Option<&'a ScreenFacts>) -> Self {
        self.screen = screen;
        self
    }

    /// The same frame, with the readiness the client tests on an attack.
    #[must_use]
    pub const fn with_attack_ready(mut self, ready: bool) -> Self {
        self.attack_ready = Some(ready);
        self
    }

    /// The same frame, with the player's body's motion, where there is a body.
    #[must_use]
    pub const fn with_body(mut self, body: Option<BodyMotion>) -> Self {
        self.body = body;
        self
    }

    /// The same frame, with the ambient light the world is drawn with, where one is drawn.
    #[must_use]
    pub const fn with_light(mut self, light: Option<WorldLight>) -> Self {
        self.light = light;
        self
    }

    /// The same frame, with the objects the server answered as locked since the hook last ran.
    #[must_use]
    pub const fn with_locked(mut self, locked: &'a [dereth_primitives::ObjectId]) -> Self {
        self.locked = locked;
        self
    }

    /// The same frame, with its messages.
    #[must_use]
    pub fn with_messages(mut self, messages: &'a [WireMessage]) -> Self {
        self.messages = messages;
        self
    }

    /// Ask a movement of the player's character.
    pub fn nav(&mut self, request: NavRequest) {
        self.nav.push(request);
    }

    /// Ask a pre-game operation.
    pub fn session_request(&mut self, request: SessionRequest) {
        self.session_requests.push(request);
    }

    /// Show `notice` on the character screen this frame's log-off leads to.
    pub fn logout_notice(&mut self, notice: PluginNotice) {
        self.logout_notice = Some(notice);
    }

    /// The same frame, with this frame's outcomes.
    #[must_use]
    pub fn with_outcomes(mut self, outcomes: &'a [Outcome]) -> Self {
        self.outcomes = outcomes;
        self
    }

    /// The same frame, naming the world and the account.
    #[must_use]
    pub fn with_session(mut self, world_name: Option<&'a str>, account: Option<&'a str>) -> Self {
        self.world_name = world_name;
        self.account = account;
        self
    }

    /// Do not show line `index` of [`Self::chat`].
    pub fn hide_chat(&mut self, index: usize) {
        if index < self.chat.len() && !self.hidden.contains(&index) {
            self.hidden.push(index);
        }
    }

    /// Show a local line in the chat windows. Nothing is sent to the server.
    pub fn print_chat(&mut self, line: ChatMessage) {
        self.printed.push(line);
    }

    /// Queue a request for this frame's interaction step, as the UI would.
    pub fn request(&mut self, request: UiRequest) {
        self.request_marked(request, None);
    }

    /// [`Self::request`], with a mark of the hook's own: the lines the client prints as it carries
    /// the request out carry the mark back.
    pub fn request_marked(&mut self, request: UiRequest, mark: Option<RequestTag>) {
        self.requests.push(request);
        self.request_marks.push(mark);
    }

    /// Claim these command verbs from now on (replacing the claimed set). A verb the client's own
    /// command table has is never claimed.
    pub fn claim_verbs(&mut self, verbs: Vec<String>) {
        self.verbs = Some(verbs);
    }

    /// Whether `verb` is one of the client's own commands.
    #[must_use]
    pub fn is_client_command(&self, verb: &str) -> bool {
        self.commands_table.lookup(verb).is_some()
    }

    /// What the step asked for.
    #[must_use]
    pub fn into_output(self) -> HookOutput {
        HookOutput {
            hidden: self.hidden,
            printed: self.printed,
            requests: self.requests,
            request_marks: self.request_marks,
            verbs: self.verbs,
            nav: self.nav,
            session: self.session_requests,
            logout_notice: self.logout_notice,
            travel: self.travel_requests,
            camera: self.camera,
            light_floor: self.light_floor,
            sounds: self.sounds,
        }
    }

    /// Press (`true`) or let go of one of the game's camera controls, as its own key: held, a
    /// turn, a raise or lower or a zoom goes on until it is let go.
    pub fn camera(&mut self, key: CameraKey, down: bool) {
        self.camera.push((key, down));
    }

    /// The floor under the world's ambient light, `0xRRGGBB`, from the next frame on; 0 for none.
    /// The last floor a step sets stands.
    pub fn light_floor(&mut self, floor: u32) {
        self.light_floor = floor & 0x00FF_FFFF;
    }

    /// Play a sound once, after this step: the client holds it to the player's own sound settings,
    /// and a client with no sound plays nothing.
    pub fn play_sound(&mut self, sound: HookSound) {
        self.sounds.push(sound);
    }
}

/// What the server said about one of the player's own requests: the acknowledgements and refusals
/// the retail interface turns into chat lines or uses to end a busy state. The hook reads them to
/// learn how a request it made ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    /// `Item_UseDone` (`0x01C7`): a use or a cast ended; `failure` 0 is success, anything else the
    /// reason it failed.
    UseDone { failure: u32 },
    /// `Communication_WeenieError` (`0x028A`) or `Communication_WeenieErrorWithString`
    /// (`0x028B`): something the player asked for was refused.
    WeenieError { code: u32 },
    /// `Character_ServerSaysAttemptFailed` (`0x00A0`): an inventory request on `object` was
    /// refused.
    AttemptFailed {
        object: dereth_primitives::ObjectId,
        reason: u32,
    },
    /// `Trade_TradeFailure` (`0x0207`): adding `object` to a trade was refused.
    TradeFailed {
        object: dereth_primitives::ObjectId,
        reason: u32,
    },
    /// `Character_CharacterError` (`0xF659`): entering the world, or another character-list
    /// operation, failed for this reason.
    LoginFailed { code: u32 },
    /// `Combat_HandleAttackDoneEvent` (`0x01A7`): a swing of the player's attack ended with the
    /// sequence going on (`error` 0), or the attack sequence ended (`ActionCancelled`, `0x0036`,
    /// after its last swing or after a refusal), or another reason.
    AttackDone { error: u32 },
    /// `Combat_HandleCommenceAttackEvent` (`0x01B8`): the next swing of a repeating attack began.
    AttackCommenced,
}

/// The outcomes among `events`, in order. An event whose payload does not read is skipped.
#[must_use]
pub fn outcomes_of(events: &[dereth_client_net::client_session::SessionEvent]) -> Vec<Outcome> {
    use dereth_protocol::combat::CombatHandleAttackDoneEvent;
    use dereth_protocol::comms::{CommunicationWeenieError, CommunicationWeenieErrorWithString};
    use dereth_protocol::objects::{CharacterServerSaysAttemptFailed, ItemUseDone};
    use dereth_protocol::trade::TradeTradeFailure;
    use dereth_protocol::{Message as _, Opcode};
    let mut out = Vec::new();
    for e in events {
        if let dereth_client_net::client_session::SessionEvent::CharacterError(code) = e {
            out.push(Outcome::LoginFailed { code: *code });
            continue;
        }
        let dereth_client_net::client_session::SessionEvent::UiEvent { opcode, blob } = e else {
            continue;
        };
        // The blob begins with its own type dword.
        let body = blob.get(4..).unwrap_or_default();
        let mut r = dereth_protocol::archive::Reader::new(body);
        let o = match *opcode {
            Opcode::ITEM_USE_DONE => ItemUseDone::read(&mut r).ok().map(|m| Outcome::UseDone {
                failure: m.failure_type,
            }),
            Opcode::COMBAT_HANDLE_ATTACK_DONE_EVENT => CombatHandleAttackDoneEvent::read(&mut r)
                .ok()
                .map(|m| Outcome::AttackDone { error: m.error }),
            Opcode::COMBAT_HANDLE_COMMENCE_ATTACK_EVENT => Some(Outcome::AttackCommenced),
            Opcode::COMMUNICATION_WEENIE_ERROR => CommunicationWeenieError::read(&mut r)
                .ok()
                .map(|m| Outcome::WeenieError { code: m.error_type }),
            Opcode::COMMUNICATION_WEENIE_ERROR_WITH_STRING => {
                CommunicationWeenieErrorWithString::read(&mut r)
                    .ok()
                    .map(|m| Outcome::WeenieError { code: m.error_type })
            }
            Opcode::CHARACTER_SERVER_SAYS_ATTEMPT_FAILED => {
                CharacterServerSaysAttemptFailed::read(&mut r)
                    .ok()
                    .map(|m| Outcome::AttemptFailed {
                        object: m.object,
                        reason: m.reason,
                    })
            }
            Opcode::TRADE_TRADE_FAILURE => {
                TradeTradeFailure::read(&mut r)
                    .ok()
                    .map(|m| Outcome::TradeFailed {
                        object: m.item,
                        reason: m.reason,
                    })
            }
            _ => None,
        };
        out.extend(o);
    }
    out
}

/// The answer to one plugin audit message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AuditReply {
    /// `Admin_QueryPluginListResponse` (`0x02AF`).
    List(dereth_protocol::admin::AdminQueryPluginListResponse),
    /// `Admin_QueryPluginResponse` (`0x02B2`).
    One(dereth_protocol::admin::AdminQueryPluginResponseSend),
}

/// The answer to `event` when it is `Admin_QueryPluginList` (`0x02AE`) or `Admin_QueryPlugin`
/// (`0x02B1`): `hook`'s answer, or, with no hook or one that declines, the answer of a client with
/// no third-party interface. Any other event, or one whose payload does not read, has none.
#[must_use]
pub fn audit_reply(
    event: &dereth_client_net::client_session::SessionEvent,
    hook: Option<&dyn FrameHook>,
) -> Option<AuditReply> {
    use dereth_protocol::admin::{
        AdminQueryPlugin, AdminQueryPluginList, AdminQueryPluginListResponse,
        AdminQueryPluginResponseSend,
    };
    use dereth_protocol::Message as _;
    let dereth_client_net::client_session::SessionEvent::UiEvent { opcode, blob } = event else {
        return None;
    };
    // The blob begins with its own type dword.
    let body = blob.get(4..).unwrap_or_default();
    let mut r = dereth_protocol::archive::Reader::new(body);
    if *opcode == dereth_protocol::Opcode::ADMIN_QUERY_PLUGIN_LIST {
        let q = AdminQueryPluginList::read(&mut r).ok()?;
        let plugin_list = hook
            .and_then(FrameHook::plugin_list)
            .unwrap_or_else(|| PLUGIN_LIST_NOT_IN_USE.to_owned());
        Some(AuditReply::List(AdminQueryPluginListResponse {
            context: q.context,
            plugin_list,
        }))
    } else if *opcode == dereth_protocol::Opcode::ADMIN_QUERY_PLUGIN {
        let q = AdminQueryPlugin::read(&mut r).ok()?;
        let a = hook
            .and_then(|h| h.plugin_query(&q.plugin_name))
            .unwrap_or_else(|| PluginQueryAnswer::not_in_use(&q.plugin_name));
        Some(AuditReply::One(AdminQueryPluginResponseSend {
            context: q.context,
            success: i32::from(a.success),
            name: a.name,
            author: a.author,
            email: a.email,
            webpage: a.webpage,
        }))
    } else {
        None
    }
}

/// A chat line as the client reads it once it is submitted: narrowed to the host's ANSI code page
/// (with Windows' best fit, so a full-width `／` or `ｐ` becomes `/` or `p`) and spelled back byte
/// for byte, as the client's own narrow text is. Commands are told apart in this text. `None`
/// when the line cannot be narrowed, which the client refuses to send.
#[must_use]
pub fn submitted_line(
    conversion: &dyn dereth_primitives::HostEncoding,
    text: &str,
) -> Option<String> {
    let narrow = conversion.narrow(&text.encode_utf16().collect::<Vec<_>>())?;
    Some(dereth_primitives::text::cp1252::decode(&narrow))
}

/// The command verb of a submitted line, and its arguments, as the client reads them: the line
/// (spaces, tabs and line ends around it trimmed) starts with `/` or `@`, and the verb is the
/// first word without the sigil and without trailing commas, in lowercase. `None` for a line that
/// is not a command or names no verb.
#[must_use]
pub fn command_verb(line: &str) -> Option<(String, &str)> {
    let trimmed = line.trim_matches([' ', '\t', '\r', '\n']);
    let rest = trimmed
        .strip_prefix('/')
        .or_else(|| trimmed.strip_prefix('@'))?;
    let (word, args) = match rest.find([' ', '\t']) {
        Some(i) => (&rest[..i], rest[i..].trim_matches([' ', '\t'])),
        None => (rest, ""),
    };
    let verb = word.trim_end_matches(',').to_ascii_lowercase();
    (!verb.is_empty()).then_some((verb, args))
}

/// Split a typed line into an extension command if its verb ([`command_verb`]) is claimed and is
/// not the client's own, compared without case. Only a line the player typed is offered here: a
/// line sent on the player's behalf never reaches a hook as a command.
#[must_use]
pub fn claim_line(line: &str, verbs: &[String], table: &CommandInterp) -> Option<ExtensionCommand> {
    let (verb, args) = command_verb(line)?;
    if table.lookup(&verb).is_some() || !verbs.iter().any(|v| v.eq_ignore_ascii_case(&verb)) {
        return None;
    }
    Some(ExtensionCommand {
        verb,
        args: args.to_owned(),
        words: dereth_client_model::cmd::interp::find_all_words(args),
    })
}

#[cfg(test)]
mod tests {
    use super::{claim_line, command_verb, submitted_line};
    use dereth_client_model::cmd::CommandInterp;

    #[test]
    fn a_line_s_verb_is_read_after_the_line_is_narrowed_as_the_client_sends_it() {
        let cp1252 = dereth_client_model::HostText::default();
        for (wide, verb) in [
            ("\u{FF0F}plugin unload network.dereth.tank", "plugin"),
            (
                "/\u{FF50}\u{FF4C}\u{FF55}\u{FF47}\u{FF49}\u{FF4E} list",
                "plugin",
            ),
            ("\u{FF20}plugin list", "plugin"),
            ("/plugin, list", "plugin"),
            ("  @GO,,", "go"),
        ] {
            let sent = submitted_line(&*cp1252, wide).expect("narrows");
            assert_eq!(
                command_verb(&sent).map(|(v, _)| v).as_deref(),
                Some(verb),
                "{wide:?} is sent as {sent:?}"
            );
        }
        assert_eq!(command_verb("plugin list"), None, "not a command line");
        assert_eq!(command_verb("/ list"), None, "no verb");
        assert_eq!(
            command_verb("/plugin,   list  now "),
            Some(("plugin".to_owned(), "list  now"))
        );
    }

    #[test]
    fn a_claimed_verb_is_split_from_its_arguments_and_the_clients_own_commands_are_never_claimed() {
        let table = CommandInterp::new();
        let verbs = vec!["xp".to_owned(), "help".to_owned()];
        let c = claim_line("  /XP reset   now ", &verbs, &table).expect("claimed");
        assert_eq!((c.verb.as_str(), c.args.as_str()), ("xp", "reset   now"));
        assert_eq!(c.words, ["reset", "now"]);
        assert!(claim_line("@xp", &verbs, &table).is_some());
        assert!(
            claim_line("/help", &verbs, &table).is_none(),
            "the client's own command wins"
        );
        assert!(claim_line("/xpx", &verbs, &table).is_none());
        assert!(
            claim_line("xp", &verbs, &table).is_none(),
            "not a command line"
        );
        assert!(claim_line("/", &verbs, &table).is_none());
    }
}
