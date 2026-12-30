//! ACE: Source/ACE.Server/Network/NetworkSession.cs::SendBundle
//! A long message goes out at a pace, not all at once as ACE sends it, and arrives over a line
//! that goes quiet; what is behind it on its queue waits, and nothing else does.
//! Fixture: locally constructed messages over the in-memory network on a virtual clock.

use std::time::Duration;

use dereth_transport::wire::{PacketFlags, ParsedPacket};
use empyrean_net::driver::memory::LinkModel;
use empyrean_net::long_messages::{BURST, BYTES_PER_SECOND, LONG, WINDOW};
use empyrean_net::testing::Harness;
use empyrean_net::{ClockSnapshotExt, GameMessageGroup, OutboundMessage, PortKind, SessionId};

use crate::common::{client_addr, connect, harness, raw_connected, session_of};
use crate::fragments::message;

/// A list of 340,000 records: the length of the longest yet served.
const LIST: usize = 15_400_000;
const FRAME: Duration = Duration::from_millis(20);

/// What came of a run over a line that loses what the test says.
#[derive(Debug, Default)]
struct Ran {
    /// Each message with the time since the start it was whole at, in the order they came.
    came: Vec<(f64, Vec<u8>)>,
    /// The datagrams that reached the client, and those the line lost.
    through: u64,
    lost: u64,
    /// The packets the server would not send again.
    refused: usize,
    /// The most bytes sent in one frame.
    most_in_a_frame: usize,
    /// The longest the client went without a datagram, in seconds.
    longest_silence: f64,
}

fn connected() -> (Harness, usize, SessionId) {
    let mut h = harness();
    let c = h.add_client(client_addr(30, 50_000), "long", "pw");
    assert!(connect(&mut h, c, Duration::from_secs(5)));
    let id = session_of(&h, c).expect("session");
    (h, c, id)
}

/// Runs until `messages` have come or `most` seconds have passed. `loses` is asked of each datagram to
/// the client, by the seconds since the start and how many came before it.
fn run(
    (h, c): (&mut Harness, usize),
    messages: usize,
    most: f64,
    loses: impl Fn(f64, u64) -> bool,
) -> Ran {
    let mut ran = Ran::default();
    let addr = h.clients[c].addr;
    let start = h.now_seconds();
    let (mut at, mut heard) = (0.0, 0.0);
    while at < most && ran.came.len() < messages {
        let now = h.now_seconds();
        at = now - start;
        h.clients[c].tick(now);
        for (to, bytes) in h.clients[c].take_outgoing() {
            h.net.client_send(addr, to, bytes);
        }
        h.net.pump();
        let mut bytes_now = 0;
        while let Some(d) = h.net.client_recv(addr) {
            bytes_now += d.bytes.len();
            if loses(at, ran.through + ran.lost) {
                ran.lost += 1;
                continue;
            }
            ran.through += 1;
            ran.longest_silence = f64::max(ran.longest_silence, at - heard);
            heard = at;
            let packet = ParsedPacket::parse(&d.bytes).expect("a packet");
            if let Some(ids) = packet.optional.get(&PacketFlags::REJECT_RETRANSMIT) {
                ran.refused += (ids.len() - 4) / 4;
            }
            h.clients[c].handle_datagram(d.from, &d.bytes, now);
        }
        ran.most_in_a_frame = ran.most_in_a_frame.max(bytes_now);
        while let Some(m) = h.clients[c].poll() {
            let mut data = m.opcode.to_le_bytes().to_vec();
            data.extend_from_slice(&m.body);
            ran.came.push((at, data));
        }
        h.net.advance(FRAME);
    }
    ran
}

fn send(h: &mut Harness, id: SessionId, group: GameMessageGroup, data: &[u8]) {
    let data = data.to_vec();
    h.net.server.send(id, OutboundMessage { group, data });
}

/// Divergence: V-long-messages-paced
/// Over a line that loses nothing, the longest list served arrives whole in the time its length
/// takes at the pace, never more than the burst at once, and the window never holds it up, nor
/// with a round trip of 0.4 s.
#[test]
fn a_long_message_arrives_at_the_pace_over_a_line_that_loses_nothing() {
    for one_way in [Duration::ZERO, Duration::from_millis(200)] {
        arrives_at_the_pace(one_way);
    }
}

fn arrives_at_the_pace(one_way: Duration) {
    let (mut h, c, id) = connected();
    let line = LinkModel {
        latency: one_way,
        ..LinkModel::perfect()
    };
    h.net.set_link_models(line, line);
    let list = message(0xF7EC, LIST);
    send(&mut h, id, GameMessageGroup::DatabaseQueue, &list);
    let ran = run((&mut h, c), 1, 60.0, |_, _| false);
    assert!(ran.came[0].1 == list, "whole");
    #[allow(clippy::cast_precision_loss)]
    // Each fragment of 448 bytes goes with its header of 16.
    let least = LIST as f64 * (464.0 / 448.0) / BYTES_PER_SECOND as f64;
    let took = ran.came[0].0;
    assert!(
        (least - 0.2..least + 0.7).contains(&took),
        "{one_way:?}: {took} s, and its length at the pace is {least} s"
    );
    let burst = usize::try_from(BURST).expect("positive");
    // Besides the burst: packet headers, and the connection's own packets.
    assert!(
        ran.most_in_a_frame < burst + burst / 10,
        "{} bytes in one frame",
        ran.most_in_a_frame
    );
    assert!(ran.longest_silence < 0.5, "{} s", ran.longest_silence);
}

