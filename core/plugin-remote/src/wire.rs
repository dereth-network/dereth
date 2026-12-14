//! A frame's bytes: a header, one JSON object, and the byte attachments the JSON names.
//!
//! ```text
//! u32  json_len       little-endian
//! u32  attach_count   little-endian
//!      json_len bytes: one JSON object, UTF-8
//!      attach_count times: u32 len (little-endian), then len bytes
//! ```
//!
//! `{ "$blob": i }` in the JSON is attachment `i`, from 0. [`Decoder`] reads frames from bytes
//! as they arrive, in any pieces; [`encode`] writes one.

use dereth_plugin_api::engine::COPY_NODES;
use dereth_plugin_api::Value;

/// The most bytes of JSON one frame may hold.
pub const MAX_JSON: usize = 16 << 20;

/// The most attachments one frame may carry.
pub const MAX_ATTACHMENTS: usize = 1024;

/// The most bytes one attachment may hold: a larger image goes as several updates of its parts.
pub const MAX_ATTACHMENT: usize = 16 << 20;

/// The most bytes one frame may hold in all, its header included.
pub const MAX_FRAME: usize = 32 << 20;

/// The most values one frame's JSON may hold, counting each object, array, string, number,
/// boolean and null and not an object's keys (a blob's marker is two): as many as any value a
/// plugin hands its host. Its JSON nests at most 128 deep, as the host's reader allows.
pub const MAX_VALUES: usize = COPY_NODES;

/// The key of the object that names an attachment.
pub const BLOB_KEY: &str = "$blob";

/// One frame as it crossed: its JSON object and its attachments.
#[derive(Debug, Clone, PartialEq)]
pub struct Raw {
    pub json: Value,
    pub blobs: Vec<Vec<u8>>,
}

/// Why bytes are not a frame. Every one closes the connection.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WireError {
    /// The JSON is longer than [`MAX_JSON`].
    JsonTooLong(usize),
    /// More attachments than [`MAX_ATTACHMENTS`].
    TooManyAttachments(usize),
    /// An attachment longer than [`MAX_ATTACHMENT`].
    AttachmentTooLong(usize),
    /// The whole frame is longer than [`MAX_FRAME`].
    FrameTooLong(usize),
    /// The JSON is not JSON, holds more than [`MAX_VALUES`] values, or is not an object.
    NotJson(String),
    /// `{ "$blob": i }` names no attachment of the frame.
    NoSuchBlob(i64),
    /// An object with a key beginning with `$` that is not `{ "$blob": i }`, `i` a whole number.
    BadMarker(String),
}

impl std::fmt::Display for WireError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::JsonTooLong(n) => write!(f, "a frame's JSON of {n} bytes, past {MAX_JSON}"),
            Self::TooManyAttachments(n) => {
                write!(f, "a frame of {n} attachments, past {MAX_ATTACHMENTS}")
            }
            Self::AttachmentTooLong(n) => {
                write!(f, "an attachment of {n} bytes, past {MAX_ATTACHMENT}")
            }
            Self::FrameTooLong(n) => write!(f, "a frame of {n} bytes, past {MAX_FRAME}"),
            Self::NotJson(why) => write!(f, "a frame's JSON is not an object: {why}"),
            Self::NoSuchBlob(i) => write!(f, "a frame names attachment {i}, which it lacks"),
            Self::BadMarker(m) => write!(
                f,
                "a frame holds {m}: a key beginning with `$` is only ever a lone `$blob` naming \
                 an attachment by a whole number"
            ),
        }
    }
}

impl std::error::Error for WireError {}

/// The attachment `v` names, when it is `{ "$blob": i }`.
#[must_use]
pub fn blob_index(v: &Value) -> Option<i64> {
    let m = v.as_map()?;
    match (m.len(), m.get(BLOB_KEY)) {
        (1, Some(Value::Int(i))) => Some(*i),
        _ => None,
    }
}

/// The value that names attachment `i`.
#[must_use]
pub fn blob_ref(i: usize) -> Value {
    Value::map().with(BLOB_KEY, i64::try_from(i).unwrap_or(i64::MAX))
}

/// `v` with each bytes value in it moved to `blobs` and named there by `{ "$blob": i }`.
#[must_use]
pub fn lower(v: &Value, blobs: &mut Vec<Vec<u8>>) -> Value {
    match v {
        Value::Bytes(b) => {
            blobs.push(b.clone());
            blob_ref(blobs.len() - 1)
        }
        Value::List(l) => Value::List(l.iter().map(|e| lower(e, blobs)).collect()),
        Value::Map(m) => Value::Map(
            m.iter()
                .map(|(k, e)| (k.clone(), lower(e, blobs)))
                .collect(),
        ),
        other => other.clone(),
    }
}

/// `v` with each `{ "$blob": i }` in it the bytes of attachment `i` (a frame read is checked to
/// name only attachments it has).
#[must_use]
pub fn lift(v: &Value, blobs: &[Vec<u8>]) -> Value {
    if let Some(b) = blob_index(v)
        .and_then(|i| usize::try_from(i).ok())
        .and_then(|i| blobs.get(i))
    {
        return Value::Bytes(b.clone());
    }
    match v {
        Value::List(l) => Value::List(l.iter().map(|e| lift(e, blobs)).collect()),
        Value::Map(m) => Value::Map(m.iter().map(|(k, e)| (k.clone(), lift(e, blobs))).collect()),
        other => other.clone(),
    }
}

