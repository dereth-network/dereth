//! The conformance driver's plugins in processes of their own: the Python reference plugin, a
//! plugin in Rust on a thread of this process standing in for one, and the engine that starts
//! either in place of a case's Lua over the socket binding.

use std::rc::Rc;
use std::thread::JoinHandle;

use dereth_plugin_api::engine::ScriptEngine;
use dereth_plugin_api::{Manifest, Value};
use dereth_plugin_process::client::{self, Handler, Host};
use dereth_plugin_process::{Admits, Launcher, RemoteEngine, StandInLauncher, Started};

use crate::conformance::workspace_root;

/// The environment variable naming the Python to run the reference plugin with, as a command
/// (`py -3`), when the first of `python3`, `python` and `py -3` that is 3.11 or later is not the
/// one wanted.
pub const PYTHON_ENV: &str = "DERETH_TEST_PYTHON";

/// The Python reference plugin, relative to the workspace root.
pub const PYTHON_REFERENCE: &str = "dereth/testkit/tests/fixtures/remote-plugin/conformance.py";

/// A Python of 3.11 or later, as a command.
///
/// # Panics
/// None is found: the remote plugin cases need one.
#[must_use]
pub fn python() -> Vec<String> {
    let recent = |cmd: &[String]| {
        let (program, rest) = cmd.split_first()?;
        std::process::Command::new(program)
            .args(rest)
            .args([
                "-c",
                "import sys; sys.exit(0 if sys.version_info >= (3, 11) else 1)",
            ])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .ok()
            .filter(std::process::ExitStatus::success)
            .map(|_| cmd.to_vec())
    };
    let named: Option<Vec<String>> = std::env::var(PYTHON_ENV)
        .ok()
        .map(|v| v.split_whitespace().map(str::to_owned).collect());
    let candidates = named.into_iter().chain(
        [vec!["python3"], vec!["python"], vec!["py", "-3"]]
            .into_iter()
            .map(|c| c.into_iter().map(str::to_owned).collect()),
    );
    for c in candidates {
        if let Some(found) = recent(&c) {
            return found;
        }
    }
    panic!("the out-of-process plugin cases need Python 3.11 or later: python3, python or py -3, or the command {PYTHON_ENV} names");
}

/// The engine that runs every case's plugin as `launcher` starts it, over the socket binding.
#[must_use]
pub fn engine(launcher: Rc<dyn Launcher>) -> Box<dyn ScriptEngine> {
    let facts = dereth_headless::plugins::host_facts(&crate::plugins::conformance_config());
    Box::new(RemoteEngine::new(launcher, Admits::StandIn, facts))
}

/// The Python reference plugin, started for every case.
#[must_use]
pub fn python_reference() -> Rc<dyn Launcher> {
    let mut argv = python();
    // Isolated from the environment, and writing no compiled files beside the sources.
    argv.push("-I".into());
    argv.push("-B".into());
    argv.push(
        workspace_root()
            .join(PYTHON_REFERENCE)
            .display()
            .to_string(),
    );
    Rc::new(StandInLauncher { argv })
}

/// A plugin in Rust on a thread of this process, connecting as a process would.
#[derive(Debug)]
pub struct ThreadPlugin(Option<JoinHandle<Result<(), String>>>);

impl ThreadPlugin {
    /// Run `plugin` on a thread of its own.
    pub fn spawn(plugin: impl FnOnce() -> Result<(), String> + Send + 'static) -> Self {
        Self(Some(std::thread::spawn(plugin)))
    }
}

impl Started for ThreadPlugin {
    fn ended(&mut self) -> Option<String> {
        self.0
            .as_ref()
            .filter(|h| h.is_finished())
            .map(|_| "its thread ended".to_owned())
    }

    fn stop(&mut self) {
        if let Some(h) = self.0.take() {
            let _ = h.join();
        }
    }
}

/// Starts [`StandIn`] on a thread for every case.
#[derive(Debug, Default)]
pub struct RustStandIn;

impl Launcher for RustStandIn {
    fn start(
        &self,
        _manifest: &Manifest,
        _origin: &str,
        endpoint: &str,
        token: &str,
    ) -> Result<Box<dyn Started>, String> {
        let (endpoint, token) = (endpoint.to_owned(), token.to_owned());
        Ok(Box::new(ThreadPlugin::spawn(move || {
            client::serve(&endpoint, &token, |w| {
                Box::new(StandIn {
                    case: w.plugin.clone(),
                    frames: 0,
                    lines: 0,
                })
            })
            .map(|_| ())
        })))
    }
}

/// A value as Lua's `tostring` writes it.
#[must_use]
pub fn lua_text(v: &Value) -> String {
    match v {
        Value::Nil => "nil".into(),
        Value::Bool(b) => b.to_string(),
        Value::Int(i) => i.to_string(),
        Value::Str(s) => s.clone(),
        Value::Num(n) if n.fract() == 0.0 && n.abs() < 1e15 => format!("{n:.0}"),
        other => other.to_json(),
    }
}

fn print(host: &mut Host<'_>, parts: &[Value]) {
    let line: Vec<String> = parts.iter().map(lua_text).collect();
    host.print(&line.join("\t"));
}

