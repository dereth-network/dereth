//! The WebSocket endpoint, one more kind of client endpoint beside a server's UDP listeners.
//!
//! A browser cannot send UDP, so a browser client sends each datagram as one binary WebSocket
//! message behind a two-byte port (`dereth_transport::web_frame`, specified in
//! `docs/networking/05-websocket-frame.md`). Each connection is one client address to the
//! sessions: its datagrams reach the server's sessions exactly as a UDP client's do, each with the
//! index of the port the frame names in the connection's run of them (`web_frame::PortRun`), and
//! what the sessions send to that address goes back over the same connection, framed with the port
//! it came from. Everything above the transport (the packets, the checksums and the key stream,
//! the sessions, the world) is the same. The server says how many ports a connection numbers, and
//! what each index is to it.
//!
//! One thread accepts, and one thread per connection carries its frames both ways, polling its
//! socket every [`POLL`] and the datagrams queued for it in between, as the web relay does. What a
//! connection received goes into one channel the server's thread drains ([`Endpoint::try_recv`]),
//! beside its UDP listeners.
//!
//! The rules it keeps:
//!
//! - **TLS by default.** With a certificate and key it serves `wss://` (rustls). Plain `ws://` only
//!   where the settings allow it ([`WebSocketSettings::validate`]): on loopback, or behind a
//!   reverse proxy that terminates TLS.
//! - **Origins.** A browser page may connect only from an origin the settings list; none listed
//!   refuses every page. A connection that sends no `Origin` is not a browser page, and is
//!   accepted.
//! - **The client's address** is the connection's peer, or, from a trusted proxy, the last address
//!   in its `X-Forwarded-For` header; with the peer's port it is the session's address.
//! - **Limits.** Connections open at once from one client address, and an idle timeout, after
//!   which the connection is closed. A connection takes a thread only with a turn at a handshake:
//!   so many at once from one address, as many as it may hold open, and [`MAX_HANDSHAKES`] in all;
//!   past them it is closed as it is accepted. A handshake has [`HANDSHAKE_TIMEOUT`] in all, however
//!   slowly its bytes come. A proxy's clients are told apart only by their handshakes, so a trusted
//!   proxy is held to the limit in all alone. IPv6 addresses count by their /64, what one household
//!   is given.
//! - **A client that stops reading** is closed once what is waiting for it has gone nowhere for
//!   [`WRITE_STALL`]: nothing here waits on it, and what waits for it stays small.
//! - **The will.** When a connection closes, however it closes, its will's datagrams are delivered
//!   as if the client had sent them, so a page that went away logs off at once.
//!
//! - **The patch stream.** A server that serves one ([`EndpointConfig::patch`]) takes a connection
//!   that asks for a path ending in [`PATCH_PATH`] as a patch stream rather than a client's
//!   datagrams: one in place of the stream a desktop client reads over TCP. Its first message is
//!   its hello, which the server's [`PatchRoute`] answers with the stream's bytes, in binary
//!   messages of at most [`PATCH_MESSAGE`]. Only the client paces it: the stream sends
//!   [`PATCH_WINDOW`] at first, and then only as many bytes as the client grants in its own
//!   messages (each a `u32`, little-endian), never holding more than [`PATCH_MOST_CREDIT`] that the
//!   client has granted and it has not yet sent. A connection that has not yet sent its hello has
//!   [`PATCH_HELLO`] to send it, and holds a handshake's turn while it waits; at most
//!   [`PATCH_WAITING_PER_IP`] wait at once from one client address. A patch stream is no client's
//!   address and leaves no will. A server with no route refuses the path (`404`).
//!
//! A connection's address stays reserved for a while after it closes ([`RETIRED_FOR`]), so what the
//! sessions still send to it is dropped here rather than sent as a UDP datagram to the same
//! address. A UDP client and a WebSocket connection could in principle share an address (the same
//! IP, and a UDP port equal to a TCP port); the WebSocket connection's traffic then wins.

use std::collections::HashMap;
use std::io::{self, Read, Write};
use std::net::{IpAddr, SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use dereth_transport::web_frame::{self, PortRun};
use tungstenite::handshake::server::{ErrorResponse, Request, Response};
use tungstenite::{Message, WebSocket};

use crate::settings::WebSocketSettings;

/// How long a connection's read waits before it looks at what is queued for it.
pub const POLL: Duration = Duration::from_millis(2);

/// How long the TLS and WebSocket handshakes may take, together.
pub const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(10);

/// How many handshakes may be under way at once, from everywhere.
pub const MAX_HANDSHAKES: usize = 256;

/// How long what is waiting for a client may go nowhere before its connection is closed.
pub const WRITE_STALL: Duration = Duration::from_secs(10);

/// How long a closed connection's address stays reserved.
pub const RETIRED_FOR: Duration = Duration::from_secs(600);

/// The path a patch stream's connection asks for, or ends with (behind a proxy that serves the
/// endpoint under a path of its own).
pub const PATCH_PATH: &str = "/patch";

/// How long a patch stream's connection may take, after its handshake, to send its hello.
pub const PATCH_HELLO: Duration = Duration::from_secs(10);

/// Patch stream connections from one client address that may wait at once to send their hello.
pub const PATCH_WAITING_PER_IP: u32 = 2;

/// The bytes a patch stream sends before the client has granted any.
pub const PATCH_WINDOW: u64 = 4 << 20;

/// The most a patch stream holds of what the client has granted and it has not yet sent, whatever
/// the client grants.
pub const PATCH_MOST_CREDIT: u64 = 16 << 20;

/// The largest binary message a patch stream sends.
pub const PATCH_MESSAGE: usize = 64 << 10;

/// What a server serves a patch stream with.
pub trait PatchRoute: Send + Sync {
    /// Serve the patch stream whose hello is `hello`, from the client at `ip`, writing its bytes to
    /// `out`, which sends them as the client grants them.
    ///
    /// # Errors
    /// The hello opens no stream, or the stream fails; the connection is closed with the reason.
    fn serve(&self, hello: &[u8], ip: IpAddr, out: &mut PatchSocket<'_>) -> io::Result<()>;
}

/// A server's [`PatchRoute`], shared by the connections that take it.
#[derive(Clone)]
pub struct PatchHandler(pub Arc<dyn PatchRoute>);

impl std::fmt::Debug for PatchHandler {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("PatchHandler")
    }
}

/// Whether `path` asks for the patch stream.
#[must_use]
pub fn asks_for_patch(path: &str) -> bool {
    path.ends_with(PATCH_PATH)
}

/// A datagram a connection received.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Inbound {
    /// The port the frame named, as its index in the connection's run of ports.
    pub port: u16,
    /// The connection's session address.
    pub from: SocketAddr,
    pub bytes: Vec<u8>,
}

