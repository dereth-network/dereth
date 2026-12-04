//! The application state machine and the frame loop.
//!
//! The application follows the startup routine's twelve steps and fatal-failure rules, the main
//! loop's exit behavior, and the window class, style, and size used by the device.
//!
//! The main loop is 58 bytes: connect once, then run the per-frame step until it returns false.
//! `App::run` is that loop and `App::frame` is that per-frame step.
//!
//! **What plugs in.** `App` owns everything the frame needs that is not drawing, a device, a UI
//! or an OS window: the session, the object tables, the HUD model, the interaction layer, the
//! body and the camera, the sound mixer and the frame's own event log. Three things are handed
//! to it:
//!
//! * a `Platform` -- the window, the clock, the frame pacer and the error box;
//! * a presentation, [`crate::present::Presentation`] -- the device, or
//!   [`crate::present::NullPresentation`], which draws nothing and counts what it was asked;
//! * a front end, `Shell` -- the modern UI, the cursor, the clipboard and whatever else draws
//!   over the world. `NullShell` is the front end with no UI at all, which is what a headless
//!   run or a client started without its UI has.
//!
//! The frame's order is decided here and nowhere else: every step the front end takes part in is
//! a `Shell` call made at the point in the frame where the retail client makes it, so a front
//! end supplies behaviour and never sequence.

#[cfg(any(test, feature = "test-support"))]
mod probe;
#[cfg(any(test, feature = "test-support"))]
pub use probe::{AppProbe, AppProbeMut};

mod access;
mod display;
mod explore;
mod frame;
mod hook;
mod hud;
mod input;
mod interaction;
mod motion;
mod movement;
mod places;
mod report;
mod scripted;
mod session;
mod shutdown;
mod startup;
mod teleport;
mod ui;
mod world;

use motion::command_interpreter_control_transfer_with_finish;
pub use motion::{
    body_motion_in, complete_player_blip_at, complete_player_teleport_at, player_timestamps,
    raw_motion_state_to_wire_in,
};
#[cfg(any(test, feature = "test-support"))]
mod testing;
pub use session::{
    character_set_from_login, chargen_result_to_wire, ddd_interrogation_response, PRODUCT_HIGHRES,
};
#[cfg(any(test, feature = "test-support"))]
pub use testing::{
    apply_player_teleport, body_jump, body_motion, command_interpreter_control_transfer,
    complete_player_blip, complete_player_teleport, jump_edge_sample, raw_motion_state_to_wire,
};

use dereth_client_contract::window_proc::style;

use dereth_primitives::{AssetSource, DataId};

pub use crate::shell::{NullShell, Shell, UiNotices};
use crate::ui_context::UiContext;
use crate::{
    camera::CameraInput,
    config::Config,
    frame::{FrameRecorder, FrameStep},
    frame_events::{
        ActionRoute, ControlLossSite, FrameEvent, FrameEventKind, FrameEvents, NoBodyReason,
        StreamStage,
    },
    net::NetLink,
    platform::window::{HostEvent, NullWindow, WindowHost},
    present::Presentation,
    pump::Pump,
};

// -------------------------------------------------------------------------------------------
// The shell seam, and the two host calls the Options page's support buttons make
// -------------------------------------------------------------------------------------------

/// One host call made while consuming an open-URL request, as recorded by
/// `record_shell_calls`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ShellCall {
    /// The URL launch. `result` is the value returned by the host or the armed recorder.
    Open { url: String, result: i32 },
    /// The error dialog requested after an unsuccessful launch.
    ErrorBox { title: String, text: String },
}

thread_local! {
    /// `Some` once a test has called `record_shell_calls`: the two host calls are then recorded
    /// instead of performed, so a station can assert that the request reached the shell without a
    /// browser window or a modal dialog appearing on the desktop. The `i32` is what the recorder
    /// answers `ShellExecuteA` with, and the list every URL it was handed, in order.
    static SHELL_LOG: std::cell::RefCell<Option<(i32, Vec<String>)>> =
        const { std::cell::RefCell::new(None) };
}

/// Record shell calls on this thread instead of making them, answering the URL launch with `33`,
/// the smallest value that the signed `result > 32` test accepts as success.
///
/// **A test that drives the support buttons must call this first**, or it opens a browser.
#[cfg(any(test, feature = "test-support"))]
pub fn record_shell_calls() {
    record_shell_calls_answering(33);
}

/// `record_shell_calls` with a chosen launch result, so a test can drive the failure leg
/// (`result <= 32`) and inspect the requested error dialog.
#[cfg(any(test, feature = "test-support"))]
pub fn record_shell_calls_answering(result: i32) {
    SHELL_LOG.with(|l| *l.borrow_mut() = Some((result, Vec::new())));
}

/// Every URL handed to the host's launch on this thread since recording was armed, in order.
#[cfg(any(test, feature = "test-support"))]
#[must_use]
pub fn recorded_launches() -> Vec<String> {
    SHELL_LOG.with(|l| {
        l.borrow()
            .as_ref()
            .map(|(_, urls)| urls.clone())
            .unwrap_or_default()
    })
}

/// The armed `ShellExecuteA` answer for `url`, which is recorded, or `None` when recording is
/// not armed and the real host call must be made.
fn armed_shell_answer(url: &str) -> Option<i32> {
    SHELL_LOG.with(|l| {
        l.borrow_mut().as_mut().map(|(result, urls)| {
            urls.push(url.to_owned());
            *result
        })
    })
}

/// Build the failure dialog text from the launch result and URL.
#[must_use]
pub fn shell_error_text(result: i32, url: &str) -> String {
    format!(
        "An error occurred while trying to launch your web browser. (Error code {result})\n\
         The web site to submit an urgent assistance request is listed below. Please go there to \
         complete your request.\n{url}\n"
    )
}

/// One `--set-at` setting, `Section.Name=value`, as the preference it names and the value the
/// preferences file's spelling stands for. The landscape options read every spelling they read
/// from the file; any other registered option is read through the option store's own load, as the
/// file would be. `None` for a name no option has, or a value it cannot take.
fn scripted_preference(setting: &str) -> Option<(&'static str, dereth_client_contract::PrefValue)> {
    use dereth_client_contract::options::{
        classic, frame_rate, interface, landscape, performance, preferences, status_bars, store,
    };
    let (key, value) = setting.split_once('=')?;
    let key = key.trim();
    // The remaster's options take a number: a box 0 or 1, the share of the pixels a percent.
    #[cfg(feature = "fidelity")]
    if let Some(name) = dereth_client_contract::options::names::fidelity::NAMES
        .iter()
        .find(|n| n.eq_ignore_ascii_case(key))
    {
        // As the preferences file spells them: `True` or `False` for a box, a share as `75%`; a
        // number too, as `--fidelity` takes it.
        let v = value.trim();
        let n = if v.eq_ignore_ascii_case("true") {
            1
        } else if v.eq_ignore_ascii_case("false") {
            0
        } else if let Some(n) = dereth_client_contract::options::remaster::god_rays_value(name, v) {
            n
        } else if let Some(n) =
            dereth_client_contract::options::remaster::reflections_value(name, v)
        {
            n
        } else {
            v.trim_end_matches('%').trim().parse::<i32>().ok()?
        };
        // A box is a boolean in the store, so the page and the saved profile follow it; the
        // share and God Rays' strength are numbers.
        let value = if dereth_client_contract::options::names::fidelity::is_menu(name) {
            dereth_client_contract::PrefValue::Int(n)
        } else {
            dereth_client_contract::PrefValue::Bool(n != 0)
        };
        return Some((name, value));
    }
    let name: &'static str = preferences::UI_PREFERENCES
        .iter()
        .map(|p| p.name)
        .chain([
            landscape::GROUND,
            landscape::SKY,
            landscape::OBJECTS,
            interface::INTERFACE,
            performance::PERFORMANCE_PANEL,
            frame_rate::MAX_FRAME_RATE,
            frame_rate::MAX_BACKGROUND_FRAME_RATE,
            status_bars::STATUS_BAR_COLORS,
            status_bars::LARGE_STATUS_BAR_NUMBERS,
        ])
        .chain(classic::NAMES)
        .find(|n| n.eq_ignore_ascii_case(key))?;
    if let Some(v) =
        landscape::parse_value(name, value).or_else(|| interface::parse_value(name, value))
    {
        return Some((name, dereth_client_contract::PrefValue::Int(v)));
    }
    let (section, bare) = name.rsplit_once('.')?;
    let ini = dereth_client_contract::persist::preferences::UserPreferences::parse(&format!(
        "[{section}]\n{bare}={}\n",
        value.trim()
    ))
    .ok()?;
    let (applied, _) = store::load(&ini);
    (applied == 1)
        .then(|| store::inq_value(name))
        .flatten()
        .map(|v| (name, v))
}

