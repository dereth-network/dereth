//! Not ACE (V519): the patch as one TCP stream, for a client that asks for it.
//!
//! A client patched to a world with a data overlay that sets `FLAG_BULK` in its interrogation
//! response is sent `0xF7ED` after `0xF7E7`, in place of the patch's `0xF7E2`s: a port and a
//! single-use token for a ticket that holds the records it lacks. It connects over TCP from the
//! session's own address, sends the magic, the version and the token, and reads every record as
//! a `DddData` body behind its length as a `u32`, until a length of 0. TCP's own flow control is
//! the only limit on the rate: a client that stops reading for a while, its own queue full, is
//! waited for, and one that takes nothing for [`Limits::write`] is dropped. The records go in
//! whatever order the workers that build them finish. To a client that also sets
//! `FLAG_MANIFEST_STREAM` the stream carries the world's manifest too, whole ahead of the first
//! record, and each frame then opens with the opcode that says which it is
//! ([`BULK_VERSION_MANIFEST`]); it is built when the stream opens, or when it has to go over the
//! game connection after all. A ticket no client claims in
//! [`TICKET_SECONDS`], and whatever a client that could not finish names in `0xF7EE`, goes back to
//! the rate-limited `0xF7E2` queue, so a client that cannot reach the port is still patched.
//!
//! The listener holds at most [`Limits::streams`] connections at once, each with its own thread
//! and [`Limits::workers`] more while it sends; a connection past the cap, or from an address
//! that holds no ticket, is closed before anything is read, and its client falls back to `0xF7E2`.
//!
//! A client playing over the server's WebSocket endpoint that sets `FLAG_BULK_WEB` is offered the
//! same stream, which it reads over a second connection to the endpoint ([`Service::serve_hello`],
//! once the server has said the endpoint serves it: [`serve_over_websocket`]). The endpoint holds
//! such a connection to its hello, and the client to what it grants; it counts against
//! [`Limits::streams`] only once its hello opens a ticket.

use std::collections::{HashMap, HashSet};
use std::io::{BufWriter, Read, Write};
use std::net::{IpAddr, SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, OnceLock};
use std::time::{Duration, Instant};

use dereth_protocol::admin::{BULK_MAGIC, BULK_VERSION, BULK_VERSION_MANIFEST};
use empyrean_dat::{DatDatabaseType, DatManager};

use crate::managers::{dat_overlay, ddd_manager};
use crate::network::game_messages::messages::game_message_ddd_data_message::ddd_data_body;
use crate::World;
use empyrean_net::SessionId;

/// How long a ticket waits for its client to connect before its records go back to `0xF7E2`.
/// Long enough for the offer to reach the client behind the begin, which lists every record of the
/// patch, and, to a client whose stream doesn't carry it, the manifest: they can take tens of
/// seconds to arrive over a lossy link. A client whose stream fails says so (`0xF7EE`) and does
/// not wait for this.
pub const TICKET_SECONDS: f64 = 120.0;
/// A ticket still unclaimed this long after it was made is dropped, whatever became of its
/// session.
const STALE: Duration = Duration::from_secs(600);
/// The zlib level the stream deflates a compressed record at when the world holds no compressed
/// copy of it: fast, as the stream is.
const LEVEL: i32 = 6;

/// The listener's bounds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    /// Connections held at once, each a thread; one past it is closed at once.
    pub streams: usize,
    /// The threads that build one stream's records.
    pub workers: usize,
    /// How long a connection may take to send its hello.
    pub hello: Duration,
    /// How long a client may take no byte of its stream before it is dropped, as one that has
    /// stopped reading. A client that pauses for less (its own queue full, or its patch waiting
    /// for the world's manifest) is waited for, and its stream goes on from the byte it stopped
    /// at.
    pub write: Duration,
    /// Whether a ticket opens only from its session's own address (off only in tests, whose
    /// sessions have no real address).
    pub same_address: bool,
}

/// The default [`Limits::streams`].
pub const DEFAULT_STREAMS: usize = 16;

impl Default for Limits {
    fn default() -> Self {
        Self {
            streams: DEFAULT_STREAMS,
            workers: std::thread::available_parallelism()
                .map_or(2, std::num::NonZero::get)
                .clamp(1, 4),
            hello: Duration::from_secs(10),
            write: Duration::from_secs(300),
            same_address: true,
        }
    }
}

/// One record of a ticket: the file, its dat, and whether it goes compressed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BulkItem {
    pub id: u32,
    pub db: DatDatabaseType,
    pub compress: bool,
}

/// A session's offered stream: its ticket's token, when it goes back to `0xF7E2` unless claimed,
/// whether a client claimed it, and the records not yet sent the old way, for that fallback, with
/// the client's bases when its stream was to carry the manifest and none has gone the old way.
#[derive(Debug, Clone)]
pub struct BulkPending {
    pub token: [u8; 16],
    pub deadline: empyrean_common::dotnet::DotNetDateTime,
    pub claimed: bool,
    pub items: Vec<(u32, DatDatabaseType)>,
    pub manifest: Option<dat_overlay::KeptBases>,
}

/// What a ticket's stream carries: its records, and the world's manifest ahead of them when
/// `manifest` gives the client's bases.
#[derive(Debug, Clone, Default)]
pub struct Load {
    pub items: Vec<BulkItem>,
    pub manifest: Option<dat_overlay::KeptBases>,
}

