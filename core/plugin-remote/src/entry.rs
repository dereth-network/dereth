//! An in-frame plugin's entries: which frame the host sends to start one, and what each frame the
//! plugin sends back means for it.
//!
//! An entry is `init` or `deliver`, numbered from 1. While it runs the plugin's calls name it and
//! are answered; it ends with the plugin's `done`. An entry the host gave up on (past its budget,
//! [`InFrame::over`]) is over for good: its later calls are answered `late` and its `done` is
//! ignored, whenever they arrive.

use dereth_plugin_api::Value;

use crate::frame::Frame;

/// What a frame from the plugin means for the entry in progress.
#[derive(Debug, Clone, PartialEq)]
pub enum Step {
    /// A call of the entry: answer it.
    Call { id: u64, op: String, args: Value },
    /// A call of an entry that is over: answer it `late`.
    Late { id: u64 },
    /// The entry finished, with its value or the plugin's error.
    Finished(Result<Value, String>),
    /// A frame to pass over: an over entry's `done`, or an extension's message.
    Ignore,
    /// The plugin broke the protocol; the instance ends.
    Fault(String),
}

/// The entries of one in-frame plugin.
#[derive(Debug, Default)]
pub struct InFrame {
    last: u64,
    current: Option<u64>,
    /// The entries given up on whose `done` has not arrived yet.
    over: std::collections::BTreeSet<u64>,
}

impl InFrame {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    fn begin(&mut self) -> u64 {
        self.last += 1;
        self.current = Some(self.last);
        self.last
    }

    /// Start the load: the `init` to send.
    pub fn init(&mut self) -> Frame {
        Frame::Init {
            entry: self.begin(),
        }
    }

    /// Start an event's entry: the `deliver` to send.
    pub fn deliver(&mut self, event: &str, data: Value) -> Frame {
        Frame::Deliver {
            entry: self.begin(),
            event: event.to_owned(),
            data,
        }
    }

    /// The entry in progress.
    #[must_use]
    pub fn current(&self) -> Option<u64> {
        self.current
    }

    /// Give up on the entry in progress (past its budget): the `over` to send.
    pub fn over(&mut self) -> Option<Frame> {
        let entry = self.current.take()?;
        self.over.insert(entry);
        Some(Frame::Over { entry })
    }

    /// What `frame`, from the plugin, means.
    pub fn on(&mut self, frame: Frame) -> Step {
        match frame {
            Frame::Call {
                id,
                entry: Some(e),
                op,
                args,
            } => {
                if Some(e) == self.current {
                    Step::Call { id, op, args }
                } else if self.over.contains(&e) {
                    Step::Late { id }
                } else {
                    Step::Fault(format!("a call in entry {e}, which is not running"))
                }
            }
            Frame::Call { entry: None, .. } => Step::Fault("a call outside an entry".into()),
            Frame::Done { entry, answer } => {
                if Some(entry) == self.current {
                    self.current = None;
                    Step::Finished(answer)
                } else if self.over.remove(&entry) {
                    Step::Ignore
                } else {
                    Step::Fault(format!("a `done` for entry {entry}, which is not running"))
                }
            }
            Frame::Extension { .. } => Step::Ignore,
            other => Step::Fault(format!("a `{}` frame out of turn", other.kind())),
        }
    }
}