/// `cfg` with the drawing, camera and mouse-look options the option store holds: every option a
/// world or a body is built from, where the store has a value for it.
#[must_use]
pub fn with_stored_options(mut cfg: crate::scene::SceneConfig) -> crate::scene::SceneConfig {
    use crate::actions::camera::MouseLookPreferences as Look;
    use crate::camera::CameraPreferences as Camera;
    use dereth_client_contract::options::{landscape, preferences, store};
    use dereth_client_contract::PrefValue;
    let names = preferences::UI_PREFERENCES.iter().map(|p| p.name).chain([
        landscape::GROUND,
        landscape::SKY,
        landscape::OBJECTS,
        store::LANDSCAPE_DETAIL_TEXTURES,
    ]);
    for name in names {
        let Some(v) = store::inq_value(name) else {
            continue;
        };
        cfg.render.set_named(name, &v);
        match (name, v) {
            (Camera::ALIGN_TO_SLOPE, PrefValue::Bool(b)) => cfg.camera.align_to_slope = b,
            (Camera::STIFFNESS, PrefValue::Float(f)) => cfg.camera.stiffness = f,
            (Camera::ADJUSTMENT_SPEED, PrefValue::Float(f)) => cfg.camera.adjustment_speed = f,
            (Look::SENSITIVITY, PrefValue::Float(f)) => cfg.mouse_look.sensitivity = f,
            (Look::SMOOTHING, PrefValue::Float(f)) => cfg.mouse_look.smoothing = f,
            (Look::INVERT_Y, PrefValue::Bool(b)) => cfg.mouse_look.invert_y = b,
            (Look::USE_MOUSE_TURNING, PrefValue::Bool(b)) => cfg.mouse_look.use_mouse_turning = b,
            _ => {}
        }
    }
    cfg
}

/// Whether a preference set while playing is also the next world's, recorded in the scene that
/// will be loaded: the landscape options, and the remaster's, which the
/// option store does not hold and [`with_stored_options`] therefore cannot read back.
#[cfg(feature = "fidelity")]
pub(crate) fn kept_for_the_next_world(name: &str) -> bool {
    dereth_client_contract::options::landscape::Landscape::of(name).is_some()
        || dereth_client_contract::options::names::fidelity::NAMES.contains(&name)
}

/// Whether a preference set while playing is also the next world's, recorded in the scene that
/// will be loaded: the landscape options, which the option store does not hold and
/// [`with_stored_options`] therefore cannot read back.
#[cfg(not(feature = "fidelity"))]
#[inline]
pub(crate) fn kept_for_the_next_world(name: &str) -> bool {
    dereth_client_contract::options::landscape::Landscape::of(name).is_some()
}

/// Consume `UiRequest::OpenUrl` requests from the two support-ticket buttons.
///
/// Each URL is passed to the desktop's registered handler. A signed result greater than `32`
/// succeeds; every other result, including zero for a missing association, requests an error
/// dialog. The dialog repeats the URL so the player can type the support address by hand.
///
/// Every other request is handed back, the way [`crate::audio::apply_preference_requests`] and
/// the three filters beside it do. The second half of the answer is **every host call this made**,
/// in order, so the caller can see what happened and a station can assert it without a browser
/// window or a modal dialog appearing on the desktop.
///
/// The launcher is installed through [`crate::platform::shell::install_uri_launcher`]. The runtime
/// preserves its signed result and records each [`ShellCall`] in order. The caller handles
/// the returned error-box request; this layer opens no browser or dialog itself. Tests can
/// install a recording launcher and inspect the same result path.
pub fn apply_open_url_requests(
    requests: Vec<dereth_client_contract::UiRequest>,
) -> (Vec<dereth_client_contract::UiRequest>, Vec<ShellCall>) {
    let mut rest = Vec::with_capacity(requests.len());
    let mut calls = Vec::new();
    for r in requests {
        match r {
            dereth_client_contract::UiRequest::OpenUrl(url) => open_url(url, &mut calls),
            other => rest.push(other),
        }
    }
    (rest, calls)
}

/// Apply the open-URL behavior to one URL.
fn open_url(url: &str, calls: &mut Vec<ShellCall>) {
    let result = shell_execute_open(url);
    calls.push(ShellCall::Open {
        url: url.to_owned(),
        result,
    });
    // The comparison is signed, so every error value and zero take the dialog leg.
    if result > 32 {
        return;
    }
    calls.push(ShellCall::ErrorBox {
        title: dereth_client_contract::options::SHELL_EXECUTE_ERROR_TITLE.to_owned(),
        text: shell_error_text(result, url),
    });
}

/// `ShellExecuteA(NULL, "open", url, NULL, NULL, SW_SHOWNORMAL)`'s answer, through the seam.
fn shell_execute_open(url: &str) -> i32 {
    if let Some(answer) = armed_shell_answer(url) {
        return answer;
    }
    crate::platform::shell::launch_uri(url)
}

/// Hand a chat link the player agreed to open to the host's launch, through the same seam the
/// support buttons use, and answer its result: greater than 32 when the browser was started.
pub(crate) fn launch_link(url: &str) -> i32 {
    shell_execute_open(url)
}

/// The application phases, deliberately smaller than the client's UI flow to begin with.
///
/// The UI flow has eight modes, which live in the front end; this is the outer shell they live
/// inside.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppState {
    /// Startup is still running.
    Startup,
    /// Initialised, no frame drawn yet.
    Idle,
    /// Inside the main frame loop.
    Running,
    /// Shutdown has been requested; the next frame exits.
    ShuttingDown,
}

/// Anything that stops the client before `Run`.
#[derive(Debug, thiserror::Error)]
pub enum StartupError {
    /// Opening or validating the required data files failed; displayed with corestrings 201.
    #[error(transparent)]
    DataFiles(#[from] crate::assets::DataFilesError),
    /// Creating the presentation or window failed; displayed with corestrings 127.
    #[error("{}", crate::corestrings::display_string(crate::corestrings::ID_FATAL_WINDOWS_API, &[]))]
    Device {
        /// What actually failed, for a log line rather than for the dialog.
        cause: String,
    },
    /// Network initialization failed.
    ///
    /// Network startup failure is fatal: startup returns the error and the process displays it
    /// before exiting.
    #[error(transparent)]
    Net(#[from] crate::net::ClientNetworkError),
    /// `--connect` with no `-a` or no `-h`.
    #[error("{0}")]
    CommandLine(String),
}

impl StartupError {
    /// The [`StartupError::Device`] `cause`, which the dialog sentence deliberately does not name.
    ///
    /// Corestrings 127 says only "a fatal Windows API issue"; the string carried beside it is what
    /// actually failed. `main` logs it as an error before the sentence, which is the "log line
    /// rather than … the dialog" the variant's field is for.
    #[must_use]
    pub fn cause(&self) -> Option<&str> {
        match self {
            Self::Device { cause } => Some(cause.as_str()),
            _ => None,
        }
    }
}

/// `Timer`, the clock and its frame pacer, and the headless step, reachable from here because
/// that is where the suite and the rest of the crate look for them: `Clock` is the retail `Timer`
/// and is what [`App::clock`] hands back.
pub use crate::platform::clock::{
    Clock as ClockSource, FixedStepClock, Pacer, SystemClock, Timer as Clock,
    EXTERNAL_TIME_EPSILON, HEADLESS_STEP,
};
pub use crate::platform::window::STANDARD_DISPLAY_MODES;

/// What the screens read out of globals, rebuilt each frame from the session: the pre-game
/// view the character screens and the data-patch screen are handed.
pub use dereth_client_contract::pregame::PregameView as HostState;

// ---------------------------------------------------------------------------------------------
// The diagnostic log throttles.
// ---------------------------------------------------------------------------------------------
//
// Four of `App`'s log lines print once per *change* rather than once per frame, which is right:
// these are the instruments this project debugs a running client with, and a line per frame
// destroys a log as thoroughly as silence does. Each of the four was gated on a **projection** of
// the line it prints — one term out of seven, or a bool over a value — so the numbers beside it
// could move and the line never go out.
//
// **A diagnostic that can go quiet is worse than none, because its silence reads as absence of
// the condition.** `ObjectPhysics::report_key` follows the same rule. A key can also be a
// superset of its line until the thing it summarises begins changing underneath it, which is
// what `last_viewer_block` guards against.
//
// The repair is the same each time and it is structural rather than an audit: a small `Copy`
// struct that holds **exactly the values the line prints**, the line formatted out of that struct
// and nothing else, and the struct itself as the key. The line and the key cannot then drift
// apart, because there is only one of them — which is the property an enumerated key does not
// have. Where a printed value climbs at message rate, it enters the key by
// [`magnitude`] and the *raw* value is still what gets printed.

/// `64 - leading_zeros`: 0 -> 0, 1 -> 1, 2..3 -> 2, 4..7 -> 3, … (the same idiom as
/// `ObjectPhysics::report_key`).
///
/// A counter that climbs on a retry or at message rate cannot be in a log key raw — the line would
/// print every frame. Announced at its first occurrence and again at 2, 4, 8, 16 …, it is bounded
/// at 64 lines apiece for the life of a session, never silent and never a flood.
const fn magnitude(n: u64) -> u64 {
    (u64::BITS - n.leading_zeros()) as u64
}

/// The net-error line's gate.
///
/// # What this key is a superset OF
///
/// The line prints one thing: `NetErrorCode::id_string()`. The key is the code itself, so it is
/// exactly a superset — a second **distinct** error prints, a repeat of the same one does not, and
/// a code cannot move underneath a held key.
///
/// A `bool` latch would be the smallest projection there is: the first error printed and every
/// distinct error after it silent, so a session that timed out
/// (`ID_ConnectionError_ClientTimedOutServer`) and then failed to log back in
/// (`ID_ConnectionError_PlayerAlreadyLoggedOn`) would report only the timeout — and the second one
/// is the interesting one, because it is what the *reconnection* did.
/// The network error code is a *value*, so the gate has to be one too.
///
/// It is a free function rather than an inline compare so that the decision has a station: the one
/// production call site holds a live [`crate::net::NetLink`], which a test cannot build, and a gate
/// no test can drive can become inert unnoticed. This is the whole decision, and the test drives it.
fn should_report_net_error(
    last: Option<dereth_transport::conn::NetErrorCode>,
    code: dereth_transport::conn::NetErrorCode,
) -> bool {
    last != Some(code)
}

/// Everything the landblock-crossing line prints, and the key it is gated on.
///
/// # What this key is a superset OF
///
/// The line reads the viewer's block and **six** of the drawn world's scene statistics' counters:
/// `blocks_meshed`, `terrain_surfaces`, `scenery_objects`, `buildings`, `static_objects` and
/// `object_triangles`. All seven values are in here and the line is formatted from this struct
/// alone, so it is a superset **by construction** and cannot become a projection by an edit to the
/// line: a value that is not in this struct cannot be printed.
///
/// Keying on the **block alone** would be cell-manager-shaped reasoning that does not hold here:
/// only in a build where the landblocks around you are already there can the six counters change
/// only when the block changes. `WorldScene::stream` meshes them asynchronously, so a player who
/// logs in and stands still watches `blocks_meshed`, `terrain_surfaces` and `object_triangles`
/// climb for several seconds with the block held still — and a block-only key would never print
/// the line that says so.
///
/// # What is deliberately excluded, and why it is not the same defect again
///
/// `SceneStats` carries **82** fields and this key holds seven of them. That is not an
/// oversight and a whole-struct key here would be wrong, not merely wider: `held_without_holding_
/// location` is *"counted once per frame per object"*, `remote_sticks_pulled` counts frames, and
/// `character_batches` is a per-frame draw cost. Keyed on those, this line would print on every
/// frame of any session in which one of them is non-zero. They are also not in the line, so their
/// movement is not a silence — they have their own readers on `SceneStats`. The rule this key
/// follows is *superset of what the line prints*, and the line is printed from this struct.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct ViewerBlockReport {
    /// `WorldScene::viewer_block()`.
    block: (i32, i32),
    blocks_meshed: usize,
    terrain_surfaces: usize,
    scenery_objects: usize,
    buildings: usize,
    static_objects: usize,
    object_triangles: usize,
}

impl ViewerBlockReport {
    fn new(block: (i32, i32), s: &crate::present::SceneCensus) -> Self {
        Self {
            block,
            blocks_meshed: s.blocks_meshed,
            terrain_surfaces: s.terrain_surfaces,
            scenery_objects: s.scenery_objects,
            buildings: s.buildings,
            static_objects: s.static_objects,
            object_triangles: s.object_triangles,
        }
    }
}

/// Everything the viewer-cell line prints, and the key it is gated on.
///
/// # What this key is a superset OF
///
/// The line reads the cell id, `is_outdoors(cell)` and the **second** half of
/// `WorldScene::env_cell_counts()` — how many interior batches the viewer's own cell carries. All
/// three are here and the line is formatted from this struct alone.
///
/// The **cell alone** would not do, because `inside` is not a function of the cell in this build
/// for two independent reasons. It streams: `env_cell_counts` walks `blocks`, so an interior cell
/// whose block is still meshing answers 0 and answers its real count a second later, with the cell
/// held still. And it is asked of a *different* cell from the one in the key — `env_cell_counts`
/// uses `viewer_cell()`, the **camera's** cell, while the key's `cell` is `viewer_cell_id()`, the
/// **body's**, so a camera pushed through a doorway behind a standing body moves one and not the
/// other.
///
/// `resident` — `env_cell_counts()`'s first half — is deliberately **not** here, because the line
/// does not print it. `main.rs`'s own summary prints it and `dereth/client/tests/gpu/world/interiors.rs` reads it, so its
/// movement is not a silence.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct ViewerCellReport {
    cell: dereth_primitives::CellId,
    /// `dereth_physics::landdefs::is_outdoors(cell)` — the word the line prints.
    outdoors: bool,
    /// `env_cell_counts().1`.
    inside: usize,
}

