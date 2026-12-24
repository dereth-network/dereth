//! The listener's own limits on a running hub: a link lives only as long as its key, a link
//! attempt takes from its address's allowance, one address cannot hold every connection, and a
//! world that stops taking its frames is dropped.
//! Fixture: the conformance fixture's hub, spoken to over loopback.

use std::io::Write;
use std::net::TcpStream;
use std::time::{Duration, Instant};

use dereth_network_conformance::hub::{Link, Open};
use dereth_network_hub::server::{HubConfig, Running, MAX_CONNECTIONS_PER_ADDRESS};
use dereth_network_protocol::limits::{Limits, Rate};
use dereth_network_protocol::{Address, Message};

/// Spec: hub: rotating or revoking a world's key closes the link opened with the old one.
#[test]
fn a_live_link_closes_when_its_key_is_rotated_or_revoked() {
    let (running, worlds, _) = super::conformance::hub();
    let base = format!("ws://{}", running.local_addr());
    let (aa, ka) = &worlds[0];
    let (bb, kb) = &worlds[1];
    let mut la = Link::open(&base, aa, ka).expect("aa links");
    la.greet().expect("aa is welcomed");
    let mut lb = Link::open(&base, bb, kb).expect("bb links");
    lb.greet().expect("bb is welcomed");
    running.registry().revoke_key(aa).expect("revoked");
    let rotated = running.registry().rotate_key(bb).expect("rotated");
    assert!(la.closes_within(Duration::from_secs(5)), "revoked");
    assert!(lb.closes_within(Duration::from_secs(5)), "rotated");
    let mut again = Link::open(&base, bb, &rotated).expect("the new key links");
    again.greet().expect("welcomed");
    assert!(!again.closes_within(Duration::from_secs(2)));
    running.shutdown();
}

/// The status and the hub's refusal mark (`X-Dereth-Hub-Refusal`) of a request to `addr`.
fn refusal_of(addr: std::net::SocketAddr, request: &str) -> (u16, Option<String>) {
    use std::io::Read as _;
    let mut s = TcpStream::connect(addr).expect("connect");
    // A guard against a hub that never answers, not the time it takes.
    s.set_read_timeout(Some(Duration::from_secs(60)))
        .expect("a timeout");
    s.write_all(request.as_bytes()).expect("the request");
    let mut out = String::new();
    let _ = s.read_to_string(&mut out);
    let (head, _) = out.split_once("\r\n\r\n").unwrap_or((&out, ""));
    let status = head
        .split_whitespace()
        .nth(1)
        .and_then(|c| c.parse().ok())
        .unwrap_or(0);
    let header = dereth_network_protocol::refusal::HEADER;
    let mark = head.lines().find_map(|l| {
        let (k, v) = l.split_once(':')?;
        k.trim()
            .eq_ignore_ascii_case(header)
            .then(|| v.trim().to_owned())
    });
    (status, mark)
}

/// A link's upgrade request for `slug` with `key`.
fn upgrade(slug: &str, key: &str) -> String {
    format!(
        "GET /v1/servers/{slug}/link HTTP/1.1\r\nHost: localhost\r\nConnection: Upgrade\r\n\
         Upgrade: websocket\r\nSec-WebSocket-Version: 13\r\n\
         Sec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\nAuthorization: Bearer {key}\r\n\r\n"
    )
}

/// Spec: hub: the hub marks its own refusals of a world's link and heartbeat, so that a world can
/// tell them from a refusal by anything in front of the hub.
#[test]
fn the_hubs_refusals_of_a_world_carry_its_mark() {
    let (running, worlds, (off, off_key)) = super::conformance::hub();
    let addr = running.local_addr();
    let bad = format!("drth_{}", "A".repeat(43));
    assert_eq!(
        refusal_of(addr, &upgrade(&worlds[0].0, &bad)),
        (401, Some("key".to_owned())),
        "a wrong key"
    );
    assert_eq!(
        refusal_of(addr, &upgrade(&off, &off_key)),
        (403, Some("federation".to_owned())),
        "a world whose flag is off"
    );
    let body = r#"{"state":"online"}"#;
    let beat = format!(
        "POST /v1/servers/{}/heartbeat HTTP/1.1\r\nHost: localhost\r\nAuthorization: Bearer {bad}\r\n\
         Content-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
        worlds[0].0,
        body.len()
    );
    assert_eq!(
        refusal_of(addr, &beat),
        (401, Some("key".to_owned())),
        "a heartbeat with a wrong key"
    );
    let missing = "GET /v1/servers/nobody HTTP/1.1\r\nHost: localhost\r\n\r\n";
    assert_eq!(
        refusal_of(addr, missing),
        (404, None),
        "an answer that is no refusal of a world is not marked"
    );
    running.shutdown();
}

