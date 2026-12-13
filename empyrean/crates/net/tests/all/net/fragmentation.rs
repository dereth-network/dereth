//! ACE: Source/ACE.Server/Network/NetworkSession.cs::SendBundle
//! Large messages fragment/reassemble both ways; SendBundle sends tail before middle; only the UI
//! queue keeps order; one bundle per 5 ms; what a session holds of messages it cannot handle yet.
//! Fixture: locally constructed packets and session state on a virtual clock.

use std::time::Duration;

use dereth_primitives::NetQueue;
use dereth_transport::wire::PacketFlags;
use empyrean_net::{ClockSnapshotExt, Event, GameMessageGroup, OutboundMessage, PortKind};

use crate::common::{client_addr, connect, harness, parse_all, raw_connected, session_of, TICK};

/// A message of `len` bytes: `opcode`, then a pattern that makes misordered fragments visible.
pub fn message(opcode: u32, len: usize) -> Vec<u8> {
    let mut m = opcode.to_le_bytes().to_vec();
    #[allow(clippy::cast_possible_truncation)]
    m.extend((0..len.saturating_sub(4)).map(|i| (i * 7 + opcode as usize) as u8));
    m
}

/// Server to client: two large messages and small ones, on two queues, all queued before one
/// flush, so their fragments share packets (ACE's tail-first packing). The client transport gets
/// every message whole, in order per queue.
#[test]
fn large_messages_fragment_and_reassemble_server_to_client() {
    let mut h = harness();
    let c = h.add_client(client_addr(10, 50_000), "frag", "pw");
    assert!(connect(&mut h, c, Duration::from_secs(5)));
    let id = session_of(&h, c).expect("session");

    let sent: Vec<(GameMessageGroup, Vec<u8>)> = vec![
        (GameMessageGroup::UIQueue, message(0xF001, 3000)),
        (GameMessageGroup::UIQueue, message(0xF002, 40)),
        (GameMessageGroup::SmartboxQueue, message(0xF003, 1500)),
        (GameMessageGroup::UIQueue, message(0xF004, 900)),
        (GameMessageGroup::SmartboxQueue, message(0xF005, 12)),
        (GameMessageGroup::SmartboxQueue, message(0xF006, 448 * 3)),
    ];
    for (group, data) in &sent {
        h.net.server.send(
            id,
            OutboundMessage {
                group: *group,
                data: data.clone(),
            },
        );
    }

    let mut got: Vec<(NetQueue, Vec<u8>)> = Vec::new();
    h.run_until(Duration::from_secs(5), TICK, |h| {
        while let Some(m) = h.clients[c].poll() {
            let mut data = m.opcode.to_le_bytes().to_vec();
            data.extend_from_slice(&m.body);
            got.push((m.queue, data));
        }
        got.len() >= sent.len()
    });

    for (group, queue) in [
        (GameMessageGroup::UIQueue, NetQueue::UiQueue),
        (GameMessageGroup::SmartboxQueue, NetQueue::WorldObjects),
    ] {
        let want: Vec<&Vec<u8>> = sent
            .iter()
            .filter(|(g, _)| *g == group)
            .map(|(_, d)| d)
            .collect();
        let have: Vec<&Vec<u8>> = got
            .iter()
            .filter(|(q, _)| *q == queue)
            .map(|(_, d)| d)
            .collect();
        assert_eq!(have, want, "{group:?}: every message once, whole, in order");
    }
    assert_eq!(h.clients[c].rejected, 0);
}

/// Client to server: large blobs from the client transport, interleaved with small ones, reach
/// the world whole and in fragment-sequence order.
#[test]
fn large_messages_fragment_and_reassemble_client_to_server() {
    let mut h = harness();
    let c = h.add_client(client_addr(11, 50_000), "frag2", "pw");
    assert!(connect(&mut h, c, Duration::from_secs(5)));
    let id = session_of(&h, c).expect("session");
    h.events.clear();

    let sent = [
        message(0xF7B1, 2500),
        message(0xF7B1, 8),
        message(0xF7B1, 1200),
        message(0xF7B1, 64),
        message(0xF7B1, 448),
    ];
    for m in &sent {
        h.clients[c].send(NetQueue::Weenie, m);
    }
    let done = h.run_until(Duration::from_secs(5), TICK, |h| {
        h.events
            .iter()
            .filter(|e| matches!(e, Event::Message { .. }))
            .count()
            >= sent.len()
    });
    assert!(done, "all messages arrived");
    let got: Vec<&Vec<u8>> = h
        .events
        .iter()
        .filter_map(|e| match e {
            Event::Message {
                session, message, ..
            } if *session == id => Some(&message.data),
            _ => None,
        })
        .collect();
    assert_eq!(got, sent.iter().collect::<Vec<_>>());
}