impl ViewerCellReport {
    fn new(cell: dereth_primitives::CellId, inside: usize) -> Self {
        Self {
            cell,
            outdoors: dereth_physics::landdefs::is_outdoors(cell),
            inside,
        }
    }
}

/// The world [`App::show_backdrop`] drew: the block it was built around, the way its camera was
/// turned and tilted when it was built, and its own clock.
#[derive(Debug, Clone, Copy)]
struct Backdrop {
    block: u16,
    /// Yaw and pitch, radians.
    home: (f32, f32),
    /// Seconds since it was built, stepped by each frame's step. Its own rather than the game's,
    /// so it keeps the hour it was built at, and a jump in the game's clock (the server's time
    /// arriving) moves it no further than a frame's step does.
    clock: f64,
}

/// Everything the object-census line prints, and the key it is gated on.
///
/// # What this key is a superset OF
///
/// The line reads the drawn-object count, **four** of the drawn world's scene statistics' counters and
/// **eight** of `ObjectStream`'s. All thirteen are here and the line is formatted from this struct
/// alone.
///
/// The eighth, `container_exits_offered`, belongs on this line: when a dropped item does not
/// appear in the world, the number that separates *"the drop never reached the
/// client"* from *"the drop reached the client and was not drawn"* is how many objects have left a
/// container. It is an **event** counter, not a rate one -- a drop is a deliberate act -- so it
/// enters the key raw, like `creates` and `parent_events` and unlike the two below.
///
/// `server_object_count()` **alone** would be a projection of eleven other numbers:
/// `creates` and `removes` moving together in one sync hold the count still, `merges` and
/// `recreates` do not change it at all, and `parent_events` changes what is *drawn on whom* rather
/// than how many there are. So the count could move underneath the line and the line stay silent —
/// and this is the line somebody debugging *"objects are arriving and nothing appears"* reads.
///
/// # The two counters that enter by magnitude, and why that is not a projection
///
/// `position_updates` and `movement_updates` climb at **message rate**: a `0xF748` for anything
/// that walks lands several times a second, so keyed raw this line would print on most frames of
/// any session with a mobile creature in it. They therefore enter the key through [`magnitude`],
/// so the condition is announced at 1, 2, 4, 8 … and is bounded at 64 lines apiece for a session.
/// **Every print carries the raw value**, so the number a reader sees is never the rounded one.
/// `ObjectPhysics::report_key` treats `moved` and `unplaced` the same way, and it is the reason a
/// whole-struct key is not the right answer here.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
struct ObjectReport {
    drawn: usize,
    animated: usize,
    held: usize,
    setups: usize,
    triangles: usize,
    creates: u64,
    merges: u64,
    recreates: u64,
    removes: u64,
    position_updates: u64,
    movement_updates: u64,
    parent_events: u64,
    container_exits_offered: u64,
}

impl ObjectReport {
    fn new(drawn: usize, w: &crate::present::SceneCensus, s: &crate::objects::ObjectStats) -> Self {
        Self {
            drawn,
            animated: w.server_objects_animated,
            held: w.server_objects_held,
            setups: w.server_object_setups,
            triangles: w.server_object_triangles,
            creates: s.creates,
            merges: s.merges,
            recreates: s.recreates,
            removes: s.removes,
            position_updates: s.position_updates,
            movement_updates: s.movement_updates,
            parent_events: s.parent_events,
            container_exits_offered: s.container_exits_offered,
        }
    }

    /// The gate. Identical to `self` except for the two message-rate counters; see this type's note.
    fn key(self) -> Self {
        Self {
            position_updates: magnitude(self.position_updates),
            movement_updates: magnitude(self.movement_updates),
            ..self
        }
    }
}

/// The three platform seams an `App` is built on: the window, the time source and the frame
/// pacer.
///
/// [`Platform::headless`] is *the* headless configuration; the windowed one is opened by the
/// executable, which owns the window system. `App::with_platform` takes one, which is how a test builds a real
/// `App` with no window system and no graphics device at all.
pub struct Platform {
    /// The application window and the event-loop state owned by it.
    pub window: Box<dyn WindowHost>,
    /// What [`Clock::update_time`] samples once a frame.
    pub clock: Box<dyn ClockSource>,
    /// The frame pacer used after each completed frame.
    pub pacer: Box<dyn Pacer>,
    /// The modal error box a failed first connection is shown in: the OS message box on the
    /// windowed path, nothing at all under `--headless`.
    pub dialog: Box<dyn crate::platform::dialog::ErrorDialogHost>,
}

impl std::fmt::Debug for Platform {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Platform")
            .field("has_window", &self.window.has_window())
            .field("fixed_step", &self.clock.fixed_step())
            .finish_non_exhaustive()
    }
}

impl Platform {
    /// No window, and a simulated clock.
    ///
    /// `--headless` is a regression harness, not a session: it steps the simulated clock so the
    /// capture is reproducible. See [`FixedStepClock`].
    ///
    /// The **pacer** is still the system one, because the frame pacer's active arm is `Sleep(0)` —
    /// a bare yield — and a headless run is always the foreground application, so there is
    /// nothing to simulate.
    #[must_use]
    pub fn headless(width: u32, height: u32) -> Self {
        Self {
            window: Box::new(NullWindow::new(width, height)),
            clock: Box::new(FixedStepClock::new(HEADLESS_STEP)),
            pacer: Box::new(SystemClock::new()),
            dialog: Box::new(crate::platform::dialog::NoDialog),
        }
    }

