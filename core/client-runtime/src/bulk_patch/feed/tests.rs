use std::time::Duration;

use dereth_protocol::admin::{DddData, BULK_MAGIC, BULK_VERSION};

use super::{BulkFeed, LARGEST, STALL};
use crate::bulk_patch::PatchSource;

/// A record of `n` bytes, numbered `id`.
fn record(id: u32, n: usize) -> DddData {
    let data: Vec<u8> = (0..n)
        .map(|i| u8::try_from((i * 7 + id as usize) % 251).expect("a byte"))
        .collect();
    DddData {
        dat_file_type: 0,
        dat_file_id: 1,
        resource_type: 0,
        resource_id: id,
        iteration: 1,
        compressed: 0,
        version: 1,
        data_size: u32::try_from(n + 4).expect("small"),
        data,
    }
}

/// `records` as the stream sends them, each behind its length, then a length of 0.
fn stream(records: &[DddData]) -> Vec<u8> {
    let mut out = Vec::new();
    for r in records {
        let body = dereth_protocol::write_body(r).expect("a body");
        out.extend_from_slice(&u32::try_from(body.len()).expect("small").to_le_bytes());
        out.extend_from_slice(&body);
    }
    out.extend_from_slice(&0u32.to_le_bytes());
    out
}

fn drain(feed: &mut BulkFeed) -> Vec<(u32, Vec<u8>)> {
    std::iter::from_fn(|| feed.next_record())
        .map(|d| (d.resource_id, d.data.clone()))
        .collect()
}

/// Behaviour: none (the browser's patch stream, as the page feeds it)
/// However the page's messages split the stream, the same records come whole and in order, and
/// the stream ends with every one.
#[test]
fn a_stream_split_anywhere_brings_the_same_records() {
    let records: Vec<DddData> = (0..9).map(|i| record(i, 1000 + 997 * i as usize)).collect();
    let bytes = stream(&records);
    let expected: Vec<(u32, Vec<u8>)> = records
        .iter()
        .map(|r| (r.resource_id, r.data.clone()))
        .collect();
    for chunk in [1, 3, 4, 5, 7, 64, 4093, bytes.len()] {
        let mut feed = BulkFeed::new([0; 16], 1);
        for piece in bytes.chunks(chunk) {
            feed.push(piece);
        }
        assert_eq!(drain(&mut feed), expected, "in pieces of {chunk}");
        assert_eq!(feed.ended(), Some(&Ok(())), "in pieces of {chunk}");
    }
}

/// Behaviour: none (the browser's patch stream, when it carries the manifest)
/// A stream that carries the world's manifest says so in its hello, and however the page's
/// messages split it, brings each part of the manifest and then each record.
#[test]
fn a_stream_that_carries_the_manifest_brings_its_parts_wherever_it_is_split() {
    use dereth_protocol::admin::{DddOverlayManifest, ManifestPart, BULK_VERSION_MANIFEST};
    let parts: Vec<DddOverlayManifest> = (0..3)
        .map(|index| DddOverlayManifest {
            world_key: "a world".to_owned(),
            part: Some(ManifestPart { index, count: 3 }),
            ..DddOverlayManifest::default()
        })
        .collect();
    let records = [record(1, 600), record(2, 900)];
    let mut bytes = Vec::new();
    let messages = parts
        .iter()
        .map(|p| dereth_protocol::write_blob(p).expect("a part"))
        .chain(
            records
                .iter()
                .map(|r| dereth_protocol::write_blob(r).expect("a record")),
        );
    for m in messages {
        bytes.extend_from_slice(&u32::try_from(m.len()).expect("small").to_le_bytes());
        bytes.extend_from_slice(&m);
    }
    bytes.extend_from_slice(&0u32.to_le_bytes());
    for chunk in [1, 5, 64, bytes.len()] {
        let mut feed = BulkFeed::new([9; 16], 1).of_version(BULK_VERSION_MANIFEST);
        assert!(feed.carries_manifest());
        let (_, hello) = feed.take_open().expect("asked once");
        assert_eq!(hello[4..8], BULK_VERSION_MANIFEST.to_le_bytes());
        for piece in bytes.chunks(chunk) {
            feed.push(piece);
        }
        assert_eq!(feed.ended(), None, "the manifest waits to be taken");
        let got: Vec<_> = std::iter::from_fn(|| feed.next_manifest())
            .map(|m| *m)
            .collect();
        assert_eq!(got, parts, "in pieces of {chunk}");
        let ids: Vec<u32> = drain(&mut feed).iter().map(|r| r.0).collect();
        assert_eq!(ids, [1, 2], "in pieces of {chunk}");
        assert_eq!(feed.ended(), Some(&Ok(())), "in pieces of {chunk}");
    }
}

