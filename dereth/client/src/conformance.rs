//! The desktop client as a host started for conformance (`--conformance <endpoint file>`): it
//! listens as for a plugin that connects of its own accord, and serves the conformance runner,
//! which connects with the mode `fixture`, its fixture (`docs/plugins/conformance.md`).
//!
//! - The connection is served on a thread of its own ([`serve`]): each of the runner's requests is
//!   handed to the client's frame and its answer waited for. That thread never touches the client.
//! - The frame ([`Conformance::frame`]) takes the requests one at a time, never waiting: a case's
//!   plugin host made anew, as the client makes its own but keeping nothing on disk, its packages
//!   loaded at its first frame, the time it runs to on the client's own clock, the player's steps,
//!   and what came out.
//!
//! It plays a case on the client's frames alone, with the player's chat lines, their input on the
//! plugins' windows and the plugin bar, and on the plugins' windows of their own drawing. Started
//! connected to a server, as a character an administrator plays, it plays a case in any world in
//! the live one: the character made ready before the case ([`live_world`]). A scripted or recorded
//! world, a character list, a scripted server's steps, and a case's own HTTPS answers or keys are
//! not this fixture's: it says so, and the runner leaves the case out for what it lacks. Its clock
//! is the client's own, real one: an advance waits for the time to pass.

use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::Duration;

use dereth_plugin_api::Value;
use dereth_plugin_host::fixture::{self, StepError, Taken};
use dereth_plugin_host::live_world::{self, Do, Found, Live, LiveStep};
use dereth_plugin_host::{Note, Package, PluginHost};
use dereth_plugin_process::fixture::{Answer, Ask};

/// The profiles this host claims: those whose cases it can play, in part.
pub const PROFILES: &[&str] = &["core", "ui", "immediate"];

/// The profiles it claims too when the client was started connected to a server: their cases in
/// any world it plays in the live one.
pub const LIVE_PROFILES: &[&str] = &["nav", "automation", "overlay"];

/// What its fixture can do, as a case's header names its needs.
pub const NEEDS: &[&str] = &[
    "input.say",
    "input.click",
    "input.set",
    "input.choose",
    "input.resize",
    "input.minimize",
    "input.hotkey",
    "input.bar",
    "input.unload",
    "input.pointer",
    "input.press",
    "input.key",
    "input.type",
    "input.paste",
    "host.also",
];

/// How long one entry of a plugin may run in a case, in milliseconds, unless the case is about the
/// budget itself: far past what any test plugin's entry takes on a machine however loaded.
pub const UNHURRIED_BUDGET_MS: f64 = 10_000.0;

/// What its fixture can do too when the client was started connected to a server: play a case in
/// the live world, and keep the character's movement for the outcome.
pub const LIVE_NEEDS: &[&str] = &["world.live", "outcome.moves"];

/// How long a live world waits for the character to come into the world before its first case: a
/// guard against a login that never ends, not a limit a login meets. It is timed apart from the
/// client's clock, which the server sets as the client connects.
pub const ENTRY_WAIT: Duration = Duration::from_secs(300);

/// The frames a case has at the least: its plugins are loaded in the first, whose end tells their
/// host the screen, and hear of it in the second.
const STARTING_FRAMES: u32 = 2;

/// How long the runner is waited for once the client listens: a guard against a client left
/// running with no runner, not a limit a run meets.
pub const RUNNER_WAIT: Duration = Duration::from_secs(3600);

/// A request of the runner's and where its answer goes.
pub type Request = (Ask, Sender<Answer>);

