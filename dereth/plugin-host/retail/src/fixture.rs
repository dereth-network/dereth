//! The conformance fixture's connection: the host, started for conformance, listens as for a
//! plugin that connects of its own accord and writes its endpoint file where only the player's
//! account can read it; the conformance runner reads the file, connects and says `hello` with the
//! mode `fixture` (`docs/plugins/conformance.md`). Then the runner asks, one frame each, and the
//! host answers ([`serve`]).
//!
//! Each request becomes an [`Op`] the client's frames carry out ([`crate::conformance`]): it is
//! handed to the frame and its [`Answer`] waited for, so this side never touches the client or the
//! plugin host. A case's scripted world, character list or recording, a scripted server's step and
//! the client's keys are not this host's: they are answered `unsupported`, naming what it lacks. A
//! step of the player's is read against the case's own plugin, the first loaded since it began.

use std::path::{Component, Path};
use std::sync::mpsc::{channel, Sender};
use std::time::Duration;

use dereth_client_sdk::plugin_api::Value;
use dereth_client_sdk::plugin_process::{fixture, AttachPoint};
use dereth_client_sdk::plugin_remote::fixture::{Answer as Reply, Ask};
use serde_json::{Map, Value as Json};

use crate::conformance::{Answer, CaseConfig, FixtureError, Input, Op, Request, Step};

/// How long the runner is waited for once the host listens: a guard against a host left running
/// with no runner, not a limit a run meets.
pub const RUNNER_WAIT: Duration = Duration::from_secs(3600);

/// Listen as the host `host` started for conformance, writing the endpoint file at
/// `endpoint_file`, and serve the first runner that connects until it says goodbye: each request
/// to the client's frames through `to_frame`.
///
/// # Errors
/// The file could not be written, no runner connected in time, or the connection broke.
pub fn serve(endpoint_file: &Path, host: &str, to_frame: &Sender<Request>) -> Result<(), String> {
    let point = AttachPoint::open_for_conformance(host, endpoint_file)?;
    let mut link = point.accept_fixture(RUNNER_WAIT)?;
    // Welcomed: the endpoint file goes and the listener closes, so no other runner attaches.
    drop(point);
    let mut session = Session::default();
    fixture::serve(&mut link, |ask| match session.answer(&ask, to_frame) {
        Ok(v) => Reply::Ok(v),
        Err(FixtureError::Unsupported(what)) => Reply::Unsupported(what),
        Err(FixtureError::Failed(why)) => Reply::Failed(why),
    })
}

/// What one runner's requests keep between them: the case's own plugin, the first loaded since
/// the case began.
#[derive(Debug, Default)]
pub struct Session {
    plugin: String,
}

/// `op` carried out by the client's frames, its answer waited for.
fn ask(to_frame: &Sender<Request>, op: Op) -> Result<Answer, FixtureError> {
    let (tx, rx) = channel();
    let stopped = || FixtureError::Failed("the client's frames have stopped".to_owned());
    to_frame.send((op, tx)).map_err(|_| stopped())?;
    match rx.recv().map_err(|_| stopped())? {
        Answer::Failed(e) => Err(e),
        a => Ok(a),
    }
}

fn unsupported(need: &str) -> FixtureError {
    FixtureError::Unsupported(need.to_owned())
}

fn malformed(what: &str) -> FixtureError {
    FixtureError::Failed(format!("a malformed {what}"))
}

/// A field of a request as JSON, as the frame reads a case's parts.
fn json_of(v: &Value) -> Json {
    serde_json::from_str(&v.to_json()).unwrap_or(Json::Null)
}

/// A JSON object of a request's, or an empty one.
fn object(v: &Value) -> Map<String, Json> {
    match json_of(v) {
        Json::Object(m) => m,
        _ => Map::new(),
    }
}

