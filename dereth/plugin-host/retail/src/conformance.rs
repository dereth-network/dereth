//! The plugin API's conformance fixture, for a host started for it: the conformance runner asks
//! over the plugin connection ([`crate::fixture`], on a thread of its own), and the client's frames
//! carry each request out.
//!
//! - The connection's side turns each of the runner's requests into an [`Op`], hands it to the
//!   frame as a [`Request`] and waits for its [`Answer`]. It never touches the client or the plugin
//!   host.
//! - The frame ([`crate::hooks`]) takes the requests one at a time, never blocking: a case's
//!   plugin host made anew with the case's configuration ([`CaseConfig`]), its packages, the time
//!   it runs to on the frame clock, the player's steps, and what came out ([`Outcome`]).
//!
//! A case with no world runs on the host's frames alone, the client standing at the character
//! screen or in the world. A case in any world runs in the live one ([`Live`]): the character in
//! the world, made ready before the case at a clear spot ([`SPOTS`]) the host reaches by its
//! server's own admin command, and what the host carried out of the plugins' movements kept for
//! its outcome ([`Moves`]). A case's scripted world, scripted character list or replay, and its
//! scripted server's steps, are not this host's: a real client on a real server has none of them,
//! and says so ([`FixtureError::Unsupported`]).

use std::cell::Cell;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;
use std::sync::mpsc::Sender;

use dereth_client_sdk::plugin_api::{ApiVersion, AutoDomain, DomainRule, HostCapability, Value};
use dereth_client_sdk::plugins::gamedata::{NoGameData, PluginGameData, Read};
use dereth_client_sdk::plugins::{HostConfig, Package, PluginHost, UiInput};
use dereth_client_sdk::primitives::Position;
use dereth_client_sdk::runtime::frame_hook::{CameraKey, NavKey};
use serde_json::{json, Map, Value as Json};

use crate::actions::Out;

/// The profiles this host claims: those its live runs pass, with what its fixture lacks
/// (`conformance-claims.toml`).
pub const PROFILES: &[&str] = &["core", "ui", "nav", "automation", "overlay"];

/// What this fixture can do, as a case's header names it: the player's steps it takes on the
/// plugins' own windows, in the chat and by the client's own movement keys, each key of a case's
/// host it configures, a case's HTTPS answers (from the case itself, never the network), the live
/// world, and the movements it carried out and the plugins' markers as it lists them. Not a data
/// folder: the host keeps none for its plugins. Nor a record of the game's data still being read
/// for a case's frames of asking: on the client's own clock, reading its own data files, a record
/// is not pending for exactly the frames a case counts.
pub const NEEDS: &[&str] = &[
    "host.net",
    "world.live",
    "outcome.moves",
    "outcome.overlays",
    "input.say",
    "input.player_moves",
    "input.pointer",
    "input.press",
    "input.key",
    "input.type",
    "input.paste",
    "input.click",
    "input.set",
    "input.bar",
    "input.resize",
    "input.minimize",
    "input.hotkey",
    "input.unload",
    "host.api",
    "host.later",
    "host.policy",
    "host.policy_document",
    "host.store_quota",
    "host.also",
];

/// An entry's time budget at the host's own time is the plugin host's; every other case runs
/// unhurried, at this many milliseconds an entry.
pub const UNHURRIED_BUDGET_MS: f64 = crate::hooks::UNHURRIED_BUDGET_MS;

/// A case's host, as its start gives it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct CaseConfig {
    /// The case, `profile/name`.
    pub case: String,
    /// Its plugins run at the host's own time budget.
    pub host_budget: bool,
    /// Its `[host]` table.
    pub host: Map<String, Json>,
    /// Its HTTPS answers: each URL and the body it is answered with.
    pub net: Vec<(String, Vec<u8>)>,
}

impl CaseConfig {
    /// `base` (the host's own configuration) as the case configures it.
    ///
    /// # Errors
    /// A key of the case's host this host cannot read.
    pub fn configure(&self, base: &mut HostConfig) -> Result<(), String> {
        let h = &self.host;
        if !self.host_budget {
            base.limits.call_budget_ms = UNHURRIED_BUDGET_MS;
        }
        if let Some(q) = h.get("store_quota").and_then(Json::as_u64) {
            base.store_quota = usize::try_from(q).unwrap_or(usize::MAX);
        }
        for (name, v) in h
            .get("later")
            .and_then(Json::as_object)
            .into_iter()
            .flatten()
        {
            let v = v
                .as_str()
                .and_then(ApiVersion::parse)
                .ok_or(format!("[host] later {name:?}"))?;
            base.later.insert(name.clone(), v);
        }
        if let Some(api) = h.get("api").and_then(Json::as_str) {
            base.api = ApiVersion::parse(api).ok_or(format!("[host] api {api:?}"))?;
        }
        for (d, r) in h
            .get("policy")
            .and_then(Json::as_object)
            .into_iter()
            .flatten()
        {
            let domain = AutoDomain::parse(d).ok_or(format!("[host] policy: no domain {d}"))?;
            let rule = r
                .as_str()
                .and_then(DomainRule::parse)
                .ok_or(format!("[host] policy: no rule {r}"))?;
            base.policy.automation.insert(domain, rule);
        }
        Ok(())
    }