    /// No window, and the system's clock: a headless run connected to a server, which is a
    /// session. Its simulation, timers and timeouts must keep the server's time, which a
    /// simulated clock stepping a thirtieth of a second each frame does not when frames come
    /// faster than that.
    #[must_use]
    pub fn headless_live(width: u32, height: u32) -> Self {
        Self {
            window: Box::new(NullWindow::new(width, height)),
            clock: Box::new(SystemClock::new()),
            pacer: Box::new(SystemClock::new()),
            dialog: Box::new(crate::platform::dialog::NoDialog),
        }
    }
}

/// A patch record waiting for its frame's share ([`App::waiting_records`]): the record, and whether
/// it was joined from parts, which told the patch screen their bytes as they came.
#[derive(Debug)]
pub struct WaitingRecord {
    pub record: Box<dereth_protocol::admin::DddData>,
    pub joined: bool,
}

/// The application: everything the frame needs that is not drawing, a device, a UI or an OS
/// window, and the frame loop over it.
///
/// `S` is the front end that plugs in (`Shell`); its presentation is `S::Present` and its HUD
/// `S::Hud`. The fields are public so that a front end's `Shell` calls can act on the state
/// they are handed, exactly as the frame's own steps do.
pub struct App<S: Shell> {
    pub cfg: Config,
    pub state: AppState,
    pub pump: Pump,
    /// The timer's state — the retail clock's arithmetic, which is all it is, because
    /// the time source is [`Self::clock`].
    pub timer: Clock,
    /// Where the time comes from: [`crate::platform::clock::SystemClock`] on the windowed path,
    /// [`crate::platform::clock::FixedStepClock`] under `--headless`.
    pub clock: Box<dyn ClockSource>,
    /// The sole frame limiter.
    pub pacer: Box<dyn Pacer>,
    /// Everything the frame did, in order, and the frame totals. Every counter accessor below is a
    /// one-line read over it and [`Self::last_frame_steps`] is [`FrameRecorder`]'s view of its step
    /// order.
    pub events: FrameEvents,
    /// The presentation. `App` owns a seam, not a device, which is what lets this
    /// struct -- and every test that builds one -- exist without one. See [`crate::present`].
    pub present: Box<S::Present>,
    /// The world's simulation and residency -- the body, every server object's
    /// simulation record, the landblock window, the camera, the clock -- which the application
    /// owns. The presentation builds it when it loads the world (and a presentation with no device
    /// leaves it `None`, as a headless run always has had no scene), draws from it, and is handed
    /// it by every world method.
    pub world: Option<crate::world_state::WorldState>,
    /// The dat store.
    ///
    /// The seam every asset consumer takes is [`AssetSource`], and [`App::assets`] hands it over as
    /// one. It is held **concretely** because the world path needs `read_typed`: a cell-dat id
    /// carries no type of its own: the top 16 bits are the landblock, the low 16 are the cell index,
    /// and the container decides the type. `DivineType` can and does collide with the portal ranges, so `AssetSource::read`
    /// cannot address a landblock unambiguously.
    pub store: std::sync::Arc<dereth_dat::RetailDatStore>,
    /// The taboo table selected by type `0x11`, enum `2`, and id `0x14`.
    /// Retained by the app because session reset replaces the game world and its scroll.
    pub taboo_table: Option<std::sync::Arc<dereth_assets::TabooTable>>,
    /// The window, its event loop and its display: a
    /// [`crate::platform::window::WindowHost`], so a headless `App` holds a
    /// [`crate::platform::window::NullWindow`] rather than a `None` every caller had to test.
    pub window: Box<dyn WindowHost>,
    /// The free camera controls. Written by [`App::apply_input_actions`] from the camera
    /// action set, plus the two residual flycam keys of [`App::note_flycam_input`].
    pub input: CameraInput,
    /// The character controls. **Written only by [`App::apply_input_actions`]**, which is
    /// downstream of `walk_input_maps` and therefore of the typing barrier.
    ///
    /// **It is a projection of [`Self::movement`]'s three command lists**, recomputed
    /// after every command rather than latched per key.
    pub char_input: crate::character::CharacterInput,
    /// The command interpreter's three command
    /// lists, the run lock and the two hold keys. The only writer of [`Self::char_input`]'s six
    /// direction slots.
    pub movement: crate::character::MovementCommands,
    /// Right button held: the cursor drives the look direction.
    pub mouse_look: bool,
    /// The orbit camera an interface asked for in place of the game's own, with its movement
    /// scheme and pointer directions; `None` is the game's camera.
    pub orbit: Option<crate::orbit::OrbitSettings>,
    /// The movement keys and mouse buttons as the orbit camera's movement reads them.
    pub orbit_keys: crate::orbit::MovementKeys,
    /// What the orbit camera's mouse buttons asked of the game since the last dispatch.
    pub orbit_pending: Vec<dereth_client_contract::actions::Action>,
    /// What the player has been told this session of the remaster refused on this device: each
    /// line is said once.
    #[cfg(feature = "fidelity")]
    fidelity_told: Vec<&'static str>,
    /// What this device refused before the player was in the world, where nothing shows it: told
    /// once the player is.
    #[cfg(feature = "fidelity")]
    fidelity_held: Vec<&'static str>,
    /// The land the world the data files hold is laid on, as art packs name lands, and the
    /// reopen of the files it was read from ([`Self::store_generation`]).
    #[cfg(feature = "fidelity")]
    art_pack_land: Option<(u64, dereth_assets::art_pack::Land)>,
    /// A look stick's push, each axis from -1 to 1, which turns the orbit camera every frame.
    pub orbit_look: (f32, f32),
    /// Every animated body drawn between its animation's keyframes, as an interface asked
    /// ([`crate::ui_context::UiContext::set_smooth_animation`]); the drawn world takes it each
    /// frame (`crate::world_state::WorldState::smooth_animation`).
    pub smooth_animation: bool,
    /// Every object physics or the server moves drawn moving between its physics ticks, as an
    /// interface asked ([`crate::ui_context::UiContext::set_smooth_movement`]); the drawn world
    /// takes it each frame (`crate::world_state::WorldState::smooth_movement`).
    pub smooth_movement: bool,
    /// A press of an attack key or an attack height button is the whole attack, which repeats
    /// until it is interrupted, and the advanced combat interface is never used, as an interface
    /// asked
    /// ([`crate::ui_context::UiContext::set_press_attacks`]); the combat system takes it each
    /// frame (`crate::interaction::Interaction::note_press_attacks`).
    pub press_attacks: bool,
    /// When the cursor last moved under mouse look, for the input poll's 0.2 s idle tick.
    last_mouse_move: f64,
    pub last_cursor: Option<(f64, f64)>,
    /// Time at the previous frame, used to compute the camera timestep.
    pub last_time: f64,
    /// The three inputs target tracking reads,
    /// as they were the last time it ran: `(tracking_target, combat_mode, selected_id)`.
    ///
    /// Retail re-runs target tracking from exactly three places, and each is a change in one
    /// of these three: the `ViewCombatTarget` option (acting only when the new value differs
    /// from the current tracking flag), the selection-changed notice and the combat-mode
    /// change. This build has no
    /// notice bus that reaches a UI element — the same deferred delivery
    /// `dereth_client_model::combat`'s `set_combat_mode` header records for the combat-mode notice — so
    /// the three edges are detected here instead of being delivered. An edge detector over exactly
    /// these three words reproduces exactly those three call sites and no fourth: it is deliberately
    /// **not** a per-frame re-run, because that would also re-track when a target stopped being
    /// attackable without the selection changing, which retail does not do until the next edge.
    pub last_target_tracking: Option<(
        bool,
        dereth_client_model::combat::CombatMode,
        Option<dereth_primitives::ObjectId>,
    )>,
    /// `(PersistentAtDay, DisableMostWeatherEffects, DisableDistanceFog)` as
    /// [`Self::apply_player_option_effects`] last applied them.
    ///
    /// The same shape, and for the same reason, as [`Self::last_target_tracking`]: this build has
    /// no notice bus that reaches the landscape, so changes to the three landscape override values
    /// and their initialization copies are detected as one edge
    /// over the three bits instead of being delivered. `None` until the first scene exists.
    pub last_option_environment: Option<(bool, bool, bool)>,
    /// The landscape environment-override globals written by visual `Admin_Environs`. The scene owns
    /// a clone of this handle so landscape replacement preserves an in-flight transition.
    pub environment_override: crate::environment::EnvironmentOverrideState,
    /// The network link, present only with `--connect`.
    pub link: Option<NetLink>,
    /// The server's stand-in, which answers what a server always answers. Present on a headless
    /// client built with no connection, and taken away when a relay links it to a real server.
    /// A run that is about waiting for an answer turns it, or one of its answers, off. See
    /// [`crate::server_stub`].
    pub server_stub: Option<crate::server_stub::ServerStub>,
    /// `--enter-world`'s script: which step it is on.
    pub script: EnterWorldScript,
    /// `--nav-proof`'s driver, while it runs.
    pub nav_proof: Option<crate::nav_proof::NavProof>,
    /// The travel: journeys for the player's character, asked for by the frame hook or
    /// `--nav-proof`, and this world's portal knowledge.
    pub travel: crate::travel::Travel,
    /// What the travel told at its last step, for the frame hook and `--nav-proof`.
    pub travel_status: crate::travel::TravelStatus,
    /// The places the game's data names (its towns, landmarks and houses), as the world map marks
    /// them: read from the data off the frame ([`crate::map_places`]) under every interface and
    /// host, so the frame hook's plugins and the map share one set. Its towns and landmarks are
    /// the server's when it publishes the world's own ([`crate::travel::Travel::published_own_places`]).
    pub(crate) map_places:
        Option<std::sync::Arc<Vec<dereth_client_contract::panels::map::MapPlace>>>,
    /// The places as the data alone names them, once read.
    pub(crate) map_places_read:
        Option<std::sync::Arc<Vec<dereth_client_contract::panels::map::MapPlace>>>,
    /// What [`Self::map_places`] was last made of: the places read, and the server's own names.
    pub(crate) map_places_of: (
        Option<std::sync::Arc<Vec<dereth_client_contract::panels::map::MapPlace>>>,
        Option<dereth_client_contract::panels::map::WorldPlaces>,
    ),
    /// The era view's own places are the server's.
    pub(crate) own_places_published: bool,
    /// The read of [`Self::map_places`] under way, for the data files open now (known by their
    /// store), until it is done.
    pub(crate) map_places_build: Option<(usize, Option<crate::map_places::MapPlacesBuild>)>,
    /// The spell table, read for the travel once a world is entered: which spells are recalls.
    nav_spells: Option<std::sync::Arc<dereth_assets::tables::SpellTable>>,
    /// The Training Academy's landblocks, read for the travel once a world is entered.
    nav_academies: Option<Vec<u16>>,
    /// Spells that fizzled since the travel's last step.
    travel_fizzles: usize,
    /// The last portal refusal the server sent since the travel last ran ([`crate::travel::PORTAL_REFUSALS`]).
    travel_portal_refused: Option<u32>,
    /// The documents the server publishes, as a host fetched them (`--nav-published`, or those
    /// the world's status names, `--world-status`): its portal table and its places, each taken
    /// into the travel at the next frame.
    pub published: std::sync::Arc<std::sync::Mutex<Vec<String>>>,
    /// The documents of the era's place package, as a host fetched them (the web client's, from
    /// the relay it plays through): taken into the travel at the next frame as hints.
    pub hinted: std::sync::Arc<std::sync::Mutex<Vec<String>>>,
    /// How many times the movement stage has carried out the player's own movement of the
    /// character (a key, a stick or a mouse button, under any interface), and how many of those
    /// the frame hook and the travel had heard of when each last ran.
    player_moves: u64,
    hook_player_moves: u64,
    travel_player_moves: u64,
    /// When the server was last told of a heading the client's own steering set.
    steered_heading_sent: f64,
    /// The house profiles the world's places have taken in, of those the model has received.
    places_house_notices: u64,
    /// The last reported, so a transition is logged once.
    pub last_link_status: Option<crate::net::LinkStatus>,
    /// The bad-packets-received counter, reported when it moves.
    pub last_rejected: u32,
    /// Which has already been logged.
    ///
    /// With a UI up the script does not end on a net error (the disconnected screen does), so the
    /// latch is its own field rather than `script == Done`.
    ///
    /// **The line prints a *code*, so the latch holds one.** A `bool` latch over a printed value is
    /// the smallest possible projection: the first error would print and every subsequent
    /// **distinct** error would be silent, so a session that timed out and then failed
    /// authentication would report only the timeout. Keyed on the code, a second distinct error
    /// prints and a repeat of the same one does not.
    pub last_net_error: Option<dereth_transport::conn::NetErrorCode>,
    /// Where a failed first connection's error box is shown. See [`Platform::dialog`].
    pub dialog: Box<dyn crate::platform::dialog::ErrorDialogHost>,
    /// The first connection's failure, once the login has ended before the link was up: the box
    /// that was shown, after which the loop ends and the process exits.
    pub connect_failure: Option<crate::connect_failure::ConnectFailure>,
    /// What the device said of why it was lost, once the graphics device is gone. See
    /// [`App::device_lost`].
    device_lost: Option<String>,
    /// How the run ended on a data record the world sent, and why the record was refused, once it
    /// has. See [`App::ended_on_record`].
    record_ended: Option<(crate::ddd::DddEnding, String)>,
    /// The object tables and the render facts that go with them.
    pub objects: crate::objects::ObjectStream,
    /// Whether the client is blocking for the cells round the player: from a portal trip's
    /// landing until they are in. Object maintenance and the physics step wait meanwhile.
    pub(crate) blocking_for_cells: bool,
    /// What kept the world from being drawn whole on the frames drawn while the player is in it,
    /// reported once a stretch has lasted a second.
    pub world_watch: crate::world_watch::WorldWatch,
    /// A scene waiting for the player's position.
    ///
    /// With `--connect` the landscape is not built at startup, because the block to build it
    /// around is the one the *server* puts the player in and nothing knows that until `0xF745` for
    /// the player arrives. The retail client is the same shape: the landscape has no landblocks until
    /// the object stream supplies it with the player's position.
    pub pending_scene: Option<crate::scene::SceneConfig>,
    /// The switches [`App::pending_scene`] was *armed* from, kept so it can be armed again.
    ///
    /// `pending_scene` is consumed by [`App::load_pending_scene`], and `App::defer_static_scene`
    /// has exactly one caller, in `main`, before the loop. Without this field nothing would refill
    /// it, so the landscape, the resident blocks, the interior cells, the viewer cell and the body
    /// would be built **once per process**, and a second login would inherit the first one's —
    /// including the `Character::teleport` to the server's position, which lives inside
    /// `load_pending_scene`. A second login would then have incorrect positions and misplaced item
    /// drops: the rendered body would stay at session 1's frame, the movement command reporter
    /// would report that frame, and the shard would place the drop against it.
    ///
    /// `None` is a build with no landscape at all (`--no-world`, the char-gen and intro slices);
    /// there is nothing to rebuild and the teardown is a no-op.
    pub scene_config: Option<crate::scene::SceneConfig>,
    /// The world drawn behind the screens before the player is in it, while one is. See
    /// [`App::show_backdrop`].
    backdrop: Option<Backdrop>,
    /// Which of the views the world names behind character select this run shows
    /// ([`crate::vista::pick`]): taken once when the client starts, so the run keeps one view.
    vista_seed: u64,
    /// What the landblock line last printed, so a crossing is logged once rather than
    /// every frame. Not the block alone; see [`ViewerBlockReport`].
    last_viewer_block: Option<ViewerBlockReport>,
    /// What the viewer-cell line last printed. Not the cell alone; see [`ViewerCellReport`].
    last_viewer_cell: Option<ViewerCellReport>,
    /// What the object-census line last printed, keyed. Not the drawn count alone, which eleven
    /// other printed numbers can move underneath; see [`ObjectReport`].
    last_object_report: Option<ObjectReport>,
    /// The landblock, object and unowned-request lines each go out at most once per
    /// [`crate::report_gate::REPORT_INTERVAL`], with the latest state.
    pub viewer_block_gate: crate::report_gate::ReportGate,
    pub object_report_gate: crate::report_gate::ReportGate,
    pub unowned_gate: crate::report_gate::ReportGate,
    /// Unowned requests not printed because the gate was shut, reported with the next one.
    pub unowned_suppressed: u64,
    /// Preferences `--set-at` set this frame, handed to their owners with the options page's.
    scripted_preferences: Vec<(&'static str, dereth_client_contract::PrefValue)>,
    /// Actions `--action-at` presses this frame, for the front end to press as its keys would.
    pub(crate) scripted_actions: Vec<dereth_client_contract::actions::ActionId>,
    /// How many frames [`Self::frame`] has begun, which is what `--set-at` and `--capture-at`
    /// count.
    frames_begun: u64,
    /// Whether the last frame was drawn: a picture of it can be taken only if it was.
    drew_last_frame: bool,
    /// The last frames' times, for the performance panel.
    pub perf: crate::perf::FramePerf,
    /// How long each step of the last whole frame took.
    perf_steps: [f32; crate::frame::STEPS],
    /// The parts of the last whole frame's steps a performance capture times on their own.
    perf_detail: crate::perf_capture::FrameDetail,
    /// Whether the performance panel's font is on the device.
    perf_font: bool,
    /// The host's last size for the window had no extent: it is minimized, where a display shows
    /// nothing and some renderers can't tell.
    window_has_no_extent: bool,
    /// The performance capture `@perfcapture` started, while it records.
    pub perf_capture: Option<crate::perf_capture::PerfCapture>,
    /// `--explore`'s state while the mode runs: how fast its camera flies.
    pub explore: Option<crate::explore::Explore>,
    /// The commit the program was built from, as its host names it, for `@report`.
    pub build_commit: &'static str,
    /// Time when `0x0013` made the session playable, used by `--linger`.
    pub playable_at: Option<f64>,
    /// Movement-command position reporting: `0xF753` on the client's own 1.0 s schedule and
    /// `0xF61C` on a movement-state change. Without it **nothing tells the server where the player
    /// is**, and ACE's copy of `Player.Location` stays at the login position for the whole
    /// session. See [`dereth_client_net::client_session::position`] and
    /// [`App::position_use_time`].
    pub position: dereth_client_net::client_session::PositionReporter,
    /// Last successful release's actual request, before transport; never used to drive motion.
    pub last_jump_request: Option<dereth_protocol::movement::MovementJump>,
    /// The world-object pick, the world-view wrapper's search-reason machine and the
    /// one place a `dereth_client_model::Request` becomes bytes. See [`crate::interaction`].
    pub interaction: crate::interaction::Interaction,
    /// The questions the game has asked the player and not had answered. See [`crate::dialogs`].
    pub dialogs: crate::dialogs::DialogService,
    /// The screen-size choice, independent of the active interface.
    pub resolution: crate::resolution::ResolutionTransaction,
    /// This frame's actions, from the front end's device input or injected by a script, on
    /// their way through the frame's handler stages. See [`crate::actions`].
    pub actions: crate::actions::ActionQueue,
    /// The sound manager's globals and the output device.
    pub audio: Option<crate::audio::Audio>,
    /// What the screens read out of globals, rebuilt each frame from the session.
    pub host_state: HostState,
    /// DDD events seen since the last `build_host_state`, waiting for the screen.
    pub pending_ddd: Vec<dereth_client_contract::pregame::DddEvent>,
    /// The patch stream being read, when the server offered one (CD-bulk-patch).
    #[cfg(not(target_arch = "wasm32"))]
    pub bulk: Option<crate::bulk_patch::BulkDownload>,
    /// The patch stream the page reads for the client, in the browser (CD-bulk-patch).
    pub bulk_feed: Option<crate::bulk_patch::BulkFeed>,
    /// How many patch streams the page has been given to read, to number the next.
    pub bulk_feeds: u32,
    /// Whether this exchange's `0xF7E6` asked for the patch as a stream (CD-bulk-patch).
    pub bulk_asked: bool,
    /// How long a frame may spend applying the patch stream's records
    /// ([`crate::bulk_patch::FRAME_SHARE`]).
    pub patch_share: std::time::Duration,
    /// The clock [`Self::patch_share`] is measured by.
    pub patch_clock: crate::bulk_patch::WorkClock,
    /// The patch's `0xF7E2` records received and not yet applied, oldest first, a record joined
    /// from parts among them in its turn: each frame applies them for its share of the frame, as
    /// the stream's ([`Self::patch_share`]).
    pub waiting_records: std::collections::VecDeque<WaitingRecord>,
    /// The shared asset cache's DDD patch state, and the writers it patches through.
    ///
    /// Aimed at [`crate::config::Config::dat_dir`], which in a normal run is the retail
    /// client directory — and `DatWriter::open` refuses to write there. So the
    /// production posture is *"a server cannot patch the installed dats"*, and every refusal is in
    /// [`crate::ddd::DddPatcher::notices`] rather than swallowed. See [`crate::ddd`].
    pub ddd: crate::ddd::DddPatcher,
    /// Set by the `0xF7EA` arm; drained by [`Self::invalidate_after_ddd`] once the `link` borrow
    /// the event loop holds has ended.
    pub ddd_invalidation: Option<crate::ddd::DddSummary>,
    /// How many times the data files have been reopened since start-up ([`Self::adopt_store`]):
    /// a front end that keeps anything read from them compares it with the count it last saw and
    /// reads again when it has moved.
    store_generation: u64,
    /// The data files as the platform opened them, when it opened them itself
    /// ([`Self::bring_up_with_store`]): the base a reopen lays the world's overlay over again, in
    /// place of opening [`crate::config::Config::dat_dir`].
    base_store: Option<std::sync::Arc<dereth_dat::RetailDatStore>>,
    /// `0x0013` has arrived and the automatic screen layout has not been applied
    /// yet. The front end's UI step ([`Shell::ui_frame`]) is where the notice's own arm runs.
    pub pending_auto_layout: bool,
    /// The presentation the window is *currently* wearing, against which
    /// full-screen preference (`self.pump.state.full_screen`) is compared once a frame. A
    /// difference triggers presentation replacement.
    pub applied_full_screen: bool,
    /// The resolution shadow used by presentation-change polling.
    ///
    /// The client polls resolution, full-screen mode, refresh rate, vertical sync, and
    /// antialiasing, raising one change flag if any differs from its applied shadow.
    /// Triple buffering is the one display-preference field that this poll does not watch. This
    /// build represents presentation size as the client rectangle, so this field stores the
    /// resolution currently applied to the swap chain.
    pub applied_resolution: (u32, u32),
    /// The `Display.SyncToRefresh` value the presentation currently wears.
    ///
    /// Presentation polling compares this with the saved vertical-sync preference alongside the
    /// resolution and full-screen shadows. Logical full-screen mode still gates the effective
    /// swap-chain interval.
    pub applied_sync_to_refresh: bool,
    /// Whether presentation loading substitutes [`Self::forced_resolution`].
    ///
    /// The flag is read after decoding the saved resolution. When set, it replaces the decoded
    /// width and height, so every presentation consumer observes the forced dimensions.
    ///
    /// It starts **true**, because client initialization first installs
    /// the forced `800x600` display resolution, before presentation setup has
    /// loaded a single preference. See [`App::force_display_resolution`].
    pub use_forced_resolution: bool,
    /// The forced width and height.
    pub forced_resolution: (u32, u32),
    /// The presentation to return to when the force is lifted.
    ///
    /// In retail this is simply the display preferences' resolution, and the restore arm reads it
    /// back through the display-preference load. Here it is latched instead, and the divergence is
    /// declared: `Config::width`/`height` is also this build's **headless render extent**, set
    /// directly by forty test files and by `--capture` runs, so restoring the *registered default*
    /// (`0x04000300` = 1024x768) would drag every such run to a size nobody asked for.
    /// [`App::bring_up`] latches the size the client was configured to run at and
    /// [`App::set_display_resolution`] moves it when the drop-down writes a legal one, which is
    /// the same "only when it was authored" rule the start-up read follows.
    pub unforced_resolution: (u32, u32),
    /// `GetSystemMetrics(SM_CXDLGFRAME, SM_CYCAPTION, SM_CYDLGFRAME)`, measured off the decorated
    /// window at start-up; see [`App::bring_up`]. `(0, 0, 0)` headless or when the window came up
    /// borderless, in which case the windowed placement is recomputed from the frame the host gives
    /// it back.
    pub frame_metrics: (i32, i32, i32),
    /// The **outer** rectangle the window last occupied, in the process's own coordinate space —
    /// Read from the host window whenever presentation changes.
    ///
    /// This is the input to the declared divergence in
    /// [`dereth_client_contract::window_proc::change_presentation_placement`]: a size change keeps this
    /// rectangle's top-left instead of re-centring. With a window it is read back off the window
    /// on every presentation change and is therefore the truth; headless it is *maintained* —
    /// seeded by [`App::bring_up`]'s own creation placement over
    /// `headless_screen_metrics` and moved by each [`App::change_presentation`] — so the rule is
    /// observable without a monitor. `None` is `GetWindowRect` failing, which falls
    /// back to the screen centre.
    pub window_rect: Option<dereth_client_contract::window_proc::Rect>,
    /// The windowed rectangle the window had when it last went full screen, remembered so that
    /// leaving full screen puts the window back where it was rather than centring it (client
    /// divergence CD-001). Taken, and so cleared, when full screen is left. `None` when the window
    /// is windowed, or when it went full screen with no rectangle to remember.
    pub windowed_rect_before_full_screen: Option<dereth_client_contract::window_proc::Rect>,
    /// The window's last windowed size with the login size not forced, saved at exit as
    /// [`crate::config::DISPLAY_WINDOW_SIZE`]. `None` until the window has reported one.
    pub windowed_size: Option<(u32, u32)>,
    /// The UI button-press sound (`0x72`) proof, played once. See `App::start_shell`.
    pub startup_sound_played: bool,
    /// UI sound-table id, resolved and cached once per session.
    pub ui_sound_table: Option<dereth_primitives::DataId>,

    /// The player system's player module, the player's description and the chat stream, applied to
    /// the gameplay screen's windows once per frame. See [`crate::hud`].
    pub hud: S::Hud,

    /// The world-object system's three teleport flags and the world-controller UI's animation. Driven at the
    /// `WorldViewStep` step and read by the teleport overlay. See [`crate::teleport`].
    pub teleport: crate::teleport::Teleport,

    /// The `AnimAssets` a preview space builds its objects through. One per process, because it
    /// memoises every setup record and animation record it decodes.
    pub anim_assets: std::sync::Arc<dereth_world_data::anim_assets::DatAnimAssets>,

    /// The step a product installed into the frame, run before the UI step. See
    /// [`crate::frame_hook`].
    frame_hook: Option<Box<dyn crate::frame_hook::FrameHook>>,
    /// Told how many players a world says it has, each time it says so at login
    /// ([`Self::on_world_players`]).
    world_players: Option<Box<dyn FnMut(u32)>>,
    /// The chat lines this frame's messages produced, gathered for the frame hook. Kept only while
    /// a hook is installed.
    hook_chat: Vec<dereth_client_contract::chat::interface::ChatMessage>,
    /// What the server said this frame about the player's own requests, gathered for the frame
    /// hook. Kept only while a hook is installed.
    hook_outcomes: Vec<crate::frame_hook::Outcome>,
    /// The messages received since the hook last ran, while it asks for them.
    hook_messages: Vec<crate::frame_hook::WireMessage>,
    /// The server's takings of control the frame hook has been told about.
    hook_control_losses: u64,
    /// A hook asked to quit while a character was in the world: the client ends once the log-off
    /// has taken the character out.
    hook_quit_pending: bool,

    /// The object identity verdicts, worked out a few milliseconds a frame from start-up when
    /// another era's files are beside the world and the scene waits for them
    /// ([`crate::scene::SceneConfig::object_identity_budget`]). `None` otherwise.
    pub object_identity: Option<ObjectIdentityPrep>,

    /// Which of the game's own per-frame duties have run this frame. See [`FrameDuties`].
    duties: FrameDuties,
    /// The interface on the world the launcher named, which the save keeps for that world once
    /// the player changes it in game. `None` for a run no launcher named a world for.
    interface_world: Option<dereth_client_contract::options::interface::WorldChoice>,
}

/// How long a frame of a connected client gives the object identity verdicts while nothing waits
/// on them ([`crate::scene::SceneConfig::object_identity_budget`]).
pub const IDENTITY_BACKGROUND_BUDGET: std::time::Duration = std::time::Duration::from_millis(3);

/// How long a frame gives them, at least, while the objects wait to take a look the player asked
/// for, and while no world is drawn.
pub const IDENTITY_WAITING_BUDGET: std::time::Duration = std::time::Duration::from_millis(8);

/// [`App::object_identity`]: the verdicts being worked out for the store, and what the frames
/// have spent on them.
#[derive(Debug)]
pub struct ObjectIdentityPrep {
    /// The work.
    pub build: crate::object_identity::IdentityBuild,
    /// How long a frame gives it while nothing waits on it.
    budget: std::time::Duration,
    /// The files it is for: a store reopened after a patch starts it again.
    store: std::sync::Arc<dereth_dat::RetailDatStore>,
    /// When it started.
    started: web_time::Instant,
    /// The longest a frame spent on it.
    pub longest_step: std::time::Duration,
    /// Whether the presentation has been handed the verdicts.
    pub offered: bool,
    /// Whether the drawn world waited on it at the last preference poll.
    awaited: bool,
    /// Whether the player has been told the look is being prepared.
    noticed: bool,
}

impl ObjectIdentityPrep {
    /// Start working out the verdicts for `store`, `budget` a frame, kept in the host's cache
    /// folder when `cache`. `None` when no other era's files are beside the world.
    #[must_use]
    pub fn start(
        store: &std::sync::Arc<dereth_dat::RetailDatStore>,
        budget: std::time::Duration,
        cache: bool,
    ) -> Option<Self> {
        let dir = if cache {
            crate::object_identity::default_cache_dir()
        } else {
            None
        };
        let build = crate::object_identity::IdentityBuild::for_store(store, dir)?;
        Some(Self {
            build,
            budget,
            store: std::sync::Arc::clone(store),
            started: web_time::Instant::now(),
            longest_step: std::time::Duration::ZERO,
            offered: false,
            awaited: false,
            noticed: false,
        })
    }
}

/// The game's own per-frame duties inside the UI step, and which of them have run.
///
/// The teleport tick (and the portal space it drives), the HUD model's sync and following the game
/// screen's size are the game's,
/// not the UI's: skip the teleport tick and the server is never told the character arrived, and
/// it keeps the player in portal space. Each runs once a frame. A front end whose timing matters
/// runs one at its own point in its UI step ([`App::teleport_use_time`], [`App::sync_hud`],
/// [`App::follow_screen_forced_resolution`]); whatever it did not run, the runtime runs at the
/// foot of the UI step, so a front end that never heard of them still has a working game.
#[derive(Debug, Default)]
struct FrameDuties {
    /// [`App::teleport_use_time`] ran this frame.
    teleport_ticked: bool,
    /// [`App::sync_hud`] ran this frame.
    hud_synced: bool,
    /// The game-screen answer the screen size last followed; `None` before the first.
    gameplay_followed: Option<bool>,
    /// Whether the interface the screen size last followed keeps the login size before the
    /// world; `None` before the first.
    login_size_followed: Option<bool>,
    /// Whether full screen was allowed where the full-screen state last followed the screen
    /// ([`App::follow_gameplay_full_screen`]); `None` before the first.
    full_screen_followed: Option<bool>,
    /// [`App::start_preferences`] has run.
    preferences_started: bool,
    /// [`App::portal_space_use_time`] ran this frame.
    portal_driven: bool,
    /// The time of the portal space's last step, which it advances by.
    portal_last_time: f64,
    /// The UI has the character-creation wizard up (`UiRequest::CharacterCreation`).
    creating_character: bool,
    /// The character has asked to leave the world and is still in it.
    leaving_world: bool,
    /// A quit has logged the character off and stops the loop once the log-off has gone out.
    quit_owed: bool,
}

/// An object notice offered to the front end's panels, and the requests they raised on the way
/// answered in order: the toolbar's queries here, at once, and the rest back to the front end.
fn object_panel_notice<S: Shell>(
    shell: &mut S,
    hud: &mut S::Hud,
    inter: &mut crate::interaction::Interaction,
    world: &mut dereth_client_model::World,
    notice: &dereth_client_model::Notice,
) {
    for request in shell.object_panel_notice(hud, world, notice) {
        if !inter.dispatch_toolbar_query(world, &request) {
            if let Some(outbox) = shell.ui_requests() {
                outbox.emit(request);
            }
        }
    }
}

/// The scripted enter-world run `--enter-world` drives, in place of the player's clicks.
///
/// Injected keystrokes do not prove application behavior, so the sequence runs through the
/// application's own update path and reports what it reached.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum EnterWorldScript {
    /// Waiting for `0xF658 Login_LoginCharacterSet`.
    #[default]
    AwaitingCharacterSet,
    /// `0xF7C8` has gone out; waiting for `0xF7DF` and then `0x0013`.
    Entering,
    /// `0x0013` arrived: the client is in world. A log-off request has been
    /// sent, because killing the process leaves the account logged in on the server until its own
    /// timeout, which makes the next run fail to enter the world.
    LoggingOff,
    /// `0xF653 Login_ExecuteLogOff` came back. The loop may end.
    Done,
}