/// The endpoint's settings, checked.
#[derive(Debug, Clone)]
pub struct EndpointConfig {
    pub listen: SocketAddr,
    /// `None` serves plain `ws://`.
    pub tls: Option<Arc<rustls::ServerConfig>>,
    pub allowed_origins: Vec<String>,
    pub trusted_proxies: Vec<IpAddr>,
    /// `None` is unlimited.
    pub max_per_ip: Option<u32>,
    pub idle_timeout: Duration,
    /// Handshakes under way at once, from everywhere.
    pub max_handshakes: usize,
    /// How long a handshake may take.
    pub handshake_timeout: Duration,
    /// How long what is waiting for a client may go nowhere.
    pub write_stall: Duration,
    /// What serves a patch stream; `None` refuses [`PATCH_PATH`].
    pub patch: Option<PatchHandler>,
    /// How long a patch stream's connection may take to send its hello.
    pub patch_hello: Duration,
}

impl EndpointConfig {
    /// The endpoint's settings from `[server.websocket]`, the certificate and key read. `base` is
    /// the directory relative paths are resolved against.
    ///
    /// # Errors
    /// A setting that cannot be served, or a certificate or key that cannot be read.
    pub fn from_settings(
        s: &WebSocketSettings,
        resolve: impl Fn(&str) -> std::path::PathBuf,
    ) -> Result<Self, String> {
        let (listen, tls) = s.validate().map_err(|e| e.to_string())?;
        let tls = if tls {
            Some(Arc::new(tls_config(
                &resolve(&s.tls_certificate),
                &resolve(&s.tls_private_key),
            )?))
        } else {
            None
        };
        Ok(Self {
            listen,
            tls,
            allowed_origins: s.allowed_origins.clone(),
            trusted_proxies: s.trusted_proxy_addresses().map_err(|e| e.to_string())?,
            max_per_ip: u32::try_from(s.maximum_connections_per_ip_address).ok(),
            idle_timeout: Duration::from_secs(u64::from(s.idle_timeout.max(1))),
            max_handshakes: MAX_HANDSHAKES,
            handshake_timeout: HANDSHAKE_TIMEOUT,
            write_stall: WRITE_STALL,
            patch: None,
            patch_hello: PATCH_HELLO,
        })
    }

    /// A plain loopback endpoint on `listen` that admits `origins`, for tests.
    #[must_use]
    pub fn plain(listen: SocketAddr, origins: &[&str]) -> Self {
        Self {
            listen,
            tls: None,
            allowed_origins: origins.iter().map(|o| (*o).to_owned()).collect(),
            trusted_proxies: Vec::new(),
            max_per_ip: None,
            idle_timeout: Duration::from_secs(60),
            max_handshakes: MAX_HANDSHAKES,
            handshake_timeout: HANDSHAKE_TIMEOUT,
            write_stall: WRITE_STALL,
            patch: None,
            patch_hello: PATCH_HELLO,
        }
    }
}

/// The server's TLS settings: the PEM certificate chain and private key.
///
/// # Errors
/// A file that cannot be read or parsed, or a key that does not suit the certificate.
pub fn tls_config(
    certificate: &std::path::Path,
    key: &std::path::Path,
) -> Result<rustls::ServerConfig, String> {
    use rustls::pki_types::pem::PemObject;
    use rustls::pki_types::{CertificateDer, PrivateKeyDer};
    let chain = CertificateDer::pem_file_iter(certificate)
        .and_then(|it| it.collect::<Result<Vec<_>, _>>())
        .map_err(|e| format!("{}: {e}", certificate.display()))?;
    if chain.is_empty() {
        return Err(format!("{}: no certificate", certificate.display()));
    }
    let key = PrivateKeyDer::from_pem_file(key).map_err(|e| format!("{}: {e}", key.display()))?;
    rustls::ServerConfig::builder_with_provider(Arc::new(rustls::crypto::ring::default_provider()))
        .with_safe_default_protocol_versions()
        .map_err(|e| e.to_string())?
        .with_no_client_auth()
        .with_single_cert(chain, key)
        .map_err(|e| format!("the certificate and key: {e}"))
}