impl Session {
    /// The answer to one of the runner's requests: what an `ok` carries, or why not.
    ///
    /// # Errors
    /// What the host lacks for it, or why it failed.
    pub fn answer(
        &mut self,
        request: &Ask,
        to_frame: &Sender<Request>,
    ) -> Result<Value, FixtureError> {
        let f = &request.fields;
        let done = |op| ask(to_frame, op).map(|_| Value::map());
        match request.op.as_str() {
            "describe" => match ask(to_frame, Op::Describe)? {
                Answer::Described(d) => Ok(crate::conformance::value_of(&d.json())),
                other => Err(FixtureError::Failed(format!("describe answered {other:?}"))),
            },
            "case.begin" => {
                let case = f
                    .get("case")
                    .as_str()
                    .ok_or_else(|| malformed("case.begin"))?;
                if !f.get("bindings").is_nil() {
                    return Err(unsupported("host.bindings"));
                }
                let mut net = Vec::new();
                for (url, body) in f.get("net").as_map().into_iter().flatten() {
                    let Value::Bytes(body) = body else {
                        return Err(malformed("case.begin's net"));
                    };
                    net.push((url.clone(), body.clone()));
                }
                self.plugin.clear();
                done(Op::Begin(CaseConfig {
                    case: case.to_owned(),
                    host_budget: f.get("budget").as_str() == Some("host"),
                    host: object(f.get("host")),
                    net,
                }))
            }
            "plugin.load" => {
                let package = package_of(f)?;
                let id = match ask(to_frame, Op::Load(package))? {
                    Answer::Loaded(id) => id,
                    other => return Err(FixtureError::Failed(format!("load answered {other:?}"))),
                };
                if self.plugin.is_empty() {
                    self.plugin.clone_from(&id);
                }
                Ok(Value::map().with("id", id.as_str()))
            }
            "world.scripted" | "world.pregame" | "world.replay" => Err(unsupported(&request.op)),
            "world.live" => {
                let ground = f
                    .get("ground")
                    .as_f64()
                    .ok_or_else(|| malformed("world.live"))?;
                done(Op::Live(ground))
            }
            "advance" => {
                let to = f.get("to").as_f64().ok_or_else(|| malformed("advance"))?;
                done(Op::Advance(to))
            }
            "input" => {
                let step = step_of(f.get("step"))?;
                match Input::of(&step, &self.plugin) {
                    Some(input) => done(Op::Input(input)),
                    None => Err(unsupported(&format!("input.{}", step.kind))),
                }
            }
            "server" => Err(unsupported(&format!(
                "server.{}",
                step_of(f.get("step"))?.kind
            ))),
            "collect" => {
                let plugin = f.get("plugin").as_str().unwrap_or_default();
                match ask(to_frame, Op::Collect(plugin.to_owned()))? {
                    Answer::Collected(o) => {
                        Ok(Value::map().with("outcome", crate::conformance::value_of(&o.json())))
                    }
                    other => Err(FixtureError::Failed(format!("collect answered {other:?}"))),
                }
            }
            "case.end" => {
                self.plugin.clear();
                done(Op::End)
            }
            other => Err(unsupported(&format!("the op {other}"))),
        }
    }
}

/// A step as a request carries it: `{ after, kind, args }`.
fn step_of(v: &Value) -> Result<Step, FixtureError> {
    Ok(Step {
        kind: v
            .get("kind")
            .as_str()
            .ok_or_else(|| malformed("step"))?
            .to_owned(),
        args: object(v.get("args")),
    })
}

/// The package a `plugin.load` carries: named by its folder's name (a single name, which names a
/// script with no manifest), each file at its path inside it, its bytes.
fn package_of(f: &Value) -> Result<dereth_client_sdk::plugins::Package, FixtureError> {
    let name = f
        .get("name")
        .as_str()
        .filter(|n| !n.is_empty())
        .unwrap_or("package");
    let single = |p: &Path| {
        p.components().count() >= 1 && p.components().all(|c| matches!(c, Component::Normal(_)))
    };
    if Path::new(name).components().count() != 1 || !single(Path::new(name)) {
        return Err(FixtureError::Failed(format!("a package named {name:?}")));
    }
    let mut files = std::collections::BTreeMap::new();
    for (rel, bytes) in f.get("files").as_map().into_iter().flatten() {
        if rel.contains('\\') || !single(Path::new(rel)) {
            return Err(FixtureError::Failed(format!(
                "a package's file outside its folder: {rel}"
            )));
        }
        let Value::Bytes(bytes) = bytes else {
            return Err(malformed("plugin.load's file"));
        };
        files.insert(rel.clone(), bytes.clone());
    }
    Ok(dereth_client_sdk::plugins::Package {
        origin: name.to_owned(),
        files,
    })
}