    /// The case's plugin host, made: its world's published policy, its HTTPS answered from the
    /// case's own answers alone (a request for any other URL fails, and none reaches the
    /// network), and a record kept of what it does with its plugins.
    ///
    /// # Errors
    /// The case's policy document does not read.
    pub fn shape(&self, host: PluginHost) -> Result<PluginHost, String> {
        let mut net = dereth_client_sdk::plugins::TableNet::default();
        for (url, body) in &self.net {
            net.answers.insert(
                url.clone(),
                dereth_client_sdk::plugins::HttpResponse {
                    status: 200,
                    content_type: None,
                    body: body.clone(),
                },
            );
        }
        let mut host = host.with_net(Box::new(net));
        if let Some(doc) = self.host.get("policy_document").and_then(Json::as_str) {
            let policy = dereth_client_sdk::plugins::policy_doc::parse(doc)
                .map_err(|e| format!("[host] policy_document: {e}"))?;
            host.set_world_policy(policy);
        }
        host.keep_notes();
        Ok(host)
    }
}

impl CaseConfig {
    /// The game's data the case's host reads: `live`, the client's own where its data files were
    /// read, else none; with the case's `data_pending`, its one record still being read from the
    /// frame it is first asked for and the frames after, to the count it gives, on the case's
    /// frame count `frame`.
    ///
    /// # Errors
    /// The case's `data_pending` names no landblock or cell, or no frames.
    pub fn game_data(
        &self,
        live: Option<Box<dyn PluginGameData>>,
        frame: Rc<Cell<u32>>,
    ) -> Result<CaseData, String> {
        let pending = match self.host.get("data_pending") {
            None => None,
            Some(p) => {
                let id = |k: &str| {
                    p.get(k)
                        .and_then(Json::as_u64)
                        .and_then(|v| u32::try_from(v).ok())
                };
                let record = match (id("landblock"), id("cell")) {
                    (Some(lb), None) => (lb << 16) | 0xFFFF,
                    (None, Some(cell)) => cell,
                    _ => return Err("[host] data_pending names a landblock or a cell".to_owned()),
                };
                let frames = id("frames").ok_or("[host] data_pending's frames")?;
                Some((record, frames))
            }
        };
        Ok(CaseData {
            inner: live.unwrap_or_else(|| Box::new(NoGameData)),
            pending,
            frame,
            first: Cell::new(None),
        })
    }
}

/// The game's data a case's host reads ([`CaseConfig::game_data`]).
#[derive(Debug)]
pub struct CaseData {
    inner: Box<dyn PluginGameData>,
    /// The record still being read, and for how many frames of asking.
    pending: Option<(u32, u32)>,
    /// The case's frames so far, and the frame the record was first asked at.
    frame: Rc<Cell<u32>>,
    first: Cell<Option<u32>>,
}

impl PluginGameData for CaseData {
    fn read_cell(&self, id: u32) -> Option<Vec<u8>> {
        self.inner.read_cell(id)
    }

    fn read_portal(&self, id: u32) -> Option<Vec<u8>> {
        self.inner.read_portal(id)
    }

    fn cell_now(&self, id: u32, now: f64) -> Read {
        if let Some((_, frames)) = self.pending.filter(|(r, _)| *r == id) {
            let at = self.frame.get();
            let first = self.first.get().unwrap_or(at);
            self.first.set(Some(first));
            if at.saturating_sub(first) < frames {
                return Read::Pending;
            }
        }
        self.inner.cell_now(id, now)
    }

    fn portal_now(&self, id: u32, now: f64) -> Read {
        self.inner.portal_now(id, now)
    }
}

/// The player's own movement a case's `player_moves` step makes: the stop key pressed, through the
/// client's own handler of the movement keys, as the player's key reaches it. As the key does, it
/// ends the run lock and stops the character where it is, and it leaves nothing held down.
pub const PLAYER_MOVES_KEY: u32 = dereth_client_sdk::contract::actions::movement::STOP_MOVING.0;

/// Why the fixture did not do what the runner asked: it is not something this host does (the
/// case is left out, naming the need), or it failed (the case is an error).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FixtureError {
    Unsupported(String),
    Failed(String),
}