/// Whether a page from `origin` may connect: no `Origin` (not a browser page), or one listed,
/// compared without case and without a trailing slash.
#[must_use]
pub fn origin_allowed(origin: Option<&str>, allowed: &[String]) -> bool {
    let Some(origin) = origin else {
        return true;
    };
    let origin = origin.trim_end_matches('/');
    allowed
        .iter()
        .any(|a| a.trim_end_matches('/').eq_ignore_ascii_case(origin))
}

/// The client's address: from a trusted proxy, the last address its `X-Forwarded-For` names;
/// otherwise the peer's.
#[must_use]
pub fn client_ip(peer: IpAddr, forwarded_for: Option<&str>, trusted: &[IpAddr]) -> IpAddr {
    if !trusted.contains(&peer) {
        return peer;
    }
    forwarded_for
        .and_then(|v| v.rsplit(',').next())
        .and_then(|a| a.trim().parse().ok())
        .unwrap_or(peer)
}

/// What a limit on one address counts by: the address, or an IPv6 address's /64.
#[must_use]
pub fn holder_of(ip: IpAddr) -> IpAddr {
    match ip.to_canonical() {
        IpAddr::V6(v6) => IpAddr::V6(std::net::Ipv6Addr::from(
            u128::from(v6) & !u128::from(u64::MAX),
        )),
        v4 => v4,
    }
}

/// Whether a connection last heard from at `heard` has gone quiet for longer than `timeout` by `now`.
#[must_use]
pub fn gone_idle(heard: Instant, now: Instant, timeout: Duration) -> bool {
    now.saturating_duration_since(heard) > timeout
}

/// One datagram for a connection: the index of the server port it comes from, and its bytes.
type Queued = (u16, Vec<u8>);

/// An open connection.
#[derive(Debug)]
struct Open {
    queue: Sender<Queued>,
    /// The port of its first datagram, once it has sent one.
    first_port: Option<u16>,
}

/// What the endpoint shares between its threads.
#[derive(Debug, Default)]
struct Shared {
    /// Each open connection's queue, by session address.
    open: HashMap<SocketAddr, Open>,
    /// Addresses of closed connections, and when they closed.
    retired: HashMap<SocketAddr, Instant>,
    /// Open connections per holder ([`holder_of`]).
    per_ip: HashMap<IpAddr, u32>,
    /// Handshakes under way per holder, and in all.
    handshaking: HashMap<IpAddr, u32>,
    handshakes: usize,
    /// Patch stream connections waiting to send their hello, per holder.
    patch_waiting: HashMap<IpAddr, u32>,
}

/// A patch stream connection's place among those waiting to send their hello, given back however
/// its thread ends.
#[derive(Debug)]
struct PatchWaiting {
    shared: Arc<Mutex<Shared>>,
    holder: IpAddr,
}

impl PatchWaiting {
    /// A place for a connection from `holder`, unless [`PATCH_WAITING_PER_IP`] already wait.
    fn take(shared: &Arc<Mutex<Shared>>, holder: IpAddr) -> Option<Self> {
        let mut s = lock(shared);
        let n = s.patch_waiting.entry(holder).or_insert(0);
        if *n >= PATCH_WAITING_PER_IP {
            return None;
        }
        *n += 1;
        drop(s);
        Some(Self {
            shared: Arc::clone(shared),
            holder,
        })
    }
}

impl Drop for PatchWaiting {
    fn drop(&mut self) {
        let mut s = lock(&self.shared);
        if let Some(n) = s.patch_waiting.get_mut(&self.holder) {
            *n = n.saturating_sub(1);
            if *n == 0 {
                s.patch_waiting.remove(&self.holder);
            }
        }
    }
}

/// A connection's turn at a handshake, given back however its thread ends.
#[derive(Debug)]
struct HandshakeTurn {
    shared: Arc<Mutex<Shared>>,
    /// Its holder, unless it comes through a trusted proxy.
    holder: Option<IpAddr>,
}

impl HandshakeTurn {
    /// A turn for a connection from `peer`, if the limits leave it one.
    fn take(shared: &Arc<Mutex<Shared>>, config: &EndpointConfig, peer: IpAddr) -> Option<Self> {
        let holder = (!config.trusted_proxies.contains(&peer)).then(|| holder_of(peer));
        let mut s = lock(shared);
        if s.handshakes >= config.max_handshakes {
            return None;
        }
        if let (Some(holder), Some(max)) = (holder, config.max_per_ip) {
            if s.handshaking.get(&holder).copied().unwrap_or(0) >= max {
                return None;
            }
        }
        s.handshakes += 1;
        if let Some(holder) = holder {
            *s.handshaking.entry(holder).or_insert(0) += 1;
        }
        drop(s);
        Some(Self {
            shared: Arc::clone(shared),
            holder,
        })
    }
}

impl Drop for HandshakeTurn {
    fn drop(&mut self) {
        let mut s = lock(&self.shared);
        s.handshakes = s.handshakes.saturating_sub(1);
        if let Some(holder) = self.holder {
            if let Some(n) = s.handshaking.get_mut(&holder) {
                *n = n.saturating_sub(1);
                if *n == 0 {
                    s.handshaking.remove(&holder);
                }
            }
        }
    }
}

