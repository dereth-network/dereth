//! The headless client as a host started for conformance (`--conformance <endpoint file>`): it
//! listens for plugins as with `--plugin-listen`, and serves the conformance runner, which connects
//! as a plugin does with the mode `fixture`, its fixture (`docs/plugins/conformance.md`).
//!
//! Each case runs on a headless client of its own ([`Run`]), built once the case's plugins are
//! known and dropped when it ends, so nothing one case leaves reaches the next. It plays a case on
//! the host's frames alone, with the player's chat lines and their input on the plugins' windows
//! and the plugin bar, or in a recorded session it replays, entered as the case's character. A
//! scripted or a live world, a character list, a scripted server's steps, and a case's own HTTPS
//! answers or keys, are not this fixture's: it says so, and the runner leaves the case out for what
//! it lacks. Its clock is its own: frames step a fixed time each, as fast as they run, and a
//! recording's datagrams arrive at their recorded times on it.
//!
//! What it collects of a case comes from its plugin host's own record (its notes, its windows, its
//! bar), written as the plugin host writes it for every host's fixture.

use std::path::Path;
use std::time::Duration;

use dereth_client_sdk::plugin_api::{ApiVersion, Value};
use dereth_client_sdk::plugin_process::AttachPoint;
use dereth_client_sdk::plugin_remote::fixture::{Answer, Ask};
use dereth_client_sdk::plugins::fixture::{self, StepError, Taken};
use dereth_client_sdk::plugins::{Note, Package};

use crate::run::{Options, Run, RunError, HALF_STEP};

/// The profiles this host claims: those whose cases it can play, in part. Their cases in a world
/// it lacks, so neither passes whole.
pub const PROFILES: &[&str] = &["core", "ui"];

/// What its fixture can do, as a case's header names its needs.
pub const NEEDS: &[&str] = &[
    "world.replay",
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

/// How long one entry of a plugin may run in a case, in milliseconds, unless the case is about
/// the budget itself: far past what any test plugin's entry takes on a machine however loaded.
pub const UNHURRIED_BUDGET_MS: f64 = 10_000.0;

/// How long the runner is waited for once the client listens: a guard against a host left
/// running with no runner, not a limit a run meets.
pub const RUNNER_WAIT: Duration = Duration::from_secs(3600);

/// Listen as a host started for conformance, writing the endpoint file at `endpoint_file`, and
/// serve the first conformance runner that connects until it says goodbye. Each case's client is
/// built with `opts` (its data files and recordings).
///
/// # Errors
/// The endpoint file could not be written, no runner connected in time, or the connection broke.
pub fn serve(endpoint_file: &Path, opts: &Options) -> Result<(), String> {
    let point = AttachPoint::open_for_conformance("dereth-headless", endpoint_file)?;
    let mut link = point.accept_fixture(RUNNER_WAIT)?;
    // Welcomed: the endpoint file goes and the listener closes, so no other runner attaches.
    drop(point);
    let mut host = HeadlessFixture::new(opts.clone());
    let served =
        dereth_client_sdk::plugin_process::fixture::serve(&mut link, |ask| host.answer(&ask));
    host.end();
    served
}

/// A case begun: whether its plugins run at the host's own budget, and its plugins, until its
/// scenario builds its client.
#[derive(Debug, Default)]
struct Begun {
    host_budget: bool,
    packages: Vec<Package>,
}

/// The headless client as the runner's fixture.
pub struct HeadlessFixture {
    opts: Options,
    begun: Option<Begun>,
    run: Option<Run<'static>>,
    /// The client's frame clock when the case's plugins began to load: a case's steps' times count
    /// from it.
    entry: f64,
    /// In a recorded session, the recorded time the character entered the world at: the case's
    /// steps' times count from it instead.
    entered: Option<f64>,
    /// What the plugin host did with the case's plugins, in order.
    notes: Vec<Note>,
    /// The case's own plugin: the first loaded since it began.
    plugin: Option<String>,
}

impl std::fmt::Debug for HeadlessFixture {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("HeadlessFixture")
            .field("plugin", &self.plugin)
            .finish_non_exhaustive()
    }
}