impl From<Vec<BulkItem>> for Load {
    fn from(items: Vec<BulkItem>) -> Self {
        Self {
            items,
            manifest: None,
        }
    }
}

struct Ticket {
    /// The bases of a client whose stream carries the world's manifest, which names them.
    manifest: Option<dat_overlay::KeptBases>,
    items: Vec<BulkItem>,
    dats: Arc<DatManager>,
    records: Arc<ddd_manager::CompressedRecords>,
    account: String,
    address: IpAddr,
    made: Instant,
}

impl Ticket {
    /// The version of the stream it opens.
    fn version(&self) -> u32 {
        stream_version(self.manifest.is_some())
    }
}

/// The version of a stream that carries the world's manifest, or of one that does not.
#[must_use]
pub const fn stream_version(manifest: bool) -> u32 {
    if manifest {
        BULK_VERSION_MANIFEST
    } else {
        BULK_VERSION
    }
}

/// The stream's listener: its tickets and what it is holding.
pub struct Service {
    port: u16,
    limits: Limits,
    tickets: Mutex<HashMap<[u8; 16], Ticket>>,
    /// Connections held now, and at most so far.
    held: AtomicUsize,
    peak: AtomicUsize,
    /// The listener's threads alive now, beyond its accept loop: one per connection and the
    /// workers of each stream.
    threads: AtomicUsize,
    /// Connections closed at once for the cap.
    turned_away: AtomicUsize,
    /// Records it compressed itself, for want of the world's compressed copy.
    deflated: AtomicUsize,
}

impl std::fmt::Debug for Service {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Service")
            .field("port", &self.port)
            .field("limits", &self.limits)
            .field("held", &self.held)
            .finish_non_exhaustive()
    }
}

/// Counts one of a [`Service`]'s threads (or connections) while it lives.
struct Counted<'a>(&'a AtomicUsize);

impl<'a> Counted<'a> {
    fn new(n: &'a AtomicUsize) -> Self {
        n.fetch_add(1, Ordering::SeqCst);
        Self(n)
    }
}

impl Drop for Counted<'_> {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

/// An address as the listener compares it: an IPv4 address mapped into IPv6 is that IPv4 one.
fn canonical(ip: IpAddr) -> IpAddr {
    ip.to_canonical()
}

impl Service {
    /// Listen on `addr` within `limits`.
    ///
    /// # Errors
    /// The address cannot be bound, or the thread cannot start.
    pub fn listen(addr: SocketAddr, limits: Limits) -> std::io::Result<Arc<Self>> {
        let listener = TcpListener::bind(addr)?;
        let service = Arc::new(Self {
            port: listener.local_addr()?.port(),
            limits,
            tickets: Mutex::new(HashMap::new()),
            held: AtomicUsize::new(0),
            peak: AtomicUsize::new(0),
            threads: AtomicUsize::new(0),
            turned_away: AtomicUsize::new(0),
            deflated: AtomicUsize::new(0),
        });
        let theirs = Arc::clone(&service);
        std::thread::Builder::new()
            .name("Bulk Patch".to_owned())
            .spawn(move || {
                for conn in listener.incoming() {
                    let Ok(stream) = conn else { continue };
                    Arc::clone(&theirs).accept(stream);
                }
            })?;
        Ok(service)
    }

    /// The port it listens on.
    #[must_use]
    pub fn port(&self) -> u16 {
        self.port
    }

    /// Its bounds.
    #[must_use]
    pub fn limits(&self) -> Limits {
        self.limits
    }

    /// Connections held now.
    #[must_use]
    pub fn held(&self) -> usize {
        self.held.load(Ordering::SeqCst)
    }

    /// The most connections held at once so far.
    #[must_use]
    pub fn peak(&self) -> usize {
        self.peak.load(Ordering::SeqCst)
    }

    /// Its threads alive now, beyond the accept loop.
    #[must_use]
    pub fn threads(&self) -> usize {
        self.threads.load(Ordering::SeqCst)
    }

    /// Connections closed at once because it held as many as it may.
    #[must_use]
    pub fn turned_away(&self) -> usize {
        self.turned_away.load(Ordering::SeqCst)
    }

    /// Records it has compressed itself, as the world held no compressed copy of them.
    #[must_use]
    pub fn deflated(&self) -> usize {
        self.deflated.load(Ordering::SeqCst)
    }

    /// Whether some ticket opens from `ip`.
    fn expects(&self, ip: IpAddr) -> bool {
        !self.limits.same_address
            || self
                .tickets
                .lock()
                .is_ok_and(|t| t.values().any(|t| t.address == canonical(ip)))
    }

    fn accept(self: Arc<Self>, stream: TcpStream) {
        let Ok(peer) = stream.peer_addr() else {
            return;
        };
        if !self.expects(peer.ip()) {
            log::info!(
                "[DDD] bulk patch: {peer} holds no ticket (none offered to it, or expired); closed"
            );
            return;
        }
        // Taken before the thread starts, so the cap holds however fast connections come.
        let held = self.held.fetch_add(1, Ordering::SeqCst) + 1;
        if held > self.limits.streams {
            self.held.fetch_sub(1, Ordering::SeqCst);
            self.turned_away.fetch_add(1, Ordering::SeqCst);
            log::info!(
                "[DDD] bulk patch: {peer} turned away, {} streams already open; it is patched over UDP",
                self.limits.streams
            );
            return;
        }
        self.peak.fetch_max(held, Ordering::SeqCst);
        self.threads.fetch_add(1, Ordering::SeqCst);
        let me = Arc::clone(&self);
        let spawned = std::thread::Builder::new()
            .name("Bulk Patch Stream".to_owned())
            .spawn(move || {
                if let Err(e) = me.serve(stream, peer.ip()) {
                    log::info!("[DDD] bulk patch stream to {peer} ended: {e}");
                }
                me.threads.fetch_sub(1, Ordering::SeqCst);
                me.held.fetch_sub(1, Ordering::SeqCst);
            });
        if spawned.is_err() {
            self.threads.fetch_sub(1, Ordering::SeqCst);
            self.held.fetch_sub(1, Ordering::SeqCst);
        }
    }