/// Listen as the desktop client started for conformance, writing the endpoint file at
/// `endpoint_file`, and serve the first runner that connects until it says goodbye: each request
/// to the client's frame through `to_frame`.
///
/// # Errors
/// The file could not be written, no runner connected in time, or the connection broke.
pub fn serve(endpoint_file: &std::path::Path, to_frame: &Sender<Request>) -> Result<(), String> {
    let point =
        dereth_plugin_process::AttachPoint::open_for_conformance("dereth-desktop", endpoint_file)?;
    let mut link = point.accept_fixture(RUNNER_WAIT)?;
    // Welcomed: the endpoint file goes and the listener closes, so no other runner attaches.
    drop(point);
    dereth_plugin_process::fixture::serve(&mut link, |ask| {
        let (tx, rx) = channel();
        if to_frame.send((ask, tx)).is_err() {
            return Answer::Failed("the client's frames have stopped".to_owned());
        }
        rx.recv()
            .unwrap_or_else(|_| Answer::Failed("the client's frames have stopped".to_owned()))
    })
}

/// What the fixture reaches of the client at a frame.
pub trait Client {
    /// The client's frame clock, in seconds: the system's on the desktop, a fixed step a frame on a
    /// platform with no window.
    fn time(&self) -> f64;
    /// Make the case's plugin host the client's, in place of any it had.
    fn install(&mut self, host: PluginHost);
    /// The client's plugin host, as installed.
    fn host(&mut self) -> Option<&mut PluginHost>;
    /// Take the client's plugin host out: the frames run on without one.
    fn uninstall(&mut self);
    /// A line typed in the chat bar, taken at the next frame as the player's.
    fn say(&mut self, line: &str);
    /// What a live world's making-ready reads of the client this frame.
    fn live_read(&self) -> live_world::Read;
    /// One thing a live world's making-ready asks, done through the client's own paths.
    fn carry_out(&mut self, what: Do);
    /// Keep a record of the client's own steering of the character from now on, afresh.
    fn keep_steering(&mut self);
    /// The client's own steering since the record was last taken, in order.
    fn take_steering(&mut self) -> Vec<dereth_client_runtime::actions::Steering>;
    /// Let go of one of the camera's controls, by its action, that a case's plugin pressed.
    fn let_go_camera(&mut self, action: dereth_client_runtime::actions::ActionId);
}

/// What an answer waits for.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Wait {
    /// The case's time, seconds after its host was made, once the host has run [`STARTING_FRAMES`].
    Until(f64),
    /// So many more frames: a step's taken in them.
    Frames(u32),
}

/// A case begun: whether its plugins run at the host's own time budget, its plugins until its
/// host is made, and when that was.
#[derive(Debug, Default)]
struct Case {
    host_budget: bool,
    packages: Vec<Package>,
    /// The client's clock when the case's host was made, and the frames it has run since.
    started: Option<(f64, u32)>,
}

/// The desktop's conformance fixture, at the frame.
#[derive(Debug)]
pub struct Conformance {
    from_runner: Receiver<Request>,
    /// How the client makes a plugin host, which the case's is made as.
    plugins: crate::plugins::DesktopPlugins,
    /// Whether the client has sound, for `audio.play`.
    sound: bool,
    case: Option<Case>,
    waiting: Option<(Wait, Sender<Answer>)>,
    /// What the host did with the case's plugins, in order.
    notes: Vec<Note>,
    /// The case's own plugin: the first loaded since it began.
    plugin: Option<String>,
    /// Whether the client was started connected to a server, to play cases in the live world.
    live_world: bool,
    /// The live world being made ready for a case, from when it was asked, and where the answer
    /// goes.
    live: Option<(Live, std::time::Instant, Sender<Answer>)>,
    /// What the making-ready keeps across the live world's cases.
    found: Found,
    /// What the client's own steering did in the case, since its host was made.
    moves: fixture::Moves,
    /// The camera's controls the cases' plugins hold pressed, by action, to let go of before the
    /// next case.
    camera_held: std::collections::BTreeSet<dereth_client_runtime::actions::ActionId>,
}

fn failed(why: impl Into<String>) -> Answer {
    Answer::Failed(why.into())
}

