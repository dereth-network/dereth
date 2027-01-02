//! Driving a real [`App`] from a parsed script.
//!
//! The client this module builds is the runtime's application with nothing plugged into it:
//! [`HeadlessShell`] for the front end (no UI, only the game's questions and pop-ups kept for the
//! script), `NullPresentation` for the device, `NullWindow` for the window, `FixedStepClock` for
//! the clock. There is no window, no graphics device and no UI; a socket is opened only to the
//! server [`Options::connect`] names and to the status [`Options::world_status`] names, and no
//! data file is read beyond the retail dats [`Options::dat_dir`] names and the plugins' folders.
//!
//! Everything this module prints goes through one `Write`, one line per fact, so the whole run is
//! a text file a test can compare.

use std::io::Write;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use dereth_client_sdk::actions::{Action, ActionId};
use dereth_client_sdk::contract::pregame::names_character;
use dereth_client_sdk::contract::{GameView, UiRequest};
use dereth_client_sdk::net::client_session::SessionState;
use dereth_client_sdk::primitives::{LocalTime, ObjectId};
use dereth_client_sdk::runtime::app::{App, Platform, HEADLESS_STEP};
use dereth_client_sdk::runtime::config::Config;
use dereth_client_sdk::runtime::frame::FrameStep;
use dereth_client_sdk::runtime::frame_events::{FrameEvent, FrameEvents};
use dereth_client_sdk::runtime::net::ClientNetwork;
use dereth_client_sdk::runtime::present::{NullPresentation, Presentation};
use dereth_client_sdk::runtime::scene::SceneConfig;
use dereth_client_sdk::runtime::sim_present::SimPresentation;

/// Half of one frame's step, the slack a count of frames' summed time is compared with.
pub(crate) const HALF_STEP: f64 = HEADLESS_STEP / 2.0;

/// What the client names itself when the game asks (`@version`): this program and Dereth's
/// version, which it carries.
pub const BUILD_ID: &str = concat!("dereth-headless ", env!("CARGO_PKG_VERSION"));

// `peer(pair)` is the address scheme every capture-replaying harness uses; it lives with the reader.
use crate::capture::{self, peer, CaptureError, Datagram};
use crate::dialogs::HeadlessShell;
use crate::script::{
    action_name, Command, Direction, Dump, ImmediateCommand, PluginCommand, UiCommand,
};
use dereth_client_sdk::plugins::{MemoryStorage, PluginHook, PluginHost, PluginStorage, UiInput};

/// Where the run reads from and how big its imaginary back buffer is.
#[derive(Debug, Clone)]
pub struct Options {
    /// The retail dats, and nothing else this run reads: `--dat-dir`, else the first of the
    /// working directory and the executable's directory that holds them.
    pub dat_dir: PathBuf,
    /// `--classic-dat-dir`: where the files from before Throne of Destiny are when they are not
    /// beside [`Self::dat_dir`]'s.
    pub classic_dat_dir: Option<PathBuf>,
    /// `--era`: the era the world plays, which by default chooses the set that draws it.
    pub era: Option<dereth_client_sdk::primitives::EraId>,
    /// `--era-features`: the launcher's bitfield or a list of named switches.
    pub era_features: Option<String>,
    /// `--world-base`: the set that draws the world, over the era's.
    pub world_base: Option<dereth_client_sdk::primitives::ContainerEra>,
    /// `fixtures/packet-captures/`, the directory `login <session>` resolves a slug in.
    pub captures_dir: PathBuf,
    /// The null presentation's extent, which is what the UI shell lays out against.
    pub width: u32,
    pub height: u32,
    /// Where `Config::preferences_file` points. **Never the user's own**: the default is a path under
    /// the temp directory that this run does not create; a settings folder named for the run
    /// ([`settings_preferences`]) holds it instead.
    pub preferences_file: PathBuf,
    /// The account name the replay endpoint is built with. Only the recorded server's own bytes
    /// drive the login FSM, so this names the endpoint and nothing else.
    pub account: String,
    /// The most frames one `login` may run before it gives up, so a recording that never reaches
    /// character select ends with an error rather than a hang.
    pub max_login_frames: u64,
    /// `--world`: build and drive the world with no device (the runtime's `SimPresentation`), so
    /// entering it over a recording, or `world <landblock>`, stands a body there that actions
    /// move. Off, the presentation is the null one and there is no world, as before.
    pub world: bool,
    /// `--plugins <dir>`: plugin packages loaded at the first frame (each a package folder or a
    /// folder of them). With none, the plugin host is installed by the first `plugin` command.
    pub plugins: Vec<PathBuf>,
    /// `--plugin-store <dir>`: where plugin stores are kept; in memory when absent.
    pub plugin_store: Option<PathBuf>,
    /// `--plugin-data <dir>`: the plugins' data folders; none when absent.
    pub plugin_data: Option<PathBuf>,
    /// `--plugin-policy <file>`: the world's plugin policy document, as its world entry publishes
    /// it; absent, the policy of a world that publishes none.
    pub plugin_policy: Option<String>,
    /// `--peers <dir>`: the bus between the player's clients reaches the other headless clients
    /// that name the same folder, by loopback datagrams; absent, a bus with no one else on it.
    pub peers: Option<PathBuf>,
    /// `--connect <host:port>`: log on to a server instead of replaying, as `--account` with
    /// `--password`; the script's `enter` then takes a character into the world.
    pub connect: Option<String>,
    pub password: String,
    /// `--nav-hints <dir>`: the place package of the world's era, taken into the client's journeys
    /// as hints: under what the character learns, and let go of once the server gives its own.
    pub nav_hints: Option<PathBuf>,
    /// `--nav-published <file>`: the server's published portal table or places, read at start
    /// and taken into the client's journeys and its record of the world's places as the
    /// server's knowledge.
    pub nav_published: Option<PathBuf>,
    /// `--world-status <url>`: the world's status document (`http://`), read at start, and the
    /// documents it names as published, each taken in as `--nav-published`'s is.
    pub world_status: Option<String>,
    /// The time a plugin's entry may take before it is stopped, in milliseconds; `None` for the
    /// host's own. A test that runs a large plugin on a busy machine raises it, so that the
    /// plugin's work, not the machine's speed, decides what happens.
    pub plugin_call_budget_ms: Option<f64>,
    /// `--plugin-listen <file>`: listen for plugins that start of their own accord, writing where
    /// they connect, and the token they prove, to the file.
    pub plugin_listen: Option<PathBuf>,
    /// `--exit-with-plugin <id>`: once the plugin has run, its going (its connection lost, its
    /// program ended, or it unloaded) ends the run, and the client logs out as it shuts down.
    pub exit_with_plugin: Option<String>,
    /// Once the recording no longer drives the body, tell the client its own position, where its
    /// body stands, every half second, as a live server's own positions follow the body. Off, the
    /// client hears only what the recording sent.
    pub echo_own_position: bool,
    /// Set (by Ctrl+C) to stop the client: `run forever` and the daemon end at the next frame,
    /// and the client logs out as it shuts down.
    pub stop: Arc<AtomicBool>,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            dat_dir: dereth_client_sdk::runtime::config::default_dat_dir(),
            classic_dat_dir: None,
            era: None,
            era_features: None,
            world_base: None,
            captures_dir: default_captures_dir(),
            width: 800,
            height: 600,
            preferences_file: std::env::temp_dir()
                .join("dereth-headless-not-created")
                .join("prefs.ini"),
            account: "dereth-headless".to_owned(),
            max_login_frames: 4_000,
            world: false,
            plugins: Vec::new(),
            plugin_store: None,
            plugin_data: None,
            plugin_policy: None,
            peers: None,
            connect: None,
            password: String::new(),
            nav_hints: None,
            nav_published: None,
            world_status: None,
            plugin_call_budget_ms: None,
            plugin_listen: None,
            exit_with_plugin: None,
            echo_own_position: false,
            stop: Arc::new(AtomicBool::new(false)),
        }
    }
}

/// `fixtures/packet-captures/` of **this** checkout, found from the crate's own directory so that a run in a
/// git worktree reads that worktree's corpus and not another tree's.
/// Each recording is `fixtures/packet-captures/<slug>.jsonl`.
#[must_use]
pub fn default_captures_dir() -> PathBuf {
    // The workspace root is two levels above this crate.
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/packet-captures")
}

/// Anything that stops a run.
#[derive(Debug, thiserror::Error)]
pub enum RunError {
    #[error("the client would not start: {0}")]
    Startup(String),
    #[error(transparent)]
    Capture(#[from] CaptureError),
    #[error("{0}")]
    Net(String),
    #[error("login {session}: the replay ran {frames} frames and reached {state:?}, not {goal:?}")]
    NotReached {
        session: String,
        frames: u64,
        goal: SessionState,
        state: SessionState,
    },
    #[error("login {session}: the character set names no {character:?}; it names {names:?}")]
    NoSuchCharacter {
        session: String,
        character: String,
        names: Vec<String>,
    },
    #[error("{0} needs a login first")]
    NoSession(&'static str),
    #[error("the client shut itself down at frame {0}")]
    Stopped(u64),
    /// The client shut itself down because its session ended, the server saying why.
    #[error("{0}")]
    Ended(String),
    #[error(transparent)]
    Io(#[from] std::io::Error),
    #[error("{0}")]
    Plugin(String),
    /// The plugin `--exit-with-plugin` names went.
    #[error("the plugin {0} went, and the client with it")]
    PluginLeft(String),
    #[error("the connection was lost: {0}")]
    Disconnected(String),
}

/// The variable that names a settings folder, the desktop client's own.
pub const SETTINGS_DIR_ENV: &str = "DERETH_SETTINGS_DIR";

/// The preferences file a run keeps in the settings folder `dir` (from [`SETTINGS_DIR_ENV`]), as
/// the desktop client keeps its own: beside it the client keeps what its journeys learn for each
/// world (portals used, portals that refused it), so the next session starts knowing them. No
/// folder named, none: the run writes nothing.
#[must_use]
pub fn settings_preferences(dir: Option<&std::ffi::OsStr>) -> Option<PathBuf> {
    let dir = dir.filter(|d| !d.is_empty())?;
    Some(PathBuf::from(dir).join(dereth_client_sdk::runtime::config::PREFERENCES_FILE_NAME))
}

/// Why a session ended, in words. A logon refused because the account is still in the world (the
/// server holds a session a client left without logging off) names that: the server logs that
/// session off as it refuses, and the next logon gets in.
/// How long frame `i` of a paced run still has to wait, `elapsed` after the run began: frame `i`
/// is due `i` steps in. `None` when it is already due.
fn frame_wait(i: u64, elapsed: std::time::Duration) -> Option<std::time::Duration> {
    #[allow(clippy::cast_precision_loss)]
    let due = std::time::Duration::from_secs_f64(i as f64 * HEADLESS_STEP);
    due.checked_sub(elapsed).filter(|w| !w.is_zero())
}

/// How many frames `secs` takes, the last one counted whole.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn frames_in(secs: f64) -> u64 {
    (secs / HEADLESS_STEP).ceil().max(0.0) as u64
}

/// How far apart paced frames come, in seconds: [`HEADLESS_STEP`], and a tenth of a second while
/// the character of a connected `run forever` rests ([`Run::rests`]). A connected run's clock is
/// the system's ([`platform`]), so the pace changes only how soon the client takes what the server
/// sent and answers it, not how fast its world runs. A tenth is soon enough for a character that
/// stands about; one that casts or fights would wait a frame or two longer between its actions.
///
/// While `run forever` has a plugin in a process of its own (`program`), a sixtieth: its calls are
/// answered a frame at a time and one action takes several, so each cast would come a tenth of a
/// second later at thirty.
const fn pace(resting: bool, program: bool) -> f64 {
    if resting {
        0.1
    } else if program {
        1.0 / 60.0
    } else {
        HEADLESS_STEP
    }
}

/// Whether a body has settled, a frame at a time: out of portal space, shown, and in one cell at
/// one place (within [`Settler::STILL`] meters) for [`Settler::STILL_FRAMES`] frames running.
#[derive(Debug, Default)]
struct Settler {
    last: Option<(u32, dereth_client_sdk::primitives::Vec3)>,
    still: u32,
}

impl Settler {
    /// How far a settled body may drift between frames, meters.
    const STILL: f32 = 0.01;
    /// How many frames running it must stand still: a second and a half at the headless step.
    const STILL_FRAMES: u32 = 45;

    /// This frame's body (its cell and origin, `None` when there is none) and whether it is
    /// hidden or in portal space; whether it has settled.
    fn step(
        &mut self,
        body: Option<(u32, dereth_client_sdk::primitives::Vec3)>,
        hidden: bool,
    ) -> bool {
        let moved = match (&self.last, &body) {
            (Some((c0, p0)), Some((c1, p1))) => {
                let (dx, dy, dz) = (p1.x - p0.x, p1.y - p0.y, p1.z - p0.z);
                c0 != c1 || dx * dx + dy * dy + dz * dz > Self::STILL * Self::STILL
            }
            _ => true,
        };
        self.last = body;
        if hidden || body.is_none() || moved {
            self.still = 0;
            return false;
        }
        self.still += 1;
        self.still >= Self::STILL_FRAMES
    }
}

/// How long `enter` waits for the server to finish with the data files: a whole converted world
/// is over a hundred megabytes.
const PATCH_WAIT_SECS: f64 = 600.0;

/// Whether a character may go into the world: over a server connection, once the server has
/// finished with the data files (the patch-time end); a replay has no patch to wait for.
const fn may_enter(connected: bool, patch_finished: bool) -> bool {
    !connected || patch_finished
}

/// Whether a held action's frames wait for the wall clock. Over a server connection they must:
/// run as fast as they can, a held movement reaches the server as many times its speed.
/// Offline (a replay, a world loaded here) they need not, and a script runs as fast as it can.
const fn hold_is_paced(connected: bool) -> bool {
    connected
}

fn ended_why(why: dereth_client_sdk::net::client_session::DisconnectReason) -> String {
    use dereth_client_sdk::net::client_session::DisconnectReason;
    match why {
        DisconnectReason::CharacterError(1) => concat!(
            "the server refused the logon: the account was still in the world ",
            "(character error 1), and the server logs that session off"
        )
        .to_owned(),
        DisconnectReason::CharacterError(code) => format!("character error {code}"),
        DisconnectReason::ServerDied => "the server went silent".to_owned(),
        DisconnectReason::AccountBooted => "the account was booted".to_owned(),
        DisconnectReason::AccountBanned => "the account is banned".to_owned(),
        DisconnectReason::LoggedOff => "logged off".to_owned(),
        DisconnectReason::Transport(code) => format!("transport error {code}"),
    }
}

/// What a finished run did, for a caller that wants numbers rather than the text.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Summary {
    /// Frames run, over the whole script.
    pub frames: u64,
    /// Commands executed, `quit` included.
    pub commands: usize,
    /// The login FSM's state when the run ended, if a `login` ever ran.
    pub state: Option<SessionState>,
    /// The characters the replayed login's character set named.
    pub characters: Vec<String>,
    /// How many login-complete notifications (`0x00A1`) the client sent: one when the log-in's
    /// portal-space animation ends, and one after each teleport.
    pub login_completes_sent: u64,
    /// Whether the client built its travel's planner, which it does the first time a journey or
    /// a plan is asked for.
    pub travel_planner_built: bool,
}

/// Build a headless client, run the script against it, and shut it down.
///
/// # Errors
/// [`RunError`] -- and the client is shut down on the way out either way.
pub fn run(commands: &[Command], opts: &Options, out: &mut dyn Write) -> Result<Summary, RunError> {
    let mut session = Run::new(opts, out)?;
    let result = session.script(commands);
    let summary = session.finish();
    result?;
    Ok(summary)
}

pub(crate) struct Run<'a> {
    app: App<HeadlessShell>,
    shell: HeadlessShell,
    opts: Options,
    out: &'a mut dyn Write,
    frames: u64,
    commands: usize,
    state: Option<SessionState>,
    characters: Vec<String>,
    /// How many of the chat windows' queued lines `chat` has printed.
    chat_seen: usize,
    /// The inbound datagrams `login` left unfed, for `replay`.
    rest: std::collections::VecDeque<Datagram>,
    /// In a recorded session, the recorded time of its last frame and the client's time then.
    paced_from: Option<(f64, f64)>,
    /// The frames now are at the wall clock's pace.
    paced: bool,
    /// A `login` or `replay` is feeding the recording: it, not the client, drives the body.
    recording_drives: bool,
    /// When the next own position is echoed ([`Options::echo_own_position`]), on the app clock.
    echo_due: f64,
    /// A `quit` ended the script.
    pub(crate) quit: bool,
    /// An `enter` took a character into the world.
    pub(crate) entered: bool,
    /// Where plugins that start of their own accord connect (`--plugin-listen`).
    attach: Option<crate::remote::AttachPoint>,
    /// The plugin `--exit-with-plugin` names has been seen running.
    exit_plugin_ran: bool,
}