    /// A ticket for `load` from `dats`, each compressed record sent as `records` holds it, for
    /// `account`, which opens from `address` alone: its token.
    #[must_use]
    pub fn offer(
        &self,
        load: impl Into<Load>,
        dats: Arc<DatManager>,
        records: Arc<ddd_manager::CompressedRecords>,
        account: &str,
        address: IpAddr,
    ) -> Option<[u8; 16]> {
        let Load { items, manifest } = load.into();
        let mut token = [0u8; 16];
        getrandom::fill(&mut token).ok()?;
        let mut tickets = self.tickets.lock().ok()?;
        tickets.retain(|_, t| t.made.elapsed() < STALE);
        tickets.insert(
            token,
            Ticket {
                manifest,
                items,
                dats,
                records,
                account: account.to_owned(),
                address: canonical(address),
                made: Instant::now(),
            },
        );
        Some(token)
    }

    /// Take back a ticket no client has claimed; false when one has, or it is gone.
    pub fn withdraw(&self, token: &[u8; 16]) -> bool {
        self.tickets
            .lock()
            .is_ok_and(|mut t| t.remove(token).is_some())
    }

    /// The ticket `token` opens from `ip` for a stream of `version`, taken so that it opens nothing
    /// again. A token presented from another address, or for a stream of another version than its
    /// offer's, opens nothing and is left for its own client.
    fn claim(&self, (token, version): &([u8; 16], u32), ip: IpAddr) -> Option<Ticket> {
        let mut tickets = self.tickets.lock().ok()?;
        let from_its_own = tickets
            .get(token)
            .filter(|t| t.version() == *version)
            .is_some_and(|t| !self.limits.same_address || t.address == canonical(ip));
        if from_its_own {
            tickets.remove(token)
        } else {
            None
        }
    }

    fn serve(&self, mut stream: TcpStream, ip: IpAddr) -> std::io::Result<()> {
        use std::io::{Error, ErrorKind};
        // Each write waits in the socket for the client to make room, so it must block.
        stream.set_nonblocking(false)?;
        stream.set_read_timeout(Some(self.limits.hello))?;
        let mut hello = [0u8; 24];
        stream.read_exact(&mut hello)?;
        let asked = token_of(&hello)?;
        let ticket = self
            .claim(&asked, ip)
            .ok_or_else(|| Error::new(ErrorKind::PermissionDenied, "no such ticket"))?;
        stream.wait_at_most(self.limits.write)?;
        let started = Instant::now();
        let out = Patient::new(stream, self.limits.write, Instant::now);
        let (records, bytes) = self.send(out, &ticket)?;
        log_sent(&ticket, records, bytes, started, "a stream");
        Ok(())
    }

    /// The stream the hello `hello` asks for, from a client at `ip`, written to `out`: the
    /// WebSocket endpoint's patch connection, which the endpoint has held to its hello and the
    /// client paces. It takes one of [`Limits::streams`] only once the hello is one, and gives it
    /// back however it ends.
    ///
    /// # Errors
    /// The hello is not one, every stream is taken, its token opens no ticket from `ip`, or the
    /// stream fails.
    pub fn serve_hello<W: Write>(&self, hello: &[u8], ip: IpAddr, out: W) -> std::io::Result<()> {
        use std::io::{Error, ErrorKind};
        let asked = token_of(hello)?;
        let held = self.held.fetch_add(1, Ordering::SeqCst) + 1;
        let _slot = Taken(&self.held);
        if held > self.limits.streams {
            self.turned_away.fetch_add(1, Ordering::SeqCst);
            return Err(Error::new(
                ErrorKind::ConnectionRefused,
                format!(
                    "{} streams already open; it is patched over 0xF7E2s",
                    self.limits.streams
                ),
            ));
        }
        self.peak.fetch_max(held, Ordering::SeqCst);
        let ticket = self
            .claim(&asked, ip)
            .ok_or_else(|| Error::new(ErrorKind::PermissionDenied, "no such ticket"))?;
        let started = Instant::now();
        let (records, bytes) = self.send(out, &ticket)?;
        log_sent(
            &ticket,
            records,
            bytes,
            started,
            "a stream over the WebSocket",
        );
        Ok(())
    }

