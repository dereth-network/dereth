//! The patch stream against a stand-in server on the loopback address: every way a stream can
//! end, each of which the frame loop turns into a decline so the patch completes the old way.

use super::*;
use dereth_protocol::admin::DddData;
use std::io::{ErrorKind, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::mpsc;
use std::time::{Duration, Instant};

/// The most one wait may take: a guard against a hang, never the expected time.
const GUARD: Duration = Duration::from_secs(60);
/// The token every stand-in expects.
const TOKEN: [u8; 16] = [9; 16];

fn record(id: u32, n: usize) -> DddData {
    DddData {
        dat_file_type: 0,
        dat_file_id: 1,
        resource_type: 6,
        resource_id: id,
        iteration: 2073,
        compressed: 0,
        version: 3,
        data_size: u32::try_from(n + 4).unwrap(),
        data: vec![u8::try_from(id % 251).unwrap(); n],
    }
}

/// A record behind its length, as the stream frames it.
fn framed(d: &DddData) -> Vec<u8> {
    let body = dereth_protocol::write_body(d).unwrap();
    let mut out = u32::try_from(body.len()).unwrap().to_le_bytes().to_vec();
    out.extend_from_slice(&body);
    out
}

/// A stand-in that takes one connection, reads its hello, and hands the connection to `then`;
/// the hello it read comes back on the channel.
fn serve(then: impl FnOnce(TcpStream) + Send + 'static) -> (SocketAddr, mpsc::Receiver<[u8; 24]>) {
    serve_ahead(Vec::new(), then)
}

/// [`serve`], with the stand-in sending `ahead` as soon as it takes the connection, before the
/// hello, in one write so that the bytes reach the client together.
fn serve_ahead(
    ahead: Vec<u8>,
    then: impl FnOnce(TcpStream) + Send + 'static,
) -> (SocketAddr, mpsc::Receiver<[u8; 24]>) {
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = l.local_addr().unwrap();
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let (mut s, _) = l.accept().unwrap();
        if s.write_all(&ahead).is_err() {
            return;
        }
        let mut hello = [0u8; 24];
        if s.read_exact(&mut hello).is_ok() {
            let _ = tx.send(hello);
            then(s);
        }
    });
    (addr, rx)
}

/// A clock that stands still: a stream on it gives a record up only when one read waits out the
/// whole of [`Limits::record`] with nothing coming.
fn still() -> WorkClock {
    WorkClock::new(|| Duration::ZERO)
}

fn open(addr: SocketAddr, limits: Limits) -> BulkDownload {
    open_after(addr, limits, 0)
}

/// A stream from `addr` on a [still](still) clock that starts reading only once the first
/// `ahead` bytes the stand-in sent have reached the client, so none of its reads of them waits
/// for the stand-in's thread to be given a turn.
fn open_after(addr: SocketAddr, limits: Limits, ahead: usize) -> BulkDownload {
    BulkDownload::start_with(
        move || {
            let s = TcpStream::connect_timeout(&addr, limits.connect)?;
            if ahead > 0 {
                s.set_read_timeout(Some(GUARD))?;
                let mut came = vec![0u8; ahead];
                let since = Instant::now();
                while s.peek(&mut came)? < ahead {
                    if since.elapsed() > GUARD {
                        return Err(std::io::Error::other("the stand-in's bytes never came"));
                    }
                    std::thread::yield_now();
                }
                s.set_read_timeout(None)?;
            }
            Ok(s)
        },
        (TOKEN, BULK_VERSION),
        limits,
        still(),
    )
    .unwrap()
}

/// Every record the stream brings, waiting for each, and how it ended.
fn all(d: &mut BulkDownload) -> (Vec<u32>, Result<(), String>) {
    let mut ids = Vec::new();
    while d.ended().is_none() {
        assert!(
            d.wait(GUARD),
            "the stream neither brought a record nor ended"
        );
        ids.extend(d.drain(usize::MAX).iter().map(|r| r.resource_id));
    }
    (ids, d.ended().cloned().unwrap())
}

/// Limits for a stand-in that stalls: a read that waits a moment with nothing coming gives the
/// record up. On a [still](still) clock only such a read can, and what the stand-in does send
/// has reached the client before the stream opens ([`open_after`]), so the only read that waits
/// is the one for what never comes, and the outcome does not depend on how fast anything runs.
fn impatient() -> Limits {
    Limits {
        record: Duration::from_millis(200),
        ..Limits::default()
    }
}

