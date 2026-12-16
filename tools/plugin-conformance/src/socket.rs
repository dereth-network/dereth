//! A host's fixture reached over the plugin connection: the runner is a plugin that connects of
//! its own accord, with the mode `fixture` (`docs/plugins/remote.md`, `docs/plugins/conformance.md`).
//!
//! The host listens as it does for any such plugin, and writes its endpoint file where only its
//! account can read it; the runner reads the file, connects, proves the token and says `hello`.
//! Only a host started for conformance welcomes it. Either the host is running already
//! ([`SocketFixture::attach`]), or the runner starts it ([`SocketFixture::start`]), handing it the
//! path of the endpoint file to write in its command line, where the command says `{endpoint}`.
//! Then the runner asks and the host answers, one frame each ([`Fixture`]'s ops).

use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use dereth_plugin_api::Value as Wire;
use dereth_plugin_process::fixture::Runner;
use dereth_plugin_remote::fixture::{Answer, Ask};
use serde_json::{json, Map, Value};

use crate::case::Step;
use crate::json::{description_of, from_wire, map_to_wire, outcome_of, step_json, to_wire};
use crate::outcome::Outcome;
use crate::run::{Begin, Description, Fixture, FixtureError};

/// What a host command says where the runner puts the path of the endpoint file the host writes.
pub const ENDPOINT_ARG: &str = "{endpoint}";

/// How long a host the runner started has to write its endpoint file and welcome the runner, and
/// to end once the runner said goodbye: a guard against a host that never does, far past what a
/// loaded machine takes, never what decides a run.
pub const START_WAIT: Duration = Duration::from_secs(120);

/// A host's fixture in a process of its own, as the runner reaches it.
#[derive(Debug)]
pub struct SocketFixture {
    runner: Runner,
    /// The host's process and the folder its endpoint file is in, where the runner started it.
    child: Option<(Child, PathBuf)>,
}

impl SocketFixture {
    /// Reach a host that is running already through its endpoint file.
    ///
    /// # Errors
    /// The file does not read, nothing answers at its endpoint, or the host refuses the runner.
    pub fn attach(endpoint_file: &Path) -> Result<Self, String> {
        Ok(Self {
            runner: Runner::attach(endpoint_file)?,
            child: None,
        })
    }

    /// Start the host `command` (its program, then its arguments, one of them [`ENDPOINT_ARG`]),
    /// and reach it through the endpoint file it writes: within `wait`, or failing once the host
    /// has ended.
    ///
    /// # Errors
    /// The command names no endpoint file, the host could not be started, ended first, or never
    /// welcomed the runner.
    pub fn start(command: &[String], wait: Duration) -> Result<Self, String> {
        if !command.iter().any(|a| a.contains(ENDPOINT_ARG)) {
            return Err(format!(
                "the host command names no {ENDPOINT_ARG}: the endpoint file it writes"
            ));
        }
        let dir = fresh_dir("plugin-conformance-host").map_err(|e| e.to_string())?;
        let file = dir.join("endpoint.json");
        let file_text = file.to_string_lossy().into_owned();
        let args: Vec<String> = command
            .iter()
            .map(|a| a.replace(ENDPOINT_ARG, &file_text))
            .collect();
        let (program, args) = args.split_first().ok_or("no host command")?;
        let mut child = Command::new(program)
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .spawn()
            .map_err(|e| format!("{program}: {e}"))?;
        let started = Instant::now();
        let runner = loop {
            // The host writes the file once it listens; until it reads whole, it is being written.
            if file.is_file() {
                if let Ok(r) = Runner::attach(&file) {
                    break Ok(r);
                }
            }
            match child.try_wait() {
                Ok(Some(status)) => {
                    break Err(format!("the host ended before welcoming: {status}"))
                }
                Ok(None) if started.elapsed() > wait => {
                    break Err("the host did not welcome the runner in time".to_owned())
                }
                Ok(None) => std::thread::sleep(Duration::from_millis(5)),
                Err(e) => break Err(e.to_string()),
            }
        };
        match runner {
            Ok(runner) => Ok(Self {
                runner,
                child: Some((child, dir)),
            }),
            Err(e) => {
                let _ = child.kill();
                let _ = child.wait();
                let _ = std::fs::remove_dir_all(dir);
                Err(e)
            }
        }
    }

    /// Stop waiting for an answer after `limit`, a guard against a host that hangs: never what
    /// decides a case.
    pub fn set_hang_limit(&mut self, limit: Option<Duration>) {
        self.runner.set_hang_limit(limit);
    }

    /// Ask the host `op` with `fields`, and read its answer: what an `ok` carried.
    fn ask(&mut self, op: &str, fields: Wire) -> Result<Wire, FixtureError> {
        match self.runner.ask(&Ask::new(op, fields)) {
            Ok(Answer::Ok(v)) => Ok(v),
            Ok(Answer::Unsupported(what)) => Err(FixtureError::Unsupported(what)),
            Ok(Answer::Failed(why)) => Err(FixtureError::Failed(why)),
            Err(e) => Err(FixtureError::Failed(e)),
        }
    }