impl Conformance {
    /// The fixture, taking the runner's requests from `from_runner`; each case's host made as
    /// `plugins` makes the client's, keeping nothing on disk, with sound where `sound`; playing
    /// cases in the live world where the client was started connected to a server (`live_world`).
    #[must_use]
    pub fn new(
        from_runner: Receiver<Request>,
        plugins: &crate::plugins::DesktopPlugins,
        sound: bool,
        live_world: bool,
    ) -> Self {
        Self {
            from_runner,
            plugins: crate::plugins::DesktopPlugins {
                settings_dir: None,
                extra_dirs: Vec::new(),
                offered_dirs: Vec::new(),
                bundled_dir: None,
                watch: false,
                ..plugins.clone()
            },
            sound,
            case: None,
            waiting: None,
            notes: Vec::new(),
            plugin: None,
            live_world,
            live: None,
            found: Found::default(),
            moves: fixture::Moves::default(),
            camera_held: std::collections::BTreeSet::new(),
        }
    }

    /// Whether an answer waits for the client's frames: to reach the case's time, or for a step to
    /// be taken.
    #[must_use]
    pub fn advancing(&self) -> bool {
        self.waiting.is_some() || self.live.is_some()
    }

    /// The runner's requests at this frame: an answer that waits answered once its frames have
    /// come, then the next request taken, if any. The runner waits for each answer; the frame
    /// never waits for the runner.
    pub fn frame(&mut self, client: &mut dyn Client) {
        let now = client.time();
        if let Some((_, frames)) = self.case.as_mut().and_then(|c| c.started.as_mut()) {
            *frames = frames.saturating_add(1);
        }
        // The case's movement, from its host's making on: none of the making-ready's.
        let steering = client.take_steering();
        if self.case.as_ref().is_some_and(|c| c.started.is_some()) {
            for s in &steering {
                self.moves.steered(s, now);
                if let dereth_client_runtime::actions::Steering::Camera(id, on) = *s {
                    if on {
                        self.camera_held.insert(id);
                    } else {
                        self.camera_held.remove(&id);
                    }
                }
            }
        }
        if let Some((mut ready, asked, reply)) = self.live.take() {
            let read = client.live_read();
            // The character comes into the world first: the client logs in as it starts.
            if !read.in_world && asked.elapsed() <= ENTRY_WAIT {
                self.live = Some((ready, asked, reply));
                return;
            }
            let mut todo = Vec::new();
            // Timed apart from the client's clock, which the server sets as it pleases.
            let step = ready.step(
                asked.elapsed().as_secs_f64(),
                &read,
                &mut self.found,
                &mut todo,
            );
            for what in todo {
                // Of the camera, only what the cases pressed is let go of.
                if what == Do::LetGo {
                    for id in std::mem::take(&mut self.camera_held) {
                        client.let_go_camera(id);
                    }
                }
                client.carry_out(what);
            }
            match step {
                LiveStep::Working => self.live = Some((ready, asked, reply)),
                LiveStep::Ready => {
                    tracing::info!("conformance: ready at {}", ready.spot.name);
                    let _ = reply.send(Answer::done());
                }
                LiveStep::Failed(why) => {
                    let _ = reply.send(failed(why));
                }
            }
            return;
        }
        if let Some((wait, reply)) = self.waiting.take() {
            let started = self.case.as_ref().and_then(|c| c.started);
            let done = match wait {
                Wait::Until(to) => {
                    started.is_some_and(|(t, frames)| frames >= STARTING_FRAMES && now - t >= to)
                }
                Wait::Frames(0) => true,
                Wait::Frames(n) => {
                    self.waiting = Some((Wait::Frames(n - 1), reply));
                    return;
                }
            };
            if !done {
                self.waiting = Some((wait, reply));
                return;
            }
            let _ = reply.send(Answer::done());
        }
        let Ok((ask, reply)) = self.from_runner.try_recv() else {
            return;
        };
        if ask.op == "world.live" {
            match self.live_for(&ask.fields) {
                Ok(ready) => self.live = Some((ready, std::time::Instant::now(), reply)),
                Err(answer) => {
                    let _ = reply.send(answer);
                }
            }
            return;
        }
        match self.answer(&ask, client) {
            Ok(Some(answer)) => {
                let _ = reply.send(answer);
            }
            Ok(None) => {}
            Err(wait) => self.waiting = Some((wait, reply)),
        }
    }