/// ACE's `SendBundle` on one 900-byte message: the first packet carries fragment 0 alone (a
/// "large" message fills it); with 452 bytes left the message is no longer "large", and the next
/// packet carries the **tail** (fragment 2, 4 bytes) because a pending tail goes before the next
/// piece; fragment 1 (448 bytes) no longer fits beside it and follows alone.
#[test]
fn send_bundle_sends_the_tail_before_the_middle() {
    let (mut net, id, _, now) = raw_connected();
    net.send(
        id,
        OutboundMessage {
            group: GameMessageGroup::UIQueue,
            data: message(0xF7B0, 900),
        },
    );
    let out: Vec<_> = net.poll(now).collect();
    let packets = parse_all(&out);
    let frags: Vec<Vec<(u16, u16, usize)>> = packets
        .iter()
        .map(|p| {
            p.fragments
                .iter()
                .map(|f| (f.header.blob_num, f.header.num_frags, f.payload.len()))
                .collect()
        })
        .collect();
    assert_eq!(
        frags,
        vec![vec![(0, 3, 448)], vec![(2, 3, 4)], vec![(1, 3, 448)]]
    );
    for p in &packets {
        assert!(p
            .header
            .header
            .contains(PacketFlags::ENCRYPTED_CHECKSUM | PacketFlags::BLOB_FRAGMENTS));
        let f = &p.fragments[0];
        assert_eq!(f.header.blob_id_high, 0x8000_0000, "MessageFragment Id");
        assert_eq!(f.header.queue_id, GameMessageGroup::UIQueue as u16);
    }
    let seqs: Vec<u32> = packets.iter().map(|p| p.header.seq_id).collect();
    assert_eq!(seqs, vec![3, 4, 5], "the TimeSync took sequence 2");
}

/// `UIQueue` stops at the first message that does not fit ("UIQueue messages must go out in
/// order"); other queues let a later small message jump into the gap.
#[test]
fn only_the_ui_queue_keeps_message_order_inside_a_packet() {
    for (group, first_packet) in [
        (GameMessageGroup::UIQueue, vec![0u32]),
        (GameMessageGroup::SmartboxQueue, vec![0, 2]),
    ] {
        let (mut net, id, _, now) = raw_connected();
        for len in [400, 100, 20] {
            net.send(
                id,
                OutboundMessage {
                    group,
                    data: message(0xF7B0, len),
                },
            );
        }
        let out: Vec<_> = net.poll(now).collect();
        let packets = parse_all(&out);
        let seqs: Vec<u32> = packets[0]
            .fragments
            .iter()
            .map(|f| f.header.blob_id_low)
            .collect();
        assert_eq!(seqs, first_packet, "{group:?}");
    }
}

/// ACE sends at most one bundle per 5 ms per session (`minimumTimeBetweenBundles`): two groups
/// with messages go out on two polls 5 ms apart.
#[test]
fn one_bundle_per_five_milliseconds() {
    let (mut net, id, _, mut now) = raw_connected();
    net.send(
        id,
        OutboundMessage {
            group: GameMessageGroup::UIQueue,
            data: message(0xF7B0, 16),
        },
    );
    net.send(
        id,
        OutboundMessage {
            group: GameMessageGroup::SmartboxQueue,
            data: message(0xF7B0, 16),
        },
    );
    assert_eq!(net.poll(now).count(), 1);
    now = now.advanced(Duration::from_millis(4));
    assert_eq!(net.poll(now).count(), 0, "4 ms later: still waiting");
    now = now.advanced(Duration::from_millis(1));
    assert_eq!(net.poll(now).count(), 1, "5 ms later: the second bundle");
}

/// Divergence: V590
/// A message of 65,535 fragments, the most a fragment's count can say, reaches the client whole.
/// One a byte longer would take 65,536: it is not sent at all, never with its count wrapped, and
/// the message queued after it in the same bundle still goes.
#[test]
fn a_message_past_65535_fragments_is_not_sent_and_the_one_behind_it_still_goes() {
    use empyrean_net::message_fragment::{
        MAX_FRAGMENTS, MAX_FRAGMENT_DATA_SIZE, MAX_MESSAGE_BYTES,
    };
    assert_eq!(MAX_FRAGMENTS, 65_535);
    assert_eq!(
        MAX_MESSAGE_BYTES,
        65_535 * usize::try_from(MAX_FRAGMENT_DATA_SIZE).unwrap()
    );

    let mut h = harness();
    let c = h.add_client(client_addr(10, 50_001), "most", "pw");
    assert!(connect(&mut h, c, Duration::from_secs(5)));
    let id = session_of(&h, c).expect("session");

    let most = message(0xF101, MAX_MESSAGE_BYTES);
    let past = message(0xF102, MAX_MESSAGE_BYTES + 1);
    let behind = message(0xF103, 40);
    for data in [&most, &past, &behind] {
        h.net.server.send(
            id,
            OutboundMessage {
                group: GameMessageGroup::DatabaseQueue,
                data: data.clone(),
            },
        );
    }

    let mut got: Vec<Vec<u8>> = Vec::new();
    let both = h.run_until(Duration::from_secs(120), TICK, |h| {
        while let Some(m) = h.clients[c].poll() {
            let mut data = m.opcode.to_le_bytes().to_vec();
            data.extend_from_slice(&m.body);
            got.push(data);
        }
        got.len() >= 2
    });
    assert!(both, "the longest message and the one behind it arrive");
    // A while longer: nothing else comes.
    h.run_until(Duration::from_secs(2), TICK, |h| {
        while let Some(m) = h.clients[c].poll() {
            let mut data = m.opcode.to_le_bytes().to_vec();
            data.extend_from_slice(&m.body);
            got.push(data);
        }
        false
    });
    // The small one may overtake the long one: only what arrives is asserted, not its order.
    got.sort_by_key(|d| u32::from_le_bytes(d[..4].try_into().unwrap()));
    let opcodes: Vec<u32> = got
        .iter()
        .map(|d| u32::from_le_bytes(d[..4].try_into().unwrap()))
        .collect();
    assert_eq!(
        opcodes,
        [0xF101, 0xF103],
        "the one past the limit never goes"
    );
    assert!(got[0] == most, "the longest message whole");
    assert!(got[1] == behind);
    assert_eq!(h.clients[c].rejected, 0);
}