impl<S: Shell> std::fmt::Debug for App<S> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("App")
            .field("state", &self.state)
            .field("frames_drawn", &self.frames_drawn())
            .field("headless", &self.cfg.headless)
            .field("device_state", &self.pump.state)
            .finish_non_exhaustive()
    }
}

/// How long the mouse stays still under mouse look before the input poll's idle tick, in
/// seconds.
const MOUSE_LOOK_IDLE: f64 = 0.2;

/// The window class name, exported so a driving harness can find the window the way it finds the
/// retail one, by class. The window system names the class itself, so this is the value to match
/// rather than the value in use.
pub const RETAIL_WINDOW_CLASS: &str = style::CLASS_NAME;

#[cfg(test)]
mod tests;

/// Spell kinds that teleport the caster from anywhere: a recall, and a sending to a fixed place.
const NAV_RECALL_KINDS: [u32; 2] = [6, 8];

/// What `--nav-proof` needs of the player for choosing teleports: name, level, mana, the
/// recall-type spells in its spellbook and the recall items it carries.
/// How fast the character's full-power jump leaves the ground, metres a second, as the jump
/// itself works it out (burden, jump skill and the world's jump scale): how high a drop a journey
/// may take. `None` while its qualities or the skill table are not known, or it is too burdened
/// to jump.
fn nav_jump_speed(
    qualities: Option<&dereth_client_model::Qualities>,
    skills: Option<&dereth_assets::tables::SkillTable>,
    filter: Option<&dereth_assets::tables::QualityFilter>,
    rules: &dereth_primitives::WorldRules,
) -> Option<f32> {
    let qualities = qualities?;
    let load = dereth_rules::burden::inq_load_in(qualities, rules);
    if load >= 2.0 {
        return None;
    }
    let skill = dereth_rules::skills::inq_jump_skill(qualities, skills?, filter)?;
    Some(dereth_rules::movement::jump_velocity(
        load,
        skill,
        1.0,
        rules.jump_scale,
    ))
}

