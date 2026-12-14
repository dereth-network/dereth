//! What the host has yet to write to a plugin in mirror mode: its frames and its answers, in the
//! order they were made, written as far as the connection takes them without waiting.
//!
//! - **A frame that has started going out is finished first,** from where it stopped, and never
//!   written again: the stream is never left mid-frame for another.
//! - **Frames not yet started merge** while the plugin is behind: a frame that follows another
//!   unsent one directly joins it, its messages and events after the other's, its facts and its
//!   `n` replacing the other's. An answer between two frames keeps them apart, so every answer
//!   stays exactly where it was made among the frames. A merged frame keeps within the wire's
//!   bounds; past them the next frame starts one of its own.
//! - **A host frame too large for one frame is split** into several, in order, every one but the
//!   last marked `more`, the facts on the last.
//! - **Answers are never merged or dropped.**
//! - **What it holds** ([`Outbox::held`]) is the bytes not yet taken by the connection: the host
//!   decides from that, never from a clock, when a plugin has stopped reading.

use std::collections::VecDeque;
use std::io::ErrorKind;

use dereth_plugin_api::Value;
use dereth_plugin_remote::wire::{lower, MAX_ATTACHMENTS, MAX_FRAME, MAX_VALUES};
use dereth_plugin_remote::{encode, Frame, Message, MirrorFrame};

/// Whether a frame of `blobs` attachments, at most `json` bytes of JSON and at most `bytes` in
/// all keeps within the wire's bounds. The values a frame holds are at most its JSON's bytes.
fn within(blobs: usize, json: usize, bytes: usize) -> bool {
    blobs <= MAX_ATTACHMENTS && json <= MAX_VALUES && bytes <= MAX_FRAME
}

/// At most the JSON of a frame with no messages, events or facts.
const FRAME_JSON: usize = 128;

/// At most the JSON of one message in a frame, its attachment's number of four digits.
const MESSAGE_JSON: usize = 64;

/// A piece's attachments, JSON and bytes, all at most.
#[derive(Debug, Clone, Copy)]
struct Size {
    blobs: usize,
    json: usize,
    bytes: usize,
}

impl Size {
    const EMPTY: Self = Self {
        blobs: 0,
        json: FRAME_JSON,
        bytes: 8 + FRAME_JSON,
    };

    fn message(m: &Message) -> Self {
        Self {
            blobs: 1,
            json: MESSAGE_JSON,
            bytes: MESSAGE_JSON + 4 + m.bytes.len(),
        }
    }

    fn event(name: &str, data: &Value) -> Self {
        let mut blobs = Vec::new();
        let json = lower(data, &mut blobs).to_json().len() + name.len() + 32 + 4 * blobs.len();
        Self {
            blobs: blobs.len(),
            json,
            bytes: json + blobs.iter().map(|b| 4 + b.len()).sum::<usize>(),
        }
    }

    fn of_facts(facts: &Value) -> Self {
        let json = facts.to_json().len();
        Self {
            blobs: 0,
            json,
            bytes: json,
        }
    }

    fn plus(self, o: Self) -> Self {
        Self {
            blobs: self.blobs + o.blobs,
            json: self.json + o.json,
            bytes: self.bytes + o.bytes,
        }
    }

    fn fits(self) -> bool {
        within(self.blobs, self.json, self.bytes)
    }
}

/// One host frame's frame as several that each keep within the wire's bounds: its messages, then
/// its events, in order, every piece but the last marked `more`, the facts on the last. A single
/// message or event past the bounds alone goes in a piece of its own, which the wire refuses.
fn split(frame: MirrorFrame) -> Vec<MirrorFrame> {
    let MirrorFrame {
        n,
        messages,
        events,
        facts,
        snapshot,
        ..
    } = frame;
    let piece = || MirrorFrame {
        n,
        messages: Vec::new(),
        events: Vec::new(),
        facts: Value::map(),
        more: true,
        snapshot,
    };
    let mut pieces = Vec::new();
    let mut cur = piece();
    let mut size = Size::EMPTY;
    let mut take = |cur: &mut MirrorFrame, size: &mut Size, add: Size| {
        let empty = cur.messages.is_empty() && cur.events.is_empty();
        if !empty && !size.plus(add).fits() {
            pieces.push(std::mem::replace(cur, piece()));
            *size = Size::EMPTY;
        }
        *size = size.plus(add);
    };
    for m in messages {
        take(&mut cur, &mut size, Size::message(&m));
        cur.messages.push(m);
    }
    for (name, data) in events {
        take(&mut cur, &mut size, Size::event(&name, &data));
        cur.events.push((name, data));
    }
    take(&mut cur, &mut size, Size::of_facts(&facts));
    cur.facts = facts;
    cur.more = false;
    pieces.push(cur);
    pieces
}

/// A mirror frame not yet started, with bounds on what it will be written as.
#[derive(Debug)]
struct Unsent {
    frame: MirrorFrame,
    /// At most the bytes it is written as.
    bytes: usize,
    /// At most the bytes of its JSON, and so at most the values it holds.
    json: usize,
    /// Its attachments.
    blobs: usize,
    /// The bytes of its facts' JSON, which a frame merged after it replaces.
    facts: usize,
}