fn call(host: &mut Host<'_>, op: &str, args: Value) -> Result<Value, String> {
    host.call(op, args).map_err(|f| f.text)
}

/// The four core cases a plugin in its own process plays, in Rust: each as the case's own Lua
/// does, chosen by the plugin id the welcome names.
#[derive(Debug)]
pub struct StandIn {
    case: String,
    /// The frames whose chat lines it has heard.
    frames: usize,
    lines: usize,
}

impl Handler for StandIn {
    fn entry(
        &mut self,
        host: &mut Host<'_>,
        event: Option<(&str, &Value)>,
    ) -> Result<Value, String> {
        let sub = |host: &mut Host<'_>, e: &str| {
            call(host, "events.subscribe", Value::map().with("event", e)).map(|_| ())
        };
        match (self.case.as_str(), event) {
            ("conformance.commands", None) => {
                call(
                    host,
                    "commands.add",
                    Value::map()
                        .with("verb", "conf")
                        .with("help", "conformance command"),
                )?;
                let t = host.call(
                    "commands.add",
                    Value::map().with("verb", "t").with("help", ""),
                );
                print(host, &["claim t".into(), t.is_ok().into()]);
            }
            ("conformance.commands", Some(("command", e))) => {
                let args = e.get("args").as_str().unwrap_or_default().to_owned();
                let words = e.get("words").as_list().map_or(0, <[Value]>::len);
                print(
                    host,
                    &[
                        "conf".into(),
                        args.as_str().into(),
                        Value::Int(words as i64),
                    ],
                );
                call(
                    host,
                    "chat.print",
                    Value::map().with("text", format!("conf answered {args}")),
                )?;
            }
            ("conformance.chatlines", None) => {
                sub(host, "chat.line")?;
                call(
                    host,
                    "chat.print",
                    Value::map()
                        .with("text", "chat-lines loaded")
                        .with("style", "system"),
                )?;
            }
            ("conformance.chatlines", Some(("chat.line", e))) => {
                if e.get("line").as_i64() == Some(0) {
                    self.frames += 1;
                }
                if self.frames == 1 {
                    let text = e.get("text").as_str().unwrap_or_default();
                    if text.contains("Welcome to Asheron's Call") {
                        print(
                            host,
                            &[
                                "welcome".into(),
                                e.get("kind").clone(),
                                e.get("type").clone(),
                            ],
                        );
                    }
                    return Ok(Value::Nil);
                }
                self.lines += 1;
                if self.lines <= 8 {
                    let parts = ["line", "kind", "type", "text"].map(|k| e.get(k).clone());
                    print(host, &parts);
                }
            }
            ("conformance.events", None) => {
                for e in [
                    "session.login",
                    "session.enter_world",
                    "character.xp",
                    "character.vital",
                    "world.selection_changed",
                ] {
                    sub(host, e)?;
                }
            }
            ("conformance.events", Some((name, e))) => {
                let parts: Vec<Value> = match name {
                    "session.login" => vec!["login".into(), e.get("character").clone()],
                    "session.enter_world" => vec!["enter_world".into()],
                    "character.xp" => {
                        vec!["xp".into(), e.get("total").clone(), e.get("gained").clone()]
                    }
                    "character.vital"
                        if e.get("vital").as_str() == Some("health")
                            || e.get("current") == e.get("max") =>
                    {
                        vec![
                            "vital".into(),
                            e.get("vital").clone(),
                            e.get("current").clone(),
                            e.get("max").clone(),
                        ]
                    }
                    "world.selection_changed" => {
                        vec!["selection".into(), (!e.get("id").is_nil()).into()]
                    }
                    _ => vec![],
                };
                if !parts.is_empty() {
                    print(host, &parts);
                }
            }
            ("conformance.store", None) => {
                sub(host, "session.login")?;
                let got = host.call(
                    "store.get",
                    Value::map().with("scope", "character").with("key", "x"),
                );
                print(host, &["before login".into(), got.is_ok().into()]);
            }
            ("conformance.store", Some(("session.login", _))) => {
                let key = |k: &str| Value::map().with("scope", "character").with("key", k);
                let visits = call(host, "store.get", key("visits"))?
                    .as_i64()
                    .unwrap_or(0)
                    + 1;
                call(host, "store.set", key("visits").with("data", visits))?;
                let list = Value::List(vec!["a".into(), "b".into(), Value::map().with("n", 3)]);
                call(host, "store.set", key("list").with("data", list))?;
                let l = call(host, "store.get", key("list"))?;
                let items = l.as_list().unwrap_or_default();
                let n = items.get(2).map(|m| m.get("n").clone()).unwrap_or_default();
                let visits = call(host, "store.get", key("visits"))?;
                print(
                    host,
                    &["visits".into(), visits, Value::Int(items.len() as i64), n],
                );
                // A function has no form in a frame: there is nothing to send, as the SDK of a
                // language that has functions refuses one before it is sent.
                print(host, &["function refused".into(), false.into()]);
            }
            (case, None) => return Err(format!("no case {case}")),
            _ => {}
        }
        Ok(Value::Nil)
    }
}