/// Spec: hub: a link attempt takes from its client address's request allowance.
#[test]
fn link_attempts_with_a_bad_key_are_limited_as_requests_are() {
    // An allowance of five a minute: twenty attempts outrun its refill however slowly they go.
    let (running, _, _) = super::conformance::hub_with(HubConfig {
        http_per_minute: 5,
        ..HubConfig::default()
    });
    let base = format!("ws://{}", running.local_addr());
    let bad = format!("drth_{}", "A".repeat(43));
    let (mut refused, mut limited) = (0, 0);
    for _ in 0..20 {
        match Link::open(&base, "aa", &bad) {
            Err(Open::Refused(429)) => limited += 1,
            Err(Open::Refused(401)) => refused += 1,
            other => panic!("{other:?}"),
        }
    }
    assert!(
        refused > 0,
        "within the allowance, a bad key is refused 401"
    );
    assert!(limited > 0, "past the allowance, an attempt is refused 429");
    running.shutdown();
}

/// Spec: hub: one address cannot hold more than its share of the hub's connections.
#[test]
fn one_address_cannot_hold_every_connection() {
    // Heads given an hour, so that nothing but the limit closes a connection while the test runs.
    let (running, _, _) = super::conformance::hub_with(HubConfig {
        head_timeout: Duration::from_secs(3_600),
        ..HubConfig::default()
    });
    const EXTRA: usize = 10;
    let mut held = Vec::new();
    for _ in 0..(MAX_CONNECTIONS_PER_ADDRESS + EXTRA) {
        let mut s = TcpStream::connect(running.local_addr()).expect("connect");
        // A request head that never ends.
        let _ = s.write_all(b"GET /healthz HTTP/1.1\r\nHost: x\r\n");
        s.set_nonblocking(true).expect("nonblocking");
        held.push(s);
    }
    // Until the hub has closed the connections past the limit, however long it takes to reach
    // them; the deadline only guards against a hang.
    let deadline = Instant::now() + Duration::from_secs(120);
    let closed = loop {
        let closed = held.iter().filter(|s| closed_by_the_hub(s)).count();
        if closed >= EXTRA || Instant::now() > deadline {
            break closed;
        }
        std::thread::sleep(Duration::from_millis(10));
    };
    assert_eq!(closed, EXTRA, "the connections past the limit are closed");
    assert_eq!(running.open_connections(), MAX_CONNECTIONS_PER_ADDRESS);
    drop(held);
    running.shutdown();
}

/// Whether the hub has closed `s`, a nonblocking stream it sends nothing on.
fn closed_by_the_hub(s: &TcpStream) -> bool {
    match s.peek(&mut [0u8; 1]) {
        Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => false,
        // The end of the stream, a reset, or anything else: the connection is gone.
        Ok(_) | Err(_) => true,
    }
}

/// Limits that hold back nothing these tests send.
fn roomy() -> Limits {
    let big = Rate {
        burst: 1e9,
        per_sec: 1e9,
    };
    Limits {
        tells_per_character: big,
        messages_per_world: big,
        tells_per_recipient: big,
        ..Limits::DEFAULT
    }
}

/// `aa` links and then takes nothing more; `bb` tells `aa`'s characters as fast as it can, until
/// it is told `aa` is offline or `within` has passed. How long that took, if it came, and both
/// links as the worlds hold them (`aa`'s never read, never closed).
fn flood_a_world_that_stops_reading(
    running: &Running,
    worlds: &[(String, String)],
    within: Duration,
) -> (Option<Duration>, Link, Link) {
    let base = format!("ws://{}", running.local_addr());
    let (aa, ka) = &worlds[0];
    let (bb, kb) = &worlds[1];
    let mut la = Link::open(&base, aa, ka).expect("aa links");
    la.greet().expect("aa is welcomed");
    let mut lb = Link::open(&base, bb, kb).expect("bb links");
    lb.greet().expect("bb is welcomed");
    let (from, to) = (
        Address::new("Bob", bb).expect("an address"),
        Address::new("Ann", aa).expect("an address"),
    );
    let text = "x".repeat(1000);
    let start = Instant::now();
    let mut n = 0u64;
    while start.elapsed() < within {
        for _ in 0..200 {
            n += 1;
            let tell = Message::Tell {
                id: format!("t{n}"),
                from: from.clone(),
                to: to.clone(),
                text: text.clone(),
                friend: false,
            };
            if let Err(e) = lb.send(&tell) {
                eprintln!("bb's send failed: {e}");
                return (None, la, lb);
            }
        }
        while let Ok(Some(m)) = lb.recv(Duration::ZERO) {
            if matches!(&m, Message::World(w) if w.slug == *aa && !w.online) {
                return (Some(start.elapsed()), la, lb);
            }
        }
    }
    (None, la, lb)
}

/// Spec: hub: a world that stops taking its frames is dropped once a write to it has waited the
/// write timeout: the other worlds are told it is offline, and its connection is freed.
#[test]
fn a_world_that_stops_reading_is_dropped_after_the_write_timeout() {
    let (running, worlds, _) = super::conformance::hub_with(HubConfig {
        limits: roomy(),
        link_write_timeout: Duration::from_secs(1),
        // Only the write timeout can drop it.
        link_queue_bytes: usize::MAX / 2,
        ..HubConfig::default()
    });
    let (took, _aa, _bb) =
        flood_a_world_that_stops_reading(&running, &worlds, Duration::from_secs(60));
    assert!(took.is_some(), "the stalled world is never dropped");
    assert!(!running.linked().contains(&worlds[0].0));
    let until = Instant::now() + Duration::from_secs(5);
    while running.open_connections() > 1 && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(50));
    }
    assert_eq!(running.open_connections(), 1, "only bb's link is left");
    running.shutdown();
}