/// Behaviour: none (the browser's patch stream grants the server what it can hold)
/// What is read is granted back while the records waiting are few enough; past that it is
/// withheld, and granted once a record is taken.
#[test]
fn what_is_read_is_granted_back_only_while_the_records_waiting_are_few() {
    let records = [record(1, 600), record(2, 600), record(3, 10)];
    let bytes = stream(&records);
    let first = 4 + dereth_protocol::write_body(&records[0])
        .expect("a body")
        .len();
    let mut feed = BulkFeed::new([0; 16], 1).holding_at_most(1000);
    feed.push(&bytes[..first]);
    assert_eq!(
        feed.take_grant(),
        Some(u32::try_from(first).expect("small"))
    );
    assert_eq!(feed.take_grant(), None, "nothing more read");
    let second = first
        + 4
        + dereth_protocol::write_body(&records[1])
            .expect("a body")
            .len();
    feed.push(&bytes[first..second]);
    assert_eq!(feed.take_grant(), None, "1,200 bytes wait");
    assert!(feed.next_record().is_some());
    assert_eq!(
        feed.take_grant(),
        Some(u32::try_from(second - first).expect("small")),
        "granted once there is room"
    );
}

/// Behaviour: none (the browser's patch stream, cut short)
/// A stream whose connection closes before its end gives the records that came, then ends with
/// the reason.
#[test]
fn a_stream_that_closes_early_gives_what_came_and_ends_with_the_reason() {
    let records = [record(1, 100), record(2, 100), record(3, 100)];
    let bytes = stream(&records);
    let mut feed = BulkFeed::new([0; 16], 1);
    feed.push(&bytes[..bytes.len() - 60]);
    feed.closed("the server went away");
    assert_eq!(drain(&mut feed).len(), 2);
    assert!(matches!(feed.ended(), Some(Err(e)) if e.contains("the server went away")));
}

/// Behaviour: none (the browser's patch stream, stalled)
/// A stream that brings nothing for its stall, by the frame loop's clock, while it has room ends
/// as stalled; one whose records wait for the frame loop is not stalled however long it waits.
#[test]
fn a_stream_that_brings_nothing_while_it_has_room_ends_as_stalled() {
    let s = Duration::from_secs;
    let mut waiting = BulkFeed::new([0; 16], 1).holding_at_most(10);
    waiting.push(&stream(&[record(1, 100)])[..50]);
    waiting.push(&stream(&[record(1, 100)])[50..]);
    for at in [0, 10, 100, 1000] {
        waiting.end_if_stalled(s(at));
    }
    assert_eq!(waiting.ended(), None, "its records wait for the frame loop");

    let mut feed = BulkFeed::new([0; 16], 1);
    feed.push(&[1, 0]);
    feed.end_if_stalled(s(5));
    feed.end_if_stalled(s(5) + STALL - Duration::from_millis(1));
    assert_eq!(feed.ended(), None);
    feed.push(&[0]);
    feed.end_if_stalled(s(5) + STALL);
    assert_eq!(feed.ended(), None, "a byte came");
    feed.end_if_stalled(s(5) + STALL * 2);
    assert!(matches!(feed.ended(), Some(Err(e)) if e.contains("stalled")));
}

/// Behaviour: none (the browser's patch stream's hello)
/// The page is asked once to open the stream, with its number and the hello: the magic, the
/// version and the token.
#[test]
fn the_page_is_asked_once_to_open_the_stream_with_its_hello() {
    let mut feed = BulkFeed::new([9; 16], 4);
    let (id, hello) = feed.take_open().expect("asked");
    assert_eq!(id, 4);
    assert_eq!(&hello[..4], &BULK_MAGIC);
    assert_eq!(&hello[4..8], &BULK_VERSION.to_le_bytes());
    assert_eq!(&hello[8..], &[9; 16]);
    assert!(feed.take_open().is_none());
}

/// Behaviour: none (the browser's patch stream, sent a record past its bound)
/// A record longer than the stream may carry ends it, and nothing more is granted.
#[test]
fn a_record_longer_than_the_stream_may_carry_ends_it() {
    let mut feed = BulkFeed::new([0; 16], 1);
    feed.push(&u32::try_from(LARGEST + 1).expect("small").to_le_bytes());
    assert!(matches!(feed.ended(), Some(Err(_))));
    assert_eq!(feed.take_grant(), None);
}