    fn op(&mut self, op: &str, fields: &Value) -> Result<Wire, FixtureError> {
        self.ask(op, to_wire(fields))
    }
}

impl Drop for SocketFixture {
    fn drop(&mut self) {
        self.runner.bye();
        if let Some((mut child, dir)) = self.child.take() {
            let started = Instant::now();
            while matches!(child.try_wait(), Ok(None)) && started.elapsed() < START_WAIT {
                std::thread::sleep(Duration::from_millis(5));
            }
            let _ = child.kill();
            let _ = child.wait();
            let _ = std::fs::remove_dir_all(dir);
        }
    }
}

/// Every file under `dir`, by its path from there with `/` between folders.
fn files_under(dir: &Path) -> std::io::Result<Vec<(String, PathBuf)>> {
    let mut out = Vec::new();
    let mut dirs = vec![dir.to_path_buf()];
    while let Some(d) = dirs.pop() {
        for e in std::fs::read_dir(&d)? {
            let p = e?.path();
            if p.is_dir() {
                dirs.push(p);
            } else if let Ok(rel) = p.strip_prefix(dir) {
                out.push((rel.to_string_lossy().replace('\\', "/"), p));
            }
        }
    }
    out.sort();
    Ok(out)
}

impl Fixture for SocketFixture {
    fn describe(&mut self) -> Result<Description, FixtureError> {
        let a = self.op("describe", &json!({}))?;
        description_of(&from_wire(&a)).map_err(FixtureError::Failed)
    }

    fn begin(&mut self, b: &Begin<'_>) -> Result<(), FixtureError> {
        let net: std::collections::BTreeMap<String, Wire> = b
            .net
            .iter()
            .map(|(url, body)| (url.clone(), Wire::Bytes(body.clone())))
            .collect();
        let fields = map_to_wire(&Map::from_iter([
            ("case".to_owned(), Value::from(b.case)),
            ("budget".to_owned(), Value::from(b.budget.name())),
            ("host".to_owned(), Value::Object(b.host.clone())),
            (
                "bindings".to_owned(),
                b.bindings.cloned().map_or(Value::Null, Value::Object),
            ),
        ]))
        .with("net", Wire::Map(net));
        self.ask("case.begin", fields).map(drop)
    }

    fn load(&mut self, package: &Path) -> Result<String, FixtureError> {
        // The folder's name goes with its files: a script with no manifest is named by it.
        let name = package
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let mut files = std::collections::BTreeMap::new();
        for (rel, path) in files_under(package)
            .map_err(|e| FixtureError::Failed(format!("{}: {e}", package.display())))?
        {
            let bytes = std::fs::read(&path)
                .map_err(|e| FixtureError::Failed(format!("{}: {e}", path.display())))?;
            files.insert(rel, Wire::Bytes(bytes));
        }
        let fields = Wire::map()
            .with("name", name.as_str())
            .with("files", Wire::Map(files));
        let a = self.ask("plugin.load", fields)?;
        Ok(a.get("id").as_str().unwrap_or_default().to_owned())
    }

    fn scripted_world(&mut self, world: &Map<String, Value>) -> Result<(), FixtureError> {
        self.op("world.scripted", &json!({ "world": world }))
            .map(drop)
    }

    fn live_world(&mut self, ground: f64) -> Result<(), FixtureError> {
        self.op("world.live", &json!({ "ground": ground }))
            .map(drop)
    }

    fn pregame(
        &mut self,
        pregame: &Map<String, Value>,
        world: &Map<String, Value>,
    ) -> Result<(), FixtureError> {
        self.op(
            "world.pregame",
            &json!({ "pregame": pregame, "world": world }),
        )
        .map(drop)
    }

    fn replay(&mut self, session: &str, character: Option<&str>) -> Result<(), FixtureError> {
        self.op(
            "world.replay",
            &json!({ "session": session, "character": character }),
        )
        .map(drop)
    }

    fn advance(&mut self, to: f64) -> Result<(), FixtureError> {
        self.op("advance", &json!({ "to": to })).map(drop)
    }

    fn input(&mut self, step: &Step) -> Result<(), FixtureError> {
        self.op("input", &json!({ "step": step_json(step) }))
            .map(drop)
    }

    fn server(&mut self, step: &Step) -> Result<(), FixtureError> {
        self.op("server", &json!({ "step": step_json(step) }))
            .map(drop)
    }

    fn collect(&mut self, plugin: &str) -> Result<Outcome, FixtureError> {
        let a = self.op("collect", &json!({ "plugin": plugin }))?;
        outcome_of(&from_wire(a.get("outcome"))).map_err(FixtureError::Failed)
    }

