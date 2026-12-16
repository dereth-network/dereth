//! The hello and the welcome: which protocol version, which mode, and what the host backs.

use std::collections::BTreeMap;

use dereth_plugin_api::Value;

use crate::frame::{count, text, FrameError};

/// The protocol version this crate speaks.
pub const PROTOCOL: u32 = 1;

/// The feeds a plugin in mirror mode may ask for: the game's messages as bytes, the frame facts,
/// and the chat lines the client prints. `snapshot` is named for the way a plugin that joins after
/// the character entered the world will catch up; no host offers it yet, so it is never granted.
pub const FEEDS: &[&str] = &["messages.raw", "frame.facts", "chat.lines", "snapshot"];

/// The feed no host offers yet.
pub const SNAPSHOT: &str = "snapshot";

/// How the plugin runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Mode {
    /// The host waits for each entry, within its budget.
    #[default]
    InFrame,
    /// The plugin keeps its own copy of the game and never holds the host's frame.
    Mirror,
    /// Not a plugin: the conformance runner, driving the host's fixture ([`crate::fixture`]). Only
    /// a host started for conformance welcomes it.
    Fixture,
}

impl Mode {
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::InFrame => "in-frame",
            Self::Mirror => "mirror",
            Self::Fixture => "fixture",
        }
    }

    #[must_use]
    pub fn parse(s: &str) -> Option<Self> {
        [Self::InFrame, Self::Mirror, Self::Fixture]
            .into_iter()
            .find(|m| m.name() == s)
    }
}

/// How a mirror plugin keeps up.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Pace {
    /// The host never waits for it.
    #[default]
    Free,
    /// The host waits after each frame for the plugin's `frame-done`.
    Lockstep,
}

impl Pace {
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Free => "free",
            Self::Lockstep => "lockstep",
        }
    }

    #[must_use]
    pub fn parse(s: &str) -> Option<Self> {
        [Self::Free, Self::Lockstep]
            .into_iter()
            .find(|m| m.name() == s)
    }
}

fn strings(v: &Value) -> Vec<String> {
    v.as_list()
        .unwrap_or_default()
        .iter()
        .filter_map(|s| s.as_str().map(str::to_owned))
        .collect()
}

fn list(items: &[String]) -> Value {
    Value::List(items.iter().map(|s| Value::from(s.as_str())).collect())
}

/// The plugin's first frame.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Hello {
    /// The protocol versions it speaks.
    pub protocol: Vec<u32>,
    /// The token; absent on a connection the host handed to the plugin itself.
    pub token: Option<String>,
    pub mode: Mode,
    /// Its manifest as JSON; absent for a child the host started from a package.
    pub plugin: Option<Value>,
    pub feeds: Vec<String>,
    pub pace: Pace,
    /// Its SDK's name and version, for the host's log.
    pub sdk: Option<Value>,
}

impl Hello {
    #[must_use]
    pub fn to_value(&self) -> Value {
        let mut v = Value::map().with("t", "hello").with(
            "protocol",
            Value::List(self.protocol.iter().map(|p| Value::from(*p)).collect()),
        );
        if let Some(t) = &self.token {
            v = v.with("token", t.as_str());
        }
        v = v.with("mode", self.mode.name());
        if let Some(p) = &self.plugin {
            v = v.with("plugin", p.clone());
        }
        v = v
            .with("feeds", list(&self.feeds))
            .with("pace", self.pace.name());
        if let Some(s) = &self.sdk {
            v = v.with("sdk", s.clone());
        }
        v
    }

    /// # Errors
    /// A field is missing or of the wrong kind.
    pub fn from_value(v: &Value) -> Result<Self, FrameError> {
        let protocol = v
            .get("protocol")
            .as_list()
            .ok_or_else(|| FrameError("`protocol` is not a list".into()))?
            .iter()
            .filter_map(|p| p.as_i64().and_then(|p| u32::try_from(p).ok()))
            .collect();
        let mode = match v.get("mode").as_str() {
            None => Mode::InFrame,
            Some(m) => Mode::parse(m).ok_or_else(|| FrameError(format!("no mode {m:?}")))?,
        };
        let pace = match v.get("pace").as_str() {
            None => Pace::Free,
            Some(p) => Pace::parse(p).ok_or_else(|| FrameError(format!("no pace {p:?}")))?,
        };
        Ok(Self {
            protocol,
            token: v.get("token").as_str().map(str::to_owned),
            mode,
            plugin: Some(v.get("plugin").clone()).filter(|p| !p.is_nil()),
            feeds: strings(v.get("feeds")),
            pace,
            sdk: Some(v.get("sdk").clone()).filter(|p| !p.is_nil()),
        })
    }
}

/// The time an entry may take, and the shares of it a load and a frame have.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Budget {
    /// An entry's budget, in milliseconds.
    pub entry_ms: f64,
    /// The budgets a load (and `context.begin`) has.
    pub load_entries: f64,
    /// The budgets a plugin's entries in one frame have together.
    pub frame_entries: f64,
    /// Mirror mode: the most bytes of frames and answers the host holds for a plugin that has not
    /// read them before it disconnects it.
    pub backlog_bytes: Option<u64>,
}