fn nav_character(
    world: &dereth_client_model::world::World,
    spells: Option<&dereth_assets::tables::SpellTable>,
    features: dereth_primitives::era::EraFeatures,
) -> dereth_navigation::CharacterState {
    /// The character's level.
    const LEVEL: u32 = 25;
    /// Current health.
    const HEALTH: u32 = 2;
    /// Current mana.
    const MANA: u32 = 6;
    let mut out = dereth_navigation::CharacterState::default();
    let Some(player) = world.player else {
        return out;
    };
    if let Some(w) = world.weenie(player) {
        out.name.clone_from(&w.pwd.name);
    }
    // The object model's copy of the spell table, or the travel's own before it has one.
    let table = world.magic.spell_table.as_deref().or(spells);
    let recall = |spell: u32| -> Option<&dereth_assets::tables::SpellBase> {
        table?
            .spells
            .get(&spell)
            .filter(|b| NAV_RECALL_KINDS.contains(&b.meta_spell_type))
    };
    if let Some(q) = world.player_qualities() {
        out.level = q.ints.as_ref().and_then(|i| i.get(&LEVEL).copied());
        out.mana = q.attribute_2nd(MANA).map(|a| a.current_level);
        out.health = q.attribute_2nd(HEALTH).map(|a| a.current_level);
        for spell in q.spell_book.iter().flat_map(|b| b.keys()) {
            if let Some(b) = recall(*spell) {
                out.recall_spells.push((
                    *spell,
                    b.name.clone(),
                    u32::try_from(b.base_mana).unwrap_or(0),
                ));
            }
        }
    }
    // The pack and the side packs in it.
    let mut containers = vec![player];
    if let Some(inv) = world.inventory(player) {
        containers.extend(inv.containers.iter().copied());
    }
    for c in containers {
        let Some(inv) = world.inventory(c) else {
            continue;
        };
        for item in &inv.items {
            let Some(w) = world.weenie(*item) else {
                continue;
            };
            if let Some(spell) = w.pwd.spell_id.map(u32::from) {
                if recall(spell).is_some() {
                    out.recall_items.push((*item, spell, w.pwd.name.clone()));
                }
            }
        }
    }
    // A route may use only the recall commands the world has: `@lifestone` recalls only where
    // it is not a death, and `@marketplace` only where the world has the Marketplace recall.
    out.recall_commands = Vec::new();
    if dereth_rules::gates::Gate::LifestoneRecall.available(&features) {
        out.recall_commands.push((
            dereth_navigation::Recall::Lifestone,
            String::from("lifestone"),
        ));
    }
    if dereth_rules::gates::Gate::MarketplaceRecall.available(&features) {
        out.recall_commands.push((
            dereth_navigation::Recall::Marketplace,
            String::from("marketplace"),
        ));
    }
    // Casting needs the magic stance, which needs a caster in hand or in the pack to take up.
    // (Being busy is a moment's matter: the cast waits it out.)
    let stance = nav_stance(world);
    out.can_cast = stance.magic || stance.caster_wielded || stance.caster_carried.is_some();
    out
}