/// Who can ask the endpoint how an open connection numbers its ports, from any thread.
#[derive(Debug, Clone)]
pub struct Numbering {
    shared: Arc<Mutex<Shared>>,
}

impl Numbering {
    /// The port the open connection at `address` numbers the port of `index` as; `None` when
    /// `address` is no open connection's, or it has sent no datagram yet.
    #[must_use]
    pub fn port(&self, address: SocketAddr, index: u16) -> Option<u16> {
        let first = lock(&self.shared).open.get(&address)?.first_port?;
        first.checked_add(index)
    }
}

/// The WebSocket endpoint.
#[derive(Debug)]
pub struct Endpoint {
    local: SocketAddr,
    tls: bool,
    rx: Receiver<Inbound>,
    shared: Arc<Mutex<Shared>>,
    stop: Arc<AtomicBool>,
    accept: Option<JoinHandle<()>>,
}

impl Endpoint {
    /// Binds `config.listen` and starts accepting, for a server of `ports` ports.
    ///
    /// # Errors
    /// The bind error.
    pub fn bind(config: EndpointConfig, ports: u16) -> io::Result<Self> {
        let listener = TcpListener::bind(config.listen)?;
        let local = listener.local_addr()?;
        listener.set_nonblocking(true)?;
        let (tx, rx) = mpsc::channel();
        let shared = Arc::new(Mutex::new(Shared::default()));
        let stop = Arc::new(AtomicBool::new(false));
        let tls = config.tls.is_some();
        let accept = {
            let (shared, stop) = (Arc::clone(&shared), Arc::clone(&stop));
            let config = Arc::new(config);
            std::thread::Builder::new()
                .name("websocket".to_owned())
                .spawn(move || accept_loop(&listener, &config, ports, &tx, &shared, &stop))?
        };
        Ok(Self {
            local,
            tls,
            rx,
            shared,
            stop,
            accept: Some(accept),
        })
    }

    /// The address it listens on.
    #[must_use]
    pub const fn local_addr(&self) -> SocketAddr {
        self.local
    }

    /// Whether it serves `wss://`.
    #[must_use]
    pub const fn tls(&self) -> bool {
        self.tls
    }

    /// A datagram a connection received, if one is waiting.
    #[must_use]
    pub fn try_recv(&self) -> Option<Inbound> {
        self.rx.try_recv().ok()
    }

    /// Waits up to `timeout` for a datagram.
    #[must_use]
    pub fn recv_timeout(&self, timeout: Duration) -> Option<Inbound> {
        self.rx.recv_timeout(timeout).ok()
    }

    /// Sends `bytes`, from the port of `index`, if `to` is a connection's address: `None` when it
    /// is not this endpoint's (it is a UDP client's), `Some(Ok)` when it was queued or dropped for
    /// a closed connection, and `Some(Err)` when the connection's thread has gone.
    #[must_use]
    pub fn transmit(&self, to: SocketAddr, index: u16, bytes: &[u8]) -> Option<io::Result<()>> {
        let mut shared = lock(&self.shared);
        if let Some(open) = shared.open.get(&to) {
            if open.queue.send((index, bytes.to_vec())).is_ok() {
                return Some(Ok(()));
            }
            shared.open.remove(&to);
            shared.retired.insert(to, Instant::now());
            return Some(Err(io::Error::from(io::ErrorKind::BrokenPipe)));
        }
        shared.retired.contains_key(&to).then_some(Ok(()))
    }

    /// How open connections number their ports.
    #[must_use]
    pub fn numbering(&self) -> Numbering {
        Numbering {
            shared: Arc::clone(&self.shared),
        }
    }

    /// Open connections.
    #[must_use]
    pub fn connections(&self) -> usize {
        lock(&self.shared).open.len()
    }

    /// Stops accepting and waits for the accept thread. Open connections close as their threads
    /// see the stop flag, delivering their wills to a server that no longer reads them.
    pub fn shutdown(mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(t) = self.accept.take() {
            let _ = t.join();
        }
    }
}

impl Drop for Endpoint {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
    }
}

fn lock(shared: &Mutex<Shared>) -> std::sync::MutexGuard<'_, Shared> {
    shared
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn accept_loop(
    listener: &TcpListener,
    config: &Arc<EndpointConfig>,
    ports: u16,
    tx: &Sender<Inbound>,
    shared: &Arc<Mutex<Shared>>,
    stop: &Arc<AtomicBool>,
) {
    while !stop.load(Ordering::SeqCst) {
        match listener.accept() {
            Ok((stream, peer)) => {
                let Some(turn) = HandshakeTurn::take(shared, config, peer.ip()) else {
                    tracing::debug!("WebSocket {peer}: closed as it came, past the limits");
                    continue;
                };
                let (config, tx, shared, stop) = (
                    Arc::clone(config),
                    tx.clone(),
                    Arc::clone(shared),
                    Arc::clone(stop),
                );
                let spawned = std::thread::Builder::new()
                    .name(format!("websocket-{peer}"))
                    .spawn(move || {
                        if let Err(e) =
                            connection(stream, peer, turn, &config, ports, &tx, &shared, &stop)
                        {
                            tracing::debug!("WebSocket {peer}: {e}");
                        }
                    });
                if let Err(e) = spawned {
                    tracing::warn!("WebSocket {peer}: no thread for the connection: {e}");
                }
            }
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                std::thread::sleep(Duration::from_millis(20));
                let mut shared = lock(shared);
                shared.retired.retain(|_, at| at.elapsed() < RETIRED_FOR);
            }
            Err(e) => {
                tracing::warn!("WebSocket accept: {e}");
                std::thread::sleep(Duration::from_millis(100));
            }
        }
    }
}