    /// The case's plugin host, made at the first request that needs it: the client's own kind of
    /// host, its plugins unhurried unless the case is about the budget, a record kept of what it
    /// does with them, and the case's packages loaded at its first frame.
    fn made(&mut self, client: &mut dyn Client) -> Result<(), String> {
        let case = self.case.as_mut().ok_or("no case begun")?;
        if case.started.is_none() {
            let mut plugins = self.plugins.clone();
            plugins.call_budget_ms = (!case.host_budget).then_some(UNHURRIED_BUDGET_MS);
            let mut host = plugins.host_with_sound(self.sound);
            host.keep_notes();
            for p in std::mem::take(&mut case.packages) {
                host.request_load(p);
            }
            client.install(host);
            client.keep_steering();
            case.started = Some((client.time(), 0));
        }
        Ok(())
    }

    /// One request's answer: `Ok(Some)` now, `Ok(None)` never (none is owed), or `Err` with what
    /// the answer waits for.
    #[allow(clippy::too_many_lines)] // one arm an op
    fn answer(&mut self, ask: &Ask, client: &mut dyn Client) -> Result<Option<Answer>, Wait> {
        let f = &ask.fields;
        Ok(Some(match ask.op.as_str() {
            "describe" => Answer::Ok(self.describe()),
            "case.begin" => {
                self.end(client);
                for (key, _) in f.get("host").as_map().into_iter().flatten() {
                    if !NEEDS.contains(&format!("host.{key}").as_str()) {
                        return Ok(Some(Answer::Unsupported(format!("host.{key}"))));
                    }
                }
                if f.get("net").as_map().is_some_and(|m| !m.is_empty()) {
                    return Ok(Some(Answer::Unsupported("host.net".to_owned())));
                }
                if !f.get("bindings").is_nil() {
                    return Ok(Some(Answer::Unsupported("host.bindings".to_owned())));
                }
                self.case = Some(Case {
                    host_budget: f.get("budget").as_str() == Some("host"),
                    ..Case::default()
                });
                Answer::done()
            }
            "plugin.load" => {
                let package = match fixture::package_of(f) {
                    Ok(p) => p,
                    Err(e) => return Ok(Some(failed(e))),
                };
                let id = package
                    .manifest()
                    .map(|m| m.id.to_string())
                    .unwrap_or_default();
                if self.plugin.is_none() {
                    self.plugin = Some(id.clone());
                }
                let Some(case) = self.case.as_mut() else {
                    return Ok(Some(failed("a plugin loaded before a case began")));
                };
                if case.started.is_some() {
                    // A plugin the player installs: loaded as it would be before, at the frame.
                    if let Some(h) = client.host() {
                        h.request_load(package);
                    }
                } else {
                    case.packages.push(package);
                }
                Answer::Ok(Value::map().with("id", id.as_str()))
            }
            "world.scripted" | "world.pregame" | "world.replay" | "world.live" => {
                Answer::Unsupported(ask.op.clone())
            }
            "advance" => {
                let Some(to) = f.get("to").as_f64() else {
                    return Ok(Some(failed("a malformed advance")));
                };
                if let Err(e) = self.made(client) {
                    return Ok(Some(failed(e)));
                }
                return Err(Wait::Until(to));
            }
            "input" => {
                if let Err(e) = self.made(client) {
                    return Ok(Some(failed(e)));
                }
                let step = f.get("step");
                let kind = step.get("kind").as_str().unwrap_or_default().to_owned();
                let own = self.plugin.clone().unwrap_or_default();
                let Some(host) = client.host() else {
                    return Ok(Some(failed("the case's host is gone")));
                };
                match fixture::take(host, &own, &kind, step.get("args")) {
                    // The chat bar's line is taken at the next frame, and a command it claims
                    // reaches its plugin in the frame after, as a player's does.
                    Ok(Taken::Say(line)) => {
                        client.say(&line);
                        return Err(Wait::Frames(2));
                    }
                    Ok(Taken::Done) => return Err(Wait::Frames(1)),
                    Err(StepError::Unsupported(what)) => Answer::Unsupported(what),
                    Err(StepError::Failed(why)) => failed(why),
                }
            }
            "server" => Answer::Unsupported(format!(
                "server.{}",
                f.get("step").get("kind").as_str().unwrap_or_default()
            )),
            "collect" => {
                if let Err(e) = self.made(client) {
                    return Ok(Some(failed(e)));
                }
                let plugin = f.get("plugin").as_str().unwrap_or_default();
                let Some(host) = client.host() else {
                    return Ok(Some(failed("the case's host is gone")));
                };
                self.notes.append(&mut host.take_notes());
                let moves = Value::List(
                    self.moves
                        .lines
                        .iter()
                        .map(|l| Value::from(l.as_str()))
                        .collect(),
                );
                Answer::Ok(Value::map().with(
                    "outcome",
                    fixture::outcome(host, plugin, &self.notes).with("moves", moves),
                ))
            }
            "case.end" => {
                self.end(client);
                Answer::done()
            }
            other => Answer::Unsupported(format!("the op {other}")),
        }))
    }