/// The character's stance and caster, for the travel's casting.
fn nav_stance(world: &dereth_client_model::world::World) -> crate::travel::Stance {
    use dereth_rules::weenie::item_type::CASTER;
    let mut out = crate::travel::Stance {
        magic: world.combat.combat_mode == dereth_client_model::combat::CombatMode::Magic,
        busy: world.magic.busy_count != 0,
        ..crate::travel::Stance::default()
    };
    let Some(player) = world.player else {
        return out;
    };
    let is_caster = |id: dereth_primitives::ObjectId| {
        world
            .weenie(id)
            .is_some_and(|w| w.pwd.obj_type & CASTER != 0)
    };
    let Some(inv) = world.inventory(player) else {
        return out;
    };
    // In hand: among what the character wields.
    out.caster_wielded = inv.placements.iter().any(|p| is_caster(p.iid))
        || world
            .tables
            .weenies
            .iter()
            .any(|(id, w)| w.pwd.wielder_id == Some(player) && is_caster(id));
    // In the pack or a side pack, to take up.
    let mut containers = vec![player];
    containers.extend(inv.containers.iter().copied());
    out.caster_carried = containers
        .iter()
        .filter_map(|c| world.inventory(*c))
        .flat_map(|i| i.items.iter().copied())
        .find(|i| is_caster(*i));
    out
}