/// The platform a run's frames go on. A run connected to a server keeps the server's time, on the
/// system clock; any other run (a recording replayed, a world with no server, a script alone)
/// steps a thirtieth of a second each frame, so it plays the same every time.
fn platform(connected: bool, width: u32, height: u32) -> Platform {
    if connected {
        Platform::headless_live(width, height)
    } else {
        Platform::headless(width, height)
    }
}

/// How long a plugin that connected has to say its hello before it is let go.
const ATTACH_HELLO_WAIT: std::time::Duration = std::time::Duration::from_secs(2);

impl<'a> Run<'a> {
    pub(crate) fn new(opts: &Options, out: &'a mut dyn Write) -> Result<Self, RunError> {
        let mut cfg = Config {
            headless: true,
            frames: None,
            // Without `--connect` no socket is ever opened: the only endpoint is the socket-free
            // one `App::attach_replay_network` installs.
            connect: false,
            sound: false,
            dat_dir: opts.dat_dir.clone(),
            classic_dat_dir: opts.classic_dat_dir.clone(),
            era: opts.era,
            world_base: opts.world_base,
            preferences_file: opts.preferences_file.clone(),
            nav_hints: opts.nav_hints.clone(),
            width: opts.width,
            height: opts.height,
            ..Config::default()
        };
        if let Some(systems) = &opts.era_features {
            cfg.apply_args(&["--era-features".into(), systems.clone()])
                .map_err(|e| RunError::Startup(e.detail))?;
        }
        if let Some(server) = &opts.connect {
            let (host, port) = server
                .rsplit_once(':')
                .and_then(|(h, p)| Some((h.to_owned(), p.parse::<u32>().ok()?)))
                .ok_or_else(|| {
                    RunError::Startup(format!("--connect {server}: want <host:port>"))
                })?;
            cfg.connect = true;
            cfg.host = host;
            cfg.port = port;
            cfg.account = opts.account.to_lowercase();
            cfg.account_as_typed.clone_from(&opts.account);
            cfg.vg_password.clone_from(&opts.password);
        }
        let (width, height) = (opts.width, opts.height);
        let world = opts.world;
        let connected = opts.connect.is_some();
        let mut app = App::<HeadlessShell>::bring_up(
            cfg,
            |_| Ok(platform(connected, width, height)),
            |_, _, _, _| {
                Ok(if world {
                    Box::new(SimPresentation::new(width, height)) as Box<dyn Presentation>
                } else {
                    Box::new(NullPresentation::new(width, height))
                })
            },
        )
        .map_err(|e| RunError::Startup(e.to_string()))?;
        app.interaction.client_build_id = BUILD_ID;
        if !opts.plugins.is_empty() {
            // The places the data names, for the plugins' first asking: read before the script
            // runs, so what a script finds never depends on how fast the read went.
            app.read_map_places_now();
        }
        if world && opts.connect.is_some() {
            // Built on world entry, at the character's own place, as for a recorded login.
            app.defer_static_scene(SceneConfig {
                character: true,
                ..SceneConfig::default()
            });
        }
        if let Some(path) = &opts.nav_published {
            let text = std::fs::read_to_string(path).map_err(|e| {
                RunError::Startup(format!("--nav-published {}: {e}", path.display()))
            })?;
            if let Ok(mut inbox) = app.published.lock() {
                inbox.push(text);
            }
        }
        if let Some(url) = &opts.world_status {
            let (texts, failed) = crate::published::fetch(url);
            for e in failed {
                tracing::warn!("--world-status: {e}");
            }
            if let Ok(mut inbox) = app.published.lock() {
                inbox.extend(texts);
            }
        }
        let mut shell = HeadlessShell::default();
        // Initialization step 10 is `App::bring_up`; starting input and the sound manager is
        // `App::start_shell`. `HeadlessShell` has no device input to start (this client acts by
        // injecting actions) and no UI but the game's questions, and `Config::sound` is false
        // above, so no audio endpoint is taken.
        app.start_shell(&mut shell)
            .map_err(|e| RunError::Startup(e.to_string()))?;
        let mut run = Self {
            app,
            shell,
            opts: opts.clone(),
            out,
            frames: 0,
            commands: 0,
            state: None,
            characters: Vec::new(),
            chat_seen: 0,
            rest: std::collections::VecDeque::new(),
            paced_from: None,
            paced: false,
            recording_drives: false,
            echo_due: 0.0,
            quit: false,
            entered: false,
            attach: None,
            exit_plugin_ran: false,
        };
        if !run.opts.plugins.is_empty() || run.opts.plugin_listen.is_some() {
            run.plugin_host();
        }
        let (w, h) = run.app.presentation().size();
        run.line(format!("app {w}x{h} headless step={HEADLESS_STEP:.6}"))?;
        Ok(run)
    }

    fn line(&mut self, s: impl AsRef<str>) -> Result<(), RunError> {
        writeln!(self.out, "{}", s.as_ref())?;
        Ok(())
    }

    pub(crate) fn finish(mut self) -> Summary {
        if let Some(host) = self.existing_host() {
            host.flush();
        }
        let summary = Summary {
            frames: self.frames,
            commands: self.commands,
            state: self.state,
            characters: self.characters.clone(),
            login_completes_sent: self.app.teleport.login_completes_sent,
            travel_planner_built: self.app.travel.planner_built(),
        };
        self.app.shutdown(&mut self.shell);
        summary
    }

    pub(crate) fn script(&mut self, commands: &[Command]) -> Result<(), RunError> {
        match self.commands(commands) {
            // The plugin the run lives with went: the script ends there, as at a `quit`.
            Err(RunError::PluginLeft(id)) => {
                self.quit = true;
                let frames = self.frames;
                self.line(format!("plugin {id} went frames={frames}"))
            }
            other => other,
        }
    }

    fn commands(&mut self, commands: &[Command]) -> Result<(), RunError> {
        for c in commands {
            self.commands += 1;
            match c {
                Command::Login { session, character } => {
                    self.recording_drives = true;
                    let r = self.login(session, character.as_deref());
                    self.recording_drives = false;
                    r
                }
                Command::Tick(n) => self.tick(*n),
                Command::Walk { direction, secs } => self.walk(*direction, *secs),
                Command::Hold { action, secs } => self.hold(*action, *secs),
                Command::Press(action) => self.press(*action),
                Command::Begin(action) => self.edge(*action, true),
                Command::End(action) => self.edge(*action, false),
                Command::Use(id) => self.use_object(*id),
                Command::Say(text) => self.say(text),
                Command::Request(request) => self.request(request),
                Command::Delete(name) => self.delete(name),
                Command::Formula(spell) => self.formula(*spell),
                Command::Dump(what) => self.dump(*what),
                Command::Snapshot => self.snapshot(),
                Command::Era => self.era(),
                Command::Near { count, offsets } => self.near(*count, *offsets),
                Command::Shop => self.shop(),
                Command::World(block) => self.world(*block),
                Command::Position => self.position(),
                Command::Settle(cap) => self.settle(*cap),
                Command::Track { secs, period } => self.track(*secs, *period),
                Command::Plugin(c) => self.plugin(c),
                Command::Ui(c) => self.ui(c),
                Command::Immediate(c) => self.immediate(c),
                Command::Chat => self.chat(),
                Command::Replay(secs) => {
                    self.recording_drives = true;
                    let r = self.replay(*secs);
                    self.recording_drives = false;
                    r
                }
                Command::Run(secs) => self.run_for(*secs),
                Command::RunForever => self.run_forever(),
                Command::Enter(name, role) => self.enter(name, *role),
                Command::Logoff => self.logoff(),
                Command::Answer(yes) => self.answer(*yes),
                Command::Quit => {
                    self.quit = true;
                    let frames = self.frames;
                    self.line(format!("quit frames={frames}"))?;
                    return Ok(());
                }
            }?;
        }
        Ok(())
    }

    /// One whole frame. `App::frame` answering `false` means the frame loop returned false, which
    /// is the client shutting itself down; a script cannot carry on past it.
    pub(crate) fn frame(&mut self) -> Result<(), RunError> {
        // The portal tunnel is one of the interface's elements, ticked by a front end's UI step;
        // this client has none, so over a server connection it ticks it here. It is what tells
        // the server the character has arrived (`Character_LoginCompleteNotification`), without
        // which the server holds the character hidden and still. A replay needs no answer.
        if self.opts.connect.is_some() {
            self.app.teleport_use_time(&self.shell);
        }
        // Frames stepped faster than the clock wait for the travel's plans, as the clock would
        // have; frames at the clock's pace never do.
        self.app.travel.wait_for_plans = !self.paced;
        // A plugin that connected of its own accord since the last frame is loaded in this one.
        let connected = self.attach.as_ref().and_then(|a| a.poll(ATTACH_HELLO_WAIT));
        match connected {
            Some(Ok(package)) => self.plugin_host().request_load(package),
            Some(Err(e)) => tracing::warn!("a plugin that connected was refused: {e}"),
            None => {}
        }
        if !self.app.frame(&mut self.shell) {
            // A client whose session ended shuts itself down with it: the reason is the server's.
            if let Some(SessionState::Disconnected(why)) =
                self.app.network_mut().map(|n| n.session_state())
            {
                return Err(RunError::Ended(ended_why(why)));
            }
            return Err(RunError::Stopped(self.frames));
        }
        self.frames += 1;
        if self.opts.echo_own_position && !self.recording_drives {
            self.echo_own_position();
        }
        self.end_with_plugin()
    }

    /// With `--exit-with-plugin`, end the run once the plugin that ran has gone: the stop is set,
    /// so the client logs out as it shuts down and a daemon does not connect again.
    fn end_with_plugin(&mut self) -> Result<(), RunError> {
        let Some(id) = self.opts.exit_with_plugin.clone() else {
            return Ok(());
        };
        let running = self.existing_host().is_some_and(|h| {
            h.plugins()
                .iter()
                .any(|p| p.id == id && p.status == "running")
        });
        if running {
            self.exit_plugin_ran = true;
        } else if self.exit_plugin_ran {
            tracing::info!("the plugin {id} went: the client logs out and ends");
            self.opts.stop.store(true, Ordering::Relaxed);
            return Err(RunError::PluginLeft(id));
        }
        Ok(())
    }

    /// The client's own position where its body stands, as a live server sends it every half
    /// second ([`Options::echo_own_position`]): the next position stamp, the others as held.
    fn echo_own_position(&mut self) {
        use dereth_client_sdk::protocol::movement::{
            position_flags, MovementPositionEvent, PositionPack,
        };
        let now = self.app.clock().cur_time;
        if now < self.echo_due {
            return;
        }
        self.echo_due = now + 0.5;
        let Some(id) = self.app.objects.player() else {
            return;
        };
        let Some(p) = self.app.objects.presence(id) else {
            return;
        };
        let (instance, stamp, teleport, force) = (
            p.instance,
            p.position_ts.wrapping_add(1),
            p.teleport_ts,
            p.force_position_ts,
        );
        let Some((at, grounded)) = self
            .app
            .world
            .as_ref()
            .and_then(|w| w.character.as_ref())
            .map(|c| (c.position(), c.on_ground()))
        else {
            return;
        };
        let (o, q) = (at.frame.origin, at.frame.rotation);
        let m = MovementPositionEvent {
            id,
            position: PositionPack {
                flags: if grounded {
                    position_flags::IS_GROUNDED
                } else {
                    0
                },
                origin: dereth_client_sdk::protocol::types::Origin {
                    objcell_id: at.cell.0,
                    origin: dereth_client_sdk::protocol::types::Vec3 {
                        x: o.x,
                        y: o.y,
                        z: o.z,
                    },
                },
                orientation: dereth_client_sdk::protocol::types::Quat {
                    w: q.w,
                    x: q.x,
                    y: q.y,
                    z: q.z,
                },
                velocity: None,
                placement_id: None,
                instance_timestamp: instance,
                position_timestamp: stamp,
                teleport_timestamp: teleport,
                force_position_timestamp: force,
            },
        };
        let Ok(blob) = dereth_client_sdk::protocol::write_blob(&m) else {
            return;
        };
        let event = dereth_client_sdk::net::client_session::SessionEvent::WorldObject {
            opcode: dereth_client_sdk::protocol::Opcode::MOVEMENT_POSITION_EVENT,
            body: blob[4..].to_vec(),
        };
        let at_time = dereth_client_sdk::primitives::LocalTime(self.app.clock().local_time);
        self.app.objects.apply_event(&event, at_time);
    }