    /// The world's manifest, when `ticket`'s stream carries it, then every record of
    /// `ticket` down `out`, in the ticket's order, built on [`Limits::workers`] threads,
    /// then a length of 0. A worker builds a record at most [`AHEAD`] places past the last
    /// one written, so what waits to be written is bounded.
    fn send<W: Write>(&self, mut out: W, ticket: &Ticket) -> std::io::Result<(usize, u64)> {
        if let Some(bases) = &ticket.manifest {
            write_manifest(&mut out, dat_overlay::manifest(&ticket.dats, &bases.get()))?;
        }
        let next = AtomicUsize::new(0);
        // The records written so far, and whether the writer has stopped.
        let written = (Mutex::new((0usize, false)), Condvar::new());
        let (tx, rx) = std::sync::mpsc::sync_channel::<(usize, Option<Vec<u8>>)>(AHEAD);
        std::thread::scope(|s| {
            for _ in 0..self.limits.workers.max(1) {
                let tx = tx.clone();
                let (next, written) = (&next, &written);
                let (threads, deflated) = (&self.threads, &self.deflated);
                s.spawn(move || {
                    let _alive = Counted::new(threads);
                    loop {
                        let at = next.fetch_add(1, Ordering::Relaxed);
                        let Some(item) = ticket.items.get(at) else {
                            break;
                        };
                        {
                            let Ok(mut w) = written.0.lock() else { break };
                            while !w.1 && at >= w.0 + AHEAD {
                                w = match written.1.wait(w) {
                                    Ok(w) => w,
                                    Err(_) => return,
                                };
                            }
                            if w.1 {
                                break;
                            }
                        }
                        if tx.send((at, frame(ticket, item, deflated))).is_err() {
                            break;
                        }
                    }
                });
            }
            drop(tx);
            let stop = || {
                if let Ok(mut w) = written.0.lock() {
                    w.1 = true;
                }
                written.1.notify_all();
            };
            let mut out = BufWriter::with_capacity(1 << 20, out);
            let sent = write_in_order(&mut out, rx, &written);
            stop();
            if sent.is_err() {
                // A stream that has failed is not written to again on the way out: what is
                // still buffered is dropped rather than flushed into another wait.
                drop(out.into_parts());
            }
            sent
        })
    }
}

/// One of [`Limits::streams`] a WebSocket stream holds, given back as it ends.
struct Taken<'a>(&'a AtomicUsize);

impl Drop for Taken<'_> {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

/// The token and the version a hello carries: the magic, the version and the token, 24 bytes in
/// all.
fn token_of(hello: &[u8]) -> std::io::Result<([u8; 16], u32)> {
    let refused =
        || std::io::Error::new(std::io::ErrorKind::InvalidData, "not a bulk patch request");
    let hello: &[u8; 24] = hello.try_into().map_err(|_| refused())?;
    let version = u32::from_le_bytes([hello[4], hello[5], hello[6], hello[7]]);
    if hello[..4] != BULK_MAGIC || !matches!(version, BULK_VERSION | BULK_VERSION_MANIFEST) {
        return Err(refused());
    }
    let mut token = [0u8; 16];
    token.copy_from_slice(&hello[8..]);
    Ok((token, version))
}

/// The bytes of records and deletions one part of a manifest carries at most in a stream: a client
/// gives each frame half a minute, so a part is short enough for a slow line.
const MANIFEST_FRAME_BYTES: usize = 512 << 10;

/// The world's manifest `m` down `out`, in parts, each a whole message behind its length.
fn write_manifest<W: Write>(
    out: &mut W,
    m: dereth_protocol::admin::DddOverlayManifest,
) -> std::io::Result<()> {
    use std::io::{Error, ErrorKind};
    for part in dat_overlay::manifest_parts(m, MANIFEST_FRAME_BYTES) {
        let message = dereth_protocol::write_blob(&part)
            .map_err(|e| Error::new(ErrorKind::InvalidData, e.to_string()))?;
        let len = u32::try_from(message.len())
            .map_err(|e| Error::new(ErrorKind::InvalidData, e.to_string()))?;
        out.write_all(&len.to_le_bytes())?;
        out.write_all(&message)?;
    }
    out.flush()
}

/// The log line for a stream sent: `how` it went.
fn log_sent(ticket: &Ticket, records: usize, bytes: u64, started: Instant, how: &str) {
    let secs = started.elapsed().as_secs_f64();
    #[allow(clippy::cast_precision_loss)] // Megabytes for a log line.
    let mib = bytes as f64 / 1_048_576.0;
    log::info!(
        "[DDD] client {} took the patch as {how}: {records} records, {mib:.1} MiB in {secs:.1} s ({:.1} MiB/s)",
        ticket.account,
        mib / secs.max(1e-3)
    );
}

/// How far past the last record written a worker may build one.
const AHEAD: usize = 64;

/// The frames `rx` brings, each tagged with its place in the ticket, written to `out` in the
/// ticket's order (a frame of `None` is a record that could not be read, and is skipped), then a
/// length of 0: the records and bytes written. `written` holds how many places are done.
fn write_in_order<W: Write>(
    out: &mut W,
    rx: std::sync::mpsc::Receiver<(usize, Option<Vec<u8>>)>,
    written: &(Mutex<(usize, bool)>, Condvar),
) -> std::io::Result<(usize, u64)> {
    let (mut records, mut bytes) = (0usize, 0u64);
    let mut waiting: std::collections::BTreeMap<usize, Option<Vec<u8>>> =
        std::collections::BTreeMap::new();
    let mut due = 0usize;
    for (at, frame) in rx {
        waiting.insert(at, frame);
        while let Some(frame) = waiting.remove(&due) {
            if let Some(frame) = frame {
                out.write_all(&frame)?;
                records += 1;
                bytes += frame.len() as u64;
            }
            due += 1;
            if let Ok(mut w) = written.0.lock() {
                w.0 = due;
            }
            written.1.notify_all();
        }
    }
    out.write_all(&0u32.to_le_bytes())?;
    out.flush()?;
    Ok((records, bytes))
}