/// A step of a case's, as the runner sends it: its kind and its arguments.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Step {
    pub kind: String,
    pub args: Map<String, Json>,
}

/// The host as it describes itself to the runner.
#[derive(Debug, Clone, PartialEq)]
pub struct Description {
    pub host: String,
    pub version: String,
    /// The API version it implements, as `"0.16"`.
    pub api: String,
    pub profiles: Vec<String>,
    /// The capabilities it offers, by name.
    pub capabilities: Vec<String>,
    /// The extensions it offers, each with its version.
    pub extensions: BTreeMap<String, u32>,
    /// What its fixture can do, as a case's header names its needs.
    pub needs: Vec<String>,
}

impl Description {
    /// As the fixture's `describe` answers it: this host's game is `dereth`, and its frames run on
    /// the client's own clock (`real`), so an advance waits for the time to pass.
    #[must_use]
    pub fn json(&self) -> Json {
        json!({
            "host": self.host,
            "version": self.version,
            "api": self.api,
            "game": "dereth",
            "profiles": self.profiles,
            "capabilities": self.capabilities,
            "extensions": self.extensions,
            "needs": self.needs,
            "clock": "real",
        })
    }
}

/// The host as it describes itself to the runner, from its own configuration; the player's own
/// movement (`input.player_moves`) only where the client's handler of the movement keys was
/// hooked (`player_moves`).
#[must_use]
pub fn describe(config: &HostConfig, player_moves: bool) -> Description {
    Description {
        host: config.name.clone(),
        version: config.version.clone(),
        api: config.api.to_string(),
        profiles: PROFILES.iter().map(|p| (*p).to_owned()).collect(),
        capabilities: config
            .capabilities
            .iter()
            .map(|c: &HostCapability| c.name().to_owned())
            .collect(),
        extensions: BTreeMap::new(),
        needs: NEEDS
            .iter()
            .filter(|&&n| player_moves || n != "input.player_moves")
            .map(|n| (*n).to_owned())
            .collect(),
    }
}

/// What a case produced, as far as this host records it: its plugin's status and console, the
/// lines printed to the chat and the events, its windows, their layout and the bar, the
/// movements the host carried out, and the plugins' markers.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Outcome {
    /// `running`, `faulted`, `suspended`, or `absent` where the plugin is not loaded.
    pub status: String,
    pub console: Vec<String>,
    /// Each line printed to the chat, in order: by a plugin (its id), or by the host (`None`).
    pub printed: Vec<(Option<String>, String)>,
    /// What the host did with the plugins, in order: the event's name as the conformance page
    /// writes it, the plugin, and what more it says.
    pub events: Vec<(&'static str, String, Option<String>)>,
    pub moves: Vec<String>,
    pub bar: Vec<String>,
    /// The plugins' markers as the host lists them, one a line.
    pub overlays: String,
    pub ui: String,
    pub layout: String,
    /// The plugins' windows of their own drawing as the host keeps them.
    pub immediate: String,
    /// What the plugins' windows copied to the clipboard, in order.
    pub copied: Vec<String>,
}

impl Outcome {
    /// As the fixture's `collect` answers it; what this host does not record is left empty.
    #[must_use]
    pub fn json(&self) -> Json {
        let printed: Vec<Json> = self
            .printed
            .iter()
            .map(|(by, text)| json!({ "by": by.as_deref().unwrap_or("host"), "text": text }))
            .collect();
        let events: Vec<Json> = self
            .events
            .iter()
            .map(|(kind, plugin, detail)| {
                json!({ "kind": kind, "plugin": plugin, "detail": detail })
            })
            .collect();
        let none: [&str; 0] = [];
        json!({
            "status": self.status,
            "console": self.console,
            "printed": printed,
            "events": events,
            "hidden": none,
            "sent": none,
            "moves": self.moves,
            "bar": self.bar,
            "copied": self.copied,
            "keys": none,
            "played": none,
            "overlays": self.overlays,
            "ui": self.ui,
            "layout": self.layout,
            "immediate": self.immediate,
            "place": Json::Null,
        })
    }
}

/// A step of the player's, as the frame takes it.
#[derive(Debug, Clone, PartialEq)]
pub enum Input {
    /// A line typed in the chat bar.
    Say(String),
    /// A click on a node of a plugin's window.
    Click {
        plugin: String,
        window: String,
        node: String,
    },
    /// A node of a plugin's window changed to a value.
    Set {
        plugin: String,
        window: String,
        node: String,
        value: Value,
    },
    /// A plugin's button on the plugin bar.
    Bar(String),
    /// A plugin's window given a size, in cells and lines.
    Resize {
        plugin: String,
        window: String,
        width: i64,
        height: i64,
    },
    /// A plugin's window's minimize button.
    Minimize { plugin: String, window: String },
    /// A plugin's hotkey node.
    Hotkey { plugin: String, node: String },
    /// A plugin unloaded, as the plugin panel does.
    Unload(String),
    /// The player moved the character themselves ([`PLAYER_MOVES_KEY`]).
    PlayerMoves,
    /// The pointer moved to a place on the screen, over the plugins' windows of their own drawing.
    Pointer(f32, f32),
    /// A button pressed and let go at a place on the screen.
    Press(f32, f32, dereth_plugin_immediate::Button),
    /// A key, by the name the plugins know it by, pressed and let go with the modifiers held.
    Key(String, dereth_plugin_immediate::Mods),
    /// Text typed.
    Type(String),
    /// The paste keystroke with text on the clipboard.
    Paste(String),
}