    /// The making-ready of the live world for the case begun, with the clear ground it asks for;
    /// or the answer that it is not to be.
    fn live_for(&self, f: &Value) -> Result<Live, Answer> {
        if !self.live_world {
            return Err(Answer::Unsupported("world.live".to_owned()));
        }
        if self.case.as_ref().is_none_or(|c| c.started.is_some()) {
            return Err(failed("a live world asked for outside a case's start"));
        }
        let ground = f.get("ground").as_f64().unwrap_or(30.0);
        Live::for_ground(ground)
            .ok_or_else(|| Answer::Unsupported(format!("world.live with {ground} metres clear")))
    }

    /// The case ended: its host taken out, its plugins with it.
    fn end(&mut self, client: &mut dyn Client) {
        if self.case.take().is_some_and(|c| c.started.is_some()) {
            client.uninstall();
        }
        self.notes.clear();
        self.plugin = None;
        self.moves = fixture::Moves::default();
    }

    /// What this host is and what its fixture can do.
    fn describe(&self) -> Value {
        let config = self.plugins.host_with_sound(self.sound).config().clone();
        let names = |l: &[&str]| Value::List(l.iter().map(|n| Value::from(*n)).collect());
        Value::map()
            .with("host", config.name.as_str())
            .with("version", env!("CARGO_PKG_VERSION"))
            .with(
                "api",
                format!("{}.{}", config.api.major, config.api.minor).as_str(),
            )
            .with("game", "dereth")
            .with(
                "profiles",
                names(&if self.live_world {
                    [PROFILES, LIVE_PROFILES].concat()
                } else {
                    PROFILES.to_vec()
                }),
            )
            .with(
                "capabilities",
                Value::List(
                    config
                        .capabilities
                        .iter()
                        .map(|c| Value::from(c.name()))
                        .collect(),
                ),
            )
            .with("extensions", Value::map())
            .with(
                "needs",
                names(&if self.live_world {
                    [NEEDS, LIVE_NEEDS].concat()
                } else {
                    NEEDS.to_vec()
                }),
            )
            .with("clock", "real")
    }
}

/// The desktop application as the fixture reaches it: its frame clock, its frame hook, its chat
/// bar, and for a live world, the character in the world and its own paths to undo what a case
/// left.
impl Client for crate::app::App {
    fn time(&self) -> f64 {
        self.clock().cur_time
    }

    fn install(&mut self, host: PluginHost) {
        let host = host.with_game_data(crate::plugins::game_data(self));
        self.install_frame_hook(Box::new(dereth_plugin_host::PluginHook { host }));
    }

    fn host(&mut self) -> Option<&mut PluginHost> {
        self.frame_hook_mut()
            .and_then(|h| {
                h.as_any_mut()
                    .downcast_mut::<dereth_plugin_host::PluginHook>()
            })
            .map(|h| &mut h.host)
    }