/// What a connection's socket needs of the TCP stream under it.
trait Tcp: Read + Write + Send + std::fmt::Debug {
    fn set_nonblocking(&mut self, nonblocking: bool) -> io::Result<()>;
    fn set_read_timeout(&mut self, timeout: Option<Duration>) -> io::Result<()>;
}

impl Tcp for TcpStream {
    fn set_nonblocking(&mut self, nonblocking: bool) -> io::Result<()> {
        Self::set_nonblocking(self, nonblocking)
    }

    fn set_read_timeout(&mut self, timeout: Option<Duration>) -> io::Result<()> {
        Self::set_read_timeout(self, timeout)
    }
}

/// A connection's socket: until `until` is cleared, a read waits no later than it. A write never
/// waits: it sends what there is room for, and when there is none it reports would-block having
/// sent nothing. A blocking write whose wait for room runs out may still have sent its bytes (on
/// Windows it does), and the WebSocket above, holding them, would send them again.
#[derive(Debug)]
struct Socket {
    tcp: Box<dyn Tcp>,
    until: Option<Instant>,
    /// Whether reads return at once rather than wait.
    nonblocking: bool,
}

impl Socket {
    fn new(tcp: impl Tcp + 'static, until: Option<Instant>) -> Self {
        Self {
            tcp: Box::new(tcp),
            until,
            nonblocking: false,
        }
    }

    /// Makes reads return at once (`true`) or wait (`false`).
    fn set_nonblocking(&mut self, nonblocking: bool) -> io::Result<()> {
        self.tcp.set_nonblocking(nonblocking)?;
        self.nonblocking = nonblocking;
        Ok(())
    }
}

impl Read for Socket {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if let Some(until) = self.until {
            let left = until.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Err(io::ErrorKind::TimedOut.into());
            }
            self.tcp.set_read_timeout(Some(left))?;
        }
        self.tcp.read(buf)
    }
}

impl Write for Socket {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        if self.nonblocking {
            return self.tcp.write(buf);
        }
        self.tcp.set_nonblocking(true)?;
        let wrote = self.tcp.write(buf);
        // Back to waiting reads. Should that fail, what was written was still sent, and is
        // reported as sent.
        let _ = self.tcp.set_nonblocking(false);
        wrote
    }

    fn flush(&mut self) -> io::Result<()> {
        self.tcp.flush()
    }
}

/// A connection's stream: plain, or TLS over it.
enum Stream {
    Plain(Socket),
    Tls(Box<rustls::StreamOwned<rustls::ServerConnection, Socket>>),
}

impl std::fmt::Debug for Stream {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Plain(_) => "Stream::Plain",
            Self::Tls(_) => "Stream::Tls",
        })
    }
}

impl Stream {
    fn socket(&mut self) -> &mut Socket {
        match self {
            Self::Plain(s) => s,
            Self::Tls(s) => &mut s.sock,
        }
    }
}

impl Read for Stream {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        match self {
            Self::Plain(s) => s.read(buf),
            Self::Tls(s) => s.read(buf),
        }
    }
}

impl Write for Stream {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        match self {
            Self::Plain(s) => s.write(buf),
            Self::Tls(s) => s.write(buf),
        }
    }

    fn flush(&mut self) -> io::Result<()> {
        match self {
            Self::Plain(s) => s.flush(),
            Self::Tls(s) => s.flush(),
        }
    }
}

/// Why a connection ended, for the log.
#[derive(Debug)]
enum Ended {
    Closed,
    Idle,
    NotReading,
    Stopped,
}