/// A connection whose writes wait for room in it, as a blocking socket's do.
trait Room: Write {
    /// Make a write wait at most `most` for room before it reports would-block.
    fn wait_at_most(&mut self, most: Duration) -> std::io::Result<()>;
}

impl Room for TcpStream {
    fn wait_at_most(&mut self, most: Duration) -> std::io::Result<()> {
        self.set_write_timeout(Some(most))
    }
}

impl<R: Room> Room for &mut R {
    fn wait_at_most(&mut self, most: Duration) -> std::io::Result<()> {
        (**self).wait_at_most(most)
    }
}

/// A client's connection as the stream writes to it. A write that finds no room in the client's
/// socket (it reports would-block when its wait for room runs out, or when it wakes early) waits
/// again for what is left of `stall`, and goes on from the byte the client last took: a write
/// reports only bytes the client took, so none is lost or sent twice. A write the client takes
/// nothing of for `stall`, by `now`, fails as timed out; so does one whose socket reports its wait
/// running out as timed out itself, at the same bound. One cut short by a signal is tried again;
/// any other error ends it.
struct Patient<W, C> {
    inner: W,
    stall: Duration,
    now: C,
    /// Whether the socket's wait was cut to what was left of a write's bound, to be set back.
    cut: bool,
}

impl<W: Room, C: FnMut() -> Instant> Patient<W, C> {
    fn new(inner: W, stall: Duration, now: C) -> Self {
        Self {
            inner,
            stall,
            now,
            cut: false,
        }
    }
}

impl<W: Room, C: FnMut() -> Instant> Write for Patient<W, C> {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        use std::io::{Error, ErrorKind};
        if self.cut {
            self.inner.wait_at_most(self.stall)?;
            self.cut = false;
        }
        let since = (self.now)();
        loop {
            match self.inner.write(buf) {
                Err(e) if e.kind() == ErrorKind::Interrupted => {}
                Err(e) if e.kind() == ErrorKind::WouldBlock => {
                    let waited = (self.now)().saturating_duration_since(since);
                    let left = self.stall.saturating_sub(waited);
                    if left.is_zero() {
                        return Err(Error::new(
                            ErrorKind::TimedOut,
                            format!("the client took nothing for {} s", self.stall.as_secs()),
                        ));
                    }
                    self.inner.wait_at_most(left)?;
                    self.cut = true;
                }
                done => return done,
            }
        }
    }

    fn flush(&mut self) -> std::io::Result<()> {
        loop {
            match self.inner.flush() {
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
                done => return done,
            }
        }
    }
}

/// `item` of `ticket` behind its length, as the stream sends it (with its opcode, where the stream
/// carries more than records), or `None` when it cannot be read.
/// A compressed record goes as the world's shared copy of it; one the world holds no copy of is
/// compressed here, and counted in `deflated`.
fn frame(ticket: &Ticket, item: &BulkItem, deflated: &AtomicUsize) -> Option<Vec<u8>> {
    let shared = item
        .compress
        .then(|| {
            ddd_manager::shared_dat_file_contents(&ticket.dats, &ticket.records, item.id, item.db)
        })
        .flatten();
    let contents = shared.or_else(|| {
        let level = item.compress.then_some(LEVEL);
        if item.compress {
            deflated.fetch_add(1, Ordering::Relaxed);
        }
        ddd_manager::dat_file_contents(&ticket.dats, item.id, item.db, level)
    });
    let Some(contents) = contents else {
        log::warn!("[DDD] bulk patch: 0x{:08X} could not be read", item.id);
        return None;
    };
    let record = ddd_data_body(contents, item.db);
    let body = if ticket.version() == BULK_VERSION {
        dereth_protocol::write_body(&record)
    } else {
        dereth_protocol::write_blob(&record)
    }
    .ok()?;
    let len = u32::try_from(body.len()).ok()?;
    let mut frame = Vec::with_capacity(4 + body.len());
    frame.extend_from_slice(&len.to_le_bytes());
    frame.extend_from_slice(&body);
    Some(frame)
}

static SERVICE: OnceLock<Arc<Service>> = OnceLock::new();

/// Listen for streams on `addr` within `limits`, as the world's one listener.
///
/// # Errors
/// The address cannot be bound, the thread cannot start, or the world already listens.
pub fn start(addr: SocketAddr, limits: Limits) -> std::io::Result<SocketAddr> {
    let service = Service::listen(addr, limits)?;
    let bound = SocketAddr::new(addr.ip(), service.port());
    SERVICE.set(service).map_err(|_| {
        std::io::Error::new(
            std::io::ErrorKind::AddrInUse,
            "the patch stream already listens",
        )
    })?;
    Ok(bound)
}

/// The world's listener, once [`start`] listens.
#[must_use]
pub fn service() -> Option<&'static Arc<Service>> {
    SERVICE.get()
}

/// Whether the server's WebSocket endpoint serves the stream.
static OVER_WEBSOCKET: AtomicBool = AtomicBool::new(false);

/// The server's WebSocket endpoint serves the stream through [`Service::serve_hello`].
pub fn serve_over_websocket() {
    OVER_WEBSOCKET.store(true, Ordering::SeqCst);
}

/// Whether a client playing over the server's WebSocket endpoint can be offered the stream: the
/// world listens for it ([`start`]) and the endpoint serves it ([`serve_over_websocket`]).
#[must_use]
pub fn over_websocket() -> bool {
    service().is_some() && OVER_WEBSOCKET.load(Ordering::SeqCst)
}