fn failed(e: impl std::fmt::Display) -> Answer {
    Answer::Failed(e.to_string())
}

impl HeadlessFixture {
    /// The fixture, each case's client built with `opts`.
    #[must_use]
    pub fn new(opts: Options) -> Self {
        Self {
            opts,
            begun: None,
            run: None,
            entry: 0.0,
            entered: None,
            notes: Vec::new(),
            plugin: None,
        }
    }

    /// Answer one of the runner's requests.
    pub fn answer(&mut self, ask: &Ask) -> Answer {
        let f = &ask.fields;
        let done = |r: Result<(), RunError>| r.map_or_else(failed, |()| Answer::done());
        match ask.op.as_str() {
            "describe" => Answer::Ok(describe()),
            "case.begin" => self.begin(f),
            "plugin.load" => self.load(f),
            "world.replay" => match (f.get("session").as_str(), f.get("character").as_str()) {
                (Some(session), Some(character)) => done(self.replay(session, character)),
                // It enters the world only as a character it is told.
                (Some(_), None) => {
                    Answer::Unsupported("world.replay as its first character".to_owned())
                }
                (None, _) => failed("a malformed world.replay"),
            },
            "world.scripted" | "world.pregame" | "world.live" => {
                Answer::Unsupported(ask.op.clone())
            }
            "advance" => match f.get("to").as_f64() {
                Some(to) => done(self.advance(to)),
                None => failed("a malformed advance"),
            },
            "input" => self.input(f.get("step")),
            "server" => Answer::Unsupported(format!(
                "server.{}",
                f.get("step").get("kind").as_str().unwrap_or_default()
            )),
            "collect" => match self.collect(f.get("plugin").as_str().unwrap_or_default()) {
                Ok(outcome) => Answer::Ok(Value::map().with("outcome", outcome)),
                Err(e) => failed(e),
            },
            "case.end" => {
                self.end();
                Answer::done()
            }
            other => Answer::Unsupported(format!("the op {other}")),
        }
    }

    fn begin(&mut self, f: &Value) -> Answer {
        self.end();
        for (key, _) in f.get("host").as_map().into_iter().flatten() {
            if !NEEDS.contains(&format!("host.{key}").as_str()) {
                return Answer::Unsupported(format!("host.{key}"));
            }
        }
        if f.get("net").as_map().is_some_and(|m| !m.is_empty()) {
            return Answer::Unsupported("host.net".to_owned());
        }
        if !f.get("bindings").is_nil() {
            return Answer::Unsupported("host.bindings".to_owned());
        }
        self.begun = Some(Begun {
            host_budget: f.get("budget").as_str() == Some("host"),
            packages: Vec::new(),
        });
        Answer::done()
    }

    fn load(&mut self, f: &Value) -> Answer {
        let package = match fixture::package_of(f) {
            Ok(p) => p,
            Err(e) => return failed(e),
        };
        let id = package
            .manifest()
            .map(|m| m.id.to_string())
            .unwrap_or_default();
        if self.plugin.is_none() {
            self.plugin = Some(id.clone());
        }
        if let Some(run) = self.run.as_mut() {
            // A plugin the player installs in the world: loaded as it would be before it.
            run.plugin_host().request_load(package);
            if let Err(e) = run.frame() {
                return failed(e);
            }
        } else if let Some(b) = self.begun.as_mut() {
            b.packages.push(package);
        } else {
            return failed("no case begun");
        }
        Answer::Ok(Value::map().with("id", id.as_str()))
    }