/// Check that every object in `v` with a key beginning with `$` is `{ "$blob": i }`, `i` a whole
/// number naming one of `count` attachments: the keys are reserved, so any other is malformed.
fn check_blobs(v: &Value, count: usize) -> Result<(), WireError> {
    if let Value::Map(m) = v {
        if m.keys().any(|k| k.starts_with('$')) {
            return match (m.len(), m.get(BLOB_KEY)) {
                (1, Some(Value::Int(i))) => {
                    if usize::try_from(*i).is_ok_and(|i| i < count) {
                        Ok(())
                    } else {
                        Err(WireError::NoSuchBlob(*i))
                    }
                }
                _ => Err(WireError::BadMarker(v.to_json())),
            };
        }
    }
    match v {
        Value::List(l) => l.iter().try_for_each(|e| check_blobs(e, count)),
        Value::Map(m) => m.values().try_for_each(|e| check_blobs(e, count)),
        _ => Ok(()),
    }
}

fn u32_le(n: usize) -> [u8; 4] {
    // Every length written is first checked against a bound far below `u32::MAX`.
    u32::try_from(n).unwrap_or(u32::MAX).to_le_bytes()
}

/// One frame's bytes.
///
/// # Errors
/// The frame breaks one of the bounds, or names an attachment it lacks.
pub fn encode(json: &Value, blobs: &[Vec<u8>]) -> Result<Vec<u8>, WireError> {
    if json.as_map().is_none() {
        return Err(WireError::NotJson("not an object".into()));
    }
    check_blobs(json, blobs.len())?;
    let text = json.to_json();
    if text.len() > MAX_JSON {
        return Err(WireError::JsonTooLong(text.len()));
    }
    if blobs.len() > MAX_ATTACHMENTS {
        return Err(WireError::TooManyAttachments(blobs.len()));
    }
    if let Some(b) = blobs.iter().find(|b| b.len() > MAX_ATTACHMENT) {
        return Err(WireError::AttachmentTooLong(b.len()));
    }
    let total = 8 + text.len() + blobs.iter().map(|b| 4 + b.len()).sum::<usize>();
    if total > MAX_FRAME {
        return Err(WireError::FrameTooLong(total));
    }
    let mut out = Vec::with_capacity(total);
    out.extend_from_slice(&u32_le(text.len()));
    out.extend_from_slice(&u32_le(blobs.len()));
    out.extend_from_slice(text.as_bytes());
    for b in blobs {
        out.extend_from_slice(&u32_le(b.len()));
        out.extend_from_slice(b);
    }
    Ok(out)
}

/// Reads frames from a connection's bytes, in whatever pieces they arrive.
#[derive(Debug, Default)]
pub struct Decoder {
    buf: Vec<u8>,
}

fn read_u32(b: &[u8], at: usize) -> Option<usize> {
    let w: [u8; 4] = b.get(at..at + 4)?.try_into().ok()?;
    usize::try_from(u32::from_le_bytes(w)).ok()
}

impl Decoder {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Take bytes read from the connection.
    pub fn push(&mut self, bytes: &[u8]) {
        self.buf.extend_from_slice(bytes);
    }

    /// The bytes taken and not yet read as a frame.
    #[must_use]
    pub fn pending(&self) -> usize {
        self.buf.len()
    }

    /// The next whole frame, or `None` until more bytes arrive.
    ///
    /// # Errors
    /// The bytes are not a frame; the connection should close.
    pub fn next_frame(&mut self) -> Result<Option<Raw>, WireError> {
        let b = &self.buf;
        let (Some(json_len), Some(count)) = (read_u32(b, 0), read_u32(b, 4)) else {
            return Ok(None);
        };
        if json_len > MAX_JSON {
            return Err(WireError::JsonTooLong(json_len));
        }
        if count > MAX_ATTACHMENTS {
            return Err(WireError::TooManyAttachments(count));
        }
        let mut at = 8 + json_len;
        let mut spans = Vec::with_capacity(count);
        for _ in 0..count {
            let Some(len) = read_u32(b, at) else {
                return Ok(None);
            };
            if len > MAX_ATTACHMENT {
                return Err(WireError::AttachmentTooLong(len));
            }
            at += 4;
            if at + len > MAX_FRAME {
                return Err(WireError::FrameTooLong(at + len));
            }
            spans.push((at, len));
            at += len;
        }
        if at > MAX_FRAME {
            return Err(WireError::FrameTooLong(at));
        }
        if b.len() < at {
            return Ok(None);
        }
        let text = std::str::from_utf8(&b[8..8 + json_len])
            .map_err(|_| WireError::NotJson("not UTF-8".into()))?;
        let json = Value::from_json_within(text, MAX_VALUES)
            .map_err(|e| WireError::NotJson(e.to_string()))?;
        if json.as_map().is_none() {
            return Err(WireError::NotJson("not an object".into()));
        }
        check_blobs(&json, count)?;
        let blobs = spans
            .into_iter()
            .map(|(s, l)| b[s..s + l].to_vec())
            .collect();
        self.buf.drain(..at);
        Ok(Some(Raw { json, blobs }))
    }
}