impl Input {
    /// The step `step` of a case whose own plugin is `plugin`; `None` for a kind this host does
    /// not take. A node named `other/window.node` is another plugin's.
    #[must_use]
    pub fn of(step: &Step, plugin: &str) -> Option<Self> {
        let a = &step.args;
        let text = |k: &str| a.get(k).and_then(Json::as_str).map(str::to_owned);
        let owned = |path: &str| -> Option<(String, String, String)> {
            let (owner, path) = match path.split_once('/') {
                Some((p, rest)) => (p.to_owned(), rest),
                None => (plugin.to_owned(), path),
            };
            let (window, node) = path.split_once('.')?;
            Some((owner, window.to_owned(), node.to_owned()))
        };
        Some(match step.kind.as_str() {
            "say" => Self::Say(text("say")?),
            "click" => {
                let (plugin, window, node) = owned(&text("click")?)?;
                Self::Click {
                    plugin,
                    window,
                    node,
                }
            }
            "set" => {
                let (plugin, window, node) = owned(&text("set")?)?;
                Self::Set {
                    plugin,
                    window,
                    node,
                    value: value_of(a.get("value").unwrap_or(&Json::Null)),
                }
            }
            "bar" => Self::Bar(text("bar")?),
            "resize" => Self::Resize {
                plugin: plugin.to_owned(),
                window: text("resize")?,
                width: a.get("width").and_then(Json::as_i64).unwrap_or(0),
                height: a.get("height").and_then(Json::as_i64).unwrap_or(0),
            },
            "minimize" => Self::Minimize {
                plugin: plugin.to_owned(),
                window: text("minimize")?,
            },
            "hotkey" => Self::Hotkey {
                plugin: plugin.to_owned(),
                node: text("hotkey")?,
            },
            "unload" => Self::Unload(text("unload")?),
            "player_moves" if a.get("player_moves").and_then(Json::as_bool) == Some(true) => {
                Self::PlayerMoves
            }
            "pointer" | "press" => {
                let at = a.get(step.kind.as_str()).and_then(Json::as_array)?;
                #[allow(clippy::cast_possible_truncation)] // a place on the screen
                let n = |i: usize| at.get(i).and_then(Json::as_f64).unwrap_or_default() as f32;
                if step.kind == "pointer" {
                    Self::Pointer(n(0), n(1))
                } else {
                    use dereth_plugin_immediate::Button;
                    let button = match a.get("button").and_then(Json::as_str).unwrap_or("left") {
                        "left" => Button::Left,
                        "right" => Button::Right,
                        "middle" => Button::Middle,
                        _ => return None,
                    };
                    Self::Press(n(0), n(1), button)
                }
            }
            "key" => {
                let held = |k: &str| a.get(k).and_then(Json::as_bool) == Some(true);
                Self::Key(
                    text("key")?,
                    dereth_plugin_immediate::Mods {
                        ctrl: held("ctrl"),
                        shift: held("shift"),
                        alt: held("alt"),
                    },
                )
            }
            "type" => Self::Type(text("type")?),
            "paste" => Self::Paste(text("paste")?),
            _ => return None,
        })
    }