    // -------------------------------------------------------------------------------------
    // login
    // -------------------------------------------------------------------------------------

    pub(crate) fn login(&mut self, session: &str, character: Option<&str>) -> Result<(), RunError> {
        // `login <name>` takes a recording's slug, which is its file name. A name
        // the corpus does not carry is "no such capture" with the name the caller typed in it.
        if self.opts.world && character.is_some() {
            // Armed before the login and built on world entry, at the player's own landblock and
            // position, exactly as the windowed client does when it connects.
            self.app.defer_static_scene(SceneConfig {
                character: true,
                ..SceneConfig::default()
            });
        }
        let path = self.opts.captures_dir.join(format!("{session}.jsonl"));
        let records = capture::load(&path)?;
        let sequence = capture::connection_sequence_number(&records).unwrap_or(0);
        let net = ClientNetwork::new(
            &peer(0).to_string(),
            7304,
            &self.opts.account,
            "unused",
            sequence,
        )
        .map_err(|e| RunError::Net(e.to_string()))?;
        self.app
            .attach_replay_network(net)
            .map_err(|_| RunError::Net("this client already has a link".to_owned()))?;
        let inbound = records.iter().filter(|r| !r.c2s).count();
        self.line(format!(
            "login {session} datagrams={} inbound={inbound} sequence={sequence}",
            records.len()
        ))?;

        let mut fed = 0_u64;
        let mut selected = character.is_none();
        let started = self.frames;
        let goal = if character.is_none() {
            SessionState::CharacterSelect
        } else {
            SessionState::Playable
        };
        let inbound: Vec<&Datagram> = records.iter().filter(|r| !r.c2s).collect();
        // The client's frames come a fixed step apart from the recording's start, each taking
        // every datagram that arrived since the frame before, as its network step does; the
        // login stops at the first frame that finds the session at its goal.
        let mut at = 0.0_f64;
        let mut next = 0;
        let mut reached = false;
        'datagrams: for (k, r) in inbound.iter().enumerate() {
            while at + HEADLESS_STEP <= r.t {
                self.frame()?;
                at += HEADLESS_STEP;
                if self.login_frame(session, character, &mut selected)? == goal
                    || self.frames - started >= self.opts.max_login_frames
                {
                    reached = true;
                    break 'datagrams;
                }
            }
            self.feed(r)?;
            fed += 1;
            next = k + 1;
        }
        if !reached {
            // The recording ended first: the next frame takes its last datagrams.
            self.frame()?;
            at += HEADLESS_STEP;
            self.login_frame(session, character, &mut selected)?;
        }
        self.paced_from = Some((at, self.app.clock().local_time));
        self.rest = inbound[next..].iter().map(|d| (*d).clone()).collect();
        // A login that stopped before the character set arrived never gave the script anything to
        // select, and a run that carried on would be asserting against an empty client.
        let state = self.session_state()?;
        self.state = Some(state);
        if self.characters.is_empty() {
            self.characters = self.character_names();
        }
        if state != goal {
            return Err(RunError::NotReached {
                session: session.to_owned(),
                frames: self.frames - started,
                goal,
                state,
            });
        }
        for n in self.characters.clone() {
            self.line(format!("character {n}"))?;
        }
        let frames = self.frames - started;
        self.line(format!(
            "login {session} fed={fed} frames={frames} state={state:?} characters={}",
            self.characters.len()
        ))
    }

    fn feed(&mut self, r: &Datagram) -> Result<(), RunError> {
        // **The recording's own timestamps are not this client's clock.** Local time comes from
        // the `FixedStepClock`'s, and the login FSM's give-up timer (20 x 2 s) is
        // measured against whatever time a datagram arrives at, so a datagram fed at its recorded
        // `t` would arrive from the client's own future and the FSM would stop. Feeding at
        // the application clock keeps every datagram in the client's present.
        let now = LocalTime(self.app.clock().local_time);
        let from = peer(r.pair);
        let net = self
            .app
            .replay_network_mut()
            .ok_or_else(|| RunError::Net("the replay endpoint is gone".to_owned()))?;
        net.feed(&r.raw, from, now);
        Ok(())
    }

    /// The login FSM's own answer. There is no sensible stand-in for "no endpoint", so it is an
    /// error: every caller has just attached one.
    fn session_state(&mut self) -> Result<SessionState, RunError> {
        self.app
            .replay_network_mut()
            .map(|net| net.session_state())
            .ok_or_else(|| RunError::Net("the replay endpoint is gone".to_owned()))
    }

    fn character_names(&mut self) -> Vec<String> {
        self.app.replay_network_mut().map_or_else(Vec::new, |net| {
            net.characters()
                .characters
                .iter()
                .map(|c| c.name.clone())
                .collect()
        })
    }

    /// What a login's frame found: the session's state, the character entered as once the
    /// character list is up. Without a character the goal is the character-select screen; with
    /// one it is being in the world, which is `0x0013 Login_PlayerDescription` and therefore
    /// `Playable`. Either way the login stops at its goal rather than running the recording's
    /// log-off, which would put the session back where it started.
    fn login_frame(
        &mut self,
        session: &str,
        character: Option<&str>,
        selected: &mut bool,
    ) -> Result<SessionState, RunError> {
        let state = self.session_state()?;
        self.state = Some(state);
        if state == SessionState::CharacterSelect && !*selected {
            self.characters = self.character_names();
            let name = character.unwrap_or_default();
            self.enter_world(session, name)?;
            *selected = true;
        }
        Ok(state)
    }

    fn enter_world(&mut self, session: &str, name: &str) -> Result<(), RunError> {
        let Some(net) = self.app.replay_network_mut() else {
            return Err(RunError::Net("the replay endpoint is gone".to_owned()));
        };
        let set = net.characters();
        let account = set.account.clone();
        let Some(gid) = set
            .characters
            .iter()
            .find(|c| c.name == name)
            .map(|c| c.gid)
        else {
            let names = set.characters.iter().map(|c| c.name.clone()).collect();
            return Err(RunError::NoSuchCharacter {
                session: session.to_owned(),
                character: name.to_owned(),
                names,
            });
        };
        net.enter_world(gid, &account);
        self.line(format!("enter-world {name} id=0x{:08X}", gid.0))
    }

    // -------------------------------------------------------------------------------------
    // the rest of the verbs
    // -------------------------------------------------------------------------------------

    fn tick(&mut self, n: u64) -> Result<(), RunError> {
        for _ in 0..n {
            self.frame()?;
        }
        let (frames, time) = (self.frames, self.app.clock().cur_time);
        self.line(format!("tick {n} frames={frames} time={time:.6}"))
    }

    /// Hold one movement action for `secs`: [`Self::hold`] on the direction's action, printed as
    /// the walk it is.
    fn walk(&mut self, direction: Direction, secs: f64) -> Result<(), RunError> {
        let frames = self.hold_frames(direction.action(), secs)?;
        self.line(format!(
            "walk {} secs={secs} frames={frames}",
            direction.name()
        ))
    }

    /// Hold an action for `secs`: of simulated time offline, and at the wall clock's pace over a
    /// server connection ([`hold_is_paced`]).
    ///
    /// The begin is injected into the runtime's action queue (`App::inject_action`), the frames
    /// run, and the end stops it. That is the same pair of edges a held key produces, and this
    /// client has no keyboard to produce them.
    fn hold(&mut self, action: ActionId, secs: f64) -> Result<(), RunError> {
        let frames = self.hold_frames(action, secs)?;
        self.line(format!(
            "hold {} secs={secs} frames={frames}",
            action_name(action)
        ))
    }

    /// Begin, `secs` of frames, end, one more frame; answers how many frames ran.
    fn hold_frames(&mut self, action: ActionId, secs: f64) -> Result<u64, RunError> {
        let frames = frames_in(secs);
        self.app.inject_action(Action::begin(action));
        self.frames_for(frames, hold_is_paced(self.opts.connect.is_some()))?;
        self.app.inject_action(Action::end(action));
        self.frame()?;
        Ok(frames + 1)
    }

    /// `frames` frames: as fast as they run, or each at its moment on the wall clock
    /// ([`frame_wait`]), as a connection to a server needs.
    fn frames_for(&mut self, frames: u64, paced: bool) -> Result<(), RunError> {
        let start = std::time::Instant::now();
        self.paced = paced;
        for i in 0..frames {
            if paced {
                if let Some(wait) = frame_wait(i, start.elapsed()) {
                    std::thread::sleep(wait);
                }
            }
            if let Err(e) = self.frame() {
                self.paced = false;
                return Err(e);
            }
        }
        self.paced = false;
        Ok(())
    }

    /// `secs` of frames at the wall clock's pace, as a connection to a server needs: each frame
    /// waits for its moment.
    fn run_for(&mut self, secs: f64) -> Result<(), RunError> {
        let frames = frames_in(secs);
        self.frames_for(frames, true)?;
        let state = self.app.network_mut().map(|n| n.session_state());
        self.state = state;
        self.line(format!("run secs={secs} frames={frames} state={state:?}"))
    }

    /// `track <secs> <period>`: [`Self::run_for`], writing where the body and the players of other
    /// worlds stand every `period` seconds.
    fn track(&mut self, secs: f64, period: f64) -> Result<(), RunError> {
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let frames = (secs / HEADLESS_STEP).ceil().max(0.0) as u64;
        let start = std::time::Instant::now();
        let mut next = 0.0;
        for i in 0..frames {
            #[allow(clippy::cast_precision_loss)]
            let due = std::time::Duration::from_secs_f64(i as f64 * HEADLESS_STEP);
            if let Some(wait) = due.checked_sub(start.elapsed()) {
                std::thread::sleep(wait);
            }
            self.paced = true;
            let r = self.frame();
            self.paced = false;
            r?;
            if start.elapsed().as_secs_f64() >= next {
                next += period;
                for row in self.track_rows() {
                    self.line(row)?;
                }
            }
        }
        self.line(format!("track secs={secs} frames={frames}"))
    }

    /// One `track` sample: the wall-clock time, the body, and each player of another world.
    fn track_rows(&self) -> Vec<String> {
        let t = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0.0, |d| d.as_secs_f64());
        let at = |p: &dereth_client_sdk::primitives::Position| {
            let o = p.frame.origin;
            format!(
                "cell={:#010X} origin={:.3},{:.3},{:.3} h={:.2}",
                p.cell.0,
                o.x,
                o.y,
                o.z,
                dereth_client_sdk::primitives::frame::get_heading(&p.frame)
            )
        };
        let mut rows = Vec::new();
        let Some(w) = self.app.world.as_ref() else {
            return rows;
        };
        if let Some(c) = w.character.as_ref() {
            rows.push(format!(
                "track t={t:.3} me {} contact={}",
                at(&c.position()),
                c.in_contact()
            ));
        }
        let model = &self.app.objects().world;
        for id in model.players_of_other_worlds() {
            let Some(name) = model.weenie(*id).map(|n| &n.pwd.name) else {
                continue;
            };
            if let Some(p) = w.objects.get(id).and_then(|o| o.sim.position.as_ref()) {
                rows.push(format!(
                    "track t={t:.3} obj=0x{:08X} {name} {}",
                    id.0,
                    at(p)
                ));
            }
        }
        rows
    }

    /// `run forever`: frames at the wall clock's pace until [`Options::stop`] is set, or the
    /// connection is lost (an error, so a daemon connects again). Each chat line the client
    /// takes is logged (target `chat`) and then let go, as a chat window would take it, so a
    /// client that runs for days does not keep every line.
    ///
    /// Over a connection the frames come further apart while the character rests ([`pace`],
    /// [`Self::rests`]), until the first frame that finds it about something, and closer together
    /// while a plugin runs in a process of its own.
    pub(crate) fn run_forever(&mut self) -> Result<(), RunError> {
        let mut last = std::time::Instant::now();
        let mut settler = Settler::default();
        let (mut resting, mut program) = (false, false);
        let started = self.frames;
        self.chat_seen = 0;
        loop {
            if self.opts.stop.load(Ordering::Relaxed) {
                break;
            }
            self.frame_after(pace(resting, program), &mut last)?;
            resting = self.opts.connect.is_some() && self.rests(&mut settler);
            program = self.opts.connect.is_some()
                && self.existing_host().is_some_and(|h| h.serves_a_program());
            for (_, m) in std::mem::take(&mut self.app.hud.pending_chat) {
                let line = format!("{}{}", m.prefix.clone().unwrap_or_default(), m.body);
                tracing::info!(target: "chat", "{}", line.trim_end().replace('\n', " / "));
            }
            if let Some(dereth_client_sdk::net::client_session::SessionState::Disconnected(why)) =
                self.app.network_mut().map(|n| n.session_state())
            {
                self.state = Some(SessionState::Disconnected(why));
                return Err(RunError::Disconnected(ended_why(why)));
            }
        }
        let frames = self.frames - started;
        self.line(format!("run forever stopped frames={frames}"))
    }

    /// Whether the character only stands about, so that frames further apart lose nothing: in the
    /// world and out of portal space, the land round it built, its body on the ground with no
    /// motion under way or waiting, no answer of the server's awaited, no journey or plan of one
    /// asked for, and no plugin acting ([`PluginHost::needs_frames`]). A fighting stance alone is
    /// nothing under way: a character that buffs others waits in one for the next to ask.
    fn stands_about(&mut self) -> bool {
        if self
            .app
            .network_mut()
            .is_some_and(|n| n.session_state() != SessionState::Playable)
        {
            return false;
        }
        if self.existing_host().is_some_and(|h| h.needs_frames()) {
            return false;
        }
        let app = &self.app;
        let world = &app.objects().world;
        if app.pending_scene.is_some()
            || app.teleport.arrival_pending()
            || app.teleport.world_hidden()
            || app.teleport.log_off_pending()
            || app.travel.wanted()
            || world.magic.busy_count != 0
        {
            return false;
        }
        let building = app
            .presentation()
            .as_any()
            .downcast_ref::<SimPresentation>()
            .is_some_and(SimPresentation::streaming);
        !building
            && app.world.as_ref().is_none_or(|w| {
                !w.blocking_for_cells
                    && w.character.as_ref().is_some_and(|c| {
                        let d = c.driver();
                        d.movement.interp.is_standing_still(&d.env)
                            && !d.movement.motions_pending()
                            && !d.movement.is_moving_to()
                    })
            })
    }

    /// Whether the character has stood about ([`Self::stands_about`]) in one place for
    /// [`Settler::STILL_FRAMES`], a frame at a time. A run that builds no world has no body to wait
    /// for.
    fn rests(&mut self, settler: &mut Settler) -> bool {
        let busy = !self.stands_about();
        let (body, hidden) = match self.body_place() {
            None if !self.opts.world => (Some((0, Default::default())), false),
            place => (place.map(|p| p.0), place.is_none_or(|p| p.1)),
        };
        settler.step(body, hidden || busy)
    }

    /// The body's cell and origin, and whether it is hidden; `None` with no body.
    fn body_place(&self) -> Option<((u32, dereth_client_sdk::primitives::Vec3), bool)> {
        self.app.world.as_ref().and_then(|w| {
            w.character.as_ref().map(|c| {
                let p = c.position();
                ((p.cell.0, p.frame.origin), w.character_state.is_hidden())
            })
        })
    }

    /// One frame at the wall clock's pace: it waits until [`HEADLESS_STEP`] after the last.
    fn paced_frame(&mut self, last: &mut std::time::Instant) -> Result<(), RunError> {
        self.frame_after(HEADLESS_STEP, last)
    }

    /// One frame at the wall clock's pace, `gap` seconds after the last.
    fn frame_after(&mut self, gap: f64, last: &mut std::time::Instant) -> Result<(), RunError> {
        let due = *last + std::time::Duration::from_secs_f64(gap);
        if let Some(wait) = due.checked_duration_since(std::time::Instant::now()) {
            std::thread::sleep(wait);
        }
        *last = std::time::Instant::now();
        self.paced = true;
        let r = self.frame();
        self.paced = false;
        r
    }

    /// Paced frames until `done` holds, for at most `secs`; answers whether it held.
    fn paced_until(
        &mut self,
        secs: f64,
        mut done: impl FnMut(&mut Self) -> bool,
    ) -> Result<bool, RunError> {
        let start = std::time::Instant::now();
        let mut last = start;
        while start.elapsed().as_secs_f64() < secs {
            if done(self) {
                return Ok(true);
            }
            self.paced_frame(&mut last)?;
        }
        Ok(done(self))
    }

    /// `enter <name>` over a server connection: once the character list is up, enter the world as
    /// `name`, creating the character first ([`character_for`]) when the account has none of that
    /// name; then frames until the character stands in the world.
    fn enter(&mut self, name: &str, role: crate::script::Role) -> Result<(), RunError> {
        use dereth_client_sdk::contract::pregame::CharGenAction;
        // A log-off this script asked for has run its course: the world is entered again.
        self.shell.logging_off = false;
        let listed = |run: &mut Self| run.app.host_state.received_set;
        if !self.paced_until(60.0, listed)? {
            return Err(RunError::Net("no character list within 60 s".to_owned()));
        }
        // The character goes in once the server has finished with the data files, as the
        // screens' own Log In waits: a world built while a patch still arrives is built from the
        // files as they were, and the patch's end is not answered once the character is in.
        let connected = self.opts.connect.is_some();
        let patched = |run: &mut Self| may_enter(connected, run.app.host_state.patch_finished);
        if !self.paced_until(PATCH_WAIT_SECS, patched)? {
            return Err(RunError::Net(format!(
                "the server had not finished with the data files within {PATCH_WAIT_SECS} s"
            )));
        }
        let find = |run: &mut Self| {
            run.app.network_mut().and_then(|n| {
                n.characters()
                    .characters
                    .iter()
                    // An administrator's characters are listed with a leading `+`.
                    .find(|c| names_character(&c.name, name))
                    .map(|c| c.gid)
            })
        };
        let mut created = false;
        if find(self).is_none() {
            let before = self.app.host_state.chargen_response_notices;
            let character = character_for(&self.app.store, self.opts.era, name, role);
            self.app
                .run_chargen_actions(vec![CharGenAction::SendCharGenResult(Box::new(character))]);
            let answered = |run: &mut Self| run.app.host_state.chargen_response_notices != before;
            if !self.paced_until(30.0, answered)? {
                return Err(RunError::Net(
                    "no answer to the character's creation".to_owned(),
                ));
            }
            created = true;
        }
        let Some(gid) = find(self) else {
            let code = self.app.host_state.chargen_response;
            return Err(RunError::Net(format!(
                "the character {name} was not created (answer {code:?})"
            )));
        };
        self.app
            .run_chargen_actions(vec![CharGenAction::LogOn(gid)]);
        let in_world = |run: &mut Self| {
            run.app
                .network_mut()
                .is_some_and(|n| n.session_state() == SessionState::Playable)
                && run.app.objects.player().is_some()
        };
        let entered = self.paced_until(90.0, in_world)?;
        self.entered |= entered;
        let state = self.app.network_mut().map(|n| n.session_state());
        self.state = state;
        self.line(format!(
            "enter {name} created={created} entered={entered} state={state:?}"
        ))
    }

    /// `logoff` over a server connection: the character logs off as the menu's Log Out does, and
    /// frames until the character list is back.
    fn logoff(&mut self) -> Result<(), RunError> {
        self.shell.logging_off = true;
        self.app.log_off_character();
        let listed = |run: &mut Self| {
            run.app
                .network_mut()
                .is_some_and(|n| n.session_state() == SessionState::CharacterSelect)
        };
        let back = self.paced_until(60.0, listed)?;
        let state = self.app.network_mut().map(|n| n.session_state());
        self.state = state;
        self.line(format!("logoff listed={back} state={state:?}"))
    }

    /// A key tapped: the begin, a frame, the end, a frame.
    fn press(&mut self, action: ActionId) -> Result<(), RunError> {
        self.app.inject_action(Action::begin(action));
        self.frame()?;
        self.app.inject_action(Action::end(action));
        self.frame()?;
        self.line(format!("press {} frames=2", action_name(action)))
    }

    /// One edge of an action alone, and the frame it lands in.
    fn edge(&mut self, action: ActionId, begin: bool) -> Result<(), RunError> {
        self.app.inject_action(if begin {
            Action::begin(action)
        } else {
            Action::end(action)
        });
        self.frame()?;
        let verb = if begin { "begin" } else { "end" };
        self.line(format!("{verb} {}", action_name(action)))
    }

    fn use_object(&mut self, id: ObjectId) -> Result<(), RunError> {
        self.app.submit_requests(vec![UiRequest::Use(id)]);
        self.frame()?;
        self.line(format!("use 0x{:08X}", id.0))
    }

    /// The object a `request` names, as it stands now.
    fn target(&mut self, target: &crate::script::Target) -> Result<ObjectId, RunError> {
        use crate::script::Target;
        if let Target::Near(word) = target {
            let word = word.to_ascii_lowercase();
            // Nearest first.
            let mut near: Vec<(f32, ObjectId)> = self
                .app
                .hud()
                .snapshot(self.app.objects())
                .radar_objects()
                .iter()
                .map(|r| {
                    let (x, y, z) = r.player_space;
                    (x * x + y * y + z * z, r.id)
                })
                .collect();
            near.sort_by(|a, b| a.0.total_cmp(&b.0));
            let world = &self.app.objects().world;
            return near
                .into_iter()
                .map(|(_, id)| id)
                .find(|&id| {
                    world.weenie(id).is_some_and(|w| {
                        w.object_name(dereth_client_sdk::model::weenie::NameType::Singular)
                            .to_ascii_lowercase()
                            .contains(&word)
                    })
                })
                .ok_or_else(|| RunError::Net(format!("request: nothing near named {word}")));
        }
        let found = match target {
            Target::Id(id) => Some(*id),
            Target::Me => self.app.objects().world.player,
            Target::Near(_) => None,
            Target::Pack(word) => self.packed(word).first().copied(),
        };
        found.ok_or_else(|| RunError::Net(format!("request: no such object: {target:?}")))
    }

    /// The things in the player's main pack whose name holds `word`, in the pack's order.
    fn packed(&self, word: &str) -> Vec<ObjectId> {
        let word = word.to_ascii_lowercase();
        let world = &self.app.objects().world;
        let Some(pack) = world.player.and_then(|me| world.inventory(me)) else {
            return Vec::new();
        };
        let named = |item: &ObjectId| {
            world.weenie(*item).is_some_and(|w| {
                w.object_name(dereth_client_sdk::model::weenie::NameType::Singular)
                    .to_ascii_lowercase()
                    .contains(&word)
            })
        };
        pack.items.iter().copied().filter(named).collect()
    }

    /// What pays for a house: each target, and for `pack:<word>` every item it names.
    fn payment(&mut self, items: &[crate::script::Target]) -> Result<Vec<ObjectId>, RunError> {
        let mut paid = Vec::new();
        for item in items {
            match item {
                crate::script::Target::Pack(word) if !self.packed(word).is_empty() => {
                    paid.extend(self.packed(word));
                }
                other => paid.push(self.target(other)?),
            }
        }
        Ok(paid)
    }

    /// `request ...`: what a panel's button asks. The next `chat` shows what came of it.
    fn request(&mut self, request: &crate::script::Request) -> Result<(), RunError> {
        use crate::script::Request as R;
        use dereth_client_sdk::contract::AllegianceAction;
        let confirm = |action, target| UiRequest::AllegianceConfirmation {
            action,
            target,
            prompt: String::new(),
        };
        let ask = match request {
            R::Select(t) => UiRequest::Select(self.target(t)?),
            R::Swear(t) => confirm(AllegianceAction::Swear, self.target(t)?),
            R::Break(t) => confirm(AllegianceAction::Break, self.target(t)?),
            R::TrainSkill { skill, credits } => UiRequest::TrainSkillAdvancementClass {
                skill: *skill,
                credits: *credits,
            },
            R::BookAdd(t) => UiRequest::BookAddPage {
                book: self.target(t)?,
            },
            R::BookWrite { book, page, text } => UiRequest::BookModifyPage {
                book: self.target(book)?,
                page: *page,
                text: text.clone(),
            },
            R::BookDelete { book, page } => UiRequest::BookDeletePage {
                book: self.target(book)?,
                page: *page,
            },
            R::Research(components) => UiRequest::TestSpellFormula {
                components: components.clone(),
            },
            R::ForgetSpell(spell_id) => UiRequest::RemoveSpell {
                spell_id: *spell_id,
            },
            R::ShortcutAdd(t) => UiRequest::CreateShortcut(self.target(t)?),
            R::ShortcutRemove(t) => UiRequest::RemoveShortcut(self.target(t)?),
            R::Abuse { name, complaint } => UiRequest::AbuseLog {
                target: name.clone(),
                complaint: complaint.clone(),
            },
            R::MapTeleport { x, y } => UiRequest::MapTeleport { x: *x, y: *y },
            R::Buy { item, count } => UiRequest::VendorBuySingle {
                item: self.shop_item(item)?,
                split: *count,
            },
            R::HousePay {
                slumlord,
                rent,
                items,
            } => UiRequest::HousePayment {
                slumlord: self.target(slumlord)?,
                rent: *rent,
                items: self.payment(items)?,
            },
            R::SpellBar { bar, place, spell } => UiRequest::AddSpellFavorite {
                spell_id: *spell,
                index: *place - 1,
                tab: *bar - 1,
            },
            R::Component { wcid, level } => UiRequest::SetDesiredComponentLevel {
                wcid: *wcid,
                level: *level,
            },
            R::Title(title_id) => UiRequest::SetDisplayCharacterTitle {
                title_id: *title_id,
            },
        };
        self.app.submit_requests(vec![ask]);
        self.frame()?;
        self.line(format!("request {request:?}"))
    }

    /// `formula <spell>`: the spell's components for this account, as `request research` takes them.
    fn formula(&mut self, spell: u32) -> Result<(), RunError> {
        let world = &self.app.objects().world;
        let base = world
            .magic
            .spell_table
            .as_ref()
            .and_then(|table| table.spells.get(&spell));
        let Some(base) = base else {
            return self.line(format!("formula {spell}: no such spell"));
        };
        let mut comps =
            dereth_client_sdk::model::magic::decrypt_formula(&base.raw_comps, base.comp_key);
        dereth_client_sdk::model::magic::randomize_for_name(
            &mut comps,
            &world.player_system.account,
            base.formula_version,
        );
        let classes: Vec<String> = comps
            .iter()
            .filter(|c| **c != 0)
            .map(|c| world.magic.catalogue.scid_to_wcid(*c).to_string())
            .collect();
        let name = base.name.clone();
        let account = world.player_system.account.clone();
        let version = base.formula_version;
        self.line(format!(
            "formula {spell} {name} version {version} for {account:?}: {}",
            classes.join(" ")
        ))
    }

    /// `delete <name>`: the character screen's Delete, once the list is up.
    fn delete(&mut self, name: &str) -> Result<(), RunError> {
        use dereth_client_sdk::contract::pregame::CharacterAction;
        let listed = |run: &mut Self| run.app.host_state.received_set;
        if !self.paced_until(60.0, listed)? {
            return Err(RunError::Net("no character list within 60 s".to_owned()));
        }
        let gid = self.app.network_mut().and_then(|n| {
            n.characters()
                .characters
                .iter()
                .find(|c| names_character(&c.name, name))
                .map(|c| c.gid)
        });
        let Some(gid) = gid else {
            return Err(RunError::Net(format!("no character {name} to delete")));
        };
        self.app
            .submit_requests(vec![UiRequest::CharacterAction(CharacterAction::Delete(
                gid,
            ))]);
        self.frame()?;
        self.line(format!("delete {name}"))
    }

    /// `say <text>`: the line, then each line the chat took in that frame (the client's own
    /// answers among them), as `chat <line>`.
    pub(crate) fn say(&mut self, text: &str) -> Result<(), RunError> {
        self.app.submit_requests(vec![UiRequest::ChatLine {
            text: text.to_owned(),
            window: 0,
        }]);
        self.frame()?;
        self.line(format!("say {text}"))?;
        let answers: Vec<String> = self
            .app
            .objects()
            .world
            .scroll
            .pending()
            .iter()
            .flat_map(|l| l.body.lines().map(str::to_owned).collect::<Vec<_>>())
            .collect();
        for answer in answers {
            self.line(format!("chat {answer}"))?;
        }
        Ok(())
    }

    fn dump(&mut self, what: Dump) -> Result<(), RunError> {
        let events: Vec<FrameEvent> = match what {
            Dump::Events => self.app.frame_events().last_frame().to_vec(),
            Dump::Steps => self
                .app
                .last_frame_steps()
                .iter()
                .copied()
                .map(FrameEvent::Step)
                .collect(),
        };
        for line in FrameEvents::text(&events).lines() {
            self.line(line)?;
        }
        Ok(())
    }

    /// `near`: the radar's objects nearest the player, a line each.
    fn near(&mut self, n: usize, offsets: bool) -> Result<(), RunError> {
        let snap = self.app.hud().snapshot(self.app.objects());
        let world = &self.app.objects().world;
        // What stands in the world: not the player, nor what is carried or worn.
        let objects: Vec<crate::near::Nearby> = snap
            .radar_objects()
            .iter()
            .filter(|r| !r.is_self)
            .filter_map(|r| {
                let w = world.weenie(r.id)?;
                let held = |o: Option<ObjectId>| o.is_some_and(|o| o.0 != 0);
                if held(w.pwd.container_id) || held(w.pwd.wielder_id) {
                    return None;
                }
                Some(crate::near::Nearby {
                    id: r.id,
                    offset: r.player_space,
                    flags: r.bitfield,
                    creature: w.is_creature(),
                    name: w
                        .object_name(dereth_client_sdk::model::weenie::NameType::Singular)
                        .to_string(),
                })
            })
            .collect();
        let rows = crate::near::rows(&objects, n, offsets);
        self.line(format!("near {} of {}", rows.len(), objects.len()))?;
        for row in rows {
            self.line(format!("near {row}"))?;
        }
        Ok(())
    }

    /// The open shop's item `item` names: its id, or its name (`_` for a space).
    fn shop_item(&self, item: &str) -> Result<ObjectId, RunError> {
        if let Some(id) = crate::script::parse_u32(item) {
            return Ok(ObjectId(id));
        }
        let name = item.replace('_', " ");
        dereth_client_sdk::runtime::vendor_view::shop(&self.app.objects().world)
            .stock
            .iter()
            .find(|r| r.name.eq_ignore_ascii_case(&name))
            .map(|r| r.item)
            .ok_or_else(|| RunError::Net(format!("request: the open shop has no {name:?}")))
    }

    /// `shop`: the open shop's stock, a line an item, or that no shop is open.
    fn shop(&mut self) -> Result<(), RunError> {
        let view = dereth_client_sdk::runtime::vendor_view::shop(&self.app.objects().world);
        if !view.open {
            return self.line("shop none");
        }
        self.line(format!("shop {} items", view.stock.len()))?;
        for row in &view.stock {
            self.line(format!(
                "shop 0x{:08X} {} price={} amount={}",
                row.item.0, row.name, row.price, row.amount
            ))?;
        }
        Ok(())
    }

    fn era(&mut self) -> Result<(), RunError> {
        let snap = self.app.hud().snapshot(self.app.objects());
        let profile = snap.era().map_or("none", |view| view.era.name());
        let settings = snap
            .era_features()
            .iter()
            .map(|(name, on)| format!("{name}={on}"))
            .collect::<Vec<_>>()
            .join(" ");
        self.line(format!("era profile={profile} {settings}"))
    }

    fn snapshot(&mut self) -> Result<(), RunError> {
        let snap = self.app.hud().snapshot(self.app.objects());
        let id = |o: Option<ObjectId>| o.map_or("none".to_owned(), |o| format!("0x{:08X}", o.0));
        let shortcuts = self
            .app
            .objects()
            .world
            .player_system
            .shortcuts
            .iter()
            .flatten()
            .map(|s| format!("{}:0x{:08X}", s.index, s.object_id.0))
            .collect::<Vec<_>>()
            .join(",");
        let rows = [
            format!("player={}", id(snap.player())),
            format!("character={}", snap.character_name().unwrap_or("none")),
            format!("selection={}", id(snap.selection())),
            format!("combat-mode={}", snap.combat_mode()),
            format!("outside={}", snap.player_outside()),
            format!("heading={:.3}", snap.player_heading()),
            format!(
                "coords={}",
                snap.player_coords()
                    .map_or("none".to_owned(), |(x, y)| format!("{x:.3},{y:.3}"))
            ),
            format!("radar={}", snap.radar_objects().len()),
            format!("skills={}", snap.skills().len()),
            format!("now={:.6}", snap.now()),
            format!("shortcuts={shortcuts}"),
        ];
        for r in rows {
            self.line(format!("snapshot {r}"))?;
        }
        Ok(())
    }

    /// `world <landblock>`: a world built offline with a body at the middle of the landblock.
    fn world(&mut self, block: u16) -> Result<(), RunError> {
        if !self.opts.world {
            return Err(RunError::Net(
                "world needs --world: with no world presentation there is nothing to load"
                    .to_owned(),
            ));
        }
        self.app
            .load_static_scene(SceneConfig {
                landblock: block,
                character: true,
                ..SceneConfig::default()
            })
            .map_err(|e| RunError::Startup(e.to_string()))?;
        self.line(format!("world {block:#06X}"))
    }

    /// `settle <cap>`: frames until the body has come out of portal space, is shown, and has
    /// stood still for [`Settler::STILL_FRAMES`], or `cap` seconds have gone; then where it
    /// stands, as `position` says it, with whether it settled and after how long.
    fn settle(&mut self, cap: f64) -> Result<(), RunError> {
        let start = std::time::Instant::now();
        let mut settler = Settler::default();
        let settled = self.paced_until(cap, |run| {
            let place = run.body_place();
            let hidden = run.app.teleport.world_hidden() || place.is_none_or(|p| p.1);
            settler.step(place.map(|p| p.0), hidden)
        })?;
        let secs = start.elapsed().as_secs_f64();
        self.line(format!("settle settled={settled} secs={secs:.1}"))?;
        self.position()
    }

    /// `position`: the body's cell and block-local origin, whether it is hidden, and whether it
    /// stands on something (what the client reports to the server as its contact).
    fn position(&mut self) -> Result<(), RunError> {
        let body = self.app.world.as_ref().and_then(|w| {
            w.character
                .as_ref()
                .map(|c| (c.position(), w.character_state.is_hidden(), c.in_contact()))
        });
        match body {
            Some((p, hidden, contact)) => {
                let o = p.frame.origin;
                self.line(format!(
                    "position cell={:#010X} origin={:.3},{:.3},{:.3} hidden={hidden} contact={contact}",
                    p.cell.0, o.x, o.y, o.z
                ))
            }
            None => self.line("position none"),
        }
    }
}