// The handshake callback's error type is the library's own response.
#[allow(clippy::result_large_err, clippy::too_many_arguments)]
fn connection(
    stream: TcpStream,
    peer: SocketAddr,
    turn: HandshakeTurn,
    config: &EndpointConfig,
    ports: u16,
    tx: &Sender<Inbound>,
    shared: &Arc<Mutex<Shared>>,
    stop: &AtomicBool,
) -> Result<(), String> {
    stream.set_nonblocking(false).map_err(|e| e.to_string())?;
    stream.set_nodelay(true).map_err(|e| e.to_string())?;
    // A write never waits (`Socket`): what waits for a client never holds up what comes from it.
    let stream = Socket::new(stream, Some(Instant::now() + config.handshake_timeout));
    let stream = match &config.tls {
        Some(tls) => Stream::Tls(Box::new(rustls::StreamOwned::new(
            rustls::ServerConnection::new(Arc::clone(tls)).map_err(|e| e.to_string())?,
            stream,
        ))),
        None => Stream::Plain(stream),
    };

    let mut forwarded: Option<String> = None;
    let mut patch = false;
    let check = |req: &Request, resp: Response| -> Result<Response, ErrorResponse> {
        let origin = req.headers().get("origin").and_then(|v| v.to_str().ok());
        forwarded = req
            .headers()
            .get("x-forwarded-for")
            .and_then(|v| v.to_str().ok())
            .map(str::to_owned);
        if !origin_allowed(origin, &config.allowed_origins) {
            tracing::info!(
                "WebSocket {peer}: refused the page origin {}",
                origin.unwrap_or("")
            );
            let mut refusal = ErrorResponse::new(Some("origin not allowed".into()));
            *refusal.status_mut() = tungstenite::http::StatusCode::FORBIDDEN;
            return Err(refusal);
        }
        if asks_for_patch(req.uri().path()) {
            if config.patch.is_none() {
                tracing::info!("WebSocket {peer}: asked for a patch stream, which is not served");
                let mut refusal = ErrorResponse::new(Some("no patch stream here".into()));
                *refusal.status_mut() = tungstenite::http::StatusCode::NOT_FOUND;
                return Err(refusal);
            }
            patch = true;
        }
        Ok(resp)
    };
    let mut ws: WebSocket<Stream> =
        tungstenite::accept_hdr(stream, check).map_err(|e| format!("handshake: {e}"))?;
    if patch {
        let ip = client_ip(peer.ip(), forwarded.as_deref(), &config.trusted_proxies);
        return patch_connection(ws, peer, ip, turn, config, shared, stop);
    }
    let socket = ws.get_mut().socket();
    socket.until = None;
    socket
        .tcp
        .set_read_timeout(Some(POLL))
        .map_err(|e| e.to_string())?;

    let ip = client_ip(peer.ip(), forwarded.as_deref(), &config.trusted_proxies);
    let address = SocketAddr::new(ip, peer.port());
    let holder = holder_of(ip);
    let (out_tx, out_rx) = mpsc::channel::<Queued>();
    {
        let mut s = lock(shared);
        let count = s.per_ip.get(&holder).copied().unwrap_or(0);
        if config.max_per_ip.is_some_and(|max| count >= max) || s.open.contains_key(&address) {
            drop(s);
            tracing::info!(
                "WebSocket {address}: refused, {count} connection(s) already open from {ip}"
            );
            let _ = ws.close(Some(tungstenite::protocol::CloseFrame {
                code: tungstenite::protocol::frame::coding::CloseCode::Policy,
                reason: "too many connections".into(),
            }));
            let _ = ws.flush();
            return Ok(());
        }
        s.per_ip.insert(holder, count + 1);
        s.retired.remove(&address);
        s.open.insert(
            address,
            Open {
                queue: out_tx,
                first_port: None,
            },
        );
    }
    drop(turn);
    tracing::info!(
        "WebSocket {address}: open{}",
        if peer.ip() == ip {
            String::new()
        } else {
            format!(" (through {})", peer.ip())
        }
    );

    let mut run = PortRun::new(ports);
    let mut will: Vec<Queued> = Vec::new();
    let result = carry(
        &mut ws, address, config, tx, &out_rx, &mut run, &mut will, shared, stop,
    );
    for (port, bytes) in will.drain(..) {
        let _ = tx.send(Inbound {
            port,
            from: address,
            bytes,
        });
    }
    {
        let mut s = lock(shared);
        s.open.remove(&address);
        s.retired.insert(address, Instant::now());
        if let Some(n) = s.per_ip.get_mut(&holder) {
            *n = n.saturating_sub(1);
            if *n == 0 {
                s.per_ip.remove(&holder);
            }
        }
    }
    match result {
        Ok(ended) => tracing::info!("WebSocket {address}: closed ({ended:?})"),
        Err(e) => tracing::info!("WebSocket {address}: closed: {e}"),
    }
    Ok(())
}

fn would_block(e: &tungstenite::Error) -> bool {
    matches!(e, tungstenite::Error::Io(io) if matches!(io.kind(), io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut))
}

/// Lets the server ask how the connection numbers its ports, once it has said (before the datagram
/// that said it reaches the server).
fn note_numbering(run: &PortRun, numbered: &mut bool, shared: &Mutex<Shared>, address: SocketAddr) {
    if *numbered {
        return;
    }
    if let Some(first) = run.port(0) {
        if let Some(open) = lock(shared).open.get_mut(&address) {
            open.first_port = Some(first);
        }
        *numbered = true;
    }
}

