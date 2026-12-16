//! The socket binding's connection: loopback TCP, a fresh token per listener, and frames read
//! against a deadline.

use std::io::{ErrorKind, Read as _, Write as _};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::time::{Duration, Instant};

use dereth_plugin_remote::token::{hex, same, TOKEN_BYTES};
use dereth_plugin_remote::wire::{self, Raw};
use dereth_plugin_remote::{encode, Decoder, Frame, Hello};

/// The environment variable a child the host starts reads its endpoint from.
pub const ENV_ENDPOINT: &str = "REMOTE_PLUGIN_ENDPOINT";

/// The environment variable a child the host starts reads its token from.
pub const ENV_TOKEN: &str = "REMOTE_PLUGIN_TOKEN";

/// Why no frame was read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RecvError {
    /// The deadline passed first.
    Timeout,
    /// The other side closed the connection.
    Closed,
    /// The bytes are not a frame, or the frame is not a message: the text says why.
    Protocol(String),
}

impl std::fmt::Display for RecvError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Timeout => f.write_str("no answer in time"),
            Self::Closed => f.write_str("the connection closed"),
            Self::Protocol(why) => f.write_str(why),
        }
    }
}

/// One connection to a plugin, or to a host.
#[derive(Debug)]
pub struct Connection {
    stream: TcpStream,
    decoder: Decoder,
}

impl Connection {
    /// A connection over an open stream.
    ///
    /// # Errors
    /// The stream refused its settings.
    pub fn new(stream: TcpStream) -> std::io::Result<Self> {
        stream.set_nodelay(true)?;
        stream.set_nonblocking(false)?;
        Ok(Self {
            stream,
            decoder: Decoder::new(),
        })
    }

    /// Connect to an endpoint, `tcp:127.0.0.1:<port>`.
    ///
    /// # Errors
    /// The endpoint is not a loopback TCP one, or nothing answers there.
    pub fn connect(endpoint: &str) -> std::io::Result<Self> {
        let addr = parse_endpoint(endpoint).ok_or_else(|| {
            std::io::Error::new(ErrorKind::InvalidInput, "not a loopback endpoint")
        })?;
        Self::new(TcpStream::connect(addr)?)
    }

    /// Write one frame.
    ///
    /// # Errors
    /// The frame breaks the wire's bounds, or the connection is gone.
    pub fn send(&mut self, frame: &Frame) -> std::io::Result<()> {
        let bytes = encode(frame)
            .map_err(|e| std::io::Error::new(ErrorKind::InvalidData, e.to_string()))?;
        self.stream.write_all(&bytes)
    }

    /// Write one frame as it is, whatever message it holds: a fixture's request or answer.
    ///
    /// # Errors
    /// The frame breaks the wire's bounds, or the connection is gone.
    pub fn send_raw(&mut self, raw: &Raw) -> std::io::Result<()> {
        let bytes = wire::encode(&raw.json, &raw.blobs)
            .map_err(|e| std::io::Error::new(ErrorKind::InvalidData, e.to_string()))?;
        self.stream.write_all(&bytes)
    }

    /// The next frame, waiting at most `wait` (forever with `None`).
    ///
    /// # Errors
    /// [`RecvError`].
    pub fn recv(&mut self, wait: Option<Duration>) -> Result<Frame, RecvError> {
        let raw = self.recv_raw(wait)?;
        Frame::from_raw(raw).map_err(|e| RecvError::Protocol(e.to_string()))
    }

    /// The next frame as it is, whatever message it holds, waiting at most `wait` (forever with
    /// `None`).
    ///
    /// # Errors
    /// [`RecvError`].
    pub fn recv_raw(&mut self, wait: Option<Duration>) -> Result<Raw, RecvError> {
        let until = wait.map(|w| Instant::now() + w);
        let mut buf = [0u8; 64 * 1024];
        loop {
            match self.decoder.next_frame() {
                Ok(Some(raw)) => return Ok(raw),
                Ok(None) => {}
                Err(e) => return Err(RecvError::Protocol(e.to_string())),
            }
            let left = match until {
                None => None,
                Some(u) => {
                    let left = u.saturating_duration_since(Instant::now());
                    if left.is_zero() {
                        return Err(RecvError::Timeout);
                    }
                    Some(left)
                }
            };
            self.stream
                .set_read_timeout(left)
                .map_err(|e| RecvError::Protocol(e.to_string()))?;
            match self.stream.read(&mut buf) {
                Ok(0) => return Err(RecvError::Closed),
                Ok(n) => self.decoder.push(&buf[..n]),
                Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => {}
                Err(e) if e.kind() == ErrorKind::Interrupted => {}
                Err(_) => return Err(RecvError::Closed),
            }
        }
    }

