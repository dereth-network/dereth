//! A connection's writes over a socket double that fills, as a real one does, until its client
//! takes what was sent.

use std::collections::VecDeque;
use std::io::{self, BufWriter, Read, Write};
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use tungstenite::protocol::Role;
use tungstenite::WebSocket;

use super::{PatchSocket, Socket, Stream, Tcp, PATCH_WINDOW};

/// A guard against a hang, not the time a step is expected to take.
const HANG: Duration = Duration::from_secs(3600);

/// What the connection holds of what the endpoint writes before its client takes it: two of the
/// stream's messages and a part of a third.
const ROOM: usize = 150 << 10;

/// The client at the far end of a [`Wire`], and the connection to it.
#[derive(Debug, Default)]
struct Far {
    /// Whether the endpoint's reads and writes on the connection return at once.
    nonblocking: bool,
    /// How much more the connection holds before the client takes what is in it.
    room: usize,
    /// What the endpoint wrote that the client has not yet taken.
    in_flight: Vec<u8>,
    /// What the client took that is not yet a whole message.
    partial: Vec<u8>,
    /// The bytes of the messages the client took, in order.
    got: Vec<u8>,
    /// What the client sends: a grant for each message it took.
    grants: VecDeque<u8>,
    /// How often a write found less room than it had bytes.
    filled: usize,
}

impl Far {
    fn send(&mut self, bytes: &[u8]) {
        self.in_flight.extend_from_slice(bytes);
        self.room = self.room.saturating_sub(bytes.len());
    }

    /// The client takes what was sent, and grants back the length of each message it completes.
    fn take(&mut self) {
        self.partial.append(&mut self.in_flight);
        self.room = ROOM;
        while let Some(payload) = whole_message(&mut self.partial) {
            self.got.extend_from_slice(&payload);
            let grant = u32::try_from(payload.len()).expect("a message");
            // Masked, as a client's frame must be, with a mask of zeros.
            self.grants.extend([0x82, 0x84, 0, 0, 0, 0]);
            self.grants.extend(grant.to_le_bytes());
        }
    }
}

/// The payload of the whole binary message at the start of `taken`, taken out of it.
fn whole_message(taken: &mut Vec<u8>) -> Option<Vec<u8>> {
    let (len, head) = match *taken.get(1)? {
        126 => (
            usize::from(u16::from_be_bytes(taken.get(2..4)?.try_into().ok()?)),
            4,
        ),
        127 => (
            usize::try_from(u64::from_be_bytes(taken.get(2..10)?.try_into().ok()?)).ok()?,
            10,
        ),
        n => (usize::from(n), 2),
    };
    let payload = taken.get(head..head + len)?.to_vec();
    assert_eq!(taken[0], 0x82, "a whole binary message");
    taken.drain(..head + len);
    Some(payload)
}

/// A TCP stream to a client the test plays, which takes what was sent whenever the endpoint
/// reads. A nonblocking write takes what fits and reports would-block when nothing does. A
/// blocking write that doesn't fit waits for room, in which time the client takes what was sent;
/// and, as a send on Windows can when its wait runs out, it reports the timeout though its bytes
/// went.
#[derive(Debug)]
struct Wire(Arc<Mutex<Far>>);

impl Wire {
    fn far(&self) -> MutexGuard<'_, Far> {
        self.0.lock().expect("the far end")
    }
}

impl Read for Wire {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let mut far = self.far();
        far.take();
        if far.grants.is_empty() {
            return Err(if far.nonblocking {
                io::ErrorKind::WouldBlock
            } else {
                io::ErrorKind::TimedOut
            }
            .into());
        }
        let n = buf.len().min(far.grants.len());
        for (to, from) in buf.iter_mut().zip(far.grants.drain(..n)) {
            *to = from;
        }
        Ok(n)
    }
}

impl Write for Wire {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let mut far = self.far();
        if buf.len() <= far.room {
            far.send(buf);
            return Ok(buf.len());
        }
        far.filled += 1;
        if far.nonblocking {
            if far.room == 0 {
                return Err(io::ErrorKind::WouldBlock.into());
            }
            let n = far.room;
            far.send(&buf[..n]);
            return Ok(n);
        }
        far.take();
        far.send(buf);
        Err(io::ErrorKind::TimedOut.into())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl Tcp for Wire {
    fn set_nonblocking(&mut self, nonblocking: bool) -> io::Result<()> {
        self.far().nonblocking = nonblocking;
        Ok(())
    }

    fn set_read_timeout(&mut self, _: Option<Duration>) -> io::Result<()> {
        Ok(())
    }
}

/// A patch stream's connection over a [`Wire`], and the wire's far end.
fn connection() -> (WebSocket<Stream>, Arc<Mutex<Far>>) {
    let far = Arc::new(Mutex::new(Far {
        room: ROOM,
        ..Far::default()
    }));
    let socket = Socket::new(Wire(Arc::clone(&far)), None);
    let ws = WebSocket::from_raw_socket(Stream::Plain(socket), Role::Server, None);
    (ws, far)
}

/// A patch stream reaches its client once, byte for byte, however often the connection fills: a
/// write that finds no room has sent nothing, and goes again once the client has taken what was
/// sent.
/// Behaviour: none (the browser's patch stream, over a connection that fills)
#[test]
fn a_patch_stream_reaches_its_client_once_however_often_the_connection_fills() {
    let (mut ws, far) = connection();
    let stop = AtomicBool::new(false);
    let window = usize::try_from(PATCH_WINDOW).expect("small");
    let stream: Vec<u8> = (0..2 * window + 12_345)
        .map(|i| u8::try_from(i % 251).expect("a byte"))
        .collect();
    {
        let mut out = BufWriter::with_capacity(1 << 20, PatchSocket::new(&mut ws, &stop, HANG));
        out.write_all(&stream).expect("written");
        out.flush().expect("flushed");
    }
    let mut far = far.lock().expect("the far end");
    far.take();
    assert!(far.filled > 0, "the connection filled");
    assert_eq!(far.got.len(), stream.len(), "every byte, once");
    assert!(far.got == stream, "every byte in its place");
}

/// Once the endpoint stops, a patch stream's write fails, and not as interrupted, which a writer
/// such as `write_all` would try again.
/// Behaviour: none (the browser's patch stream, as the server stops)
#[test]
fn once_the_endpoint_stops_a_patch_streams_write_fails_for_good() {
    let (mut ws, _far) = connection();
    let stop = AtomicBool::new(true);
    let mut out = PatchSocket::new(&mut ws, &stop, HANG);
    let e = out.write(&[7; 100]).expect_err("the endpoint stopped");
    assert_ne!(e.kind(), io::ErrorKind::Interrupted, "{e}");
}