/// The world's stream port, once [`start`] listens.
#[must_use]
pub fn port() -> Option<u32> {
    service().map(|s| u32::from(s.port()))
}

/// [`Service::withdraw`] on the world's listener.
pub fn withdraw(token: &[u8; 16]) -> bool {
    service().is_some_and(|s| s.withdraw(token))
}

/// The manifest a session's stream was to carry, sent over the game connection instead: once, and
/// ahead of the records that go the same way.
pub fn send_manifest(w: &mut World, session: SessionId, bases: &dat_overlay::KeptBases) {
    let messages = dat_overlay::game_messages_overlay_manifest(
        dat_overlay::manifest(&w.dats, &bases.get()),
        true,
    );
    crate::network::game_messages::game_message::enqueue_send_many(w, session, messages);
}

/// A session whose offer is past its deadline: unclaimed, its records go back to `0xF7E2`, behind
/// the manifest when the stream was to carry it; claimed, the stream carries them, and a decline
/// brings back what it did not.
pub fn expire(w: &mut World, session: SessionId) {
    let now = w.now.utc;
    let Some(s) = w.sessions.get_mut(session) else {
        return;
    };
    let Some(p) = s.bulk.as_mut() else {
        return;
    };
    if p.claimed || now < p.deadline {
        return;
    }
    if withdraw(&p.token) {
        let items = std::mem::take(&mut p.items);
        let manifest = p.manifest.take();
        s.bulk = None;
        if let Some(bases) = manifest {
            send_manifest(w, session, &bases);
        }
        let Some(s) = w.sessions.get_mut(session) else {
            return;
        };
        let n = items.len();
        for (id, db) in items {
            s.add_to_ddd_queue(id, db);
        }
        log::info!("[DDD] a bulk patch stream was not collected: its {n} records go as 0xF7E2s");
    } else {
        p.claimed = true;
    }
}