impl Run<'_> {
    // -------------------------------------------------------------------------------------
    // plugins
    // -------------------------------------------------------------------------------------

    /// The installed plugin host, if any.
    fn existing_host(&mut self) -> Option<&mut PluginHost> {
        self.app
            .frame_hook_mut()
            .and_then(|h| h.as_any_mut().downcast_mut::<PluginHook>())
            .map(|h| &mut h.host)
    }

    /// The plugin host, installed into the runtime on first use with the packages `--plugins`
    /// names queued for the next frame.
    pub(crate) fn plugin_host(&mut self) -> &mut PluginHost {
        if self.existing_host().is_none() {
            let storage: Box<dyn PluginStorage> = match &self.opts.plugin_store {
                Some(root) => Box::new(crate::plugins::DirStorage { root: root.clone() }),
                None => Box::new(MemoryStorage::default()),
            };
            let mut config = crate::plugins::host_config(self.opts.world);
            if let Some(ms) = self.opts.plugin_call_budget_ms {
                config.limits.call_budget_ms = ms;
            }
            let mut processes = crate::plugins::process_engine(&config);
            if let Some(file) = &self.opts.plugin_listen {
                match crate::remote::AttachPoint::open(Some(file)) {
                    Ok(point) => {
                        processes = processes.with_attached(point.attached());
                        self.attach = Some(point);
                    }
                    Err(e) => tracing::warn!("--plugin-listen: {e}"),
                }
            }
            let mut host = PluginHost::new(
                config,
                Box::new(dereth_client_sdk::plugin_lua::LuauEngine::dereth()),
                Box::new(crate::plugins::DirSource {
                    roots: self.opts.plugins.clone(),
                }),
                storage,
            )
            .with_engine(Box::new(
                dereth_client_sdk::plugin_wasm::WasmEngine::interpreted(),
            ))
            .with_engine(Box::new(processes))
            // The other headless clients that name the same folder, or a bus with no one else on
            // it.
            .with_peers(
                match self
                    .opts
                    .peers
                    .as_deref()
                    .map(crate::plugins::LoopbackPeers::open)
                {
                    Some(Ok(bus)) => Box::new(bus),
                    Some(Err(e)) => {
                        tracing::warn!("--peers: {e}; no other clients are heard");
                        Box::new(dereth_client_sdk::plugins::LocalBus::new().endpoint())
                    }
                    None => Box::new(dereth_client_sdk::plugins::LocalBus::new().endpoint()),
                },
            );
            if let Some(root) = &self.opts.plugin_data {
                host = host.with_files(Box::new(
                    crate::plugins::DirFiles { root: root.clone() }.with_publications(),
                ));
            }
            if let Some(text) = &self.opts.plugin_policy {
                match dereth_client_sdk::plugins::policy_doc::parse(text) {
                    Ok(p) => host.set_world_policy(p),
                    Err(e) => tracing::warn!("--plugin-policy: {e}; the defaults apply"),
                }
            }
            if self.opts.world {
                host = host.with_game_data(Box::new(dereth_client_sdk::DatGameData(
                    self.app.store.clone(),
                )));
            }
            let (w, h) = crate::plugins::IMMEDIATE_SCREEN;
            host.set_immediate_screen(w, h, 1.0);
            host.load_all();
            self.app.install_frame_hook(Box::new(PluginHook { host }));
        }
        self.existing_host().expect("installed above")
    }

    /// `immediate ...`: the plugins' windows of their own drawing as kept, or the player's input
    /// on them, heard at the next frame.
    fn immediate(&mut self, c: &ImmediateCommand) -> Result<(), RunError> {
        use dereth_client_sdk::plugins::immediate::{Button, Mods};
        let host = self.plugin_host();
        match c {
            ImmediateCommand::Dump => {
                let text = host.immediate_dump();
                for l in text.lines() {
                    self.line(l)?;
                }
            }
            ImmediateCommand::Copied => {
                for text in host.take_immediate_copies() {
                    self.line(format!("copied {text}"))?;
                }
            }
            ImmediateCommand::Pointer(x, y) => {
                host.immediate_pointer_moved(*x, *y);
            }
            ImmediateCommand::Press(x, y, button) => {
                let button = match button.as_str() {
                    "right" => Button::Right,
                    "middle" => Button::Middle,
                    _ => Button::Left,
                };
                host.immediate_pointer_moved(*x, *y);
                host.immediate_button(button, true);
                host.immediate_button(button, false);
            }
            ImmediateCommand::Key(key, ctrl, shift, alt) => {
                let mods = Mods {
                    ctrl: *ctrl,
                    shift: *shift,
                    alt: *alt,
                };
                host.immediate_key(key, true, mods);
                host.immediate_key(key, false, mods);
            }
            ImmediateCommand::Type(text) => {
                host.immediate_text(text);
            }
            ImmediateCommand::Paste(text) => {
                if host.immediate_wants_paste() {
                    host.immediate_paste(text);
                }
            }
        }
        Ok(())
    }

    fn plugin_list(&mut self) -> Result<(), RunError> {
        let list = self.plugin_host().plugins();
        if list.is_empty() {
            self.line("plugin none")?;
        }
        for p in list {
            let why = p.reason.map(|r| format!(": {r}")).unwrap_or_default();
            self.line(format!("plugin {} {} {}{why}", p.id, p.version, p.status))?;
        }
        Ok(())
    }

    fn plugin(&mut self, c: &PluginCommand) -> Result<(), RunError> {
        match c {
            PluginCommand::Load(dir) => {
                let path = std::path::Path::new(dir);
                let package = if path.is_file() {
                    crate::plugins::read_zip_package(path)
                } else {
                    crate::plugins::read_package(path)
                }
                .map_err(RunError::Plugin)?;
                self.plugin_host().request_load(package);
                self.frame()?;
                self.plugin_list()
            }
            PluginCommand::Unload(id) => {
                self.plugin_host().request_unload(id);
                self.frame()?;
                self.plugin_list()
            }
            PluginCommand::Reload(id) => {
                self.plugin_host().request_reload(id);
                self.frame()?;
                self.plugin_list()
            }
            PluginCommand::List => self.plugin_list(),
            PluginCommand::Wait(id, secs) => {
                self.plugin_host();
                let until = std::time::Instant::now() + std::time::Duration::from_secs(*secs);
                loop {
                    if self
                        .existing_host()
                        .is_some_and(|h| h.plugins().iter().any(|p| p.id == *id))
                    {
                        return self.plugin_list();
                    }
                    let Some(point) = self.attach.as_ref() else {
                        return Err(RunError::Plugin(
                            "plugin wait needs --plugin-listen".to_owned(),
                        ));
                    };
                    // No frame runs while it waits: the client is where it was when the plugin
                    // comes, and the plugin hears everything from its first frame on.
                    match point.poll(ATTACH_HELLO_WAIT) {
                        Some(Ok(package)) => {
                            self.plugin_host().request_load(package);
                            self.frame()?;
                        }
                        Some(Err(e)) => tracing::warn!("a plugin that connected was refused: {e}"),
                        None if std::time::Instant::now() >= until => {
                            return Err(RunError::Plugin(format!(
                                "{id} did not connect within {secs} seconds"
                            )));
                        }
                        None => std::thread::sleep(std::time::Duration::from_millis(5)),
                    }
                }
            }
            PluginCommand::Console(id) => {
                let lines = self
                    .plugin_host()
                    .console(id)
                    .ok_or_else(|| RunError::Plugin(format!("no plugin {id} is loaded")))?;
                for l in lines {
                    self.line(format!("console {id}: {l}"))?;
                }
                Ok(())
            }
        }
    }

    fn ui(&mut self, c: &UiCommand) -> Result<(), RunError> {
        let (plugin, window, input) = match c {
            UiCommand::Dump => {
                let dumps: Vec<(String, String, bool, String)> = self
                    .plugin_host()
                    .windows()
                    .into_iter()
                    .map(|(p, w, win)| (p, w, win.open, win.tree.dump()))
                    .collect();
                for (p, w, open, tree) in dumps {
                    self.line(format!("window {p} {w} open={open}"))?;
                    for l in tree.lines() {
                        self.line(format!("  {l}"))?;
                    }
                }
                return Ok(());
            }
            UiCommand::Layout => {
                let laid: Vec<(String, String, String)> = self
                    .plugin_host()
                    .windows()
                    .into_iter()
                    .filter(|(_, _, win)| win.open)
                    .map(|(p, w, win)| {
                        let text = dereth_client_sdk::plugin_api::layout::reference_dump(
                            &win.tree, win.size,
                        );
                        (p, w, text)
                    })
                    .collect();
                for (p, w, text) in laid {
                    self.line(format!("window {p} {w}"))?;
                    for l in text.lines() {
                        self.line(format!("  {l}"))?;
                    }
                }
                return Ok(());
            }
            UiCommand::Click {
                plugin,
                window,
                node,
            } => (plugin, window, UiInput::Click { node: node.clone() }),
            UiCommand::Set {
                plugin,
                window,
                node,
                value,
            } => {
                let value = dereth_client_sdk::plugin_api::Value::from_json(value)
                    .map_err(|e| RunError::Plugin(format!("ui set: {value:?} is not JSON: {e}")))?;
                (
                    plugin,
                    window,
                    UiInput::Change {
                        node: node.clone(),
                        value,
                    },
                )
            }
            UiCommand::Close { plugin, window } => (plugin, window, UiInput::Close),
            UiCommand::Resize {
                plugin,
                window,
                width,
                height,
            } => (
                plugin,
                window,
                UiInput::Resize {
                    width: *width,
                    height: *height,
                },
            ),
            UiCommand::Hotkey { plugin, node } => {
                self.plugin_host()
                    .press_hotkey(plugin, node)
                    .map_err(RunError::Plugin)?;
                self.frame()?;
                return self.line(format!("hotkey {plugin} {node} ok"));
            }
            UiCommand::Bar { plugin } => {
                self.plugin_host()
                    .toggle_window(plugin)
                    .map_err(RunError::Plugin)?;
                self.frame()?;
                return self.line(format!("bar {plugin} ok"));
            }
        };
        self.plugin_host()
            .ui_input(plugin, window, input)
            .map_err(RunError::Plugin)?;
        self.frame()?;
        self.line(format!("ui {plugin} {window} ok"))
    }

    /// Carry on with the recording at its recorded pace for `secs` of recorded time, or to its end
    /// ([`Self::replay_to`]), and a frame more for the datagrams that came after the last.
    fn replay(&mut self, secs: Option<f64>) -> Result<(), RunError> {
        let Some((t0, _)) = self.paced_from else {
            return Err(RunError::NoSession("replay"));
        };
        let started = self.frames;
        let (fed, waiting) = self.replay_to(secs.map(|s| t0 + s))?;
        // The datagrams that came after the last frame are taken by the next, here, so the
        // replay's report is of all it fed.
        if let (true, Some((at, _))) = (waiting, self.paced_from) {
            self.frame()?;
            self.paced_from = Some((at + HEADLESS_STEP, 0.0));
        }
        let state = self.session_state()?;
        self.state = Some(state);
        let frames = self.frames - started;
        self.line(format!(
            "replay fed={fed} frames={frames} left={} state={state:?}",
            self.rest.len()
        ))
    }

    /// Play the recording past the login to recorded time `until` (to its end with none), as the
    /// client plays its session: frames a fixed step apart from the login's last, each taking
    /// every datagram that arrived since the frame before, as the client's network step does.
    /// Answers how many datagrams it fed and whether any came after the last frame, to be taken
    /// by the next.
    ///
    /// # Errors
    /// No `login` came first, or the client failed.
    pub(crate) fn replay_to(&mut self, until: Option<f64>) -> Result<(u64, bool), RunError> {
        let Some((mut at, _)) = self.paced_from else {
            return Err(RunError::NoSession("replay"));
        };
        let mut fed = 0_u64;
        let mut waiting = false;
        while let Some(r) = self.rest.front() {
            if until.is_some_and(|u| r.t > u) {
                break;
            }
            let r = self.rest.pop_front().expect("front exists");
            while at + HEADLESS_STEP <= r.t {
                self.frame()?;
                at += HEADLESS_STEP;
            }
            self.feed(&r)?;
            fed += 1;
            waiting = true;
        }
        if let Some(u) = until {
            while at + HEADLESS_STEP <= u {
                self.frame()?;
                at += HEADLESS_STEP;
                waiting = false;
            }
        }
        self.paced_from = Some((at, 0.0));
        Ok((fed, waiting))
    }

    /// The recorded time of the replay's last frame: the world's entry once `login` has entered
    /// it.
    pub(crate) fn recorded_time(&self) -> Option<f64> {
        self.paced_from.map(|(t, _)| t)
    }

    /// The run's own clock: the frames run, each a fixed step ([`HEADLESS_STEP`]), in seconds. A
    /// run with no server plays the same on any machine by it.
    pub(crate) fn frame_time(&self) -> f64 {
        #[allow(clippy::cast_precision_loss)] // frames a run takes, far below 2^52
        let frames = self.frames as f64;
        frames * HEADLESS_STEP
    }

    /// The lines queued for the chat windows since the last `chat`: this client has no chat
    /// window, so the queue is the record of what one would have shown.
    fn chat(&mut self) -> Result<(), RunError> {
        let lines: Vec<(u8, String)> = {
            let queued = &self.app.hud.pending_chat;
            if queued.len() < self.chat_seen {
                self.chat_seen = 0;
            }
            let new = queued[self.chat_seen..]
                .iter()
                .map(|(_, m)| {
                    (
                        m.ty,
                        format!("{}{}", m.prefix.clone().unwrap_or_default(), m.body),
                    )
                })
                .collect();
            self.chat_seen = queued.len();
            new
        };
        for (ty, text) in lines {
            self.line(format!("chat {ty} {text}"))?;
        }
        for shown in self.shell.questions.take_shown() {
            self.line(format!("dialog {shown}"))?;
        }
        Ok(())
    }

    /// `answer yes|no`: the player's answer to the oldest question on screen, taken at the next
    /// frame.
    fn answer(&mut self, yes: bool) -> Result<(), RunError> {
        let word = if yes { "yes" } else { "no" };
        match self.shell.questions.answer(yes) {
            Some(q) => self.line(format!("answer {word}: {}", q.replace('\n', " "))),
            None => self.line(format!("answer {word}: no question on screen")),
        }
    }
}