/// Behaviour: net.dat-patch.a-bulk-stream-brings-every-record-and-tells-its-end-from-a-break
#[test]
fn a_stream_brings_every_record_in_order_after_its_hello_then_ends() {
    let (addr, hello) = serve(|mut s| {
        for id in 1..=600 {
            s.write_all(&framed(&record(id, 3))).unwrap();
        }
        s.write_all(&0u32.to_le_bytes()).unwrap();
    });
    let mut d = open(addr, Limits::default());
    assert_eq!(all(&mut d), ((1..=600).collect(), Ok(())));
    assert_eq!(d.progress().0, 600);
    let hello = hello.recv().unwrap();
    assert_eq!(&hello[..4], b"DBLK");
    assert_eq!(&hello[4..8], &1u32.to_le_bytes());
    assert_eq!(&hello[8..], &TOKEN);
}

/// Behaviour: net.dat-patch.every-way-a-bulk-stream-fails-is-a-failure-the-patch-falls-back-from
#[test]
fn every_way_a_stream_can_fail_ends_it_as_failed_with_what_came_before() {
    type Then = Box<dyn FnOnce(TcpStream) + Send>;
    /// A way: what the stand-in sends ahead of the hello, then after it, within which limits,
    /// and the records that come before the failure.
    type Way = (&'static str, Vec<u8>, Then, Limits, Vec<u32>);
    let mut trickle = framed(&record(7, 3));
    trickle.extend_from_slice(&framed(&record(8, 3))[..2]);
    let cases: Vec<Way> = vec![
        (
            "cut part way",
            Vec::new(),
            Box::new(|mut s| {
                s.write_all(&framed(&record(7, 3))).unwrap();
                s.write_all(&framed(&record(8, 3))).unwrap();
                // Half of a third record, then gone.
                let third = framed(&record(9, 300));
                s.write_all(&third[..100]).unwrap();
            }),
            Limits::default(),
            vec![7, 8],
        ),
        (
            "closed before its end",
            Vec::new(),
            Box::new(|mut s| s.write_all(&framed(&record(7, 3))).unwrap()),
            Limits::default(),
            vec![7],
        ),
        (
            "closed at once (a wrong or used token, or a server past its cap)",
            Vec::new(),
            Box::new(drop),
            Limits::default(),
            vec![],
        ),
        (
            "a record larger than the client takes",
            Vec::new(),
            Box::new(|mut s| {
                s.write_all(&framed(&record(7, 3))).unwrap();
                s.write_all(&framed(&record(8, 5000))).unwrap();
            }),
            Limits {
                largest: 1000,
                ..Limits::default()
            },
            vec![7],
        ),
        (
            "a length its body does not fill",
            Vec::new(),
            Box::new(|mut s| {
                // A length of 3 is too short for any record's fields.
                s.write_all(&3u32.to_le_bytes()).unwrap();
                s.write_all(&[1, 2, 3]).unwrap();
                s.write_all(&0u32.to_le_bytes()).unwrap();
            }),
            Limits::default(),
            vec![],
        ),
        (
            "stalled, sending nothing",
            Vec::new(),
            Box::new(|s| {
                let mut s = s;
                // Hold the connection open until the client gives up on it.
                let _ = s.read(&mut [0u8; 1]);
            }),
            impatient(),
            vec![],
        ),
        (
            "trickling: a record's first bytes, then nothing",
            // A whole record and the first bytes of the next, all at the client before it reads.
            trickle,
            Box::new(|s| {
                let mut s = s;
                let _ = s.read(&mut [0u8; 1]);
            }),
            impatient(),
            vec![7],
        ),
    ];
    for (name, ahead, then, limits, came) in cases {
        let sent = ahead.len();
        let (addr, _hello) = serve_ahead(ahead, then);
        let mut d = open_after(addr, limits, sent);
        let (ids, end) = all(&mut d);
        assert_eq!(ids, came, "{name}");
        assert!(end.is_err(), "{name}: {end:?}");
        if limits == impatient() {
            assert_eq!(end, Err(STALLED.to_owned()), "{name} says it stalled");
        }
    }
}

/// A source whose every read waits out its timeout and fails with `kind`.
struct Silent(ErrorKind);

impl Read for Silent {
    fn read(&mut self, _: &mut [u8]) -> std::io::Result<usize> {
        Err(std::io::Error::new(self.0, "os error"))
    }
}

impl Timed for Silent {
    fn set_read_timeout(&mut self, _: Duration) -> std::io::Result<()> {
        Ok(())
    }
}

/// Behaviour: none (the words a stalled stream ends with, on every system)
/// A read that waits out its timeout ends the stream as stalled, whichever way the system says
/// so: would-block (macOS and Linux) or timed out (Windows). The socket's own error is not what
/// the stream ends with.
#[test]
fn a_read_that_waits_out_its_timeout_ends_the_stream_as_stalled_on_every_system() {
    for kind in [ErrorKind::WouldBlock, ErrorKind::TimedOut] {
        let mut buf = [0u8; 4];
        let e =
            read_by(&mut Silent(kind), &mut buf, GUARD, &mut still()).expect_err("nothing came");
        assert_eq!(e.kind(), ErrorKind::TimedOut, "{kind:?}");
        assert_eq!(e.to_string(), STALLED, "{kind:?}");
    }
    // Any other failure is still told as itself.
    let e = read_by(
        &mut Silent(ErrorKind::ConnectionReset),
        &mut [0u8; 4],
        GUARD,
        &mut still(),
    )
    .expect_err("the connection was reset");
    assert_eq!(e.kind(), ErrorKind::ConnectionReset);
}

/// A source that brings a byte a read, each read a tenth of a second on `now`, and keeps the
/// longest each read was told it may wait.
struct Trickle {
    now: Arc<AtomicU64>,
    waits: Vec<Duration>,
}

impl Read for Trickle {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        self.now.fetch_add(100, Ordering::Relaxed);
        buf[0] = 1;
        Ok(1)
    }
}

