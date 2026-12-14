//! The contract's messages as frames: each a JSON object whose `t` names it, read from and
//! written to [`Raw`] frames.

use std::collections::BTreeMap;

use dereth_plugin_api::Value;

use crate::negotiate::{Hello, Welcome};
use crate::wire::{blob_index, blob_ref, lift, lower, Raw};

/// Why a call failed (`err.kind`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FailKind {
    /// No such operation, or one the host does not answer.
    Unknown,
    /// The arguments are wrong.
    BadArgs,
    /// The operation failed for a reason of its own.
    Failed,
    /// The host never carries it out, or cannot just now.
    Unavailable,
    /// The entry the call belongs to is over.
    Late,
}

impl FailKind {
    const ALL: [Self; 5] = [
        Self::Unknown,
        Self::BadArgs,
        Self::Failed,
        Self::Unavailable,
        Self::Late,
    ];

    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Unknown => "unknown",
            Self::BadArgs => "bad_args",
            Self::Failed => "failed",
            Self::Unavailable => "unavailable",
            Self::Late => "late",
        }
    }

    #[must_use]
    pub fn parse(s: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|k| k.name() == s)
    }
}

/// A call's failure: its kind and the text a Lua plugin would see raised.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Failure {
    pub kind: FailKind,
    pub text: String,
}

/// Which way a game message went.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dir {
    Received,
    Sent,
}

/// One game message in a mirror frame: its direction and its bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Message {
    pub dir: Dir,
    pub bytes: Vec<u8>,
}

/// A mirror frame: what one host frame applied, the events heard, and the frame facts.
#[derive(Debug, Clone, PartialEq)]
pub struct MirrorFrame {
    pub n: u64,
    pub messages: Vec<Message>,
    /// Each event's name and data, in delivery order.
    pub events: Vec<(String, Value)>,
    /// The frame facts the host fills (a map).
    pub facts: Value,
    /// The host frame goes on in the next `frame`: one host frame too large for one `frame` is
    /// sent as several, every one but the last marked so, the facts on the last.
    pub more: bool,
    /// It is part of the snapshot a plugin that joins late is sent first (the feed `snapshot`):
    /// the received messages that bring the session to the present, no host frame of its own.
    pub snapshot: bool,
}

/// One message of the contract.
#[derive(Debug, Clone, PartialEq)]
pub enum Frame {
    Hello(Hello),
    Welcome(Box<Welcome>),
    Refused {
        reason: String,
    },
    Init {
        entry: u64,
    },
    Deliver {
        entry: u64,
        event: String,
        data: Value,
    },
    /// A host operation: in-frame, inside entry `entry`; in mirror mode, with none.
    Call {
        id: u64,
        entry: Option<u64>,
        op: String,
        args: Value,
    },
    Result {
        id: u64,
        answer: Result<Value, Failure>,
    },
    Done {
        entry: u64,
        answer: Result<Value, String>,
    },
    Over {
        entry: u64,
    },
    Frame(MirrorFrame),
    FrameDone {
        n: u64,
    },
    Bye {
        reason: String,
    },
    /// A message of an extension (`x-<client>.<name>.<type>`), kept whole.
    Extension {
        t: String,
        body: Value,
    },
}

/// Why a frame is not a message of the contract.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FrameError(pub String);

impl std::fmt::Display for FrameError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for FrameError {}

fn bad(s: impl Into<String>) -> FrameError {
    FrameError(s.into())
}

/// A whole number at `key`, 0 or more.
pub(crate) fn count(v: &Value, key: &str) -> Result<u64, FrameError> {
    v.get(key)
        .as_i64()
        .and_then(|n| u64::try_from(n).ok())
        .ok_or_else(|| bad(format!("`{key}` is not a whole number")))
}

pub(crate) fn text(v: &Value, key: &str) -> Result<String, FrameError> {
    v.get(key)
        .as_str()
        .map(str::to_owned)
        .ok_or_else(|| bad(format!("`{key}` is not a string")))
}