    /// The next frame if one has already arrived, without waiting.
    ///
    /// # Errors
    /// As [`Self::recv`], but never [`RecvError::Timeout`].
    pub fn try_recv(&mut self) -> Result<Option<Frame>, RecvError> {
        let mut buf = [0u8; 64 * 1024];
        loop {
            match self.decoder.next_frame() {
                Ok(Some(raw)) => {
                    return Frame::from_raw(raw)
                        .map(Some)
                        .map_err(|e| RecvError::Protocol(e.to_string()))
                }
                Ok(None) => {}
                Err(e) => return Err(RecvError::Protocol(e.to_string())),
            }
            self.stream
                .set_nonblocking(true)
                .map_err(|e| RecvError::Protocol(e.to_string()))?;
            let read = self.stream.read(&mut buf);
            let _ = self.stream.set_nonblocking(false);
            match read {
                Ok(0) => return Err(RecvError::Closed),
                Ok(n) => self.decoder.push(&buf[..n]),
                Err(e) if e.kind() == ErrorKind::WouldBlock => return Ok(None),
                Err(e) if e.kind() == ErrorKind::Interrupted => {}
                Err(_) => return Err(RecvError::Closed),
            }
        }
    }

    /// Write as much of `bytes` as the connection takes now, without waiting: how many it took.
    /// A connection that takes none now answers [`ErrorKind::WouldBlock`]; what it did not take is
    /// the caller's to write later, from where this stopped.
    ///
    /// # Errors
    /// The connection is gone, or would take nothing now.
    pub fn write_now(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.stream.set_nonblocking(true)?;
        let wrote = self.stream.write(bytes);
        let _ = self.stream.set_nonblocking(false);
        wrote
    }

    /// How long a write may wait for the other side to read before it fails: a plugin that does
    /// not read is not let hold the host for longer.
    ///
    /// # Errors
    /// The stream refused the setting.
    pub fn set_write_timeout(&self, wait: Option<Duration>) -> std::io::Result<()> {
        self.stream.set_write_timeout(wait)
    }

    /// Close both directions.
    pub fn close(&self) {
        let _ = self.stream.shutdown(std::net::Shutdown::Both);
    }
}

/// The address of an endpoint `tcp:127.0.0.1:<port>`; `None` for anything but loopback TCP.
#[must_use]
pub fn parse_endpoint(endpoint: &str) -> Option<SocketAddr> {
    let addr: SocketAddr = endpoint.strip_prefix("tcp:")?.parse().ok()?;
    addr.ip().is_loopback().then_some(addr)
}

/// A fresh token: 32 bytes from the system's secure source, as hexadecimal.
///
/// # Errors
/// The system's random source failed.
pub fn new_token() -> Result<String, String> {
    let mut bytes = [0u8; TOKEN_BYTES];
    getrandom::fill(&mut bytes).map_err(|e| format!("no random source: {e}"))?;
    Ok(hex(&bytes))
}

/// How long a connection that has not yet said its hello is waited for, across frames, before it is
/// closed with nothing said.
pub const HELLO_WAIT: Duration = Duration::from_secs(2);

/// A loopback listener and the token a connection to it must prove.
#[derive(Debug)]
pub struct Listener {
    listener: TcpListener,
    token: String,
    endpoint: String,
    /// The connections taken that have not yet said their hello, each with when it was taken
    /// ([`Self::poll_now`]).
    unheard: std::cell::RefCell<Vec<(Connection, Instant)>>,
}