/// The records of `pending` a client names in `0xF7EE`, by `(dat_file_type, dat_file_id, id)`,
/// or all of them when it names none, taken out of `pending` so that none goes twice.
pub fn take_declined(
    pending: &mut BulkPending,
    named: &[(u32, u32, u32)],
) -> Vec<(u32, DatDatabaseType)> {
    if named.is_empty() {
        return std::mem::take(&mut pending.items);
    }
    let named: HashSet<(DatDatabaseType, u32)> = named
        .iter()
        .filter_map(|&(t, f, id)| {
            let db = match (t, f) {
                (0, 1) => DatDatabaseType::Portal,
                (1, 2) => DatDatabaseType::Cell,
                (1, 3) => DatDatabaseType::Language,
                (t, 1) if t.cast_signed() == ddd_manager::HI_FI_STRING_AS_INT => {
                    DatDatabaseType::HighRes
                }
                _ => return None,
            };
            Some((db, id))
        })
        .collect();
    let (again, kept) = std::mem::take(&mut pending.items)
        .into_iter()
        .partition(|(id, db)| named.contains(&(*db, *id)));
    pending.items = kept;
    again
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::collections::BTreeMap;
    use std::io::{Error, ErrorKind, Write};
    use std::net::Ipv4Addr;
    use std::rc::Rc;
    use std::sync::atomic::AtomicUsize;
    use std::sync::{Arc, Mutex};
    use std::time::{Duration, Instant};

    use empyrean_dat::{DatDatabaseType, FakeDats};

    use super::{BulkItem, Limits, Patient, Room, Service, Ticket};

    const FIRST: u32 = 0x0600_0100;
    const RECORDS: u32 = 24;
    /// Most records go uncompressed at this size, so the stream is larger than the writer's
    /// buffer and is written while the workers still build it.
    const SIZE: usize = 96 * 1024;
    const STALL: Duration = Duration::from_secs(300);
    /// [`STALL`] in the one-second waits of [`Socket`].
    const STALL_WAITS: usize = 300;

    fn service() -> Service {
        Service {
            port: 0,
            limits: Limits {
                workers: 3,
                ..Limits::default()
            },
            tickets: Mutex::default(),
            held: AtomicUsize::new(0),
            peak: AtomicUsize::new(0),
            threads: AtomicUsize::new(0),
            turned_away: AtomicUsize::new(0),
            deflated: AtomicUsize::new(0),
        }
    }

    fn ticket() -> Ticket {
        let mut fake = FakeDats::new();
        for n in 0..RECORDS {
            let bytes = (0..SIZE)
                .map(|i| u8::try_from((i * 7 + n as usize * 13) % 251).expect("a byte"))
                .collect();
            fake = fake.with_raw(DatDatabaseType::Portal, FIRST + n, bytes);
        }
        Ticket {
            manifest: None,
            items: (0..RECORDS)
                .map(|n| BulkItem {
                    id: FIRST + n,
                    db: DatDatabaseType::Portal,
                    compress: n % 4 == 0,
                })
                .collect(),
            dats: fake.build().expect("fake dats"),
            records: Arc::default(),
            account: "a client".to_owned(),
            address: Ipv4Addr::LOCALHOST.into(),
            made: Instant::now(),
        }
    }

    /// The hello for `token`.
    fn hello(token: [u8; 16]) -> Vec<u8> {
        let mut h = super::BULK_MAGIC.to_vec();
        h.extend_from_slice(&super::BULK_VERSION.to_le_bytes());
        h.extend_from_slice(&token);
        h
    }

    /// `service` holding [`ticket`] under `token`.
    fn holding(service: &Service, token: [u8; 16]) {
        service
            .tickets
            .lock()
            .expect("tickets")
            .insert(token, ticket());
    }

    /// The whole stream as a client that never pauses takes it.
    fn whole(service: &Service, ticket: &Ticket) -> Vec<u8> {
        let mut out = Vec::new();
        service.send(&mut out, ticket).expect("the stream");
        out
    }

    /// Where each frame of `stream` starts, its closing length of 0 last.
    fn frame_starts(stream: &[u8]) -> Vec<usize> {
        let mut starts = vec![0];
        let mut at = 0;
        loop {
            let len = u32::from_le_bytes(stream[at..at + 4].try_into().expect("a length"));
            if len == 0 {
                return starts;
            }
            at += 4 + len as usize;
            starts.push(at);
        }
    }

    /// A client's socket: a write takes at most `chunk` bytes and never runs past an offset in
    /// `refusals`; one that starts there fails with that offset's errors first, in turn, as a
    /// socket with no room reports would-block. Each would-block is a second gone on `clock`,
    /// the wait the socket made before giving up. From `stops_at` on it takes nothing ever again.
    struct Socket {
        took: Vec<u8>,
        chunk: usize,
        refusals: BTreeMap<usize, Vec<ErrorKind>>,
        stops_at: Option<usize>,
        clock: Rc<Cell<Duration>>,
        /// Writes refused, would-block or otherwise.
        refused: usize,
        /// Each time a write was told how long it may wait for room.
        waits: Vec<Duration>,
    }

    impl Room for Socket {
        fn wait_at_most(&mut self, most: Duration) -> std::io::Result<()> {
            self.waits.push(most);
            Ok(())
        }
    }

    impl Socket {
        fn new(clock: &Rc<Cell<Duration>>) -> Self {
            Self {
                took: Vec::new(),
                chunk: 4093,
                refusals: BTreeMap::new(),
                stops_at: None,
                clock: Rc::clone(clock),
                refused: 0,
                waits: Vec::new(),
            }
        }

        fn refuse(&mut self, kind: ErrorKind) -> std::io::Result<usize> {
            self.refused += 1;
            if kind == ErrorKind::WouldBlock {
                self.clock.set(self.clock.get() + Duration::from_secs(1));
            }
            Err(Error::from(kind))
        }
    }

    impl Write for Socket {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            let at = self.took.len();
            if self.stops_at.is_some_and(|s| at >= s) {
                return self.refuse(ErrorKind::WouldBlock);
            }
            if let Some(kind) = self.refusals.get_mut(&at).and_then(|k| {
                let kind = k.first().copied();
                if kind.is_some() {
                    k.remove(0);
                }
                kind
            }) {
                return self.refuse(kind);
            }
            let next = self
                .refusals
                .range(at + 1..)
                .find(|(_, k)| !k.is_empty())
                .map(|(o, _)| *o)
                .into_iter()
                .chain(self.stops_at)
                .min();
            let n = buf
                .len()
                .min(self.chunk)
                .min(next.map_or(usize::MAX, |o| o - at));
            self.took.extend_from_slice(&buf[..n]);
            Ok(n)
        }

        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    /// A clock that moves only when the socket says it waited.
    fn clock(at: &Rc<Cell<Duration>>) -> impl FnMut() -> Instant {
        let origin = Instant::now();
        let at = Rc::clone(at);
        move || origin + at.get()
    }

    /// Divergence: V519
    ///
    /// A hello over the WebSocket endpoint takes the same bytes as the TCP stream, and opens its
    /// ticket once: a second hello with the token is refused, and the stream it held is given back.
    #[test]
    fn a_hello_over_the_websocket_takes_the_tcp_streams_bytes_and_opens_its_ticket_once() {
        let service = service();
        let expected = whole(&service, &ticket());
        holding(&service, [7; 16]);
        let mut out = Vec::new();
        service
            .serve_hello(&hello([7; 16]), Ipv4Addr::LOCALHOST.into(), &mut out)
            .expect("the stream");
        assert_eq!(out, expected);
        let again = service.serve_hello(&hello([7; 16]), Ipv4Addr::LOCALHOST.into(), Vec::new());
        assert_eq!(
            again.map_err(|e| e.kind()),
            Err(ErrorKind::PermissionDenied)
        );
        assert_eq!((service.held(), service.peak()), (0, 1));
    }

    /// Divergence: V519
    ///
    /// A hello from an address other than its session's opens nothing, and leaves the ticket for
    /// its own client.
    #[test]
    fn a_hello_from_another_address_opens_nothing_and_leaves_the_ticket() {
        let service = service();
        holding(&service, [7; 16]);
        let elsewhere = service.serve_hello(
            &hello([7; 16]),
            Ipv4Addr::new(192, 0, 2, 7).into(),
            Vec::new(),
        );
        assert_eq!(
            elsewhere.map_err(|e| e.kind()),
            Err(ErrorKind::PermissionDenied)
        );
        assert!(service
            .serve_hello(&hello([7; 16]), Ipv4Addr::LOCALHOST.into(), Vec::new())
            .is_ok());
    }

    /// Divergence: V519
    ///
    /// What is no hello takes none of the streams and claims nothing; past the streams it may hold,
    /// a hello is refused and its ticket kept for when one is free.
    #[test]
    fn what_is_no_hello_takes_no_stream_and_past_the_cap_a_ticket_is_kept() {
        let mut service = service();
        service.limits.streams = 1;
        holding(&service, [7; 16]);
        for junk in [&b"junk"[..], &[0u8; 24][..], &hello([7; 16])[..23]] {
            let refused = service.serve_hello(junk, Ipv4Addr::LOCALHOST.into(), Vec::new());
            assert_eq!(refused.map_err(|e| e.kind()), Err(ErrorKind::InvalidData));
        }
        assert_eq!((service.peak(), service.turned_away()), (0, 0));
        service.held.store(1, std::sync::atomic::Ordering::SeqCst);
        let busy = service.serve_hello(&hello([7; 16]), Ipv4Addr::LOCALHOST.into(), Vec::new());
        assert_eq!(
            busy.map_err(|e| e.kind()),
            Err(ErrorKind::ConnectionRefused)
        );
        assert_eq!((service.held(), service.turned_away()), (1, 1));
        service.held.store(0, std::sync::atomic::Ordering::SeqCst);
        assert!(service
            .serve_hello(&hello([7; 16]), Ipv4Addr::LOCALHOST.into(), Vec::new())
            .is_ok());
    }

    /// Divergence: V519
    ///
    /// A client whose socket has no room, again and again and at awkward places (before the
    /// first byte, inside a record's length, inside its body, past the writer's buffer, inside
    /// the closing length), and once for most of the bound in one go, is waited for each time:
    /// the stream goes on from the byte it stopped at, and the client takes every byte once.
    #[test]
    fn a_client_whose_socket_fills_mid_stream_is_waited_for_and_takes_every_byte_once() {
        let (service, ticket) = (service(), ticket());
        let want = whole(&service, &ticket);
        let starts = frame_starts(&want);
        assert_eq!(starts.len(), RECORDS as usize + 1);
        let end = *starts.last().expect("the end");
        assert!(want.len() > 1 << 20, "larger than the writer's buffer");

        let at = Rc::new(Cell::new(Duration::ZERO));
        let mut socket = Socket::new(&at);
        let blocked = |n: usize| vec![ErrorKind::WouldBlock; n];
        let mut mixed = blocked(2);
        mixed.insert(1, ErrorKind::Interrupted);
        for (offset, kinds) in [
            (0, blocked(3)),
            (2, mixed),
            (starts[1] + 4 + 1000, blocked(5)),
            (starts[5] + 3, blocked(2)),
            ((1 << 20) + 17, blocked(STALL_WAITS - 1)),
            (starts[RECORDS as usize - 1] + 1, blocked(4)),
            (end + 2, blocked(3)),
        ] {
            socket.refusals.insert(offset, kinds);
        }
        let refusals: usize = socket.refusals.values().map(Vec::len).sum();

        let sent = service.send(Patient::new(&mut socket, STALL, clock(&at)), &ticket);
        assert_eq!(
            sent.expect("the stream completes"),
            (RECORDS as usize, u64::try_from(end).expect("a size"))
        );
        assert!(socket.took == want, "every byte once, in order");
        assert_eq!(socket.refused, refusals, "each refusal met once");
        // The whole bound is set back before the next write after each pause but the last.
        assert!(
            socket.waits.iter().all(|w| *w <= STALL),
            "no wait past the bound"
        );
        assert_eq!(socket.waits.iter().filter(|w| **w == STALL).count(), 6);
        assert_eq!(service.threads(), 0, "its workers have ended");
    }

    /// Divergence: V519
    ///
    /// A client that takes nothing for the whole bound is dropped: the stream fails as timed out
    /// having sent what the client took, its workers end, and nothing more is written to it on
    /// the way out.
    #[test]
    fn a_client_that_takes_nothing_for_the_whole_bound_is_dropped() {
        let (service, ticket) = (service(), ticket());
        let want = whole(&service, &ticket);
        let stops_at = (3 << 19) + 5;

        let at = Rc::new(Cell::new(Duration::ZERO));
        let mut socket = Socket::new(&at);
        socket.stops_at = Some(stops_at);
        let sent = service.send(Patient::new(&mut socket, STALL, clock(&at)), &ticket);
        let e = sent.expect_err("dropped");
        assert_eq!(e.kind(), ErrorKind::TimedOut, "{e}");
        assert!(socket.took == want[..stops_at], "what it took, as sent");
        assert_eq!(
            socket.refused, STALL_WAITS,
            "one wait a second until the bound, and none after it"
        );
        let left = (1..STALL_WAITS)
            .rev()
            .map(|s| Duration::from_secs(u64::try_from(s).expect("seconds")));
        assert!(
            socket.waits.iter().copied().eq(left),
            "each wait for what is left of the bound: {:?}",
            socket.waits
        );
        assert_eq!(service.threads(), 0, "its workers have ended");
    }

    /// Divergence: V519
    ///
    /// Any other failure of the client's socket ends the stream at once.
    #[test]
    fn any_other_socket_error_ends_the_stream_at_once() {
        let (service, ticket) = (service(), ticket());
        let at = Rc::new(Cell::new(Duration::ZERO));
        let mut socket = Socket::new(&at);
        socket
            .refusals
            .insert(40_000, vec![ErrorKind::BrokenPipe; 5]);
        let sent = service.send(Patient::new(&mut socket, STALL, clock(&at)), &ticket);
        assert_eq!(sent.expect_err("ended").kind(), ErrorKind::BrokenPipe);
        assert_eq!(socket.refused, 1, "not tried again");
        assert_eq!(service.threads(), 0, "its workers have ended");
    }
}