    /// Take the step on `host`.
    ///
    /// # Errors
    /// The window, node or plugin the step names is not there.
    pub fn take(self, host: &mut PluginHost) -> Result<(), String> {
        match self {
            Self::Say(_) | Self::PlayerMoves => Ok(()),
            Self::Click {
                plugin,
                window,
                node,
            } => host.ui_input(&plugin, &window, UiInput::Click { node }),
            Self::Set {
                plugin,
                window,
                node,
                value,
            } => host.ui_input(&plugin, &window, UiInput::Change { node, value }),
            Self::Bar(plugin) => host.toggle_window(&plugin),
            Self::Resize {
                plugin,
                window,
                width,
                height,
            } => host.ui_input(&plugin, &window, UiInput::Resize { width, height }),
            Self::Minimize { plugin, window } => {
                let rolled_up = host.window(&plugin, &window).is_some_and(|w| w.minimized);
                let input = if rolled_up {
                    UiInput::Restore
                } else {
                    UiInput::Minimize
                };
                host.ui_input(&plugin, &window, input)
            }
            Self::Hotkey { plugin, node } => host.press_hotkey(&plugin, &node),
            Self::Unload(id) => {
                host.request_unload(&id);
                Ok(())
            }
            // As the player's own input reaches the plugins' windows of their own drawing.
            Self::Pointer(x, y) => {
                host.immediate_pointer_moved(x, y);
                Ok(())
            }
            Self::Press(x, y, button) => {
                host.immediate_pointer_moved(x, y);
                host.immediate_button(button, true);
                host.immediate_button(button, false);
                Ok(())
            }
            Self::Key(key, mods) => {
                host.immediate_key(&key, true, mods);
                host.immediate_key(&key, false, mods);
                Ok(())
            }
            Self::Type(text) => {
                host.immediate_text(&text);
                Ok(())
            }
            Self::Paste(text) => {
                if host.immediate_wants_paste() {
                    host.immediate_paste(&text);
                }
                Ok(())
            }
        }
    }
}

/// A JSON value as a plugin's.
#[must_use]
pub fn value_of(v: &Json) -> Value {
    match v {
        Json::Null => Value::Nil,
        Json::Bool(b) => Value::Bool(*b),
        Json::Number(n) => n
            .as_i64()
            .map_or_else(|| Value::Num(n.as_f64().unwrap_or(0.0)), Value::Int),
        Json::String(s) => Value::Str(s.clone()),
        Json::Array(l) => Value::List(l.iter().map(value_of).collect()),
        Json::Object(m) => Value::Map(
            m.iter()
                .map(|(k, v)| (k.clone(), value_of(v)))
                .collect::<BTreeMap<_, _>>(),
        ),
    }
}

/// What a case whose own plugin is `plugin` produced: its status (`absent` where it is not
/// loaded) and console, the lines printed and the events, from `notes`, the plugin host's own
/// record since the case began; the windows, their layout and the bar, as this host keeps them;
/// `moves`, what the host carried out of its plugins' movements; and the plugins' markers as the
/// host lists them. The rest (messages sent, sounds, keys) is not recorded.
#[must_use]
pub fn collect(
    host: &PluginHost,
    plugin: &str,
    notes: &[dereth_client_sdk::plugins::Note],
    moves: &Moves,
) -> Outcome {
    Outcome {
        status: host
            .plugins()
            .into_iter()
            .find(|p| p.id == plugin)
            .map_or_else(|| "absent".to_owned(), |p| p.status),
        console: host.console(plugin).unwrap_or_default(),
        printed: notes
            .iter()
            .filter_map(dereth_client_sdk::plugins::Note::printed)
            .map(|(by, text)| (by.map(str::to_owned), text.to_owned()))
            .collect(),
        events: notes
            .iter()
            .filter_map(dereth_client_sdk::plugins::Note::event)
            .map(|(kind, plugin, detail)| (kind, plugin.to_owned(), detail))
            .collect(),
        moves: moves.lines.clone(),
        bar: host.bar_lines(),
        overlays: host.overlays_text(),
        ui: host.windows_text(),
        layout: host.layout_text(),
        immediate: host.immediate_dump(),
        copied: Vec::new(),
    }
}

/// A movement control's name, as a case's `moves` name it, by the motion the client's own key
/// presses for it.
fn control_of(motion: u32) -> Option<&'static str> {
    [
        (NavKey::Forward, "forward"),
        (NavKey::Backward, "backward"),
        (NavKey::StrafeLeft, "strafe_left"),
        (NavKey::StrafeRight, "strafe_right"),
        (NavKey::TurnLeft, "turn_left"),
        (NavKey::TurnRight, "turn_right"),
    ]
    .into_iter()
    .find(|&(k, _)| crate::actions::motion_of(k) == Some(motion))
    .map(|(_, name)| name)
}

/// What the host carried out of a case's plugins' movements, as a case's `moves` writes it, one
/// line each, in order: `face <heading>`, `autorun on|off`, `hold <control>` and `let go
/// <control>` (the walk key's `walk` among them), and a jump's `hold jump`, `let go jump` and the
/// leap it made, `leap <seconds charged> s <the ways held, or up>`, or `put down jump` for one put
/// down without a leap. A heading set while running is no line.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Moves {
    pub lines: Vec<String>,
    held: BTreeSet<&'static str>,
    charging: Option<f64>,
}