/// A client packet under `key` carrying the given fragments, each `(fragment sequence, count,
/// index)` with four bytes of data.
fn fragments_packet(
    session: empyrean_net::SessionId,
    seq: u32,
    key: u32,
    fragments: &[(u32, u16, u16)],
) -> Vec<u8> {
    use dereth_transport::wire::{OutPacket, ProtoHeader};
    let mut p = OutPacket::new(ProtoHeader {
        seq_id: seq,
        rec_id: session.client_id,
        iteration: 1,
        ..ProtoHeader::default()
    });
    for &(sequence, count, index) in fragments {
        p.add_fragment(dereth_transport::Fragment::new(
            dereth_transport::FragmentHeader {
                blob_id_low: sequence,
                blob_id_high: 0x8000_0000,
                num_frags: count,
                blob_num: index,
                queue_id: 5,
                blob_frag_size: 0,
            },
            message(0xF7B1, 4),
        ))
        .expect("fragment");
    }
    p.serialize(Some(key)).expect("encrypted")
}

/// Fragments that can never become a message to handle are dropped, not held: a fragment of a
/// message already handled (whole or split), one of a message of no fragments, and a copy of a
/// complete message already waiting for its turn.
#[test]
fn fragments_of_handled_or_empty_messages_are_not_held() {
    let (mut net, session, from, mut stream, now) = crate::keys::by_hand();
    let held = |net: &empyrean_net::ServerNet| {
        net.session(session).expect("live").network.held_fragments()
    };
    let mut seq = 1;
    let mut send = |net: &mut empyrean_net::ServerNet, fragments: &[(u32, u16, u16)]| {
        seq += 1;
        net.on_datagram(
            PortKind::C2S,
            from,
            &fragments_packet(session, seq, stream.next(), fragments),
            now,
        );
    };

    send(&mut net, &[(1, 1, 0)]);
    send(&mut net, &[(1, 1, 0), (1, 2, 0), (5, 0, 0)]);
    assert_eq!(
        held(&net),
        0,
        "a handled message's fragments and an empty message's"
    );

    send(&mut net, &[(3, 1, 0)]);
    send(&mut net, &[(3, 1, 0)]);
    assert_eq!(held(&net), 1, "message 3 waits for 2, once");
    send(&mut net, &[(2, 1, 0)]);
    assert_eq!(held(&net), 0);
    let handled = net
        .events()
        .filter(|e| matches!(e, Event::Message { .. }))
        .count();
    assert_eq!(handled, 3);
}

/// A session holds at most 16,384 fragments of messages it cannot handle yet; one more ends it.
#[test]
fn more_than_16384_held_fragments_end_the_session() {
    use empyrean_net::SessionTerminationReason;

    let (mut net, session, from, mut stream, now) = crate::keys::by_hand();
    let termination = |net: &empyrean_net::ServerNet| {
        net.session(session)
            .expect("live")
            .core
            .pending_termination
            .as_ref()
            .map(|p| p.reason)
    };
    // Complete messages from fragment sequence 2 on, all waiting for 1, twenty to a packet.
    let early: Vec<u32> = (2..2 + 16_384).collect();
    for (i, chunk) in early.chunks(20).enumerate() {
        let fragments: Vec<(u32, u16, u16)> = chunk.iter().map(|&s| (s, 1, 0)).collect();
        let seq = u32::try_from(i).expect("small") + 2;
        net.on_datagram(
            PortKind::C2S,
            from,
            &fragments_packet(session, seq, stream.next(), &fragments),
            now,
        );
    }
    assert_eq!(
        net.session(session).expect("live").network.held_fragments(),
        16_384
    );
    assert_eq!(termination(&net), None);

    let seq = u32::try_from(early.len().div_ceil(20)).expect("small") + 2;
    net.on_datagram(
        PortKind::C2S,
        from,
        &fragments_packet(session, seq, stream.next(), &[(2 + 16_384, 1, 0)]),
        now,
    );
    assert_eq!(
        termination(&net),
        Some(SessionTerminationReason::AbnormalSequenceReceived)
    );
}
