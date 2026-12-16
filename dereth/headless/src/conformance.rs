//! The headless client as a host started for conformance (`--conformance <endpoint file>`): it
//! listens for plugins as with `--plugin-listen`, and serves the conformance runner, which connects
//! as a plugin does with the mode `fixture`, its fixture (`docs/plugins/conformance.md`).
//!
//! Each case runs on a headless client of its own ([`Run`]), built once the case's plugins are
//! known and dropped when it ends, so nothing one case leaves reaches the next. It plays a case on
//! the host's frames alone, with the player's chat lines and their input on the plugins' windows
//! and the plugin bar. A world (scripted, recorded, or a live one), a character list, a scripted
//! server's steps, and a case's own HTTPS answers or keys, are not this fixture's: it says so, and
//! the runner leaves the case out for what it lacks. Its clock is its own: frames step a fixed time
//! each, as fast as they run.
//!
//! What it collects of a case comes from its plugin host's own record (its notes, its windows, its
//! bar), written as the plugin host writes it for every host's fixture.

use std::path::Path;
use std::time::Duration;

use dereth_client_sdk::plugin_api::{ApiVersion, Value};
use dereth_client_sdk::plugin_process::{fixture, AttachPoint};
use dereth_client_sdk::plugin_remote::fixture::{Answer, Ask};
use dereth_client_sdk::plugins::{Note, Package, UiInput};

use crate::run::{Options, Run, RunError, HALF_STEP};

/// The profiles this host claims: those whose cases it can play, in part. Their cases in a world
/// it lacks, so neither passes whole.
pub const PROFILES: &[&str] = &["core", "ui"];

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
    let served = fixture::serve(&mut link, |ask| host.answer(&ask));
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
            "world.scripted" | "world.pregame" | "world.replay" | "world.live" => {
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
        let name = f.get("name").as_str().unwrap_or("package");
        let files = f
            .get("files")
            .as_map()
            .into_iter()
            .flatten()
            .filter_map(|(path, bytes)| match bytes {
                Value::Bytes(b) => Some((path.clone(), b.clone())),
                _ => None,
            })
            .collect();
        let package = Package {
            origin: format!("conformance/{name}"),
            files,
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

    /// Run the client's frames until `to` seconds after its plugins began to load.
    fn advance(&mut self, to: f64) -> Result<(), RunError> {
        self.run()?;
        let (run, entry) = (self.run.as_mut().expect("built above"), self.entry);
        // Half a frame's slack: a frame's time is a float, summed.
        while run.frame_time() - entry + HALF_STEP < to {
            run.frame()?;
        }
        Ok(())
    }

    fn input(&mut self, step: &Value) -> Answer {
        let kind = step.get("kind").as_str().unwrap_or_default().to_owned();
        let args = step.get("args").clone();
        let own = self.plugin.clone().unwrap_or_default();
        // `plugin/window.node` names another owner's window (the host's own, `dereth.plugins`).
        let node_of = |v: &Value| -> Option<(String, String, String)> {
            let path = v.as_str()?;
            let (plugin, rest) = path.split_once('/').unwrap_or((own.as_str(), path));
            let (window, node) = rest.split_once('.')?;
            Some((plugin.to_owned(), window.to_owned(), node.to_owned()))
        };
        let run = match self.run() {
            Ok(r) => r,
            Err(e) => return failed(e),
        };
        let r: Result<(), String> = match kind.as_str() {
            // The chat bar's line is taken in its frame, and a command it claims reaches its plugin
            // in the frame after, as a player's does.
            "say" => run
                .say(args.get("say").as_str().unwrap_or_default())
                .and_then(|()| run.frame())
                .map_err(|e| e.to_string()),
            "click" | "set" | "choose" => {
                let Some((p, w, node)) = node_of(args.get(kind.as_str())) else {
                    return failed(format!("a {kind} names window.node"));
                };
                let input = match kind.as_str() {
                    "click" => UiInput::Click { node },
                    "set" => UiInput::Change {
                        node,
                        value: args.get("value").clone(),
                    },
                    _ => UiInput::Select {
                        node,
                        rows: args
                            .get("rows")
                            .as_list()
                            .unwrap_or_default()
                            .iter()
                            .filter_map(Value::as_i64)
                            .collect(),
                        column: None,
                    },
                };
                run.plugin_host()
                    .ui_input(&p, &w, input)
                    .and_then(|()| run.frame().map_err(|e| e.to_string()))
            }
            "resize" => {
                let window = args.get("resize").as_str().unwrap_or_default().to_owned();
                let n = |k: &str| args.get(k).as_i64().unwrap_or_default();
                let input = UiInput::Resize {
                    width: n("width"),
                    height: n("height"),
                };
                run.plugin_host()
                    .ui_input(&own, &window, input)
                    .and_then(|()| run.frame().map_err(|e| e.to_string()))
            }
            "minimize" => {
                let window = args.get("minimize").as_str().unwrap_or_default().to_owned();
                let host = run.plugin_host();
                let rolled_up = host.window(&own, &window).is_some_and(|w| w.minimized);
                let input = if rolled_up {
                    UiInput::Restore
                } else {
                    UiInput::Minimize
                };
                host.ui_input(&own, &window, input)
                    .and_then(|()| run.frame().map_err(|e| e.to_string()))
            }
            "hotkey" => {
                let node = args.get("hotkey").as_str().unwrap_or_default().to_owned();
                run.plugin_host()
                    .press_hotkey(&own, &node)
                    .and_then(|()| run.frame().map_err(|e| e.to_string()))
            }
            "bar" => {
                let plugin = args.get("bar").as_str().unwrap_or_default().to_owned();
                run.plugin_host()
                    .toggle_window(&plugin)
                    .and_then(|()| run.frame().map_err(|e| e.to_string()))
            }
            "unload" => {
                let plugin = args.get("unload").as_str().unwrap_or_default().to_owned();
                run.plugin_host().request_unload(&plugin);
                run.frame().map_err(|e| e.to_string())
            }
            other => return Answer::Unsupported(format!("input.{other}")),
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
        let status = host
            .plugins()
            .into_iter()
            .find(|p| p.id == plugin)
            .map_or_else(|| "absent".to_owned(), |p| p.status);
        let lines = |l: Vec<String>| Value::List(l.into_iter().map(Value::Str).collect());
        let printed = notes
            .iter()
            .filter_map(Note::printed)
            .map(|(by, text)| {
                Value::map()
                    .with("by", by.unwrap_or("host"))
                    .with("text", text)
            })
            .collect();
        let events = notes
            .iter()
            .filter_map(Note::event)
            .map(|(kind, plugin, detail)| {
                let e = Value::map().with("kind", kind).with("plugin", plugin);
                match detail {
                    Some(d) => e.with("detail", d.as_str()),
                    None => e,
                }
            })
            .collect();
        Ok(Value::map()
            .with("status", status.as_str())
            .with("console", lines(host.console(plugin).unwrap_or_default()))
            .with("printed", Value::List(printed))
            .with("events", Value::List(events))
            .with("bar", lines(host.bar_lines()))
            .with("copied", lines(host.take_immediate_copies()))
            .with("overlays", host.overlays_text().as_str())
            .with("ui", host.windows_text().as_str())
            .with("layout", host.layout_text().as_str())
            .with("immediate", host.immediate_dump().as_str()))
    }

    /// End the case: its client shut down, its plugins with it.
    pub fn end(&mut self) {
        if let Some(run) = self.run.take() {
            run.finish();
        }
        self.begun = None;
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