impl Moves {
    /// The client was asked `out` at `now`, on the frame clock.
    pub fn carried_out(&mut self, out: &Out, now: f64) {
        match *out {
            Out::Face(h) => self.lines.push(format!("face {h:.0}")),
            Out::Autorun(on) => self
                .lines
                .push(format!("autorun {}", if on { "on" } else { "off" })),
            Out::Motion { motion, on } => {
                if let Some(name) = control_of(motion) {
                    let verb = if on { "hold" } else { "let go" };
                    self.lines.push(format!("{verb} {name}"));
                    if on {
                        self.held.insert(name);
                    } else {
                        self.held.remove(name);
                    }
                }
            }
            Out::Walk(on) => self
                .lines
                .push(format!("{} walk", if on { "hold" } else { "let go" })),
            Out::Camera { key, on } => self.lines.push(format!(
                "{} camera {}",
                if on { "press" } else { "let go" },
                key.name()
            )),
            Out::ChargeJump => {
                self.lines.push("hold jump".to_owned());
                self.charging.get_or_insert(now);
            }
            Out::Jump => {
                self.lines.push("let go jump".to_owned());
                if let Some(since) = self.charging.take() {
                    let charge = (now - since).clamp(0.0, 1.0);
                    let ways: Vec<&str> = ["forward", "backward", "strafe_left", "strafe_right"]
                        .into_iter()
                        .filter(|w| self.held.contains(w))
                        .collect();
                    let way = if ways.is_empty() {
                        "up".to_owned()
                    } else {
                        ways.join(" ")
                    };
                    self.lines.push(format!("leap {charge:.1} s {way}"));
                }
            }
            Out::PutDownJump => {
                self.lines.push("put down jump".to_owned());
                self.charging = None;
            }
            _ => {}
        }
    }
}

/// A clear spot of the live world: a place in the open, level and free of buildings, objects and
/// scenery for `clear` metres about, that the character is put at before a case in any world.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Spot {
    /// What it is, for the host's log.
    pub name: &'static str,
    /// Its outdoor cell, and the place in its landblock, in metres.
    pub cell: u32,
    pub x: f32,
    pub y: f32,
    pub z: f32,
    /// The metres of clear, level, open ground about it.
    pub clear: f64,
}

/// The live world's clear spots, the narrowest first: a case takes the first with the ground it
/// asks for. The shore northwest of Holtburg has thirty metres; a high plain far to the west, a
/// hundred.
pub const SPOTS: &[Spot] = &[
    Spot {
        name: "the shore northwest of Holtburg",
        cell: 0xA8B5_0023,
        x: 108.0,
        y: 60.0,
        z: 28.0,
        clear: 30.0,
    },
    Spot {
        name: "the high plain of landblock 0x67AA",
        cell: 0x67AA_0014,
        x: 58.0,
        y: 86.0,
        z: 240.0,
        clear: 100.0,
    },
];

impl Spot {
    /// The first spot with `ground` metres of clear ground; none where no spot has so much.
    #[must_use]
    pub fn for_ground(ground: f64) -> Option<Self> {
        SPOTS.iter().copied().find(|s| s.clear >= ground)
    }

    /// The administrator's command that puts the character there, facing north (the rotation
    /// `1 0 0 0`, w first).
    #[must_use]
    pub fn command(&self) -> String {
        format!(
            "@teleloc {:08X} {} {} {} 1 0 0 0",
            self.cell, self.x, self.y, self.z
        )
    }

    /// How far `p` is from it across the ground, in metres.
    #[must_use]
    pub fn distance(&self, p: &Position) -> f32 {
        let (x, y) = world_xy(p.cell.0, p.frame.origin.x, p.frame.origin.y);
        let (sx, sy) = world_xy(self.cell, self.x, self.y);
        dereth_client_sdk::num::math::hypotf(x - sx, y - sy)
    }
}

/// A place in a landblock as metres across the whole world.
#[allow(clippy::cast_precision_loss)] // a landblock's column and row
fn world_xy(cell: u32, x: f32, y: f32) -> (f32, f32) {
    let (bx, by) = (cell >> 24, (cell >> 16) & 0xFF);
    (bx as f32 * 192.0 + x, by as f32 * 192.0 + y)
}

/// What the host keeps across a live world's cases: the movement controls it holds down, a jump
/// it charges and the panels it showed, from what it carried out; and the character's options
/// as the first case found them.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Kept {
    held: BTreeSet<u32>,
    walking: bool,
    camera: Vec<CameraKey>,
    charging: bool,
    panels: BTreeSet<u32>,
    options: Option<(u32, u32)>,
}

impl Kept {
    /// The client was asked `out`.
    pub fn carried_out(&mut self, out: &Out) {
        match *out {
            Out::Motion { motion, on: true } => {
                self.held.insert(motion);
            }
            Out::Motion { motion, on: false } => {
                self.held.remove(&motion);
            }
            Out::Walk(on) => self.walking = on,
            Out::Camera { key, on } => {
                self.camera.retain(|k| *k != key);
                if on && key.held() {
                    self.camera.push(key);
                }
            }
            Out::ChargeJump => self.charging = true,
            Out::Jump | Out::PutDownJump => self.charging = false,
            Out::Panel { panel, shown } => {
                if shown {
                    self.panels.insert(panel);
                } else {
                    self.panels.remove(&panel);
                }
            }
            _ => {}
        }
    }
}