/// The fourteen frame steps, as `dump steps` prints them. Exposed so that a test
/// can compare a run's output against the order rather than against a copy of it.
#[must_use]
pub fn step_lines() -> Vec<String> {
    FrameStep::ORDER
        .iter()
        .copied()
        .map(|s| FrameEvent::Step(s).to_string())
        .collect()
}

/// A new character for `enter <name> mage`: the soldier's look and start, with War Magic,
/// Creature Enchantment, Life Magic and Mana Conversion trained and Focus and Self high.
fn caster(
    name: &str,
    offers: &dyn Fn(u32) -> bool,
) -> dereth_client_sdk::contract::pregame::CharGenResultData {
    let mut c = soldier(name, offers);
    c.skill_advancement_classes = trained(&CASTER_SKILLS, offers);
    c.strength = 10;
    c.endurance = 60;
    c.coordination = 50;
    c.quickness = 10;
    c.focus = 100;
    c.self_ = 100;
    c
}

/// The character-creation table and, when the files hold it, the skill table it prices skills by.
type CreationTables = (
    dereth_client_sdk::assets::tables::CharGen,
    Option<dereth_client_sdk::assets::tables::SkillTable>,
);

/// The character `enter` creates as `name` on a world of `era` drawn from `store`: on a Launch
/// world the character-creation table's template ([`new_character`]); on any other, the soldier
/// (for a mage, the caster) with the skills the world's skill table offers, each as its heritage
/// starts it, as the world's creation requires.
#[must_use]
pub fn character_for(
    store: &dereth_client_sdk::dat::RetailDatStore,
    era: Option<dereth_client_sdk::primitives::EraId>,
    name: &str,
    role: crate::script::Role,
) -> dereth_client_sdk::contract::pregame::CharGenResultData {
    let tables = skill_tables(store);
    let offers = |skill| offered(tables.as_ref(), skill);
    let mut character = new_character(era, || creation_tables(store), &offers, name, role);
    if era != Some(dereth_client_sdk::primitives::EraId::Launch) {
        if let Some((cg, skills)) = &tables {
            with_starting_skills(&mut character, cg, skills);
        }
    }
    character
}