fn int(n: u64) -> Value {
    Value::Int(i64::try_from(n).unwrap_or(i64::MAX))
}

/// A frame's JSON with `t` set.
fn of(t: &str) -> Value {
    Value::map().with("t", t)
}

impl Frame {
    /// The frame's type, as `t` names it.
    #[must_use]
    pub fn kind(&self) -> &str {
        match self {
            Self::Hello(_) => "hello",
            Self::Welcome(_) => "welcome",
            Self::Refused { .. } => "refused",
            Self::Init { .. } => "init",
            Self::Deliver { .. } => "deliver",
            Self::Call { .. } => "call",
            Self::Result { .. } => "result",
            Self::Done { .. } => "done",
            Self::Over { .. } => "over",
            Self::Frame(_) => "frame",
            Self::FrameDone { .. } => "frame-done",
            Self::Bye { .. } => "bye",
            Self::Extension { t, .. } => t,
        }
    }

    /// The frame as JSON and attachments.
    #[must_use]
    pub fn to_raw(&self) -> Raw {
        let mut blobs = Vec::new();
        let json = match self {
            Self::Hello(h) => h.to_value(),
            Self::Welcome(w) => w.to_value(),
            Self::Refused { reason } | Self::Bye { reason } => {
                of(self.kind()).with("reason", reason.as_str())
            }
            Self::Init { entry } | Self::Over { entry } => {
                of(self.kind()).with("entry", int(*entry))
            }
            Self::Deliver { entry, event, data } => of("deliver")
                .with("entry", int(*entry))
                .with("event", event.as_str())
                .with("data", lower(data, &mut blobs)),
            Self::Call {
                id,
                entry,
                op,
                args,
            } => {
                let mut v = of("call").with("id", int(*id)).with("op", op.as_str());
                if let Some(e) = entry {
                    v = v.with("entry", int(*e));
                }
                v.with("args", lower(args, &mut blobs))
            }
            Self::Result { id, answer } => {
                let v = of("result").with("id", int(*id));
                match answer {
                    Ok(ok) => v.with("ok", lower(ok, &mut blobs)),
                    Err(f) => v.with(
                        "err",
                        Value::map()
                            .with("kind", f.kind.name())
                            .with("text", f.text.as_str()),
                    ),
                }
            }
            Self::Done { entry, answer } => {
                let v = of("done").with("entry", int(*entry));
                match answer {
                    Ok(value) => v.with("value", lower(value, &mut blobs)),
                    Err(e) => v.with("error", e.as_str()),
                }
            }
            Self::Frame(f) => {
                let messages = f
                    .messages
                    .iter()
                    .map(|m| {
                        blobs.push(m.bytes.clone());
                        let dir = match m.dir {
                            Dir::Received => "received",
                            Dir::Sent => "sent",
                        };
                        Value::map()
                            .with("dir", dir)
                            .with("data", blob_ref(blobs.len() - 1))
                    })
                    .collect::<Vec<_>>();
                let events = f
                    .events
                    .iter()
                    .map(|(e, d)| {
                        let d = lower(d, &mut blobs);
                        Value::map().with("event", e.as_str()).with("data", d)
                    })
                    .collect::<Vec<_>>();
                let v = of("frame")
                    .with("n", int(f.n))
                    .with("messages", Value::List(messages))
                    .with("events", Value::List(events))
                    .with("facts", f.facts.clone());
                let v = if f.more { v.with("more", true) } else { v };
                if f.snapshot {
                    v.with("snapshot", true)
                } else {
                    v
                }
            }
            Self::FrameDone { n } => of("frame-done").with("n", int(*n)),
            Self::Extension { t, body } => {
                let mut m = body.as_map().cloned().unwrap_or_default();
                m.insert("t".into(), Value::from(t.as_str()));
                Value::Map(m)
            }
        };
        Raw { json, blobs }
    }