/// Divergence: V-long-messages-paced
/// A long message arrives whole, with no packet refused, whatever the line does short of the
/// session's own timeout: nothing getting through for a second from its start, or for half a
/// minute in its middle, and 25,000 datagrams lost out of its run. ACE's burst never arrives over
/// any of them: more is lost than the client can ask for before it is let go, or the client
/// refuses all that comes after.
#[test]
fn a_long_message_arrives_over_a_line_that_goes_quiet() {
    let list = message(0xF7EC, LIST);
    type Loses = fn(f64, u64) -> bool;
    let lines: [(&str, Loses); 4] = [
        ("a second from the start", |at, _| at < 1.0),
        ("half a minute from the start", |at, _| at < 30.0),
        ("half a minute in the middle", |at, _| {
            (5.0..35.0).contains(&at)
        }),
        ("25,000 datagrams, two of every three", |_, n| {
            n < 37_500 && n % 3 != 0
        }),
    ];
    for (line, loses) in lines {
        let (mut h, c, id) = connected();
        send(&mut h, id, GameMessageGroup::DatabaseQueue, &list);
        let ran = run((&mut h, c), 1, 400.0, loses);
        assert_eq!(ran.came.len(), 1, "{line}: it arrives; {} lost", ran.lost);
        assert!(ran.came[0].1 == list, "{line}: whole");
        assert_eq!(ran.refused, 0, "{line}");
        assert_eq!(h.clients[c].rejected, 0, "{line}");
    }
}

/// Divergence: V-long-messages-paced
/// Over a line that always loses one datagram in twenty, the client is asking for something all
/// the while and never says it has everything. What it asks for says how far it has come, so the
/// message keeps its pace and never waits for the window.
#[test]
fn a_long_message_keeps_its_pace_over_a_line_that_always_loses_some() {
    let (mut h, c, id) = connected();
    let list = message(0xF7EC, LIST);
    send(&mut h, id, GameMessageGroup::DatabaseQueue, &list);
    let ran = run((&mut h, c), 1, 100.0, |_, n| n % 20 == 0);
    assert!(ran.came[0].1 == list, "whole");
    assert_eq!(ran.refused, 0);
    assert!(ran.came[0].0 < 20.0, "{} s", ran.came[0].0);
}

/// Divergence: V-long-messages-paced
/// While the client acknowledges nothing, a long message stops with the window's packets out.
#[test]
fn a_long_message_waits_with_a_window_unacknowledged() {
    let (mut h, c, id) = connected();
    send(
        &mut h,
        id,
        GameMessageGroup::DatabaseQueue,
        &message(0xF7EC, LIST),
    );
    let ran = run((&mut h, c), 1, 30.0, |_, _| true);
    // The connection's own packets go on: an acknowledgement every two seconds and the like.
    let most = u64::from(WINDOW) + 60;
    assert!(
        (u64::from(WINDOW)..most).contains(&ran.lost),
        "{} sent",
        ran.lost
    );
}

/// Divergence: V-long-messages-paced
/// What is sent on the same queue after a long message comes after it, in order; what is sent on
/// another queue comes at once.
#[test]
fn only_the_messages_behind_a_long_one_on_its_queue_wait_for_it() {
    let (mut h, c, id) = connected();
    let first = message(0xF101, 40);
    let long = message(0xF102, 3_000_000);
    let behind = [message(0xF103, 40), message(0xF104, 900)];
    let other = message(0xF105, 40);
    for data in [&first, &long, &behind[0]] {
        send(&mut h, id, GameMessageGroup::DatabaseQueue, data);
    }
    // Later ones find it still going out.
    let before = run((&mut h, c), usize::MAX, 0.5, |_, _| false);
    send(&mut h, id, GameMessageGroup::DatabaseQueue, &behind[1]);
    send(&mut h, id, GameMessageGroup::UIQueue, &other);
    let after = run((&mut h, c), 4, 10.0, |_, _| false);
    assert_eq!(before.came.len(), 1, "the one ahead of it goes at once");
    assert!(before.came[0].1 == first);
    let came: Vec<&Vec<u8>> = after.came.iter().map(|(_, m)| m).collect();
    assert!(
        came == [&other, &long, &behind[0], &behind[1]],
        "{:X?}",
        came.iter().map(|m| &m[..2]).collect::<Vec<_>>()
    );
    assert!(after.came[0].0 < 0.1, "the other queue's: at once");
    assert!(after.came[1].0 > 1.0, "the long one takes its time");
}

/// Divergence: V-long-messages-paced
/// A message of the length that is not yet long leaves whole in one flush, as ACE's do; one a
/// byte longer does not. To a client on a stream, which loses nothing, any length leaves at once.
#[test]
fn a_message_up_to_the_limit_goes_at_once_and_so_does_any_over_a_stream() {
    let packets = |len: usize, over_stream: bool| {
        let (mut net, id, from, now) = raw_connected();
        if over_stream {
            net.on_stream_datagram(PortKind::C2S, from, &[], now);
            assert!(net.session(id).expect("live").core.over_stream);
        }
        let now = now.advanced(Duration::from_secs(1));
        let _ = net.poll(now).count();
        let data = message(0xF7E2, len);
        net.send(
            id,
            OutboundMessage {
                group: GameMessageGroup::DatabaseQueue,
                data,
            },
        );
        net.poll(now.advanced(Duration::from_millis(50))).count()
    };
    assert_eq!(packets(LONG, false), LONG.div_ceil(448));
    assert_eq!(packets(2 * LONG, true), (2 * LONG).div_ceil(448));
    let burst = usize::try_from(BURST).expect("positive").div_ceil(464);
    assert_eq!(packets(2 * LONG, false), burst, "a burst of it");
}