/// What a frame reads of the client and the session for a live world.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct LiveRead {
    /// The game is on screen, with the player in it.
    pub in_world: bool,
    /// The client is in portal space: the server has sent the character elsewhere, and the
    /// client has not yet said it is there.
    pub portal_space: bool,
    /// The player's place as the client has it, and its run lock.
    pub body: Option<Position>,
    pub autorun: bool,
    pub stance: Option<u32>,
    pub selected: Option<u32>,
    pub open_vendor: Option<u32>,
    pub options: Option<(u32, u32)>,
    /// An attack of the host's is underway.
    pub attacking: bool,
    /// A trade is open, and the trade window's panel number when the client's path to hide it
    /// was found.
    pub trade_open: bool,
    pub trade_panel: Option<u32>,
    /// The character is in a fellowship.
    pub fellowship: bool,
    /// The client's path to close a vendor was found.
    pub can_close_vendor: bool,
}

/// How far from its spot, in metres, the character counts as there.
pub const AT_SPOT: f32 = 1.0;
/// How long, in seconds, the character stands still at its spot before a case begins.
pub const STILL_FOR: f64 = 1.0;
/// The longest, in seconds, the character takes to reach its spot.
pub const REACH_WITHIN: f64 = 60.0;
/// How near north, in degrees, the character counts as facing it, and the longest it takes to
/// turn there, in seconds.
pub const FACED_WITHIN: f32 = 3.0;
pub const TURN_WITHIN: f64 = 10.0;
/// The peace stance.
const PEACE: u32 = 1;

/// Where a live world's making-ready is.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Stage {
    /// Undo what the last case left.
    Undo,
    /// Send the character to its spot.
    Send,
    /// Wait for it there, through portal space and out, standing still.
    Arrive {
        since: f64,
        sent: bool,
        still: Option<(Position, f64)>,
    },
    /// Wait for it to face north.
    Turn { since: f64 },
}

/// What a frame's step of a live world's making-ready came to.
#[derive(Debug, Clone, PartialEq)]
pub enum LiveStep {
    Working,
    Ready,
    Failed(String),
}

/// A live world made ready for a case in any world, over frames: what the last case left undone
/// (the controls it held, the walk key, the camera's controls, its run lock, a jump it left
/// charging, put down without a leap, an attack, the stance, the selection, a vendor, a trade, a
/// fellowship, the panels it showed, the options it changed), then the character sent
/// to a clear spot by the server's administrator command, typed as the player would, facing
/// north, waited for through portal space until it stands still there, and turned north should
/// the client face otherwise: a case in any world starts facing north.
#[derive(Debug, Clone, PartialEq)]
pub struct Live {
    pub spot: Spot,
    stage: Stage,
}

impl Live {
    /// The making-ready for a case that needs `ground` metres of clear ground; none where no spot
    /// has so much.
    #[must_use]
    pub fn for_ground(ground: f64) -> Option<Self> {
        Some(Self {
            spot: Spot::for_ground(ground)?,
            stage: Stage::Undo,
        })
    }

    /// One frame's step at `now`: what the client is asked goes to `outs`, a line typed to `say`.
    pub fn step(
        &mut self,
        now: f64,
        read: &LiveRead,
        kept: &mut Kept,
        outs: &mut Vec<Out>,
        say: &mut Vec<String>,
    ) -> LiveStep {
        if !read.in_world {
            return LiveStep::Failed("the character is not in the world".to_owned());
        }
        match self.stage {
            Stage::Undo => {
                undo(read, kept, outs);
                self.stage = Stage::Send;
                LiveStep::Working
            }
            Stage::Send => {
                say.push(self.spot.command());
                self.stage = Stage::Arrive {
                    since: now,
                    sent: false,
                    still: None,
                };
                LiveStep::Working
            }
            Stage::Arrive { since, sent, still } => {
                if now - since > REACH_WITHIN {
                    return LiveStep::Failed(if sent {
                        format!(
                            "the character did not stand still at {} within {REACH_WITHIN} seconds",
                            self.spot.name
                        )
                    } else {
                        format!(
                            "the server did not send the character to {}",
                            self.spot.name
                        )
                    });
                }
                // Sent once the client has gone into portal space; there once it is out of it.
                if read.portal_space {
                    self.stage = Stage::Arrive {
                        since,
                        sent: true,
                        still: None,
                    };
                    return LiveStep::Working;
                }
                let there = read
                    .body
                    .filter(|b| sent && !read.autorun && self.spot.distance(b) <= AT_SPOT);
                let still = match (there, still) {
                    (Some(b), Some((p, t))) if p.cell == b.cell && moved(&p, &b) < 0.05 => {
                        if now - t >= STILL_FOR {
                            if facing(&b) <= FACED_WITHIN {
                                return LiveStep::Ready;
                            }
                            outs.push(Out::Face(0.0));
                            self.stage = Stage::Turn { since: now };
                            return LiveStep::Working;
                        }
                        Some((p, t))
                    }
                    (Some(b), _) => Some((b, now)),
                    (None, _) => None,
                };
                self.stage = Stage::Arrive { since, sent, still };
                LiveStep::Working
            }
            Stage::Turn { since } => match read.body {
                Some(b) if facing(&b) <= FACED_WITHIN => LiveStep::Ready,
                _ if now - since > TURN_WITHIN => LiveStep::Failed(format!(
                    "the character did not face north within {TURN_WITHIN} seconds"
                )),
                _ => LiveStep::Working,
            },
        }
    }
}