    /// The message a frame is.
    ///
    /// # Errors
    /// Its `t` names no message of the contract or of an extension, or a field is missing or of
    /// the wrong kind.
    pub fn from_raw(raw: Raw) -> Result<Self, FrameError> {
        let v = &raw.json;
        let t = text(v, "t")?;
        Ok(match t.as_str() {
            "hello" => Self::Hello(Hello::from_value(v)?),
            "welcome" => Self::Welcome(Box::new(Welcome::from_value(v)?)),
            "refused" => Self::Refused {
                reason: text(v, "reason").unwrap_or_default(),
            },
            "bye" => Self::Bye {
                reason: text(v, "reason").unwrap_or_default(),
            },
            "init" => Self::Init {
                entry: count(v, "entry")?,
            },
            "over" => Self::Over {
                entry: count(v, "entry")?,
            },
            "deliver" => Self::Deliver {
                entry: count(v, "entry")?,
                event: text(v, "event")?,
                data: lift(v.get("data"), &raw.blobs),
            },
            "call" => Self::Call {
                id: count(v, "id")?,
                entry: match v.get("entry") {
                    Value::Nil => None,
                    _ => Some(count(v, "entry")?),
                },
                op: text(v, "op")?,
                args: match v.get("args") {
                    Value::Nil => Value::map(),
                    a if a.as_map().is_some() => lift(a, &raw.blobs),
                    _ => return Err(bad("`args` is not an object")),
                },
            },
            "result" => Self::Result {
                id: count(v, "id")?,
                answer: match v.get("err") {
                    Value::Nil => Ok(lift(v.get("ok"), &raw.blobs)),
                    e => Err(Failure {
                        kind: e
                            .get("kind")
                            .as_str()
                            .and_then(FailKind::parse)
                            .unwrap_or(FailKind::Failed),
                        text: e.get("text").as_str().unwrap_or_default().to_owned(),
                    }),
                },
            },
            "done" => Self::Done {
                entry: count(v, "entry")?,
                answer: match v.get("error") {
                    Value::Nil => Ok(lift(v.get("value"), &raw.blobs)),
                    e => Err(e.as_str().unwrap_or("an error").to_owned()),
                },
            },
            "frame" => Self::Frame(mirror_from(v, &raw.blobs)?),
            "frame-done" => Self::FrameDone { n: count(v, "n")? },
            t if t.starts_with("x-") => {
                let mut body: BTreeMap<String, Value> = v.as_map().cloned().unwrap_or_default();
                body.remove("t");
                Self::Extension {
                    t: t.to_owned(),
                    body: Value::Map(body),
                }
            }
            other => return Err(bad(format!("no message `{other}`"))),
        })
    }
}

fn mirror_from(v: &Value, blobs: &[Vec<u8>]) -> Result<MirrorFrame, FrameError> {
    let mut messages = Vec::new();
    for m in v.get("messages").as_list().unwrap_or_default() {
        let dir = match m.get("dir").as_str() {
            Some("received") => Dir::Received,
            Some("sent") => Dir::Sent,
            _ => return Err(bad("a message's `dir` is not received or sent")),
        };
        let i = blob_index(m.get("data")).ok_or_else(|| bad("a message's `data` is no blob"))?;
        let bytes = usize::try_from(i)
            .ok()
            .and_then(|i| blobs.get(i))
            .ok_or_else(|| bad("a message's blob is missing"))?
            .clone();
        messages.push(Message { dir, bytes });
    }
    let events = v
        .get("events")
        .as_list()
        .unwrap_or_default()
        .iter()
        .map(|e| Ok((text(e, "event")?, lift(e.get("data"), blobs))))
        .collect::<Result<Vec<_>, FrameError>>()?;
    Ok(MirrorFrame {
        n: count(v, "n")?,
        messages,
        events,
        facts: v.get("facts").clone(),
        more: v.get("more").as_bool().unwrap_or(false),
        snapshot: v.get("snapshot").as_bool().unwrap_or(false),
    })
}