/// Carries frames both ways until the connection closes, goes idle or the endpoint stops, keeping
/// the connection's latest will.
#[allow(clippy::too_many_arguments)]
fn carry(
    ws: &mut WebSocket<Stream>,
    address: SocketAddr,
    config: &EndpointConfig,
    tx: &Sender<Inbound>,
    out_rx: &Receiver<Queued>,
    run: &mut PortRun,
    will: &mut Vec<Queued>,
    shared: &Mutex<Shared>,
    stop: &AtomicBool,
) -> Result<Ended, String> {
    let mut last_heard = Instant::now();
    let mut numbered = false;
    // Since when what is waiting for the client has gone nowhere.
    let mut stalled: Option<Instant> = None;
    loop {
        if stop.load(Ordering::SeqCst) {
            let _ = ws.close(None);
            let _ = ws.flush();
            return Ok(Ended::Stopped);
        }
        match ws.read() {
            Ok(Message::Binary(message)) => {
                last_heard = Instant::now();
                if let Some(datagrams) = web_frame::decode_will(&message) {
                    *will = datagrams
                        .into_iter()
                        .filter_map(|(port, d)| Some((run.index(port)?, d)))
                        .collect();
                    note_numbering(run, &mut numbered, shared, address);
                } else if let Some((port, datagram)) = web_frame::decode(&message) {
                    if let Some(index) = run.index(port) {
                        note_numbering(run, &mut numbered, shared, address);
                        if tx
                            .send(Inbound {
                                port: index,
                                from: address,
                                bytes: datagram.to_vec(),
                            })
                            .is_err()
                        {
                            return Ok(Ended::Stopped);
                        }
                    }
                }
            }
            Ok(Message::Close(_)) => return Ok(Ended::Closed),
            Ok(_) => last_heard = Instant::now(),
            Err(e) if would_block(&e) => {}
            Err(tungstenite::Error::ConnectionClosed | tungstenite::Error::AlreadyClosed) => {
                return Ok(Ended::Closed)
            }
            Err(e) => return Err(e.to_string()),
        }
        if gone_idle(last_heard, Instant::now(), config.idle_timeout) {
            let _ = ws.close(None);
            let _ = ws.flush();
            return Ok(Ended::Idle);
        }
        // What the socket isn't taking stays in the queue, and this loop comes round to the client.
        while stalled.is_none() {
            let Ok((index, bytes)) = out_rx.try_recv() else {
                break;
            };
            let Some(port) = run.port(index) else {
                continue;
            };
            let framed = web_frame::encode(port, &bytes);
            match ws.write(Message::Binary(framed.into())) {
                Ok(()) => {}
                Err(e) if would_block(&e) => break,
                Err(e) => return Err(e.to_string()),
            }
        }
        match ws.flush() {
            Ok(()) => stalled = None,
            Err(e) if would_block(&e) => {
                let since = *stalled.get_or_insert_with(Instant::now);
                if gone_idle(since, Instant::now(), config.write_stall) {
                    return Ok(Ended::NotReading);
                }
            }
            Err(tungstenite::Error::ConnectionClosed | tungstenite::Error::AlreadyClosed) => {
                return Ok(Ended::Closed)
            }
            Err(e) => return Err(e.to_string()),
        }
    }
}

/// Closes `ws` with `code` and `reason`, then reads until the client answers the close (or `most`
/// passes), so that nothing it still sends is left unread: a socket closed with bytes unread may
/// reset the connection, and the client lose the end of what was sent.
fn close_patch(
    ws: &mut WebSocket<Stream>,
    code: tungstenite::protocol::frame::coding::CloseCode,
    reason: &str,
    most: Duration,
) {
    let _ = ws.close(Some(tungstenite::protocol::CloseFrame {
        code,
        reason: reason.to_owned().into(),
    }));
    let until = Instant::now() + most;
    while Instant::now() < until {
        match ws.read() {
            Ok(_) => {}
            Err(e) if would_block(&e) => {}
            Err(_) => return,
        }
        if !matches!(ws.flush(), Ok(()) | Err(tungstenite::Error::Io(_))) {
            return;
        }
    }
}

/// A patch stream's connection, its handshake done: its hello within [`EndpointConfig::patch_hello`]
/// while it holds `turn` and a place among those waiting, then the route's stream.
fn patch_connection(
    mut ws: WebSocket<Stream>,
    peer: SocketAddr,
    ip: IpAddr,
    turn: HandshakeTurn,
    config: &EndpointConfig,
    shared: &Arc<Mutex<Shared>>,
    stop: &AtomicBool,
) -> Result<(), String> {
    use tungstenite::protocol::frame::coding::CloseCode;
    let Some(route) = config.patch.clone() else {
        return Ok(());
    };
    let Some(waiting) = PatchWaiting::take(shared, holder_of(ip)) else {
        tracing::info!(
            "WebSocket {peer}: a patch stream refused, {PATCH_WAITING_PER_IP} from {ip} already \
             waiting to send their hello"
        );
        close_patch(
            &mut ws,
            CloseCode::Policy,
            "too many patch streams waiting",
            config.patch_hello,
        );
        return Ok(());
    };
    ws.get_mut().socket().until = Some(Instant::now() + config.patch_hello);
    let hello = loop {
        if stop.load(Ordering::SeqCst) {
            return Ok(());
        }
        match ws.read() {
            Ok(Message::Binary(m)) => break m,
            Ok(Message::Close(_)) => return Ok(()),
            Ok(_) => {}
            Err(e) => return Err(format!("a patch stream sent no hello: {e}")),
        }
    };
    drop((waiting, turn));
    let socket = ws.get_mut().socket();
    socket.until = None;
    socket
        .tcp
        .set_read_timeout(Some(POLL))
        .map_err(|e| e.to_string())?;
    let mut out = PatchSocket::new(&mut ws, stop, config.write_stall);
    let served = route.0.serve(&hello, ip, &mut out);
    let served = served.and_then(|()| out.flush());
    let (sent, stall) = (out.sent, out.stall);
    match served {
        Ok(()) => {
            tracing::info!("WebSocket {peer}: patch stream for {ip} sent, {sent} bytes");
            close_patch(&mut ws, CloseCode::Normal, "", stall);
        }
        Err(e) => {
            tracing::info!("WebSocket {peer}: patch stream for {ip} ended after {sent} bytes: {e}");
            close_patch(
                &mut ws,
                CloseCode::Policy,
                &e.to_string(),
                config.patch_hello,
            );
        }
    }
    Ok(())
}