/// How far from north the body faces, in degrees.
fn facing(b: &Position) -> f32 {
    let h = crate::game::heading_of(b.frame.rotation).rem_euclid(360.0);
    h.min(360.0 - h)
}

/// How far the body went from `a` to `b` in one cell, in metres.
fn moved(a: &Position, b: &Position) -> f32 {
    let (a, b) = (a.frame.origin, b.frame.origin);
    dereth_client_sdk::primitives::Vec3::new(a.x - b.x, a.y - b.y, a.z - b.z).magnitude()
}

/// What the last case left, undone through the client's own paths.
fn undo(read: &LiveRead, kept: &mut Kept, outs: &mut Vec<Out>) {
    for motion in std::mem::take(&mut kept.held) {
        outs.push(Out::Motion { motion, on: false });
    }
    if std::mem::take(&mut kept.walking) {
        outs.push(Out::Walk(false));
    }
    for key in std::mem::take(&mut kept.camera) {
        outs.push(Out::Camera { key, on: false });
    }
    if std::mem::take(&mut kept.charging) {
        outs.push(Out::PutDownJump);
    }
    if read.autorun {
        outs.push(Out::Autorun(false));
    }
    if read.attacking {
        outs.push(Out::StopAttack);
    }
    if read.stance.is_some_and(|s| s != PEACE) {
        outs.push(Out::CombatMode(PEACE));
    }
    if read.selected.is_some_and(|s| s != 0) {
        outs.push(Out::Select(0));
    }
    if read.open_vendor.is_some_and(|v| v != 0) && read.can_close_vendor {
        outs.push(Out::CloseVendor);
    }
    if read.trade_open {
        if let Some(panel) = read.trade_panel {
            outs.push(Out::Panel {
                panel,
                shown: false,
            });
        }
    }
    if read.fellowship {
        outs.push(Out::Send(Box::new(
            dereth_client_sdk::model::Request::FellowshipQuit(
                dereth_client_sdk::protocol::social::FellowshipQuitRequest { disband: 0 },
            ),
        )));
    }
    for panel in std::mem::take(&mut kept.panels) {
        outs.push(Out::Panel {
            panel,
            shown: false,
        });
    }
    // The options as the first case found them.
    match (kept.options, read.options) {
        (None, now) => kept.options = now,
        (Some(found), Some(now)) if found != now => {
            use dereth_client_sdk::model::player::options::{Options, PLAYER_OPTIONS};
            let (was, is) = (
                Options {
                    options: found.0,
                    options2: found.1,
                },
                Options {
                    options: now.0,
                    options2: now.1,
                },
            );
            for option in 0..PLAYER_OPTIONS.len() {
                if was.get(option) != is.get(option) {
                    outs.push(Out::SetOption {
                        option: u32::try_from(option).unwrap_or(u32::MAX),
                        on: was.get(option),
                    });
                }
            }
        }
        _ => {}
    }
}

/// A request of the runner's, as the frame takes it.
#[derive(Debug)]
pub enum Op {
    Describe,
    Begin(CaseConfig),
    Load(Package),
    /// Put the character in the live world, ready for a case that needs so many metres of clear
    /// ground.
    Live(f64),
    /// Run the frames to so many seconds after the case's plugins loaded.
    Advance(f64),
    Input(Input),
    Collect(String),
    End,
}

/// The frame's answer.
#[derive(Debug)]
pub enum Answer {
    Described(Box<Description>),
    Done,
    Loaded(String),
    Collected(Box<Outcome>),
    Failed(FixtureError),
}

/// A request and where its answer goes.
pub type Request = (Op, Sender<Answer>);