impl Unsent {
    fn new(frame: MirrorFrame) -> Self {
        let facts = frame.facts.to_json().len();
        let whole = Frame::Frame(frame);
        let raw = whole.to_raw();
        let blobs = raw.blobs.len();
        // Room for each attachment's number to grow to four digits once merged.
        let json = raw.json.to_json().len() + 4 * blobs;
        let bytes = 8 + json + raw.blobs.iter().map(|b| 4 + b.len()).sum::<usize>();
        let Frame::Frame(frame) = whole else {
            unreachable!("built as a mirror frame")
        };
        Self {
            frame,
            bytes,
            json,
            blobs,
            facts,
        }
    }

    /// Whether it keeps within the wire's bounds.
    fn fits(&self) -> bool {
        within(self.blobs, self.json, self.bytes)
    }

    /// Take `later` in after this frame, if the two together keep within the wire's bounds; if
    /// they don't, `later` back.
    fn merge(&mut self, later: Self) -> Option<Self> {
        // The snapshot and the frames after it stay apart.
        if self.frame.snapshot != later.frame.snapshot {
            return Some(later);
        }
        let blobs = self.blobs + later.blobs;
        let json = self.json - self.facts + later.json;
        let bytes = self.bytes - self.facts + later.bytes;
        if !within(blobs, json, bytes) {
            return Some(later);
        }
        let f = &mut self.frame;
        f.n = later.frame.n;
        f.messages.extend(later.frame.messages);
        f.events.extend(later.frame.events);
        f.facts = later.frame.facts;
        self.blobs = blobs;
        self.json = json;
        self.bytes = bytes;
        self.facts = later.facts;
        None
    }
}

#[derive(Debug)]
enum Queued {
    Frame(Unsent),
    Bytes(Vec<u8>),
}

/// A plugin's outbound frames.
#[derive(Debug, Default)]
pub struct Outbox {
    /// The frame going out now, and how much of it the connection has taken.
    head: Vec<u8>,
    written: usize,
    queue: VecDeque<Queued>,
    /// The bytes queued and not yet taken.
    held: usize,
}

impl Outbox {
    /// Queue a mirror frame: merged into the frame before it when that one has not started, or
    /// split into several when it is too large for one.
    pub fn push_frame(&mut self, frame: MirrorFrame) {
        let next = Unsent::new(frame);
        if !next.fits() {
            for piece in split(next.frame) {
                let piece = Unsent::new(piece);
                self.held += piece.bytes;
                self.queue.push_back(Queued::Frame(piece));
            }
            return;
        }
        let next = match self.queue.back_mut() {
            Some(Queued::Frame(last)) => {
                let before = last.bytes;
                match last.merge(next) {
                    None => {
                        self.held = self.held - before + last.bytes;
                        return;
                    }
                    Some(next) => next,
                }
            }
            _ => next,
        };
        self.held += next.bytes;
        self.queue.push_back(Queued::Frame(next));
    }

    /// Queue any other frame, behind everything already queued.
    ///
    /// # Errors
    /// The frame breaks one of the wire's bounds.
    pub fn push(&mut self, frame: &Frame) -> Result<(), String> {
        let bytes = encode(frame).map_err(|e| e.to_string())?;
        self.held += bytes.len();
        self.queue.push_back(Queued::Bytes(bytes));
        Ok(())
    }

    /// The bytes queued and not yet taken by the connection; a merged frame counts at most what
    /// it is written as.
    #[must_use]
    pub fn held(&self) -> usize {
        self.held
    }

    /// Whether everything queued has been taken.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.written == self.head.len() && self.queue.is_empty()
    }

    /// Write what is queued, in order, as far as `write` takes it now. `write` answers how many
    /// bytes it took, or [`ErrorKind::WouldBlock`] when it takes none now; nothing it was handed is
    /// handed to it again once taken.
    ///
    /// # Errors
    /// The connection is gone, or a frame breaks one of the wire's bounds; the text says which.
    pub fn flush(
        &mut self,
        mut write: impl FnMut(&[u8]) -> std::io::Result<usize>,
    ) -> Result<(), String> {
        loop {
            if self.written == self.head.len() {
                self.head = match self.queue.pop_front() {
                    None => {
                        self.head.clear();
                        self.written = 0;
                        return Ok(());
                    }
                    Some(Queued::Bytes(b)) => b,
                    Some(Queued::Frame(u)) => {
                        // What it is written as, no more than was counted for it.
                        let bytes = encode(&Frame::Frame(u.frame)).map_err(|e| e.to_string())?;
                        self.held = self.held - u.bytes + bytes.len();
                        bytes
                    }
                };
                self.written = 0;
            }
            match write(&self.head[self.written..]) {
                Ok(0) => return Err("the connection closed".into()),
                Ok(n) => {
                    self.written += n;
                    self.held -= n;
                }
                Err(e) if e.kind() == ErrorKind::WouldBlock => return Ok(()),
                Err(e) if e.kind() == ErrorKind::Interrupted => {}
                Err(e) => return Err(e.to_string()),
            }
        }
    }
}