/// The host's answer to a hello it accepts.
#[derive(Debug, Clone, PartialEq)]
pub struct Welcome {
    pub protocol: u32,
    /// The API version the host implements.
    pub api: String,
    /// The game it plays.
    pub game: String,
    pub host_name: String,
    pub host_version: String,
    /// The plugin's id, as the host knows it.
    pub plugin: String,
    /// Each capability it offers, by name, with how far it backs it.
    pub capabilities: Value,
    /// The operations it answers; `None` for all of them.
    pub ops: Option<Vec<String>>,
    /// The actions and operations it never carries out.
    pub unavailable: Vec<String>,
    /// The extensions it offers, each by name (`x-<client>.<name>`) with its version.
    pub extensions: BTreeMap<String, u32>,
    /// The feeds granted (mirror mode).
    pub feeds: Vec<String>,
    /// The frame facts it fills (mirror mode).
    pub facts: Vec<String>,
    pub budget: Budget,
    pub mode: Mode,
    pub pace: Pace,
    /// Where the session is: `none`, `pregame` or `world`.
    pub session: String,
}

impl Welcome {
    #[must_use]
    pub fn to_value(&self) -> Value {
        let ops = match &self.ops {
            None => Value::from("all"),
            Some(l) => list(l),
        };
        let mut limits = Value::map()
            .with("entry_ms", self.budget.entry_ms)
            .with("load_entries", self.budget.load_entries)
            .with("frame_entries", self.budget.frame_entries);
        if let Some(n) = self
            .budget
            .backlog_bytes
            .and_then(|n| i64::try_from(n).ok())
        {
            limits = limits.with("backlog_bytes", n);
        }
        Value::map()
            .with("t", "welcome")
            .with("protocol", self.protocol)
            .with("api", self.api.as_str())
            .with("game", self.game.as_str())
            .with(
                "host",
                Value::map()
                    .with("name", self.host_name.as_str())
                    .with("version", self.host_version.as_str()),
            )
            .with("plugin", Value::map().with("id", self.plugin.as_str()))
            .with("capabilities", self.capabilities.clone())
            .with("ops", ops)
            .with("unavailable", list(&self.unavailable))
            .with(
                "extensions",
                Value::Map(
                    self.extensions
                        .iter()
                        .map(|(k, v)| (k.clone(), Value::from(*v)))
                        .collect(),
                ),
            )
            .with("feeds", list(&self.feeds))
            .with("facts", list(&self.facts))
            .with("limits", limits)
            .with("mode", self.mode.name())
            .with("pace", self.pace.name())
            .with("session", self.session.as_str())
    }

    /// # Errors
    /// A field is missing or of the wrong kind.
    pub fn from_value(v: &Value) -> Result<Self, FrameError> {
        let ops = match v.get("ops") {
            Value::Str(s) if s == "all" => None,
            l => Some(strings(l)),
        };
        let limits = v.get("limits");
        let num = |k: &str| limits.get(k).as_f64().unwrap_or(0.0);
        Ok(Self {
            protocol: u32::try_from(count(v, "protocol")?).unwrap_or(0),
            api: text(v, "api")?,
            game: text(v, "game")?,
            host_name: text(v.get("host"), "name")?,
            host_version: text(v.get("host"), "version").unwrap_or_default(),
            plugin: text(v.get("plugin"), "id").unwrap_or_default(),
            capabilities: v.get("capabilities").clone(),
            ops,
            unavailable: strings(v.get("unavailable")),
            extensions: v
                .get("extensions")
                .as_map()
                .map(|m| {
                    m.iter()
                        .filter_map(|(k, n)| Some((k.clone(), u32::try_from(n.as_i64()?).ok()?)))
                        .collect()
                })
                .unwrap_or_default(),
            feeds: strings(v.get("feeds")),
            facts: strings(v.get("facts")),
            budget: Budget {
                entry_ms: num("entry_ms"),
                load_entries: num("load_entries"),
                frame_entries: num("frame_entries"),
                backlog_bytes: limits
                    .get("backlog_bytes")
                    .as_i64()
                    .and_then(|n| u64::try_from(n).ok()),
            },
            mode: v
                .get("mode")
                .as_str()
                .and_then(Mode::parse)
                .unwrap_or_default(),
            pace: v
                .get("pace")
                .as_str()
                .and_then(Pace::parse)
                .unwrap_or_default(),
            session: text(v, "session").unwrap_or_default(),
        })
    }
}

/// The protocol version both speak: the highest of the hello's that this host speaks.
///
/// # Errors
/// They have none in common; the text is the refusal's reason.
pub fn choose_protocol(hello: &Hello) -> Result<u32, String> {
    hello
        .protocol
        .iter()
        .copied()
        .filter(|p| *p == PROTOCOL)
        .max()
        .ok_or_else(|| {
            format!(
                "this host speaks protocol {PROTOCOL}, and the plugin {:?}",
                hello.protocol
            )
        })
}

/// The feeds granted from those asked for, of those the host `offers`: a feed of the contract the
/// host lacks (`snapshot`, for one) or an extension's it does not speak is left out, for the
/// plugin to see in the welcome.
///
/// # Errors
/// A feed that is neither the contract's nor an extension's; the text is the refusal's reason.
pub fn grant_feeds(asked: &[String], offers: &[&str]) -> Result<Vec<String>, String> {
    let mut out = Vec::new();
    for f in asked {
        if !FEEDS.contains(&f.as_str()) && !f.starts_with("x-") {
            return Err(format!("no feed {f:?}"));
        }
        if offers.contains(&f.as_str()) && !out.contains(f) {
            out.push(f.clone());
        }
    }
    Ok(out)
}