/// The character `enter` creates on a world of `era`. A world whose characters take a template
/// whole (no credits to spend) is sent the character-creation table's template, read from `table`
/// only then; any other world, or one whose table has no usable template, the soldier (for a
/// mage, the caster), each skill one the world `offers`.
fn new_character(
    era: Option<dereth_client_sdk::primitives::EraId>,
    table: impl FnOnce() -> Option<CreationTables>,
    offers: &dyn Fn(u32) -> bool,
    name: &str,
    role: crate::script::Role,
) -> dereth_client_sdk::contract::pregame::CharGenResultData {
    (era == Some(dereth_client_sdk::primitives::EraId::Launch))
        .then(table)
        .flatten()
        .and_then(|(cg, skills)| templated(&cg, skills.as_ref(), name, role))
        .unwrap_or_else(|| {
            if role == crate::script::Role::Mage {
                caster(name, offers)
            } else {
                soldier(name, offers)
            }
        })
}

/// Whether the world whose character-creation and skill tables are `tables` offers skill `skill`
/// to a new Aluvian: its skill table has it, at costs its creation takes. Without the tables,
/// every skill.
fn offered(
    tables: Option<&(
        dereth_client_sdk::assets::tables::CharGen,
        dereth_client_sdk::assets::tables::SkillTable,
    )>,
    skill: u32,
) -> bool {
    use dereth_client_sdk::rules::chargen::{default_skill_class, SkillAdvancementClass};
    tables.is_none_or(|(cg, skills)| {
        !matches!(
            default_skill_class(cg, skills, 1, skill),
            SkillAdvancementClass::Inactive
        )
    })
}

/// The character-creation and skill tables: the 1999 ones when the world's own files are the
/// older ones beside the later.
fn creation_tables(store: &dereth_client_sdk::dat::RetailDatStore) -> Option<CreationTables> {
    use dereth_client_sdk::assets::{
        tables::{CharGen, SkillTable},
        Decode,
    };
    use dereth_client_sdk::primitives::AssetSource as _;
    let store = store.classic_files().unwrap_or_else(|| store.clone());
    let chargen = dereth_client_sdk::primitives::DataId(0x0E00_0002);
    let skills = dereth_client_sdk::primitives::DataId(0x0E00_0004);
    let cg = CharGen::decode_payload_in(store.era(), chargen, &store.read(chargen).ok()?).ok()?;
    let skills = store
        .read(skills)
        .ok()
        .and_then(|bytes| SkillTable::decode_payload_in(store.era(), skills, &bytes).ok());
    Some((cg, skills))
}

/// The later files' character-creation and skill tables, which say which skills a heritage
/// starts with.
fn skill_tables(
    store: &dereth_client_sdk::dat::RetailDatStore,
) -> Option<(
    dereth_client_sdk::assets::tables::CharGen,
    dereth_client_sdk::assets::tables::SkillTable,
)> {
    use dereth_client_sdk::assets::{
        tables::{CharGen, SkillTable},
        Decode,
    };
    use dereth_client_sdk::primitives::AssetSource as _;
    let read = |id: u32| store.read(dereth_client_sdk::primitives::DataId(id)).ok();
    let cg = CharGen::decode_payload_in(
        store.era(),
        dereth_client_sdk::primitives::DataId(0x0E00_0002),
        &read(0x0E00_0002)?,
    )
    .ok()?;
    let skills = SkillTable::decode_payload_in(
        store.era(),
        dereth_client_sdk::primitives::DataId(0x0E00_0004),
        &read(0x0E00_0004)?,
    )
    .ok()?;
    Some((cg, skills))
}

/// Each skill of `c` raised to the class it starts at for its heritage, as the client's own
/// character creation starts it: a skill given free is trained, and every other on offer
/// untrained. A world may refuse a character that leaves one of them below.
fn with_starting_skills(
    c: &mut dereth_client_sdk::contract::pregame::CharGenResultData,
    cg: &dereth_client_sdk::assets::tables::CharGen,
    skills: &dereth_client_sdk::assets::tables::SkillTable,
) {
    use dereth_client_sdk::rules::chargen::default_skill_class;
    for (id, class) in c.skill_advancement_classes.iter_mut().enumerate() {
        let Ok(id) = u32::try_from(id) else { continue };
        *class = (*class).max(default_skill_class(cg, skills, c.heritage_group, id) as i32);
    }
}