    fn uninstall(&mut self) {
        self.remove_frame_hook();
    }

    fn say(&mut self, line: &str) {
        self.submit_requests(vec![dereth_client_contract::UiRequest::ChatLine {
            text: line.to_owned(),
            window: 0,
        }]);
    }

    fn live_read(&self) -> live_world::Read {
        let world = &self.objects.world;
        let body = self
            .world
            .as_ref()
            .and_then(|w| w.character.as_ref())
            .map(dereth_client_runtime::character::Character::position);
        let options = &world.player_system.options;
        live_world::Read {
            in_world: body.is_some() && self.objects.player().is_some(),
            // In portal space until the world has faded back in: the tunnel holds the body still
            // until then, though the cells round it are in.
            portal_space: self.teleport.teleport_in_progress()
                || self.teleport.anim.teleport_in_progress,
            body,
            autorun: self.char_input.auto_run,
            stance: Some(world.combat.combat_mode.raw()),
            selected: world.selected.map(|s| s.0),
            open_vendor: world.shop.vendor_id.map(|v| v.0),
            options: Some((options.options, options.options2)),
            attacking: world.attack_in_progress,
            trade_open: world.trade.open || world.trade.partner.0 != 0,
            fellowship: world.fellowship.is_some(),
        }
    }

    fn carry_out(&mut self, what: Do) {
        use dereth_client_contract::UiRequest;
        use dereth_client_runtime::frame_hook::{NavKey, NavRequest};
        match what {
            Do::LetGo => {
                // A jump left charging is put down first, so letting go of it does not leap.
                let held = self.actions.steered_held().to_vec();
                let mut steer = vec![NavRequest::CancelJump];
                for key in [
                    NavKey::Forward,
                    NavKey::Backward,
                    NavKey::StrafeLeft,
                    NavKey::StrafeRight,
                    NavKey::TurnLeft,
                    NavKey::TurnRight,
                    NavKey::Walk,
                    NavKey::Jump,
                ] {
                    if held.contains(&key.action()) {
                        steer.push(NavRequest::Hold(key, false));
                    }
                }
                self.steer(&steer);
            }
            Do::RunLockOff => self.steer(&[NavRequest::Autorun(false)]),
            Do::StopAttack => self.submit_requests(vec![UiRequest::CombatAbortAttack]),
            Do::Peace => self.submit_requests(vec![UiRequest::SetCombatMode(live_world::PEACE)]),
            Do::Deselect => {
                self.submit_requests(vec![UiRequest::Select(dereth_primitives::ObjectId(0))])
            }
            Do::CloseVendor => self.submit_requests(vec![UiRequest::VendorClose]),
            Do::CloseTrade => self.submit_requests(vec![UiRequest::TradeClose]),
            Do::LeaveFellowship => {
                self.submit_requests(vec![UiRequest::FellowshipQuit { disband: false }]);
            }
            // The pages a case's plugins showed go with its host.
            Do::HidePanels => {}
            Do::SetOption { option, on } => {
                let Ok(ordinal) = usize::try_from(option) else {
                    return;
                };
                if let Some(o) = dereth_client_contract::PlayerOption::ALL
                    .into_iter()
                    .find(|o| dereth_client_runtime::hud::option_ordinal(*o) == ordinal)
                {
                    self.submit_requests(vec![UiRequest::SetPlayerOption(o, on)]);
                }
            }
            Do::Say(line) => self.say(&line),
            Do::FaceNorth => self.steer(&[NavRequest::Face(0.0)]),
        }
    }

    fn keep_steering(&mut self) {
        self.actions.keep_journal(true);
    }

    fn take_steering(&mut self) -> Vec<dereth_client_runtime::actions::Steering> {
        self.actions.take_journal()
    }

    fn let_go_camera(&mut self, action: dereth_client_runtime::actions::ActionId) {
        self.actions
            .inject(dereth_client_runtime::actions::Action::end(action));
    }
}
