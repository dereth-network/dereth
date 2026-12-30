//! The patch stream in the browser (CD-bulk-patch): the same records over a second connection to
//! the server's WebSocket endpoint, which the page opens, reads and closes for the client.
//!
//! The browser has no thread to read a socket on and no way to make a WebSocket wait, so the page
//! hands the client each message's bytes as it comes ([`BulkFeed::push`]) and the client paces the
//! stream itself: the server sends a window, then only what the client grants, and the client
//! grants what it has read while the records it has not yet written are few enough
//! ([`BulkFeed::take_grant`]); while they wait, it withholds the grant, and the server stops. A
//! record is inflated and hashed when the frame loop takes it, within the frame's share.

use std::collections::VecDeque;
use std::time::Duration;

use dereth_protocol::admin::{BulkFrame, DddData, DddOverlayManifest, BULK_VERSION};

use super::{PatchSource, Tally};
use crate::ddd::Decoded;

/// How long a stream may bring nothing while it has room for more before it is given up on, as
/// the desktop's stream gives up on a record that takes this long.
pub const STALL: Duration = Duration::from_secs(30);

/// The bytes of records waiting for the frame loop past which the client grants the server no
/// more; a record larger than this alone still comes.
pub const MOST_QUEUED: usize = 64 << 20;

/// The largest record body the stream may carry.
pub const LARGEST: usize = 64 << 20;

/// A patch stream the page feeds.
#[derive(Debug)]
pub struct BulkFeed {
    /// Which stream this is, so the page's connection for an earlier one feeds nothing here.
    id: u32,
    token: [u8; 16],
    /// The stream's version, by its offer.
    version: u32,
    /// Whether the page has been asked to open the connection.
    opened: bool,
    /// What came and is not yet a whole record, from `at` on.
    partial: Vec<u8>,
    at: usize,
    /// The parts of the manifest that came and are not yet taken, which come ahead of the records.
    manifest: VecDeque<Box<DddOverlayManifest>>,
    queue: VecDeque<Box<DddData>>,
    /// The record bytes in `queue`, and past how many the server is granted no more.
    queued: usize,
    most: usize,
    /// Read and not yet granted back.
    owed: u64,
    /// Read while the queue was full, granted back once it has room.
    withheld: u64,
    /// The stream ended with a length of 0, every record it carries come.
    all: bool,
    end: Option<Result<(), String>>,
    /// The bytes that have come, and since when, by the frame loop's clock, none has.
    received: u64,
    quiet: Option<(u64, Duration)>,
    /// What has arrived and what the frame loop has taken.
    arrived_records: u64,
    arrived_bytes: u64,
    tally: Tally,
    held_since: Option<Duration>,
}

impl BulkFeed {
    /// The stream `token` opens, numbered `id`.
    #[must_use]
    pub fn new(token: [u8; 16], id: u32) -> Self {
        Self {
            id,
            token,
            version: BULK_VERSION,
            opened: false,
            partial: Vec::new(),
            at: 0,
            manifest: VecDeque::new(),
            queue: VecDeque::new(),
            queued: 0,
            most: MOST_QUEUED,
            owed: 0,
            withheld: 0,
            all: false,
            end: None,
            received: 0,
            quiet: None,
            arrived_records: 0,
            arrived_bytes: 0,
            tally: Tally::default(),
            held_since: None,
        }
    }

    /// This stream, whose offer said it is of `version`.
    #[must_use]
    pub fn of_version(mut self, version: u32) -> Self {
        self.version = version;
        self
    }

    /// This stream, whose offer said it carries `bytes` of records.
    #[must_use]
    pub fn expecting(mut self, bytes: u64) -> Self {
        self.tally.expected = bytes;
        self
    }

    /// This stream, granting the server no more while `bytes` of records wait.
    #[must_use]
    pub fn holding_at_most(mut self, bytes: usize) -> Self {
        self.most = bytes;
        self
    }

    /// Its number.
    #[must_use]
    pub const fn id(&self) -> u32 {
        self.id
    }

    /// Once: its number and the hello the page sends when its connection opens.
    pub fn take_open(&mut self) -> Option<(u32, Vec<u8>)> {
        if self.opened {
            return None;
        }
        self.opened = true;
        Some((self.id, super::hello(self.token, self.version)))
    }