impl Timed for Trickle {
    fn set_read_timeout(&mut self, wait: Duration) -> std::io::Result<()> {
        self.waits.push(wait);
        Ok(())
    }
}

/// Behaviour: none (a record's time is counted on the stream's clock)
/// A record whose bytes keep coming, but too slowly to make it whole in its time by the stream's
/// clock, ends the stream as stalled; each read may wait only what is left of that time.
#[test]
fn a_record_that_keeps_coming_but_not_in_its_time_by_the_clock_ends_the_stream_as_stalled() {
    let now = Arc::new(AtomicU64::new(0));
    let clock = Arc::clone(&now);
    let mut clock = WorkClock::new(move || Duration::from_millis(clock.load(Ordering::Relaxed)));
    let mut r = Trickle {
        now: Arc::clone(&now),
        waits: Vec::new(),
    };
    let e = read_by(&mut r, &mut [0u8; 64], Duration::from_secs(1), &mut clock)
        .expect_err("ten bytes in a second, of 64");
    assert_eq!(e.to_string(), STALLED);
    let waits: Vec<Duration> = (0..10)
        .map(|i| Duration::from_millis(1000 - 100 * i))
        .collect();
    assert_eq!(r.waits, waits);
}

/// Behaviour: net.dat-patch.a-bulk-stream-nobody-answers-fails-so-the-patch-falls-back
#[test]
fn a_stream_refused_or_blocked_fails_at_once() {
    // Refused: nothing listens on the port.
    let addr = TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap();
    let mut d = open(addr, Limits::default());
    let (ids, end) = all(&mut d);
    assert!(ids.is_empty() && end.is_err(), "refused: {end:?}");

    // Blocked by a firewall: the connection never opens, and the attempt times out.
    let mut d = BulkDownload::start_with(
        || Err(std::io::Error::from(ErrorKind::TimedOut)),
        (TOKEN, BULK_VERSION),
        Limits::default(),
        still(),
    )
    .unwrap();
    let (ids, end) = all(&mut d);
    assert!(ids.is_empty() && end.is_err(), "blocked: {end:?}");
}

/// Behaviour: net.dat-patch.a-bulk-stream-holds-a-bounded-number-of-bytes-for-the-frame-loop
#[test]
fn a_stream_holds_no_more_bytes_than_its_bound_until_the_frame_loop_drains_them() {
    let (addr, _hello) = serve(|mut s| {
        for id in 1..=20 {
            s.write_all(&framed(&record(id, 1000))).unwrap();
        }
        s.write_all(&0u32.to_le_bytes()).unwrap();
    });
    let mut d = open(
        addr,
        Limits {
            queued: 2500,
            ..Limits::default()
        },
    );
    let mut ids = Vec::new();
    while d.ended().is_none() {
        assert!(d.wait(GUARD));
        assert!(d.queued() <= 2500, "{} bytes held", d.queued());
        // A frame takes one record at a time.
        ids.extend(d.drain(1).iter().map(|r| r.resource_id));
    }
    assert_eq!(ids, (1..=20).collect::<Vec<_>>());
    assert_eq!(d.ended(), Some(&Ok(())));
}