/// The Training Academy's exit person, who gives a new character a token and, handed it back,
/// sends it on to its town for good; the token; and what the player is asked before a journey
/// hands it back.
const ACADEMY_EXIT_PERSON: &str = "Jonathan";
const ACADEMY_EXIT_TOKEN: &str = "Academy Exit Token";
/// Why a journey out of the Academy that nobody can agree to ends.
const ACADEMY_EXIT_REFUSED: &str = "needs the player to agree to leave the Training Academy";
const ACADEMY_EXIT_QUESTION: &str = "Leave the Training Academy? Jonathan sends you on to your \
     town once you hand his Academy Exit Token back to him, and you can never come back to the \
     Academy.";

/// The Training Academy's landblocks: those of the character-creation table's starts that are
/// inside (the Academies new characters begin in; an era whose characters begin in towns has
/// none).
fn academy_blocks(store: &dereth_dat::RetailDatStore) -> Vec<u16> {
    use dereth_assets::Decode;
    let id = dereth_primitives::DataId(0x0E00_0002);
    let Some(cg) = store
        .read(id)
        .ok()
        .and_then(|b| dereth_assets::tables::CharGen::decode_payload(id, &b).ok())
    else {
        return Vec::new();
    };
    let mut out: Vec<u16> = cg
        .starter_areas
        .iter()
        .flat_map(|a| a.locations.iter())
        .filter(|l| l.cell.0 & 0xFFFF >= 0x0100)
        .filter_map(|l| u16::try_from(l.cell.0 >> 16).ok())
        .collect();
    out.sort_unstable();
    out.dedup();
    out
}

/// The people in sight who send the character on for a token handed back: in a Training Academy,
/// its exit person, where the world shows them standing.
fn nav_hand_backs(
    world: &dereth_client_model::world::World,
    character: Option<&crate::character::Character>,
    academies: &[u16],
) -> Vec<crate::travel::HandBackSeen> {
    let Some(character) = character else {
        return Vec::new();
    };
    let block = |cell: dereth_primitives::CellId| u16::try_from(cell.0 >> 16).ok();
    let here = block(character.position().cell);
    if !here.is_some_and(|b| academies.contains(&b)) {
        return Vec::new();
    }
    let mut out = Vec::new();
    for (id, _) in world.tables.physics.iter() {
        let Some(w) = world.weenie(id) else { continue };
        if w.pwd.name != ACADEMY_EXIT_PERSON
            || w.pwd.obj_type & dereth_rules::weenie::item_type::CREATURE == 0
        {
            continue;
        }
        let Some(o) = character
            .world
            .by_object_id(id)
            .and_then(|h| character.world.get(h))
        else {
            continue;
        };
        if block(o.position.cell) != here {
            continue;
        }
        out.push(crate::travel::HandBackSeen {
            object: id,
            name: w.pwd.name.clone(),
            at: o.position,
            token: String::from(ACADEMY_EXIT_TOKEN),
            question: String::from(ACADEMY_EXIT_QUESTION),
            refused: String::from(ACADEMY_EXIT_REFUSED),
        });
    }
    out
}

/// An item of this name the character holds, in the pack or a side pack.
fn nav_held(
    world: &dereth_client_model::world::World,
    name: &str,
) -> Option<dereth_primitives::ObjectId> {
    let player = world.player?;
    let mut containers = vec![player];
    if let Some(inv) = world.inventory(player) {
        containers.extend(inv.containers.iter().copied());
    }
    containers
        .iter()
        .filter_map(|c| world.inventory(*c))
        .flat_map(|i| i.items.iter().copied())
        .find(|i| world.weenie(*i).is_some_and(|w| w.pwd.name == name))
}

/// The portals in sight, for the travel.
fn nav_portals(
    world: &dereth_client_model::world::World,
    character: Option<&crate::character::Character>,
) -> Vec<crate::travel::PortalSeen> {
    /// `ObjectDescriptionFlag` bit 18: the object is a portal.
    const PORTAL: u32 = 0x0004_0000;
    /// The physics state's bit for an object nothing collides with.
    const IGNORE_COLLISIONS: u32 = 0x10;
    let Some(character) = character else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for (id, presence) in world.tables.physics.iter() {
        let Some(w) = world.weenie(id) else { continue };
        if w.pwd.bitfield & PORTAL == 0 {
            continue;
        }
        let Some(o) = character
            .world
            .by_object_id(id)
            .and_then(|h| character.world.get(h))
        else {
            continue;
        };
        out.push(crate::travel::PortalSeen {
            id,
            sighting: dereth_navigation::PortalSighting {
                wcid: (w.pwd.wcid != 0).then_some(w.pwd.wcid),
                name: w.pwd.name.clone(),
                position: o.position,
                // Its body, as the client builds it: the setup it is drawn as, at its scale.
                shape: (presence.setup_id >> 24 == 0x02).then_some(
                    dereth_navigation::PortalShape {
                        setup: presence.setup_id,
                        scale: o.scale,
                        touches: presence.state & IGNORE_COLLISIONS == 0,
                    },
                ),
            },
        });
    }
    out
}

/// The world's objects as `--nav-proof` obstacles: every door, open when its body is ethereal,
/// every portal (which the driver keeps off unless the walk starts or ends at it), every other
/// solid body, and every creature (which the driver keeps only while it stands or ambles near the
/// route).
fn nav_obstacles(
    world: &dereth_client_model::world::World,
    character: &crate::character::Character,
) -> Vec<crate::travel::WorldObstacle> {
    use dereth_navigation::{Obstacle, ObstacleKind};
    /// `ObjectDescriptionFlag` bit 12: the object is a door.
    const DOOR: u32 = 0x0000_1000;
    /// `ObjectDescriptionFlag` bit 18: the object is a portal.
    const PORTAL: u32 = 0x0004_0000;
    let mut out = Vec::new();
    for (id, _) in world.tables.physics.iter() {
        if world.player == Some(id) {
            continue;
        }
        let Some(w) = world.weenie(id) else { continue };
        let Some(o) = character
            .world
            .by_object_id(id)
            .and_then(|h| character.world.get(h))
        else {
            continue;
        };
        let creature = w.pwd.obj_type & dereth_rules::weenie::item_type::CREATURE != 0;
        let door = w.pwd.bitfield & DOOR != 0;
        let portal = w.pwd.bitfield & PORTAL != 0;
        let open = o.state.is_ethereal();
        if open && !door && !portal {
            continue;
        }
        let kind = if portal {
            ObstacleKind::Portal
        } else if creature {
            ObstacleKind::Creature
        } else if door {
            ObstacleKind::Door(crate::travel::door_state(open, w.pwd.useability))
        } else {
            ObstacleKind::Solid
        };
        out.push(crate::travel::WorldObstacle {
            obstacle: Obstacle {
                id,
                position: o.position,
                setup: std::sync::Arc::clone(&o.geometry),
                scale: o.scale,
                kind,
            },
            name: w.pwd.name.clone(),
        });
    }
    out
}

#[cfg(test)]
#[path = "resolution_app_tests.rs"]
mod resolution_app_tests;
