//! The plugin host's own lines, for the host's log: what it says of the plugins as it runs them
//! (one refused, one suspended) and the warnings of the plugin
//! crates, taken as they are said and written to the log at the next frame.
//!
//! The plugin crates say these through the process's one log collector, which nothing else in the
//! client sets: [`install`] sets it once, at start, keeping only Dereth's own lines (the plugin
//! host's at its information level, every Dereth crate's warnings and errors) and nothing of
//! anyone else's. The collector only queues a line, from whichever thread says it; the frame
//! takes them ([`take`]) and writes them, so no file is touched where the line is said.

use std::fmt::Write as _;
use std::sync::Mutex;

use tracing::field::{Field, Visit};
use tracing::span::{Attributes, Id, Record};
use tracing::{Event, Level, Metadata, Subscriber};

/// The plugin host's own lines' target.
const HOST_TARGET: &str = "dereth::plugins";

/// The most lines kept between two frames; past it the rest are counted, not kept.
const MOST: usize = 1_000;

/// The lines said since the last frame took them, and how many were past [`MOST`].
static QUEUE: Mutex<(Vec<String>, usize)> = Mutex::new((Vec::new(), 0));

/// Collect Dereth's own lines from now on: once, at start; a second call, or a collector already
/// set by someone else, changes nothing.
pub fn install() {
    let _ = tracing::subscriber::set_global_default(Lines);
}

/// The lines said since the last call, oldest first, and a line saying how many were dropped
/// when there were too many.
#[must_use]
pub fn take() -> Vec<String> {
    let mut q = QUEUE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let (mut lines, dropped) = (std::mem::take(&mut q.0), std::mem::take(&mut q.1));
    if dropped > 0 {
        lines.push(format!("{dropped} more plugin host lines were not kept"));
    }
    lines
}

/// Whether a line of `meta`'s is Dereth's own and worth the log.
fn wanted(meta: &Metadata<'_>) -> bool {
    let target = meta.target();
    let ours = target.starts_with("dereth::") || target.starts_with("dereth_");
    let level = *meta.level();
    ours && (level <= Level::WARN || (target == HOST_TARGET && level <= Level::INFO))
}

/// The collector: lines only, no spans.
struct Lines;

/// An event's message and its other fields, as text.
#[derive(Default)]
struct Text(String);

impl Visit for Text {
    fn record_debug(&mut self, field: &Field, value: &dyn std::fmt::Debug) {
        if !self.0.is_empty() {
            self.0.push(' ');
        }
        if field.name() == "message" {
            let _ = write!(self.0, "{value:?}");
        } else {
            let _ = write!(self.0, "{}={value:?}", field.name());
        }
    }

    fn record_str(&mut self, field: &Field, value: &str) {
        if field.name() == "message" {
            if !self.0.is_empty() {
                self.0.push(' ');
            }
            self.0.push_str(value);
        } else {
            self.record_debug(field, &value);
        }
    }
}

impl Subscriber for Lines {
    fn enabled(&self, meta: &Metadata<'_>) -> bool {
        meta.is_event() && wanted(meta)
    }

    fn new_span(&self, _span: &Attributes<'_>) -> Id {
        Id::from_u64(1)
    }

    fn record(&self, _span: &Id, _values: &Record<'_>) {}

    fn record_follows_from(&self, _span: &Id, _follows: &Id) {}

    fn event(&self, event: &Event<'_>) {
        let meta = event.metadata();
        if !wanted(meta) {
            return;
        }
        let mut text = Text::default();
        event.record(&mut text);
        let line = format!("{} {}: {}", meta.level(), meta.target(), text.0);
        let mut q = QUEUE
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if q.0.len() < MOST {
            q.0.push(line);
        } else {
            q.1 += 1;
        }
    }

    fn enter(&self, _span: &Id) {}

    fn exit(&self, _span: &Id) {}
}