/// Behaviour: net.dat-patch.a-bulk-stream-is-held-up-while-it-waits-for-room-or-has-ended
/// A stream is held up, bringing nothing more until records are taken from it, while its reader
/// waits for room and once it has ended, and not while records can still come; how long it has
/// been held up is counted by the caller's clock from the first call that found it so.
#[test]
fn a_stream_is_held_up_while_its_reader_waits_for_room_and_once_it_has_ended() {
    let (go_tx, go) = mpsc::channel::<()>();
    let (addr, _hello) = serve(move |mut s| {
        s.write_all(&framed(&record(1, 1000))).unwrap();
        // The second record only once the test says, so the first is all there is for now.
        let _ = go.recv();
        for id in 2..=4 {
            s.write_all(&framed(&record(id, 1000))).unwrap();
        }
        s.write_all(&0u32.to_le_bytes()).unwrap();
    });
    let mut d = open(
        addr,
        Limits {
            queued: 1500,
            ..Limits::default()
        },
    );
    assert!(d.wait(GUARD), "the first record");
    assert!(!d.held_up(), "more can come");
    assert_eq!(d.held_for(Duration::from_secs(5)), None);
    go_tx.send(()).unwrap();
    // The second record has no room behind the first until the first is taken.
    let since = std::time::Instant::now();
    while !d.held_up() {
        assert!(since.elapsed() < GUARD, "the reader comes to wait for room");
        std::thread::yield_now();
    }
    assert_eq!(d.held_for(Duration::from_secs(7)), Some(Duration::ZERO));
    assert_eq!(
        d.held_for(Duration::from_secs(9)),
        Some(Duration::from_secs(2))
    );
    // Taking the records lets the rest come, and the stream ends: held up again.
    let mut ids = Vec::new();
    while d.ended().is_none() {
        assert!(d.wait(GUARD));
        ids.extend(d.drain(1).iter().map(|r| r.resource_id));
    }
    assert_eq!(ids, [1, 2, 3, 4]);
    assert!(d.held_up(), "ended");
}

/// Behaviour: net.dat-patch.a-bulk-stream-the-client-stops-reading-closes
#[test]
fn a_stream_dropped_by_the_client_stops_its_reader_and_closes_the_connection() {
    let (closed_tx, closed) = mpsc::channel();
    let (addr, _hello) = serve(move |mut s| {
        // Records until the client's side goes away.
        let mut id = 0;
        let r = loop {
            id += 1;
            if let Err(e) = s.write_all(&framed(&record(id, 4000))) {
                break e;
            }
        };
        let _ = closed_tx.send(r.kind());
    });
    let mut d = open(
        addr,
        Limits {
            queued: 8000,
            ..Limits::default()
        },
    );
    assert!(d.wait(GUARD));
    drop(d);
    let kind = closed
        .recv_timeout(GUARD)
        .expect("the server's writes fail");
    assert!(
        matches!(
            kind,
            ErrorKind::ConnectionReset | ErrorKind::ConnectionAborted | ErrorKind::BrokenPipe
        ),
        "{kind:?}"
    );
}

/// Behaviour: none (the patch screen's applying stage: what the stream has brought and applied)
/// While a stream is still arriving there is no applying stage; once every record has arrived,
/// the stage is the bytes applied of the bytes brought, until the last is applied.
#[test]
fn a_stream_that_has_all_arrived_reports_what_is_applied_until_the_last_record() {
    let (addr, _hello) = serve(|mut s| {
        for id in 1..=4 {
            s.write_all(&framed(&record(id, 100))).unwrap();
        }
        s.write_all(&0u32.to_le_bytes()).unwrap();
    });
    let mut d = open(addr, Limits::default()).expecting(400);
    assert!(d.wait(GUARD), "the stream brought a record");
    let first = d.next_record().expect("a record");
    assert_eq!(first.resource_id, 1);
    // The thread marks the stream whole before it sends its end, which comes after the records.
    let started = std::time::Instant::now();
    while !d.arrived().1 {
        assert!(started.elapsed() < GUARD, "the stream never ended");
        std::thread::yield_now();
    }
    assert_eq!(d.arrived(), (400, true));
    assert_eq!(d.applying(), Some((100, 400)));
    d.note_progress();
    let rest = d.drain(usize::MAX);
    assert_eq!(rest.len(), 3);
    assert_eq!(d.applying(), None, "every record is applied");
    d.note_progress();
    // The end comes after the stream is marked whole, so it may not have arrived yet: wait for it.
    assert!(d.wait(GUARD), "the stream's end arrives");
    assert!(
        d.drain(usize::MAX).is_empty(),
        "nothing after the last record"
    );
    assert_eq!(d.ended(), Some(&Ok(())));
}