    /// The case's client, built with its plugin host and its plugins loaded, the case's own first;
    /// its clock then is where a case with no world counts from.
    fn run(&mut self) -> Result<&mut Run<'static>, RunError> {
        if self.run.is_none() {
            let begun = self.begun.take().unwrap_or_default();
            let mut opts = self.opts.clone();
            opts.plugins.clear();
            opts.plugin_listen = None;
            opts.world = false;
            opts.plugin_call_budget_ms = (!begun.host_budget).then_some(UNHURRIED_BUDGET_MS);
            // The transcript of a script is no part of a case: the outcome is.
            let out: &'static mut std::io::Sink = Box::leak(Box::new(std::io::sink()));
            let mut run = Run::new(&opts, out)?;
            run.plugin_host().keep_notes();
            self.entry = run.frame_time();
            for p in begun.packages {
                run.plugin_host().request_load(p);
            }
            run.frame()?;
            self.run = Some(run);
        }
        Ok(self.run.as_mut().expect("built above"))
    }

    /// Log in to the recorded session `session` and enter the world as `character`, with the
    /// case's plugins loaded.
    fn replay(&mut self, session: &str, character: &str) -> Result<(), RunError> {
        let run = self.run()?;
        run.login(session, Some(character))?;
        self.entered = run.recorded_time();
        Ok(())
    }

    /// Run the client's frames until `to` seconds after its plugins began to load, or in a
    /// recorded session after its character entered the world, the recording playing meanwhile.
    fn advance(&mut self, to: f64) -> Result<(), RunError> {
        let entered = self.entered;
        let run = self.run()?;
        if let Some(entered) = entered {
            return run.replay_to(Some(entered + to)).map(drop);
        }
        let (run, entry) = (self.run.as_mut().expect("built above"), self.entry);
        // Half a frame's slack: a frame's time is a float, summed.
        while run.frame_time() - entry + HALF_STEP < to {
            run.frame()?;
        }
        Ok(())
    }

    fn input(&mut self, step: &Value) -> Answer {
        let kind = step.get("kind").as_str().unwrap_or_default().to_owned();
        let own = self.plugin.clone().unwrap_or_default();
        let run = match self.run() {
            Ok(r) => r,
            Err(e) => return failed(e),
        };
        let taken = fixture::take(run.plugin_host(), &own, &kind, step.get("args"));
        let r = match taken {
            // The chat bar's line is taken in its frame, and a command it claims reaches its
            // plugin in the frame after, as a player's does.
            Ok(Taken::Say(line)) => run.say(&line).and_then(|()| run.frame()),
            Ok(Taken::Done) => run.frame(),
            Err(StepError::Unsupported(what)) => return Answer::Unsupported(what),
            Err(StepError::Failed(why)) => return failed(why),
        };
        r.map_or_else(failed, |()| Answer::done())
    }

    /// What the case produced, as the runner reads it: its plugin's status and console, the host's
    /// record of the chat and of what it did with the plugins, and the plugins' windows, bar and
    /// drawing as it keeps them.
    fn collect(&mut self, plugin: &str) -> Result<Value, RunError> {
        self.run()?;
        let (run, notes) = (self.run.as_mut().expect("built above"), &mut self.notes);
        let host = run.plugin_host();
        notes.append(&mut host.take_notes());
        Ok(fixture::outcome(host, plugin, notes))
    }

    /// End the case: its client shut down, its plugins with it.
    pub fn end(&mut self) {
        if let Some(run) = self.run.take() {
            run.finish();
        }
        self.begun = None;
        self.entered = None;
        self.notes.clear();
        self.plugin = None;
    }
}

/// What this host is and what its fixture can do.
fn describe() -> Value {
    let config = crate::plugins::host_config(false);
    let names = |l: &[&str]| Value::List(l.iter().map(|n| Value::from(*n)).collect());
    let api: ApiVersion = config.api;
    Value::map()
        .with("host", "dereth-headless")
        .with("version", env!("CARGO_PKG_VERSION"))
        .with("api", format!("{}.{}", api.major, api.minor).as_str())
        .with("game", "dereth")
        .with("profiles", names(PROFILES))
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
        .with("needs", names(NEEDS))
        .with("clock", "virtual")
}