    fn end(&mut self) {
        let _ = self.op("case.end", &json!({}));
    }
}

/// A new, empty folder of the system's temporary folder, named from `prefix`, this process and a
/// count: made here, never one that was there already, so what removes it later removes only
/// what this process made, whatever else runs beside it.
///
/// # Errors
/// No folder could be made.
pub fn fresh_dir(prefix: &str) -> std::io::Result<PathBuf> {
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(0);
    loop {
        let dir = std::env::temp_dir().join(format!(
            "{prefix}-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        match std::fs::create_dir(&dir) {
            Ok(()) => return Ok(dir),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(e),
        }
    }
}

/// A host started anew for each case (`--fresh-host`): nothing one case leaves in it reaches the
/// next. Each case's host is the runner's own child, as [`SocketFixture::start`] starts it, and
/// ends with the case.
#[derive(Debug)]
pub struct FreshHost {
    command: Vec<String>,
    hang: Option<Duration>,
    current: Option<SocketFixture>,
}

impl FreshHost {
    /// Start `command` for each case; `hang` guards each answer against a host that hangs.
    #[must_use]
    pub fn new(command: Vec<String>, hang: Option<Duration>) -> Self {
        Self {
            command,
            hang,
            current: None,
        }
    }

    fn started(&self) -> Result<SocketFixture, FixtureError> {
        let mut f = SocketFixture::start(&self.command, START_WAIT)
            .map_err(|e| FixtureError::Failed(format!("the host: {e}")))?;
        f.set_hang_limit(self.hang);
        Ok(f)
    }

    fn host(&mut self) -> Result<&mut SocketFixture, FixtureError> {
        self.current
            .as_mut()
            .ok_or_else(|| FixtureError::Failed("no case begun".to_owned()))
    }
}

impl Fixture for FreshHost {
    fn describe(&mut self) -> Result<Description, FixtureError> {
        self.started()?.describe()
    }

    fn begin(&mut self, b: &Begin<'_>) -> Result<(), FixtureError> {
        self.current = None;
        let mut f = self.started()?;
        f.begin(b)?;
        self.current = Some(f);
        Ok(())
    }

    fn load(&mut self, package: &Path) -> Result<String, FixtureError> {
        self.host()?.load(package)
    }

    fn scripted_world(&mut self, world: &Map<String, Value>) -> Result<(), FixtureError> {
        self.host()?.scripted_world(world)
    }

    fn live_world(&mut self, ground: f64) -> Result<(), FixtureError> {
        self.host()?.live_world(ground)
    }

    fn pregame(
        &mut self,
        pregame: &Map<String, Value>,
        world: &Map<String, Value>,
    ) -> Result<(), FixtureError> {
        self.host()?.pregame(pregame, world)
    }

    fn replay(&mut self, session: &str, character: Option<&str>) -> Result<(), FixtureError> {
        self.host()?.replay(session, character)
    }

    fn advance(&mut self, to: f64) -> Result<(), FixtureError> {
        self.host()?.advance(to)
    }

    fn input(&mut self, step: &Step) -> Result<(), FixtureError> {
        self.host()?.input(step)
    }

    fn server(&mut self, step: &Step) -> Result<(), FixtureError> {
        self.host()?.server(step)
    }

    fn collect(&mut self, plugin: &str) -> Result<Outcome, FixtureError> {
        self.host()?.collect(plugin)
    }

    fn end(&mut self) {
        if let Some(mut f) = self.current.take() {
            f.end();
        }
    }
}

/// Serve `fixture` on `link`, a runner's connection a host started for conformance took
/// (`dereth_plugin_process::AttachPoint::take_fixture`): answer each op until the runner says
/// goodbye or the connection closes. A package's files are written under a folder of the system's
/// temporary folder for the case, and removed with it; a panic in the fixture fails the op.
///
/// # Errors
/// The connection failed, or the runner broke the protocol.
pub fn serve(
    fixture: &mut dyn Fixture,
    link: &mut dereth_plugin_process::Connection,
) -> Result<(), String> {
    let mut packages = Packages::default();
    dereth_plugin_process::fixture::serve(link, |ask| match answer(fixture, &ask, &mut packages) {
        Ok(v) => Answer::Ok(v),
        Err(FixtureError::Unsupported(what)) => Answer::Unsupported(what),
        Err(FixtureError::Failed(why)) => Answer::Failed(why),
    })
}

/// The folders a case's packages are written to, removed when the case ends.
#[derive(Debug, Default)]
struct Packages {
    dirs: Vec<PathBuf>,
}

impl Packages {
    /// Write a package's files to a folder of its own, named as the runner's was.
    fn write(&mut self, fields: &Wire) -> Result<PathBuf, FixtureError> {
        use std::path::Component;
        let failed = |e: std::io::Error| FixtureError::Failed(format!("a package's files: {e}"));
        let dir = fresh_dir("plugin-conformance-package").map_err(failed)?;
        self.dirs.push(dir.clone());
        let name = fields
            .get("name")
            .as_str()
            .filter(|n| !n.is_empty())
            .unwrap_or("package");
        let one_name = |p: &Path| {
            p.components().count() > 0 && p.components().all(|c| matches!(c, Component::Normal(_)))
        };
        if !one_name(Path::new(name)) || Path::new(name).components().count() != 1 {
            return Err(FixtureError::Failed(format!("a package named {name:?}")));
        }
        let dir = dir.join(name);
        std::fs::create_dir_all(&dir).map_err(failed)?;
        for (rel, bytes) in fields.get("files").as_map().into_iter().flatten() {
            if !one_name(Path::new(rel)) {
                return Err(FixtureError::Failed(format!(
                    "a package's file outside its folder: {rel}"
                )));
            }
            let Wire::Bytes(bytes) = bytes else {
                return Err(FixtureError::Failed(format!(
                    "a package's file {rel} has no bytes"
                )));
            };
            let path = dir.join(rel);
            if let Some(parent) = path.parent() {
                std::fs::create_dir_all(parent).map_err(failed)?;
            }
            std::fs::write(&path, bytes).map_err(failed)?;
        }
        Ok(dir)
    }

    fn clear(&mut self) {
        for d in self.dirs.drain(..) {
            let _ = std::fs::remove_dir_all(d);
        }
    }
}

impl Drop for Packages {
    fn drop(&mut self) {
        self.clear();
    }
}

/// One op's answer.
fn answer(f: &mut dyn Fixture, ask: &Ask, packages: &mut Packages) -> Result<Wire, FixtureError> {
    let j = from_wire(&ask.fields);
    let bad = |what: &str| FixtureError::Failed(format!("a malformed {what}"));
    let map = |k: &str| {
        j.get(k)
            .and_then(Value::as_object)
            .cloned()
            .unwrap_or_default()
    };
    let step = |side| {
        crate::json::step_of(j.get("step").unwrap_or(&Value::Null), side).map_err(|_| bad("step"))
    };
    let done = |()| Wire::map();
    match ask.op.as_str() {
        "describe" => Ok(to_wire(&crate::json::description_json(&f.describe()?))),
        "case.begin" => {
            packages.clear();
            let case = j
                .get("case")
                .and_then(Value::as_str)
                .ok_or_else(|| bad("case.begin"))?;
            let budget = match j.get("budget").and_then(Value::as_str) {
                Some("host") => crate::case::Budget::Host,
                _ => crate::case::Budget::Unhurried,
            };
            let mut net = Vec::new();
            for (url, body) in ask.fields.get("net").as_map().into_iter().flatten() {
                let Wire::Bytes(body) = body else {
                    return Err(bad("net answer"));
                };
                net.push((url.clone(), body.clone()));
            }
            let host = map("host");
            let bindings = j.get("bindings").and_then(Value::as_object).cloned();
            f.begin(&Begin {
                case,
                budget,
                host: &host,
                net: &net,
                bindings: bindings.as_ref(),
            })
            .map(done)
        }
        "plugin.load" => {
            let dir = packages.write(&ask.fields)?;
            let id = f.load(&dir)?;
            Ok(Wire::map().with("id", id.as_str()))
        }
        "world.scripted" => f.scripted_world(&map("world")).map(done),
        "world.live" => {
            let ground = j
                .get("ground")
                .and_then(Value::as_f64)
                .ok_or_else(|| bad("world.live"))?;
            f.live_world(ground).map(done)
        }
        "world.pregame" => f.pregame(&map("pregame"), &map("world")).map(done),
        "world.replay" => {
            let session = j
                .get("session")
                .and_then(Value::as_str)
                .ok_or_else(|| bad("world.replay"))?;
            f.replay(session, j.get("character").and_then(Value::as_str))
                .map(done)
        }
        "advance" => {
            let to = j
                .get("to")
                .and_then(Value::as_f64)
                .ok_or_else(|| bad("advance"))?;
            f.advance(to).map(done)
        }
        "input" => f.input(&step(crate::case::Side::Player)?).map(done),
        "server" => f.server(&step(crate::case::Side::Server)?).map(done),
        "collect" => {
            let plugin = j.get("plugin").and_then(Value::as_str).unwrap_or_default();
            let outcome = crate::json::outcome_json(&f.collect(plugin)?);
            Ok(Wire::map().with("outcome", to_wire(&outcome)))
        }
        "case.end" => {
            f.end();
            packages.clear();
            Ok(Wire::map())
        }
        other => Err(FixtureError::Unsupported(format!("the op {other}"))),
    }
}