impl Listener {
    /// Listen on a free loopback port, with a fresh token.
    ///
    /// # Errors
    /// No port, or no random source.
    pub fn bind() -> Result<Self, String> {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).map_err(|e| e.to_string())?;
        listener.set_nonblocking(true).map_err(|e| e.to_string())?;
        let port = listener.local_addr().map_err(|e| e.to_string())?.port();
        Ok(Self {
            listener,
            token: new_token()?,
            endpoint: format!("tcp:127.0.0.1:{port}"),
            unheard: std::cell::RefCell::new(Vec::new()),
        })
    }

    /// `tcp:127.0.0.1:<port>`.
    #[must_use]
    pub fn endpoint(&self) -> &str {
        &self.endpoint
    }

    #[must_use]
    pub fn token(&self) -> &str {
        &self.token
    }

    /// A connection waiting now that proves the token in its hello, read within `wait`; `None`
    /// when none is waiting. One that does not prove it is closed with nothing said.
    ///
    /// # Errors
    /// The listener failed.
    pub fn poll(&self, wait: Duration) -> Result<Option<(Connection, Hello)>, String> {
        loop {
            match self.listener.accept() {
                Ok((stream, peer)) => {
                    if !peer.ip().is_loopback() {
                        continue;
                    }
                    let Ok(mut c) = Connection::new(stream) else {
                        continue;
                    };
                    match c.recv(Some(wait)) {
                        Ok(Frame::Hello(h))
                            if h.token.as_deref().is_some_and(|t| same(t, &self.token)) =>
                        {
                            return Ok(Some((c, h)));
                        }
                        _ => c.close(),
                    }
                }
                Err(e) if e.kind() == ErrorKind::WouldBlock => return Ok(None),
                Err(e) => return Err(e.to_string()),
            }
        }
    }

    /// A connection that has proved the token in its hello, without waiting: each connection
    /// waiting is taken now, and its hello read as it arrives, at this call or a later one. One
    /// that does not prove the token (a wrong or missing one, a first frame that is not a hello, or
    /// nothing within [`HELLO_WAIT`]) is closed with nothing said.
    ///
    /// # Errors
    /// The listener failed.
    pub fn poll_now(&self) -> Result<Option<(Connection, Hello)>, String> {
        let mut unheard = self.unheard.borrow_mut();
        loop {
            match self.listener.accept() {
                Ok((stream, peer)) => {
                    if !peer.ip().is_loopback() {
                        continue;
                    }
                    if let Ok(c) = Connection::new(stream) {
                        unheard.push((c, Instant::now()));
                    }
                }
                Err(e) if e.kind() == ErrorKind::WouldBlock => break,
                Err(e) => return Err(e.to_string()),
            }
        }
        let mut proved = None;
        let mut keep = Vec::new();
        for (mut c, since) in unheard.drain(..) {
            if proved.is_some() {
                keep.push((c, since));
                continue;
            }
            match c.try_recv() {
                Ok(None) if since.elapsed() < HELLO_WAIT => keep.push((c, since)),
                Ok(Some(Frame::Hello(h)))
                    if h.token.as_deref().is_some_and(|t| same(t, &self.token)) =>
                {
                    proved = Some((c, h));
                }
                _ => c.close(),
            }
        }
        *unheard = keep;
        Ok(proved)
    }

    /// The first connection that proves the token in its hello, within `wait`. A connection that
    /// does not (a wrong or missing token, a first frame that is not a hello, or nothing in time)
    /// is closed with nothing said, and the wait goes on. `gone` is asked between tries whether
    /// the plugin will never come (its process ended): it answers why.
    ///
    /// # Errors
    /// Nothing proved the token in time, or `gone` said why it never will.
    pub fn accept(
        &self,
        wait: Duration,
        mut gone: impl FnMut() -> Option<String>,
    ) -> Result<(Connection, Hello), String> {
        let until = Instant::now() + wait;
        loop {
            if let Some(why) = gone() {
                return Err(why);
            }
            let left = until.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Err(format!(
                    "the plugin did not connect within {} seconds",
                    wait.as_secs()
                ));
            }
            match self.listener.accept() {
                Ok((stream, peer)) => {
                    if !peer.ip().is_loopback() {
                        continue;
                    }
                    let Ok(mut c) = Connection::new(stream) else {
                        continue;
                    };
                    match c.recv(Some(left)) {
                        Ok(Frame::Hello(h))
                            if h.token.as_deref().is_some_and(|t| same(t, &self.token)) =>
                        {
                            return Ok((c, h));
                        }
                        _ => c.close(),
                    }
                }
                Err(e) if e.kind() == ErrorKind::WouldBlock => {
                    std::thread::sleep(Duration::from_millis(1));
                }
                Err(e) => return Err(e.to_string()),
            }
        }
    }
}