/// A patch stream's connection as its route writes to it: each write goes as one binary message
/// of at most [`PATCH_MESSAGE`], and no more than the client has granted ([`PATCH_WINDOW`] at
/// first, then what its own messages grant, never more than [`PATCH_MOST_CREDIT`] held at once).
/// A write first sends what an earlier one left held, waiting for room in the connection while
/// it takes the client's grants, and then, if it may send nothing, waits for the client's grant;
/// either wait fails as timed out once it has waited its stall ([`Self::set_stall`]). Its message
/// then goes as the connection has room, or is held for the next write or the flush. So a write
/// that fails has taken none of its bytes, and one tried again sends nothing twice. Once the
/// endpoint stops, a write fails, and not as interrupted, which a writer would try again.
pub struct PatchSocket<'a> {
    ws: &'a mut WebSocket<Stream>,
    stop: &'a AtomicBool,
    /// What the client has granted and has not yet been sent.
    allowance: u64,
    sent: u64,
    stall: Duration,
}

impl std::fmt::Debug for PatchSocket<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PatchSocket")
            .field("allowance", &self.allowance)
            .field("sent", &self.sent)
            .field("stall", &self.stall)
            .finish_non_exhaustive()
    }
}

impl<'a> PatchSocket<'a> {
    fn new(ws: &'a mut WebSocket<Stream>, stop: &'a AtomicBool, stall: Duration) -> Self {
        Self {
            ws,
            stop,
            allowance: PATCH_WINDOW,
            sent: 0,
            stall,
        }
    }

    /// How long a write may wait for the client's grant or for room before it fails.
    pub fn set_stall(&mut self, stall: Duration) {
        self.stall = stall;
    }

    /// The stream's bytes written so far: sent, or held to go with the next write or the flush.
    #[must_use]
    pub const fn sent(&self) -> u64 {
        self.sent
    }

    fn stopped(&self) -> io::Result<()> {
        if self.stop.load(Ordering::SeqCst) {
            Err(io::Error::other("the endpoint stopped"))
        } else {
            Ok(())
        }
    }

    /// Takes one message from the client: a grant adds to the allowance, up to
    /// [`PATCH_MOST_CREDIT`]. False when none was waiting.
    fn take_one(&mut self) -> io::Result<bool> {
        match self.ws.read() {
            Ok(Message::Binary(m)) => {
                let Ok(grant) = <[u8; 4]>::try_from(&m[..]) else {
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidData,
                        "the client sent something other than a grant",
                    ));
                };
                let grant = u64::from(u32::from_le_bytes(grant));
                self.allowance = (self.allowance + grant).min(PATCH_MOST_CREDIT);
                Ok(true)
            }
            Ok(Message::Close(_)) => Err(io::Error::new(
                io::ErrorKind::ConnectionAborted,
                "the client closed the stream",
            )),
            Ok(_) => Ok(true),
            Err(e) if would_block(&e) => Ok(false),
            Err(e) => Err(io::Error::other(e.to_string())),
        }
    }

    /// Takes every grant already waiting, without waiting for more.
    fn take_waiting(&mut self) -> io::Result<()> {
        self.ws.get_mut().socket().set_nonblocking(true)?;
        let taken = loop {
            match self.take_one() {
                Ok(true) => {}
                Ok(false) => break Ok(()),
                Err(e) => break Err(e),
            }
        };
        self.ws.get_mut().socket().set_nonblocking(false)?;
        taken
    }

    /// Waits for the client to grant something.
    fn wait_for_grant(&mut self) -> io::Result<()> {
        let since = Instant::now();
        while self.allowance == 0 {
            self.stopped()?;
            if !self.take_one()? && gone_idle(since, Instant::now(), self.stall) {
                return Err(io::Error::new(
                    io::ErrorKind::TimedOut,
                    format!("the client granted nothing for {} s", self.stall.as_secs()),
                ));
            }
        }
        Ok(())
    }

    /// Writes out what the connection holds, waiting for room: while there is none, it waits on
    /// the client, taking what it grants.
    fn drain(&mut self) -> io::Result<()> {
        let since = Instant::now();
        loop {
            match self.ws.flush() {
                Ok(()) => return Ok(()),
                Err(e) if would_block(&e) => {
                    self.stopped()?;
                    if gone_idle(since, Instant::now(), self.stall) {
                        return Err(io::Error::new(
                            io::ErrorKind::TimedOut,
                            format!("the client took nothing for {} s", self.stall.as_secs()),
                        ));
                    }
                    self.take_one()?;
                }
                Err(e) => return Err(io::Error::other(e.to_string())),
            }
        }
    }
}

impl Write for PatchSocket<'_> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        if buf.is_empty() {
            return Ok(0);
        }
        self.stopped()?;
        self.drain()?;
        if self.allowance < PATCH_WINDOW / 2 {
            self.take_waiting()?;
        }
        if self.allowance == 0 {
            self.wait_for_grant()?;
        }
        let most = usize::try_from(self.allowance).unwrap_or(usize::MAX);
        let n = buf.len().min(PATCH_MESSAGE).min(most);
        match self.ws.write(Message::Binary(buf[..n].to_vec().into())) {
            // Would-block: the message is held, and goes out as the connection takes it.
            Ok(()) => {}
            Err(e) if would_block(&e) => {}
            Err(e) => return Err(io::Error::other(e.to_string())),
        }
        self.allowance -= n as u64;
        self.sent += n as u64;
        // The message is taken. What the connection has no room for now, or fails to send, waits
        // for the next write or the flush, which wait for room or report the failure.
        let _ = self.ws.flush();
        Ok(n)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.drain()
    }
}

#[cfg(test)]
mod tests;