/// Spec: hub: a world that takes its frames more slowly than they come is dropped once its waiting
/// frames reach the hub's bound, long before a write times out: the other worlds are told it is
/// offline, and its connection is freed.
#[test]
fn a_world_whose_frames_pile_up_is_dropped_at_the_bound() {
    let (running, worlds, _) = super::conformance::hub_with(HubConfig {
        limits: roomy(),
        link_write_timeout: Duration::from_secs(120),
        // More than a world reading as it should ever has waiting, so the link is dropped only
        // once its thread is held in a write.
        link_queue_bytes: 8 * 1024 * 1024,
        ..HubConfig::default()
    });
    let (took, _aa, _bb) =
        flood_a_world_that_stops_reading(&running, &worlds, Duration::from_secs(60));
    let took = took.expect("the world is dropped");
    assert!(took < Duration::from_secs(60), "{took:?}");
    assert!(!running.linked().contains(&worlds[0].0));
    let until = Instant::now() + Duration::from_secs(5);
    while running.open_connections() > 1 && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(50));
    }
    assert_eq!(
        running.open_connections(),
        1,
        "the dropped link's thread and slot are freed at once"
    );
    running.shutdown();
}

/// Spec: hub: a phase message that is not one is answered `malformed` with why, which says what is
/// wrong and repeats nothing of the message; one with an entry out of its bounds is taken, without
/// that entry.
#[test]
fn a_malformed_phase_message_is_answered_with_why() {
    let (running, worlds, _) = super::conformance::hub();
    let base = format!("ws://{}", running.local_addr());
    let (aa, ka) = &worlds[0];
    let mut la = Link::open(&base, aa, ka).expect("aa links");
    la.greet().expect("aa is welcomed");
    let state = |who: &str, x: f64| {
        format!(
            r#"{{"who":"{who}@{aa}","cell":2847146009,"x":{x:?},"y":1.0,"z":1.0,"heading":0.0,"motion":{{"stance":2147483709}}}}"#
        )
    };
    let error = |la: &mut Link| {
        let until = Instant::now() + Duration::from_secs(5);
        while Instant::now() < until {
            if let Ok(Some(Message::Error { code, message })) = la.recv(Duration::from_millis(200))
            {
                return Some((code, message));
            }
        }
        None
    };
    la.send_raw(&format!(
        r#"{{"type":"phase.state","states":[{},{}]}}"#,
        state("Bob", 1.0),
        state("Ann", 90_000.0)
    ))
    .expect("sent");
    la.send_raw(&format!(
        r#"{{"type":"phase.state","states":[{}]}}"#,
        state("Ann", 90_000.0)
    ))
    .expect("sent");
    let (code, why) = error(&mut la).expect("the second is answered");
    assert_eq!(code, "malformed");
    assert!(why.contains("phase.state"), "{why}");
    assert!(
        why.contains("coordinate") && !why.contains("Ann") && !why.contains("90000"),
        "{why}"
    );
    assert_eq!(
        la.recv(Duration::from_millis(300)),
        Ok(None),
        "the first was taken"
    );
    running.shutdown();
}

/// Spec: hub: a world that sends faster than the hub routes waits, and nothing it sent is lost: the
/// hub reads no more from its link while its frames wait to be routed.
#[test]
fn a_world_that_sends_faster_than_the_hub_routes_loses_nothing() {
    let (running, worlds, _) = super::conformance::hub_with(HubConfig {
        limits: roomy(),
        ..HubConfig::default()
    });
    let base = format!("ws://{}", running.local_addr());
    let (aa, ka) = &worlds[0];
    let (bb, kb) = &worlds[1];
    let mut la = Link::open(&base, aa, ka).expect("aa links");
    la.greet().expect("aa is welcomed");
    let mut lb = Link::open(&base, bb, kb).expect("bb links");
    lb.greet().expect("bb is welcomed");
    let from = Address::new("Ann", aa).expect("an address");
    let to = Address::new("Bob", bb).expect("an address");
    let tells = 2_000;
    for n in 0..tells {
        la.send(&Message::Tell {
            id: format!("t{n}"),
            from: from.clone(),
            to: to.clone(),
            text: format!("line {n}"),
            friend: false,
        })
        .expect("sent");
    }
    let mut next = 0;
    let until = Instant::now() + Duration::from_secs(60);
    while next < tells && Instant::now() < until {
        if let Ok(Some(Message::Tell { text, .. })) = lb.recv(Duration::from_millis(500)) {
            assert_eq!(text, format!("line {next}"));
            next += 1;
        }
    }
    assert_eq!(next, tells, "every one came, in order");
    running.shutdown();
}