/// A new character for `enter` in a world whose characters take a template whole: an Aluvian
/// male of the character-creation table's first template that trains what `role` asks for, its attributes and skills as the template gives them, at the heritage's first start.
/// A skill the heritage trains for nothing starts trained, as the wizard starts it (specialized
/// when specializing is free too).
fn templated(
    cg: &dereth_client_sdk::assets::tables::CharGen,
    skill_table: Option<&dereth_client_sdk::assets::tables::SkillTable>,
    name: &str,
    role: crate::script::Role,
) -> Option<dereth_client_sdk::contract::pregame::CharGenResultData> {
    use crate::script::Role;
    use dereth_client_sdk::rules::chargen::{default_skill_class, SkillAdvancementClass};
    const BOW: u32 = 2;
    const WAR_MAGIC: u32 = 34;
    let wanted = match role {
        Role::Any => None,
        Role::Mage => Some(WAR_MAGIC),
        Role::Archer => Some(BOW),
    };
    let heritage = cg.heritage_groups.get(&1)?;
    let (number, template) = heritage.templates.iter().enumerate().find(|(_, t)| {
        wanted.is_none_or(|skill| {
            t.normal_skills.contains(&skill) || t.primary_skills.contains(&skill)
        })
    })?;
    let color = *heritage.sexes.get(&1)?.clothing_colors.first()?;
    let mut c = soldier(name, &|_| true);
    let mut skills: Vec<i32> = (0..55u32)
        .map(
            |id| match skill_table.map(|t| default_skill_class(cg, t, 1, id)) {
                Some(SkillAdvancementClass::Specialized) => 3,
                Some(SkillAdvancementClass::Trained) => 2,
                _ => 0,
            },
        )
        .collect();
    for &skill in &template.normal_skills {
        let class = skills.get_mut(usize::try_from(skill).ok()?)?;
        *class = (*class).max(2);
    }
    for &skill in &template.primary_skills {
        *skills.get_mut(usize::try_from(skill).ok()?)? = 3;
    }
    c.skill_advancement_classes = skills;
    c.template_num = i32::try_from(number).ok()?;
    [
        c.strength,
        c.endurance,
        c.coordination,
        c.quickness,
        c.focus,
        c.self_,
    ] = template.attributes.map(|a| i32::try_from(a).unwrap_or(0));
    (
        c.headgear_color,
        c.shirt_color,
        c.trousers_color,
        c.footwear_color,
    ) = (color, color, color, color);
    c.start_area = *heritage.primary_start_areas.first()?;
    Some(c)
}

/// The skills the soldier trains, each the first of its choices the world offers: a weapon (Heavy
/// Weapons, a skill since the weapon skills were merged in 2012; on an older world Sword, else
/// Unarmed Combat), Melee Defense, Healing, Jump and Run.
const SOLDIER_SKILLS: [&[u32]; 5] = [&[44, 11, 13], &[6], &[21], &[22], &[24]];

/// The skills the caster trains: War Magic, Creature Enchantment, Life Magic and Mana Conversion.
const CASTER_SKILLS: [&[u32]; 4] = [&[34], &[31], &[33], &[16]];

/// Each of `choices` trained as the first of its skills the world `offers`; one the world offers
/// none of is left out.
fn trained(choices: &[&[u32]], offers: &dyn Fn(u32) -> bool) -> Vec<i32> {
    let mut skills = vec![0; 55];
    for choice in choices {
        let first = choice.iter().copied().find(|&skill| offers(skill));
        if let Some(class) = first
            .and_then(|skill| usize::try_from(skill).ok())
            .and_then(|skill| skills.get_mut(skill))
        {
            *class = 2;
        }
    }
    skills
}

/// A new character for `enter`: an Aluvian male soldier (template 6) with a weapon, Melee
/// Defense, Healing, Jump and Run trained ([`SOLDIER_SKILLS`]), starting in Holtburg.
fn soldier(
    name: &str,
    offers: &dyn Fn(u32) -> bool,
) -> dereth_client_sdk::contract::pregame::CharGenResultData {
    let skills = trained(&SOLDIER_SKILLS, offers);
    dereth_client_sdk::contract::pregame::CharGenResultData {
        heritage_group: 1,
        gender: 1,
        eyes_strip: 0,
        nose_strip: 0,
        mouth_strip: 0,
        hair_color: 0,
        eye_color: 0,
        hair_style: 0,
        headgear_style: 0,
        headgear_color: 3,
        shirt_style: 0,
        shirt_color: 4,
        trousers_style: 0,
        trousers_color: 5,
        footwear_style: 0,
        footwear_color: 6,
        skin_shade: 1.0,
        hair_shade: 0.5,
        headgear_shade: 0.25,
        shirt_shade: 0.125,
        trousers_shade: 0.375,
        footwear_shade: 0.625,
        template_num: 6,
        strength: 100,
        endurance: 60,
        coordination: 100,
        quickness: 50,
        focus: 10,
        self_: 10,
        slot: 0,
        class_id: 1,
        skill_advancement_classes: skills,
        name: name.to_owned(),
        start_area: 0,
        is_admin: 0,
        is_envoy: 0,
    }
}

#[cfg(test)]
mod tests {
    use super::{
        caster, ended_why, frame_wait, frames_in, hold_is_paced, may_enter, new_character, offered,
        pace, platform, settings_preferences, soldier, with_starting_skills, Action, Options, Run,
        RunError, Settler, HEADLESS_STEP,
    };
    use crate::script::{Direction, Role};
    use dereth_client_sdk::net::client_session::DisconnectReason;

    use dereth_client_sdk::assets::tables::{
        CharGen, CharGenTemplate, HeritageGroup, ObjDesc, SexCg,
    };
    use dereth_client_sdk::primitives::{DataId, EraId};
    use std::collections::BTreeMap;

    /// A creation table with one heritage (Aluvian), one sex wearing color 7, a first start area
    /// of 3, and two templates: a fighter, then one that trains War Magic as its primary.
    fn creation_table() -> CharGen {
        let sex = SexCg {
            naming_help: None,
            name: "Male".into(),
            scale: 100,
            setup: DataId(0),
            sound_table: DataId(0),
            icon: 0,
            base_palette: DataId(0),
            skin_palset: DataId(0),
            physics_table: DataId(0),
            motion_table: DataId(0),
            combat_table: DataId(0),
            base_objdesc: ObjDesc {
                version: 11,
                palette: None,
                subpalettes: Vec::new(),
                texture_changes: Vec::new(),
                anim_part_changes: Vec::new(),
            },
            hair_colors: Vec::new(),
            hair_styles: Vec::new(),
            eye_colors: Vec::new(),
            eye_strips: Vec::new(),
            nose_strips: Vec::new(),
            mouth_strips: Vec::new(),
            headgear: Vec::new(),
            shirts: Vec::new(),
            pants: Vec::new(),
            footwear: Vec::new(),
            clothing_colors: vec![7, 9],
        };
        let template = |name: &str, attributes, normal_skills, primary_skills| CharGenTemplate {
            name: name.into(),
            icon: 0,
            title: 0,
            attributes,
            normal_skills,
            primary_skills,
        };
        let heritage = HeritageGroup {
            description: None,
            name: "Aluvian".into(),
            icon: 0,
            setup: DataId(0),
            environment_setup: DataId(0),
            attribute_credits: 0,
            skill_credits: 0,
            primary_start_areas: vec![3, 1],
            secondary_start_areas: Vec::new(),
            skills: Vec::new(),
            templates: vec![
                template("Fighter", [90, 80, 70, 60, 20, 10], vec![6], vec![45]),
                template("Mage", [10, 40, 20, 30, 100, 100], vec![6], vec![34]),
                template("Archer", [40, 40, 100, 60, 30, 30], vec![2], vec![6]),
            ],
            sex_order: vec![1],
            template_presentations: BTreeMap::new(),
            sex_table_marker: 0,
            sexes: BTreeMap::from([(1, sex)]),
        };
        CharGen {
            help_strings: Vec::new(),
            id: DataId(0x0E00_0002),
            second_data_id: DataId(0),
            starter_areas: Vec::new(),
            hg_table_marker: 0,
            heritage_order: vec![1],
            heritage_groups: BTreeMap::from([(1, heritage)]),
        }
    }

    /// Behaviour: none (when this client's scripted `settle` returns is the script's own contract)
    #[test]
    fn a_body_settles_once_shown_and_still_and_not_while_hidden_falling_or_gone() {
        use dereth_client_sdk::primitives::Vec3;
        let at = |z: f32| Some((0x5A7F_002A, Vec3::new(135.0, 35.0, z)));
        let mut s = Settler::default();
        // In portal space, however still: not settled.
        for _ in 0..100 {
            assert!(!s.step(at(34.5), true));
        }
        // Shown and falling: not settled while it moves.
        for k in 0..20u8 {
            assert!(!s.step(at(34.5 - f32::from(k) * 0.1), false));
        }
        // Landed: settled after the still frames, not before.
        let mut frames = 0;
        while !s.step(at(32.3), false) {
            frames += 1;
            assert!(frames <= 45, "never settled");
        }
        assert_eq!(frames, 45, "a second and a half at the fixed step");
        // Gone from the world, or moved to another cell: not settled.
        assert!(!s.step(None, false));
        let mut s = Settler::default();
        for _ in 0..45 {
            s.step(at(32.3), false);
        }
        assert!(!s.step(Some((0x5A7F_0109, Vec3::new(135.0, 35.0, 32.3))), false));
    }

    /// Behaviour: none (when this client's scripted `enter` goes in is the script's own contract)
    #[test]
    fn a_connected_client_enters_only_once_the_server_has_finished_with_the_data_files() {
        assert!(
            !may_enter(true, false),
            "a patch still arriving holds the character back"
        );
        assert!(may_enter(true, true));
        assert!(may_enter(false, false), "a replay has no patch to wait for");
    }

    /// A skill the heritage gives free goes out trained and every other one on offer untrained, as
    /// the client's own creation starts them, or a world refuses the character.
    #[test]
    fn a_new_character_carries_each_skill_as_its_heritage_starts_it() {
        use dereth_client_sdk::assets::tables::{SkillBase, SkillFormula, SkillTable};
        let row = |trained: i32| SkillBase {
            description: String::new(),
            name: String::new(),
            icon: 0,
            trained_cost: trained,
            specialized_cost: 8,
            category: 1,
            chargen_use: 0,
            min_level: 1,
            formula: SkillFormula {
                w: 0,
                x: 1,
                y: 1,
                z: 3,
                attr1: 4,
                attr2: 3,
            },
            upper_bound: 0.0,
            lower_bound: 0.0,
            learn_mod: 0.0,
        };
        let skills = SkillTable {
            id: DataId(0x0E00_0004),
            buckets: 11,
            skills: BTreeMap::from([(14, row(0)), (22, row(4)), (34, row(0))]),
            order: Vec::new(),
        };
        let mut c = caster("Pell", &|_| true);
        assert_eq!(c.skill_advancement_classes[14], 0);
        with_starting_skills(&mut c, &creation_table(), &skills);
        assert_eq!(
            c.skill_advancement_classes[14], 2,
            "the free skill, trained"
        );
        assert_eq!(
            c.skill_advancement_classes[22], 1,
            "a skill that costs credits, untrained"
        );
        assert_eq!(
            c.skill_advancement_classes[23], 0,
            "a skill the world has not"
        );
        assert_eq!(
            c.skill_advancement_classes[34], 2,
            "one trained already stays trained"
        );
    }

    #[test]
    fn a_launch_world_is_sent_the_creation_tables_template_whole() {
        let fighter = new_character(
            Some(EraId::Launch),
            || Some((creation_table(), None)),
            &|_| true,
            "Pell",
            Role::Any,
        );
        assert_eq!(fighter.name, "Pell");
        assert_eq!(fighter.template_num, 0);
        assert_eq!(
            [
                fighter.strength,
                fighter.endurance,
                fighter.coordination,
                fighter.quickness,
                fighter.focus,
                fighter.self_,
            ],
            [90, 80, 70, 60, 20, 10]
        );
        assert_eq!(fighter.skill_advancement_classes[6], 2);
        assert_eq!(fighter.skill_advancement_classes[45], 3);
        assert_eq!(
            fighter
                .skill_advancement_classes
                .iter()
                .filter(|&&c| c != 0)
                .count(),
            2,
            "only the template's skills are trained"
        );
        assert_eq!(fighter.start_area, 3);
        assert_eq!(
            (
                fighter.headgear_color,
                fighter.shirt_color,
                fighter.trousers_color,
                fighter.footwear_color
            ),
            (7, 7, 7, 7)
        );
        let mage = new_character(
            Some(EraId::Launch),
            || Some((creation_table(), None)),
            &|_| true,
            "Pell",
            Role::Mage,
        );
        assert_eq!(
            mage.template_num, 1,
            "the first template that trains War Magic"
        );
        assert_eq!(mage.skill_advancement_classes[34], 3);
    }

    /// A skill table in which Run (24) costs nothing to train and the fighter's two skills cost
    /// something.
    fn skill_table() -> dereth_client_sdk::assets::tables::SkillTable {
        use dereth_client_sdk::assets::tables::{SkillBase, SkillFormula, SkillTable};
        let skill = |trained_cost| SkillBase {
            description: String::new(),
            name: String::new(),
            icon: 0,
            trained_cost,
            specialized_cost: 4,
            category: 0,
            chargen_use: 1,
            min_level: 1,
            formula: SkillFormula {
                w: 0,
                x: 0,
                y: 0,
                z: 0,
                attr1: 0,
                attr2: 0,
            },
            upper_bound: 0.0,
            lower_bound: 0.0,
            learn_mod: 0.0,
        };
        SkillTable {
            id: DataId(0x0E00_0004),
            buckets: 0,
            skills: BTreeMap::from([(6, skill(4)), (24, skill(0)), (45, skill(4))]),
            order: Vec::new(),
        }
    }

    #[test]
    fn a_launch_template_also_trains_the_skills_the_heritage_gets_for_nothing() {
        let fighter = new_character(
            Some(EraId::Launch),
            || Some((creation_table(), Some(skill_table()))),
            &|_| true,
            "Pell",
            Role::Any,
        );
        assert_eq!(fighter.skill_advancement_classes[24], 2, "Run is free");
        assert_eq!(fighter.skill_advancement_classes[6], 2);
        assert_eq!(fighter.skill_advancement_classes[45], 3);
        assert_eq!(
            fighter
                .skill_advancement_classes
                .iter()
                .filter(|&&c| c != 0)
                .count(),
            3
        );
    }