    /// One message's bytes from the server.
    pub fn push(&mut self, bytes: &[u8]) {
        if self.end.is_some() || self.all {
            return;
        }
        self.received += bytes.len() as u64;
        self.partial.extend_from_slice(bytes);
        while let Some(len) = self.partial.get(self.at..self.at + 4) {
            let len = u32::from_le_bytes(len.try_into().expect("four bytes")) as usize;
            if len == 0 {
                self.all = true;
                self.end = Some(Ok(()));
                self.at += 4;
                break;
            }
            if len > LARGEST {
                self.fail("a record too large".to_owned());
                return;
            }
            let Some(body) = self.partial.get(self.at + 4..self.at + 4 + len) else {
                break;
            };
            match BulkFrame::read(self.version, body) {
                Ok(BulkFrame::Manifest(m)) => self.manifest.push_back(m),
                Ok(BulkFrame::Record(d)) => {
                    self.queued += d.data.len();
                    self.arrived_records += 1;
                    self.arrived_bytes += d.data.len() as u64;
                    self.queue.push_back(d);
                }
                Err(e) => {
                    self.fail(e.to_string());
                    return;
                }
            }
            self.at += 4 + len;
        }
        if self.at > 0 && self.at * 2 >= self.partial.len() {
            self.partial.drain(..self.at);
            self.at = 0;
        }
        if self.queued < self.most {
            self.owed += bytes.len() as u64;
        } else {
            self.withheld += bytes.len() as u64;
        }
    }

    /// What to grant the server now, if anything: what was read, once the records waiting are
    /// few enough.
    pub fn take_grant(&mut self) -> Option<u32> {
        if self.end.is_some() {
            return None;
        }
        if self.queued < self.most {
            self.owed += std::mem::take(&mut self.withheld);
        }
        let grant = u32::try_from(self.owed).unwrap_or(u32::MAX);
        self.owed -= u64::from(grant);
        (grant > 0).then_some(grant)
    }

    /// The page's connection closed, for `reason`: the stream ends, with every record if it had
    /// brought its length of 0.
    pub fn closed(&mut self, reason: &str) {
        if self.end.is_none() {
            self.end = Some(if self.all {
                Ok(())
            } else {
                Err(format!("the stream closed early ({reason})"))
            });
        }
    }

    fn fail(&mut self, why: String) {
        if self.end.is_none() {
            self.end = Some(Err(why));
        }
    }

    /// Whether it can bring nothing more until records are taken from it.
    #[must_use]
    pub fn held_up(&self) -> bool {
        self.end.is_some() || self.all || self.queued >= self.most
    }

    /// The record bytes read and not yet taken.
    #[must_use]
    pub const fn queued(&self) -> usize {
        self.queued
    }

    /// A stream that has brought nothing for [`STALL`] by the frame loop's clock at `now`, while
    /// it had room for more, has stalled, and ends.
    pub fn end_if_stalled(&mut self, now: Duration) {
        if self.held_up() {
            self.quiet = None;
            return;
        }
        match self.quiet {
            Some((seen, since)) if seen == self.received => {
                if now.saturating_sub(since) >= STALL {
                    self.fail("the stream stalled".to_owned());
                }
            }
            _ => self.quiet = Some((self.received, now)),
        }
    }
}

impl PatchSource for BulkFeed {
    fn held_for(&mut self, now: Duration) -> Option<Duration> {
        if self.held_up() {
            let since = *self.held_since.get_or_insert(now);
            Some(now.saturating_sub(since))
        } else {
            self.held_since = None;
            None
        }
    }

    fn carries_manifest(&self) -> bool {
        self.version != BULK_VERSION
    }

    fn next_manifest(&mut self) -> Option<Box<DddOverlayManifest>> {
        self.manifest.pop_front()
    }

    fn next_record(&mut self) -> Option<Decoded> {
        let d = self.queue.pop_front()?;
        self.queued -= d.data.len();
        self.tally.took(d.data.len());
        Some(crate::ddd::decode(d))
    }

    fn note_progress(&mut self) {
        self.tally
            .note(self.arrived_records, self.arrived_bytes, self.all);
    }

    fn ended(&self) -> Option<&Result<(), String>> {
        if self.queue.is_empty() && self.manifest.is_empty() {
            self.end.as_ref()
        } else {
            None
        }
    }

    fn progress(&self) -> (u64, u64, f64) {
        self.tally.progress()
    }

    fn applying(&self) -> Option<(u64, u64)> {
        self.tally.applying(self.arrived_bytes, self.all)
    }
}

#[cfg(test)]
mod tests;
