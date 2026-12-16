//! The fixture mode: the conformance runner connected to a host as a plugin is, setting each case
//! up and taking its steps through the host's fixture (`docs/plugins/conformance.md`).
//!
//! The runner says `hello` with the mode `fixture` and the host's token, as any plugin that
//! connects does; a host started for conformance answers [`welcome`], and every other host
//! `refused`. Then the runner asks and the host answers, one frame each: an [`Ask`] (`t` the op,
//! its fields beside it) and an [`Answer`] (`ok` with what the op answers, `unsupported` naming
//! what the host lacks, or `failed` with why). A bytes value in either is an attachment of its
//! frame, as in every frame. The runner ends with `bye`, which has no answer.

use dereth_plugin_api::Value;

use crate::frame::{text, FrameError};
use crate::wire::{lift, lower, Raw};
use crate::PROTOCOL;

/// The ops a runner asks a host's fixture, in the order a case asks them.
pub const OPS: &[&str] = &[
    "describe",
    "case.begin",
    "plugin.load",
    "world.scripted",
    "world.pregame",
    "world.replay",
    "world.live",
    "advance",
    "input",
    "server",
    "collect",
    "case.end",
];

/// What a host refuses a fixture's hello with when it was not started for conformance: a fixture
/// types lines and clicks things as the player, so a player's own session never offers it.
pub const NOT_OFFERED: &str = "this host was not started for conformance: it offers no fixture";

/// The host's welcome to a runner: the protocol it speaks, and the mode.
#[must_use]
pub fn welcome() -> Raw {
    Raw {
        json: Value::map()
            .with("t", "welcome")
            .with("protocol", i64::from(PROTOCOL))
            .with("mode", "fixture"),
        blobs: Vec::new(),
    }
}

/// Whether `raw` is a host's welcome to a runner.
#[must_use]
pub fn is_welcome(raw: &Raw) -> bool {
    raw.json.get("t").as_str() == Some("welcome")
        && raw.json.get("mode").as_str() == Some("fixture")
}

/// The runner's goodbye: it asks nothing more, and closes the connection.
#[must_use]
pub fn bye() -> Raw {
    Raw {
        json: Value::map().with("t", "bye"),
        blobs: Vec::new(),
    }
}

/// One of the runner's requests: an op of [`OPS`], or `bye`, with its fields.
#[derive(Debug, Clone, PartialEq)]
pub struct Ask {
    /// The op.
    pub op: String,
    /// Its fields, each bytes value as its bytes.
    pub fields: Value,
}

impl Ask {
    /// A request for `op` with `fields` (a map).
    #[must_use]
    pub fn new(op: &str, fields: Value) -> Self {
        Self {
            op: op.to_owned(),
            fields,
        }
    }

    /// Whether it is the runner's goodbye.
    #[must_use]
    pub fn is_bye(&self) -> bool {
        self.op == "bye"
    }

    /// Its frame: the fields beside `t`, each bytes value an attachment.
    #[must_use]
    pub fn to_raw(&self) -> Raw {
        let mut blobs = Vec::new();
        let mut json = match lower(&self.fields, &mut blobs) {
            v @ Value::Map(_) => v,
            _ => Value::map(),
        };
        json = json.with("t", self.op.as_str());
        Raw { json, blobs }
    }

    /// The request a frame is.
    ///
    /// # Errors
    /// It names no op.
    pub fn from_raw(raw: &Raw) -> Result<Self, FrameError> {
        let op = text(&raw.json, "t")?;
        let mut fields = lift(&raw.json, &raw.blobs);
        if let Value::Map(m) = &mut fields {
            m.remove("t");
        }
        Ok(Self { op, fields })
    }
}

/// A host's answer to one request.
#[derive(Debug, Clone, PartialEq)]
pub enum Answer {
    /// Done: what the op answers (a map; empty for most).
    Ok(Value),
    /// The fixture does not do this: what it lacks, as a case's needs name it (`world.scripted`,
    /// `input.canvas`, `host.retail_ui`), or `the op <name>` for an op it does not know.
    Unsupported(String),
    /// It failed: why. The case is an error, not a failure.
    Failed(String),
}

impl Answer {
    /// Done, answering nothing more.
    #[must_use]
    pub fn done() -> Self {
        Self::Ok(Value::map())
    }

    /// Its frame.
    #[must_use]
    pub fn to_raw(&self) -> Raw {
        let mut blobs = Vec::new();
        let json = match self {
            Self::Ok(v) => match lower(v, &mut blobs) {
                v @ Value::Map(_) => v.with("t", "ok"),
                _ => Value::map().with("t", "ok"),
            },
            Self::Unsupported(what) => Value::map()
                .with("t", "unsupported")
                .with("what", what.as_str()),
            Self::Failed(why) => Value::map().with("t", "failed").with("why", why.as_str()),
        };
        Raw { json, blobs }
    }

    /// The answer a frame is.
    ///
    /// # Errors
    /// It is none of `ok`, `unsupported` and `failed`.
    pub fn from_raw(raw: &Raw) -> Result<Self, FrameError> {
        let t = text(&raw.json, "t")?;
        let field = |k: &str| raw.json.get(k).as_str().unwrap_or_default().to_owned();
        match t.as_str() {
            "ok" => {
                let mut v = lift(&raw.json, &raw.blobs);
                if let Value::Map(m) = &mut v {
                    m.remove("t");
                }
                Ok(Self::Ok(v))
            }
            "unsupported" => Ok(Self::Unsupported(field("what"))),
            "failed" => Ok(Self::Failed(field("why"))),
            other => Err(FrameError(format!("an answer of no kind: {other:?}"))),
        }
    }
}