    #[test]
    fn an_archer_is_the_first_template_that_trains_the_bow() {
        let archer = new_character(
            Some(EraId::Launch),
            || Some((creation_table(), None)),
            &|_| true,
            "Pell",
            Role::Archer,
        );
        assert_eq!(archer.template_num, 2);
        assert_eq!(archer.skill_advancement_classes[2], 2);
    }

    #[test]
    fn a_later_world_or_a_launch_world_without_a_table_is_sent_the_built_in_characters() {
        for era in [None, Some(EraId::Infiltration), Some(EraId::Eor)] {
            let read = std::cell::Cell::new(false);
            let table = || {
                read.set(true);
                Some((creation_table(), None))
            };
            assert_eq!(
                new_character(era, table, &|_| true, "Pell", Role::Any),
                soldier("Pell", &|_| true),
                "{era:?}"
            );
            assert!(
                !read.get(),
                "{era:?}: the table is read only for a Launch world"
            );
            assert_eq!(
                new_character(
                    era,
                    || Some((creation_table(), None)),
                    &|_| true,
                    "Pell",
                    Role::Mage
                ),
                caster("Pell", &|_| true)
            );
        }
        assert_eq!(
            new_character(Some(EraId::Launch), || None, &|_| true, "Pell", Role::Any),
            soldier("Pell", &|_| true)
        );
        assert_eq!(
            new_character(Some(EraId::Launch), || None, &|_| true, "Pell", Role::Mage),
            caster("Pell", &|_| true)
        );
    }

    /// The soldier's weapon is Heavy Weapons where the world offers it, else Sword, else Unarmed
    /// Combat, and a skill the world lacks is left out: a world refuses a character that trains
    /// a skill it doesn't have.
    #[test]
    fn the_built_in_characters_train_only_skills_the_world_offers() {
        let trains = |c: dereth_client_sdk::contract::pregame::CharGenResultData| -> Vec<usize> {
            (0..c.skill_advancement_classes.len())
                .filter(|&s| c.skill_advancement_classes[s] != 0)
                .collect()
        };
        assert_eq!(trains(soldier("Pell", &|_| true)), [6, 21, 22, 24, 44]);
        assert_eq!(
            trains(soldier("Pell", &|s| s != 44)),
            [6, 11, 21, 22, 24],
            "a world from before the weapon skills were merged"
        );
        assert_eq!(
            trains(soldier("Pell", &|s| s != 44 && s != 11)),
            [6, 13, 21, 22, 24]
        );
        assert_eq!(trains(soldier("Pell", &|s| s != 21)), [6, 22, 24, 44]);
        assert_eq!(trains(caster("Pell", &|_| true)), [16, 31, 33, 34]);
        assert_eq!(trains(caster("Pell", &|s| s != 16)), [31, 33, 34]);
        let older = |s| s != 44;
        assert_eq!(
            new_character(
                Some(EraId::Infiltration),
                || None,
                &older,
                "Pell",
                Role::Any
            ),
            soldier("Pell", &older)
        );
    }

    #[test]
    fn a_world_offers_the_skills_its_skill_table_has() {
        let tables = Some((creation_table(), skill_table()));
        assert!(offered(tables.as_ref(), 6));
        assert!(offered(tables.as_ref(), 24), "a free skill too");
        assert!(!offered(tables.as_ref(), 44), "one the table lacks");
        assert!(offered(None, 44), "without the tables, every skill");
    }

    #[test]
    fn a_settings_folder_named_holds_the_preferences_and_none_named_writes_nothing() {
        let dir = std::ffi::OsString::from("runs/bot");
        assert_eq!(
            settings_preferences(Some(&dir)),
            Some(std::path::Path::new("runs/bot").join("UserPreferences.ini"))
        );
        assert_eq!(settings_preferences(Some(std::ffi::OsStr::new(""))), None);
        assert_eq!(settings_preferences(None), None);
    }

    /// Behaviour: none (a script option must be checked before opening a client)
    #[test]
    fn invalid_era_settings_stop_the_run_before_startup() {
        let opts = Options {
            era_features: Some("trade=maybe".into()),
            ..Options::default()
        };
        assert!(
            matches!(Run::new(&opts, &mut Vec::new()), Err(RunError::Startup(e)) if e.contains("--era-features"))
        );
    }

    /// Behaviour: headless.a-run-connected-to-a-server-runs-thirty-frames-a-second-and-ten-at-rest
    #[test]
    fn frames_come_thirty_a_second_and_ten_while_the_character_rests() {
        assert_eq!(pace(false, false), 1.0 / 30.0);
        assert_eq!(pace(true, false), 0.1);
        assert_eq!(pace(false, true), 1.0 / 60.0, "a plugin that is a program");
        assert_eq!(
            platform(false, 64, 64).clock.fixed_step(),
            Some(pace(false, false)),
            "an unconnected run's frames are its clock's steps"
        );
    }

    /// Behaviour: headless.a-run-connected-to-a-server-runs-thirty-frames-a-second-and-ten-at-rest
    /// A character logged in rests once it has stood a second and a half. It is about
    /// something the frame after it begins to walk or turn, for as long as it does and until it
    /// has stood again as long; and while it waits for the server's answer, has a journey asked
    /// for, or a plugin of its acts. It rests in a fighting stance as at peace.
    #[test]
    #[cfg_attr(
        not(feature = "retail-dats"),
        ignore = "reads the retail dats: --features retail-dats"
    )]
    fn a_character_rests_while_it_only_stands_about_and_not_while_it_is_about_anything() {
        use dereth_client_sdk::model::combat::CombatMode;
        let dir = std::env::temp_dir().join(format!("dereth-rests-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("a temporary folder");
        std::fs::write(
            dir.join("plugin.toml"),
            "id = \"test.asks\"\nname = \"Asks\"\nversion = \"0.1.0\"\napi = \"0.15\"\n\n\
             [permissions]\n\"act.interactive\" = \"Uses a thing when the test asks.\"\n",
        )
        .expect("the manifest");
        std::fs::write(
            dir.join("main.lua"),
            "task.every(60, function() end)\n\
             commands.add('ask', 'uses a thing', function() act.use(9) end)\n",
        )
        .expect("the plugin");
        let opts = Options {
            dat_dir: dereth_client_sdk::dat::testing::dat_dir(),
            world: true,
            plugins: vec![dir.clone()],
            ..Options::default()
        };
        let mut out: Vec<u8> = Vec::new();
        let mut run = Run::new(&opts, &mut out).expect("a run builds without a server");
        run.login("first-login-walk-jump", Some("+Aldis"))
            .expect("the recorded login");
        run.replay(Some(9.0)).expect("the recording");
        let mut settler = Settler::default();
        // One frame, and whether the character rests after it.
        let mut frame = |run: &mut Run<'_>| {
            run.frame().expect("a frame");
            run.rests(&mut settler)
        };
        // How many frames it takes to rest, from now.
        let until_rest = |run: &mut Run<'_>, frame: &mut dyn FnMut(&mut Run<'_>) -> bool| {
            (1..5_000)
                .find(|_| frame(run))
                .expect("the character never rests")
        };
        let first = until_rest(&mut run, &mut frame);
        assert!(first >= Settler::STILL_FRAMES, "{first} frames");
        assert!((0..30).all(|_| frame(&mut run)), "it goes on resting");

        for direction in [Direction::Forward, Direction::Left] {
            run.app.inject_action(Action::begin(direction.action()));
            assert!(!frame(&mut run), "{direction:?}: from its first frame");
            assert!(!(0..30).any(|_| frame(&mut run)), "{direction:?}");
            run.app.inject_action(Action::end(direction.action()));
            let after = until_rest(&mut run, &mut frame);
            assert!(
                after >= Settler::STILL_FRAMES,
                "{direction:?}: {after} frames"
            );
        }

        let peace = run.app.objects.world.combat.combat_mode;
        run.app.objects.world.combat.combat_mode = CombatMode::Magic;
        assert!((0..30).all(|_| frame(&mut run)), "in a fighting stance");
        run.app.objects.world.combat.combat_mode = peace;

        run.app.objects.world.magic.busy_count = 1;
        assert!(!frame(&mut run), "an answer awaited");
        run.app.objects.world.magic.busy_count = 0;
        until_rest(&mut run, &mut frame);

        // A plugin's action waits for its answer, with nothing else about it busy.
        run.say("/ask").expect("the plugin's command");
        run.app.objects.world.magic.busy_count = 0;
        assert!(!frame(&mut run), "a plugin acts");
        run.app.objects.world.magic.busy_count = 0;
        assert!(!run.stands_about(), "a plugin's action still waits");
        run.plugin_host().request_unload("test.asks");
        until_rest(&mut run, &mut frame);

        run.app
            .travel
            .request(dereth_client_sdk::runtime::travel::TravelRequest::LearnRecalls { id: 1 });
        assert!(!run.stands_about(), "a journey asked for");
        drop(run);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Behaviour: presentation.other-worlds.one-is-told-by-its-id-its-player-flag-and-its-address-together
    /// What `track` writes is where the body stands and where each player of another world does. A
    /// monster the server numbers in the same block and names with an `@` has no row.
    #[test]
    #[cfg_attr(
        not(feature = "retail-dats"),
        ignore = "reads the retail dats: --features retail-dats"
    )]
    fn track_writes_where_the_body_and_each_player_of_another_world_stand_and_nobody_else() {
        use dereth_client_sdk::protocol::objects::{ItemCreateObject, ObjectCreatePayload};
        use dereth_client_sdk::protocol::types::{physicsdesc::flags, PhysicsDesc};
        use dereth_client_sdk::protocol::types::{Frame, PositionWire, PublicWeenieDesc};
        use dereth_client_sdk::rules::weenie::bitfield::{ATTACKABLE, PLAYER};
        let opts = Options {
            dat_dir: dereth_client_sdk::dat::testing::dat_dir(),
            world: true,
            ..Options::default()
        };
        let mut out: Vec<u8> = Vec::new();
        let mut run = Run::new(&opts, &mut out).expect("a run builds without a server");
        run.world(0xA9B4).expect("a world to stand in");
        let body = run.app.world.as_ref().and_then(|w| w.character.as_ref());
        let at = body.expect("a body").position();
        for (id, name, bits) in [
            (0x6000_0001, "Bob@coldeve", PLAYER),
            (0x6000_0002, "Drudge@home", ATTACKABLE),
        ] {
            let create = ItemCreateObject(ObjectCreatePayload {
                id: dereth_client_sdk::primitives::ObjectId(id),
                physicsdesc: PhysicsDesc {
                    bitfield: flags::SETUP | flags::POSITION,
                    setup_id: Some(0x0200_0001),
                    position: Some(PositionWire {
                        objcell_id: at.cell.0,
                        frame: Frame {
                            origin: at.frame.origin.into(),
                            orientation: at.frame.rotation.into(),
                        },
                    }),
                    ..PhysicsDesc::default()
                },
                wdesc: PublicWeenieDesc {
                    name: name.into(),
                    bitfield: bits,
                    ..PublicWeenieDesc::default()
                },
                ..Default::default()
            });
            let event = dereth_client_sdk::net::client_session::SessionEvent::WorldObject {
                opcode: dereth_client_sdk::protocol::Opcode::ITEM_CREATE_OBJECT,
                body: dereth_client_sdk::protocol::write_body(&create).expect("encode"),
            };
            let now = dereth_client_sdk::primitives::LocalTime(run.app.clock().local_time);
            run.app.objects.apply_event(&event, now);
        }
        run.frame().expect("a frame");
        let rows = run.track_rows();
        assert_eq!(rows.len(), 2, "{rows:?}");
        assert!(rows[0].contains(" me cell=0xA9B4"), "{rows:?}");
        let theirs = " obj=0x60000001 Bob@coldeve cell=0xA9B4";
        assert!(rows[1].contains(theirs), "{rows:?}");
    }

    /// Behaviour: headless.a-run-connected-to-a-server-keeps-the-servers-time
    #[test]
    fn a_connected_run_takes_the_system_clock_and_any_other_the_fixed_step() {
        assert_eq!(
            platform(true, 64, 64).clock.fixed_step(),
            None,
            "connected: the system clock"
        );
        assert_eq!(
            platform(false, 64, 64).clock.fixed_step(),
            Some(HEADLESS_STEP),
            "offline: a thirtieth of a second each frame"
        );
    }

    /// Behaviour: headless.a-held-action-over-a-server-connection-runs-at-the-wall-clocks-pace
    #[test]
    fn a_held_action_over_a_server_connection_waits_for_each_frames_moment() {
        assert!(hold_is_paced(true), "a hold over a connection is paced");
        assert!(
            !hold_is_paced(false),
            "offline, a hold runs as fast as it can"
        );
        // Frame 30 is due one second in: 0.2 s in, it waits the other 0.8 s.
        let wait = frame_wait(30, std::time::Duration::from_millis(200)).expect("not due yet");
        let want = 30.0 * HEADLESS_STEP - 0.2;
        assert!((wait.as_secs_f64() - want).abs() < 1e-9, "{wait:?}");
        // A frame already due, or late, does not wait.
        assert_eq!(frame_wait(0, std::time::Duration::ZERO), None);
        assert_eq!(frame_wait(3, std::time::Duration::from_secs(1)), None);
    }

    /// Behaviour: none (how long a script's hold, walk or run lasts is the script's own contract)
    #[test]
    fn a_hold_lasts_its_seconds() {
        for (secs, frames) in [(0.3, 9), (0.5, 15), (1.0, 30), (2.5, 75)] {
            assert_eq!(frames_in(secs), frames, "{secs} s");
            // Its last frame is due its seconds in.
            let due = frame_wait(frames, std::time::Duration::ZERO).expect("due later");
            assert!((due.as_secs_f64() - secs).abs() < 1e-9, "{secs} s: {due:?}");
        }
        // A part of a frame is a whole one, and nothing is none.
        assert_eq!(frames_in(0.25), 8);
        assert_eq!(frames_in(0.0), 0);
    }

    #[test]
    fn a_logon_refused_while_the_account_is_still_in_the_world_says_so() {
        let why = ended_why(DisconnectReason::CharacterError(1));
        assert!(why.contains("the account was still in the world"), "{why}");
        assert_eq!(
            ended_why(DisconnectReason::CharacterError(13)),
            "character error 13"
        );
        assert_eq!(
            ended_why(DisconnectReason::ServerDied),
            "the server went silent"
        );
    }
}
