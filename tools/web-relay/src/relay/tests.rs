//! A session's writes over a socket double that fills, as a real one does, until the page takes
//! what was sent.

use std::io::{self, Read, Write};
use std::sync::{Arc, Mutex, MutexGuard};

use tungstenite::protocol::Role;
use tungstenite::{Message, WebSocket};

use super::{Socket, Tcp};
use crate::session::would_block;

/// What the connection holds of what the relay writes before the page takes it: less than what
/// one turn of the session writes.
const ROOM: usize = 8 << 10;

/// The page at the far end of a [`Wire`], and the connection to it.
#[derive(Debug, Default)]
struct Page {
    /// Whether the relay's reads and writes on the connection return at once.
    nonblocking: bool,
    /// How much more the connection holds before the page takes what is in it.
    room: usize,
    /// What the relay wrote that the page has not yet taken.
    in_flight: Vec<u8>,
    /// What the page took that is not yet a whole message.
    partial: Vec<u8>,
    /// The messages the page took, in order.
    got: Vec<Vec<u8>>,
    /// How often a write found less room than it had bytes.
    filled: usize,
}

impl Page {
    fn send(&mut self, bytes: &[u8]) {
        self.in_flight.extend_from_slice(bytes);
        self.room = self.room.saturating_sub(bytes.len());
    }

    /// The page takes what was sent.
    fn take(&mut self) {
        self.partial.append(&mut self.in_flight);
        self.room = ROOM;
        while let Some(message) = whole_message(&mut self.partial) {
            self.got.push(message);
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

/// A TCP stream to a page the test plays, which takes what was sent whenever the relay reads; it
/// sends nothing itself. A nonblocking write takes what fits and reports would-block when nothing
/// does. A blocking write that doesn't fit waits for room, in which time the page takes what was
/// sent; and, as a send on Windows can when its wait runs out, it reports the timeout though its
/// bytes went.
#[derive(Debug)]
struct Wire(Arc<Mutex<Page>>);

impl Wire {
    fn page(&self) -> MutexGuard<'_, Page> {
        self.0.lock().expect("the page")
    }
}

impl Read for Wire {
    fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
        let mut page = self.page();
        page.take();
        Err(if page.nonblocking {
            io::ErrorKind::WouldBlock
        } else {
            io::ErrorKind::TimedOut
        }
        .into())
    }
}

impl Write for Wire {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let mut page = self.page();
        if buf.len() <= page.room {
            page.send(buf);
            return Ok(buf.len());
        }
        page.filled += 1;
        if page.nonblocking {
            if page.room == 0 {
                return Err(io::ErrorKind::WouldBlock.into());
            }
            let n = page.room;
            page.send(&buf[..n]);
            return Ok(n);
        }
        page.take();
        page.send(buf);
        Err(io::ErrorKind::TimedOut.into())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl Tcp for Wire {
    fn set_nonblocking(&self, nonblocking: bool) -> io::Result<()> {
        self.page().nonblocking = nonblocking;
        Ok(())
    }
}

/// Each turn of a session reads what the page sent, then writes what the server sent and flushes
/// it, a write or flush that would block leaving its frames queued, as the session does: every
/// frame reaches the page once, in order, however often the connection fills.
/// Behaviour: none (the relay's sessions, over a connection that fills)
#[test]
fn a_sessions_frames_reach_the_page_once_however_often_the_connection_fills() {
    let page = Arc::new(Mutex::new(Page {
        room: ROOM,
        ..Page::default()
    }));
    let socket = Socket {
        tcp: Wire(Arc::clone(&page)),
        writes_wait: false,
    };
    let mut ws = WebSocket::from_raw_socket(socket, Role::Server, None);
    let frames: Vec<Vec<u8>> = (0..200u32)
        .map(|n| {
            let len = 1_000 + usize::try_from(n % 7).expect("small") * 500;
            (0..len)
                .map(|i| {
                    u8::try_from((i + 3 * usize::try_from(n).expect("small")) % 251)
                        .expect("a byte")
                })
                .collect()
        })
        .collect();
    let ok = |r: Result<(), tungstenite::Error>| match r {
        Ok(()) => {}
        Err(e) if would_block(&e) => {}
        Err(e) => panic!("{e}"),
    };
    for turn in frames.chunks(5) {
        match ws.read() {
            Err(e) if would_block(&e) => {}
            other => panic!("the page sent nothing: {other:?}"),
        }
        for frame in turn {
            ok(ws.write(Message::Binary(frame.clone().into())));
        }
        ok(ws.flush());
    }
    for _ in 0..frames.len() {
        let _ = ws.read();
        ok(ws.flush());
    }
    let mut page = page.lock().expect("the page");
    page.take();
    assert!(page.filled > 0, "the connection filled");
    assert_eq!(page.got.len(), frames.len(), "every frame, once");
    assert!(page.got == frames, "every frame in its place");
}
