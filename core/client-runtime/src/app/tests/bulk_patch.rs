//! The patch stream as the frame loop runs it (client divergence CD-bulk-patch): a server that
//! never offers one sees nothing but the flag, whichever server it is; an offer the client did not
//! ask for, or cannot open, or that arrives malformed, is declined or dropped; a stream that
//! breaks is declined with exactly what is still pending, and the patch completes the old way.
//! A stream that carries the world's manifest too brings it ahead of its records; when it breaks
//! first, the decline says so and the manifest comes the old way with them.
//! A manifest overtaken by the start of the patch still deletes what it names, whichever way the
//! records come.
//!
//! The test speaks for the server: its messages go through the client's own queue-5 dispatcher,
//! and what the client sends is read back off its session.

use std::io::{Read, Write};
use std::net::{SocketAddr, TcpListener};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use dereth_client_net::client_session::dispatch::database::{dispatch, DddDispatch};
use dereth_client_net::client_session::testing::{Corpus, Direction};
use dereth_client_net::client_session::{DddState, SessionEvent};
use dereth_dat::RetailDatStore;
use dereth_primitives::{DataId, IncomingMessage, NetBlobId, NetQueue, RecipientId};
use dereth_protocol::admin::{
    DddBeginDdd, DddBulkDecline, DddBulkOffer, DddData, DddDataPart, DddEndDdd, DddInterrogation,
    DddInterrogationResponse, DddOverlayManifest, ManifestPart, OverlayFileManifest, OverlayRecord,
    PatchRevision, BULK_VERSION_MANIFEST,
};
use dereth_protocol::{read_body, write_body, Message};

use super::*;

/// The most one wait may take: a guard against a hang, never the expected time.
const GUARD: Duration = Duration::from_secs(60);
/// The first of the pictures the tests' world adds; each test's records follow it.
const FIRST: u32 = 0x0600_E000;

pub(super) fn retail_store() -> Arc<RetailDatStore> {
    Arc::new(dereth_dat::testing::open_store().unwrap_or_else(|| {
        panic!(
            "the retail dats are this test's oracle and they are not under {}",
            dereth_dat::testing::dat_dir().display()
        )
    }))
}

/// A scripted run with no interface, keeping the world's records in an overlay at `folder`,
/// asking for the stream unless `bulk` is off (`--no-bulk-patch`).
pub(super) fn app(
    store: &Arc<RetailDatStore>,
    settings: &Path,
    folder: PathBuf,
    bulk: bool,
) -> App<NullShell> {
    let cfg = Config {
        headless: true,
        frames: None,
        connect: false,
        sound: false,
        host: "127.0.0.1".into(),
        port: 9000,
        account: "builder".into(),
        vg_password: "password".into(),
        enter_world: true,
        start_char: "Builder".into(),
        preferences_file: settings.join("UserPreferences.ini"),
        dat_dir: PathBuf::from("a directory that does not exist"),
        overlay_dat_dir: Some(folder),
        bulk_patch: bulk,
        ..Config::default()
    };
    let mut app = App::<NullShell>::bring_up_with_store(
        cfg,
        Some(Arc::clone(store)),
        |_| Ok(Platform::headless(64, 64)),
        |_, _, _, _| Ok(Box::new(crate::present::NullPresentation::new(64, 64))),
    )
    .expect("bring-up");
    let net = crate::net::ClientNetwork::new("127.0.0.1", 9000, "builder", "password", 1)
        .expect("an endpoint");
    assert!(app.attach_replay_network(net).is_ok());
    let link = app.link.as_mut().expect("the replay link");
    link.net
        .set_handshake_addr(SocketAddr::from(([127, 0, 0, 1], 9001)));
    link.net.session.keep_sent(true);
    app
}

/// A server's queue-5 blob, `[opcode][body]`, as the client's transport hands it on.
fn incoming(blob: &[u8]) -> IncomingMessage {
    IncomingMessage {
        opcode: u32::from_le_bytes(blob[..4].try_into().unwrap()),
        queue: NetQueue::ClientCache,
        sender: RecipientId(0),
        blob_id: NetBlobId::default(),
        body: blob[4..].to_vec(),
    }
}

pub(super) fn blob<M: Message>(m: &M) -> Vec<u8> {
    dereth_protocol::write_blob(m).unwrap()
}

/// The client in one frame of `blobs` from the server: each goes through the queue-5 dispatcher,
/// whose own `0xF7EA` the session would send, and the events go to the frame loop; then every
/// `0xF7E2` record waiting is applied, over as many frames' shares as it takes.
pub(super) fn frame(app: &mut App<NullShell>, state: &mut DddState, blobs: &[Vec<u8>]) {
    let mut events = Vec::new();
    for b in blobs {
        let DddDispatch { event, send_end } = dispatch(state, &incoming(b));
        if send_end {
            let link = app.link.as_mut().unwrap();
            link.net.session.send_ddd_end();
        }
        events.push(event);
    }
    app.process_logon_event_queue(&mut NullShell, events);
    while !app.waiting_records.is_empty() {
        app.apply_waiting_records();
    }
}

/// What the client sent, as `[opcode][body]` blobs.
pub(super) fn sent(app: &mut App<NullShell>) -> Vec<Vec<u8>> {
    app.link.as_mut().unwrap().net.session.take_sent()
}

fn opcode(b: &[u8]) -> u32 {
    u32::from_le_bytes(b[..4].try_into().unwrap())
}

/// The declines among `sent`.
fn declines(sent: &[Vec<u8>]) -> Vec<DddBulkDecline> {
    sent.iter()
        .filter(|b| opcode(b) == DddBulkDecline::OPCODE.0)
        .map(|b| read_body::<DddBulkDecline>(&b[4..]).unwrap())
        .collect()
}

/// The answer among `sent`.
pub(super) fn answer(sent: &[Vec<u8>]) -> DddInterrogationResponse {
    let b = sent
        .iter()
        .find(|b| opcode(b) == DddInterrogationResponse::OPCODE.0)
        .expect("an answer");
    read_body(&b[4..]).unwrap()
}

/// One server's session as the client sees it: what it sent, how the patch stood after.
#[derive(Debug, PartialEq)]
struct Seen {
    sent: Vec<Vec<u8>>,
    finished: bool,
    streaming: bool,
}

fn play(
    store: &Arc<RetailDatStore>,
    dir: &Path,
    name: &str,
    bulk: bool,
    frames: &[Vec<Vec<u8>>],
) -> Seen {
    let side = if bulk { "asks" } else { "never-asks" };
    let settings = dir.join(format!("{name}-{side}-settings"));
    std::fs::create_dir_all(&settings).unwrap();
    let mut app = app(store, &settings, dir.join(format!("{name}-{side}")), bulk);
    let mut state = DddState::default();
    for blobs in frames {
        frame(&mut app, &mut state, blobs);
    }
    Seen {
        sent: sent(&mut app),
        finished: app.host_state().patch_finished,
        streaming: app.bulk.is_some(),
    }
}

/// `seen` with the stream's flags taken out of its answer.
fn without_the_flag(mut seen: Seen) -> Seen {
    for b in &mut seen.sent {
        if opcode(b) == DddInterrogationResponse::OPCODE.0 {
            let mut a: DddInterrogationResponse = read_body(&b[4..]).unwrap();
            a.flags &= !(DddInterrogationResponse::FLAG_BULK
                | DddInterrogationResponse::FLAG_MANIFEST_STREAM);
            *b = blob(&a);
        }
    }
    seen
}

/// The world the tests' servers patch: `n` pictures after [`FIRST`], over the player's portal.
fn world(store: &RetailDatStore, n: u32) -> (DddOverlayManifest, DddBeginDdd, Vec<DddData>) {
    let records: Vec<DddData> = (0..n)
        .map(|i| {
            let data = vec![u8::try_from(i % 251).unwrap(); 64 + i as usize];
            DddData {
                dat_file_type: 0,
                dat_file_id: 1,
                resource_type: 6,
                resource_id: FIRST + i,
                iteration: 1,
                compressed: 0,
                version: 1,
                data_size: u32::try_from(data.len() + 4).unwrap(),
                data,
            }
        })
        .collect();
    let manifest = DddOverlayManifest {
        world_key: "a streamed world".into(),
        total_bytes: 0,
        files: vec![OverlayFileManifest {
            dat_file_type: 0,
            dat_file_id: 1,
            base_name: "client_portal.dat".into(),
            base_fingerprint: dereth_dat::overlay::fingerprint(store.portal()),
            base_records: None,
            base_iterations: 0,
            exact_iterations: false,
            revisions: Vec::new(),
            records: records
                .iter()
                .map(|d| OverlayRecord {
                    id: d.resource_id,
                    iteration: 1,
                    size: u32::try_from(d.data.len()).unwrap(),
                    sha256: dereth_dat::overlay::record_hash(&d.data),
                })
                .collect(),
            tombstones: Vec::new(),
        }],
        part: None,
    };
    let next = dereth_dat::overlay::base_iterations(store.portal())
        .last()
        .copied()
        .unwrap_or(0)
        + 1;
    let begin = DddBeginDdd {
        data_expected: 0,
        revisions: vec![PatchRevision {
            dat_file_type: 0,
            dat_file_id: 1,
            iteration: next,
            ids_to_download: records.iter().map(|d| d.resource_id).collect(),
            ids_to_purge: Vec::new(),
        }],
    };
    (manifest, begin, records)
}

/// Behaviour: net.dat-patch.a-server-that-never-offers-a-stream-sees-only-the-flag
/// Every kind of server that offers no stream is patched exactly as before when the client asks
/// for one: ACE (its recorded sessions), GDLE (its exchange, which answers the client's answer
/// with `0xF7EA` alone), and an Empyrean that offers none (an older one, or one with the stream
/// turned off), which patches the old way. What the client sends differs only by the flag in its
/// answer, the patch ends the same, and no stream is opened.
#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "reads the retail dats: --features retail-dats"
)]
fn a_server_that_never_offers_a_stream_sees_only_the_flag_and_patches_as_before() {
    let store = retail_store();
    let scratch = dereth_dat::testing::ScratchDir::new("bulk-never-offered").expect("scratch");
    let mut servers: Vec<(String, Vec<Vec<Vec<u8>>>)> = Vec::new();
    // ACE, as recorded: each queue-5 message the server sent, a frame each.
    for name in [
        "ddd-interrogation-only",
        "first-login-walk-jump",
        "short-second-connection",
    ] {
        let frames: Vec<Vec<Vec<u8>>> = Corpus::shared(name)
            .blobs
            .iter()
            .filter(|b| b.dir == Direction::ServerToClient && b.queue == NetQueue::ClientCache)
            .map(|b| vec![b.payload.clone()])
            .collect();
        assert!(!frames.is_empty(), "{name}: the recording has its exchange");
        servers.push((format!("ACE {name}"), frames));
    }
    // GDLE: its interrogation, then `0xF7EA` once the answer is in.
    servers.push((
        "GDLE".into(),
        vec![
            vec![blob(&DddInterrogation {
                servers_region: 1,
                name_rule_language: 1,
                product_id: 1,
                supported_languages: vec![0, 1],
            })],
            vec![blob(&DddEndDdd)],
        ],
    ));
    // An Empyrean that offers no stream: the manifest, the begin, every record, the end.
    let (manifest, begin, records) = world(&store, 5);
    servers.push((
        "Empyrean without the stream".into(),
        vec![
            vec![blob(&DddInterrogation::default())],
            vec![blob(&manifest), blob(&begin)],
            records.iter().map(blob).collect(),
            vec![blob(&DddEndDdd)],
        ],
    ));
    for (name, frames) in &servers {
        let slug: String = name.chars().filter(char::is_ascii_alphanumeric).collect();
        let asks = play(&store, scratch.path(), &slug, true, frames);
        let never = play(&store, scratch.path(), &slug, false, frames);
        let a = answer(&asks.sent);
        assert_ne!(
            a.flags & DddInterrogationResponse::FLAG_OVERLAY,
            0,
            "{name}: the client keeps an overlay"
        );
        assert_ne!(
            a.flags & DddInterrogationResponse::FLAG_BULK,
            0,
            "{name}: it asks"
        );
        assert_eq!(
            answer(&never.sent).flags & DddInterrogationResponse::FLAG_BULK,
            0,
            "{name}: --no-bulk-patch never asks"
        );
        assert!(!asks.streaming && declines(&asks.sent).is_empty(), "{name}");
        assert_eq!(without_the_flag(asks), never, "{name}");
    }
}

/// Behaviour: net.dat-patch.an-offer-not-asked-for-or-unusable-is-declined-whole
/// An offer the client did not ask for (`--no-bulk-patch`) or that names no port it can reach is
/// declined whole, with an empty list, at once; a second offer while a stream is read is left
/// alone; the browser's client, which cannot open one, declines every offer. An offer whose body
/// does not read is dropped like any message that does not read, and the patch goes on.
#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "reads the retail dats: --features retail-dats"
)]
fn an_offer_not_asked_for_or_unusable_is_declined_whole_and_a_malformed_one_is_dropped() {
    use crate::bulk_patch::{offer_choice, OfferChoice};
    let store = retail_store();
    let scratch = dereth_dat::testing::ScratchDir::new("bulk-declined").expect("scratch");
    let (manifest, begin, _) = world(&store, 3);
    let offer = |port: u32| DddBulkOffer {
        port,
        token: [5; 16],
        records: 3,
        bytes: 200,
        ..DddBulkOffer::default()
    };
    let start = vec![
        vec![blob(&DddInterrogation::default())],
        vec![blob(&manifest), blob(&begin)],
    ];
    for (name, bulk, port) in [
        ("not asked for", false, 9001),
        ("port 0", true, 0),
        ("a port past 65535", true, 70_000),
    ] {
        let mut frames = start.clone();
        frames.push(vec![blob(&offer(port))]);
        let seen = play(
            &store,
            scratch.path(),
            &name.replace(' ', "-"),
            bulk,
            &frames,
        );
        assert_eq!(
            declines(&seen.sent),
            vec![DddBulkDecline::default()],
            "{name}: the whole offer is declined"
        );
        assert!(!seen.streaming, "{name}");
    }

    // Malformed: a body that ends short is dropped, and nothing is declined or opened.
    let mut short = blob(&offer(9001));
    short.truncate(4 + 10);
    let mut state = DddState::default();
    assert!(matches!(
        dispatch(&mut state, &incoming(&short)).event,
        SessionEvent::Dropped { .. }
    ));
    let mut frames = start.clone();
    frames.push(vec![short]);
    let seen = play(&store, scratch.path(), "malformed", true, &frames);
    assert!(declines(&seen.sent).is_empty() && !seen.streaming);

    // Unknown to this client: a later number on the queue is dropped as any unknown message is.
    let mut state = DddState::default();
    assert!(matches!(
        dispatch(&mut state, &incoming(&[0xFF, 0xF7, 0, 0, 1, 2, 3, 4])).event,
        SessionEvent::Dropped { .. }
    ));

    assert_eq!(
        offer_choice(true, true, true),
        OfferChoice::Ignore,
        "a second offer"
    );
    assert_eq!(offer_choice(true, true, false), OfferChoice::Take);
    assert_eq!(
        offer_choice(false, true, false),
        OfferChoice::Decline,
        "the browser"
    );
    assert_eq!(offer_choice(false, false, false), OfferChoice::Decline);
}

/// Behaviour: net.dat-patch.a-broken-bulk-stream-is-declined-with-what-is-pending-and-completes-the-old-way
/// A stream that breaks part way is declined, once its records are applied, with exactly the
/// records still pending, on queue 5; the server sends those as `0xF7E2`s, and the patch completes
/// with every record in the overlay, the streamed ones and the rest alike. A long list goes as
/// several declines.
#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "reads the retail dats: --features retail-dats"
)]
fn a_stream_that_breaks_is_declined_with_what_is_pending_and_the_patch_completes_the_old_way() {
    let store = retail_store();
    let scratch = dereth_dat::testing::ScratchDir::new("bulk-broken").expect("scratch");
    let n = u32::try_from(DddBulkDecline::MOST).unwrap() + 40;
    let (manifest, begin, records) = world(&store, n);
    let streamed = 30usize;

    // The stand-in sends the first records, then half of the next, and is gone.
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let to_send: Vec<Vec<u8>> = records[..=streamed]
        .iter()
        .map(|d| {
            let body = write_body(d).unwrap();
            let mut f = u32::try_from(body.len()).unwrap().to_le_bytes().to_vec();
            f.extend_from_slice(&body);
            f
        })
        .collect();
    let server = std::thread::spawn(move || {
        let (mut s, _) = listener.accept().unwrap();
        let mut hello = [0u8; 24];
        s.read_exact(&mut hello).unwrap();
        for f in &to_send[..streamed] {
            s.write_all(f).unwrap();
        }
        s.write_all(&to_send[streamed][..10]).unwrap();
        hello
    });

    let settings = scratch.path().join("settings");
    std::fs::create_dir_all(&settings).unwrap();
    let folder = scratch.path().join("overlay");
    let mut app = app(&store, &settings, folder.clone(), true);
    let mut state = DddState::default();
    frame(&mut app, &mut state, &[blob(&DddInterrogation::default())]);
    frame(&mut app, &mut state, &[blob(&manifest), blob(&begin)]);
    frame(
        &mut app,
        &mut state,
        &[blob(&DddBulkOffer {
            port: u32::from(port),
            token: [5; 16],
            records: n,
            bytes: 0,
            ..DddBulkOffer::default()
        })],
    );
    assert!(app.bulk.is_some(), "the stream is open");
    let hello = server.join().unwrap();
    assert_eq!(&hello[8..], &[5; 16], "the offer's token");

    // Frames, each applying what the stream brought, until it is done with.
    while app.bulk.is_some() {
        assert!(app.bulk.as_mut().unwrap().wait(GUARD), "the stream ends");
        app.apply_bulk_records();
        app.process_logon_event_queue(&mut NullShell, Vec::new());
    }
    let out = sent(&mut app);
    let named: Vec<(u32, u32, u32)> = declines(&out).into_iter().flat_map(|d| d.pending).collect();
    let mut want: Vec<(u32, u32, u32)> = records[streamed..]
        .iter()
        .map(|d| (0, 1, d.resource_id))
        .collect();
    let mut got = named.clone();
    got.sort_unstable();
    want.sort_unstable();
    assert_eq!(got, want, "exactly what is pending, once each");
    assert_eq!(
        declines(&out).len(),
        2,
        "split at {} a message",
        DddBulkDecline::MOST
    );
    assert!(!app.host_state().patch_finished);

    // The server sends what was declined the old way, and the patch completes.
    let rest: Vec<Vec<u8>> = records[streamed..].iter().map(blob).collect();
    frame(&mut app, &mut state, &rest);
    let out = sent(&mut app);
    assert!(
        out.iter().any(|b| opcode(b) == DddEndDdd::OPCODE.0),
        "the client ends the patch"
    );
    frame(&mut app, &mut state, &[blob(&DddEndDdd)]);
    assert!(app.host_state().patch_finished);
    assert_eq!(app.world_refused(), None, "{:?}", app.ddd().notices());
    for d in &records {
        assert_eq!(
            app.store.read_portal(DataId(d.resource_id)).unwrap(),
            d.data,
            "{:#010X}",
            d.resource_id
        );
    }
}

/// A stand-in stream server at a port of its own: on the client's hello it sends each of
/// `records` and the stream's end.
fn serve(records: &[DddData]) -> (u16, std::thread::JoinHandle<[u8; 24]>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let frames: Vec<Vec<u8>> = records
        .iter()
        .map(|d| {
            let body = write_body(d).unwrap();
            let mut f = u32::try_from(body.len()).unwrap().to_le_bytes().to_vec();
            f.extend_from_slice(&body);
            f
        })
        .collect();
    let server = std::thread::spawn(move || {
        let (mut s, _) = listener.accept().unwrap();
        let mut hello = [0u8; 24];
        s.read_exact(&mut hello).unwrap();
        for f in &frames {
            s.write_all(f).unwrap();
        }
        s.write_all(&0u32.to_le_bytes()).unwrap();
        hello
    });
    (port, server)
}

fn offer_of(port: u16, records: &[DddData]) -> DddBulkOffer {
    DddBulkOffer {
        port: u32::from(port),
        token: [5; 16],
        records: u32::try_from(records.len()).unwrap(),
        bytes: records.iter().map(|d| d.data.len() as u64).sum(),
        ..DddBulkOffer::default()
    }
}

/// `manifest` cut into `count` parts, as a server sends one down the stream.
fn cut(manifest: &DddOverlayManifest, count: usize) -> Vec<DddOverlayManifest> {
    let file = &manifest.files[0];
    let each = file.records.len().div_ceil(count);
    let parts: Vec<DddOverlayManifest> = file
        .records
        .chunks(each)
        .enumerate()
        .map(|(i, records)| DddOverlayManifest {
            files: vec![OverlayFileManifest {
                records: records.to_vec(),
                ..file.clone()
            }],
            part: Some(ManifestPart {
                index: u32::try_from(i).unwrap(),
                count: u32::try_from(count).unwrap(),
            }),
            ..manifest.clone()
        })
        .collect();
    assert_eq!(parts.len(), count);
    parts
}

/// A whole message behind its length, as a stream that carries the manifest sends each.
fn framed<M: Message>(m: &M) -> Vec<u8> {
    let message = blob(m);
    let mut f = u32::try_from(message.len()).unwrap().to_le_bytes().to_vec();
    f.extend_from_slice(&message);
    f
}

/// A stand-in stream server at a port of its own that sends `bytes` on the client's hello, and is
/// gone.
fn serve_bytes(bytes: Vec<u8>) -> (u16, std::thread::JoinHandle<[u8; 24]>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let server = std::thread::spawn(move || {
        let (mut s, _) = listener.accept().unwrap();
        let mut hello = [0u8; 24];
        s.read_exact(&mut hello).unwrap();
        s.write_all(&bytes).unwrap();
        hello
    });
    (port, server)
}

/// The client's frames, as the frame loop runs them, until it is done with the stream.
fn frames_until_done(app: &mut App<NullShell>) {
    while app.bulk.is_some() {
        assert!(app.bulk.as_mut().unwrap().wait(GUARD), "the stream ends");
        let manifest = app.streamed_manifest();
        app.process_logon_event_queue(&mut NullShell, manifest);
        app.apply_bulk_records();
        app.process_logon_event_queue(&mut NullShell, Vec::new());
    }
}

/// The patch at its end: the client has ended it, the server answers, and the world's overlay
/// holds every one of `records`.
fn ends_with(app: &mut App<NullShell>, state: &mut DddState, records: &[DddData]) {
    assert!(
        sent(app).iter().any(|b| opcode(b) == DddEndDdd::OPCODE.0),
        "the client ends the patch"
    );
    frame(app, state, &[blob(&DddEndDdd)]);
    assert!(app.host_state().patch_finished);
    assert_eq!(app.world_refused(), None, "{:?}", app.ddd().notices());
    for d in records {
        assert_eq!(
            app.store.read_portal(DataId(d.resource_id)).unwrap(),
            d.data,
            "{:#010X}",
            d.resource_id
        );
    }
}

/// Behaviour: net.dat-patch.a-bulk-stream-can-bring-the-manifest-ahead-of-its-records
/// A client asks for the manifest in the stream along with the stream. Offered one, it says that
/// version in its hello, takes the manifest from its parts and then the records, and the patch
/// completes though its start came first. A stream that ends before the manifest is whole is
/// declined at once, saying so: the server sends the manifest and the records the old way, and
/// the patch completes. One that breaks behind the manifest is declined with what is pending
/// alone. An offer of a version this client does not know is declined the same way as the first.
#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "reads the retail dats: --features retail-dats"
)]
fn a_stream_that_carries_the_manifest_completes_the_patch_wherever_it_breaks() {
    let store = retail_store();
    let scratch = dereth_dat::testing::ScratchDir::new("bulk-manifest-stream").expect("scratch");
    let (manifest, begin, records) = world(&store, 40);
    let name = DddOverlayManifest {
        files: Vec::new(),
        ..manifest.clone()
    };
    let parts = cut(&manifest, 3);
    let head: Vec<u8> = parts.iter().flat_map(framed).collect();
    let streamed = |n: usize| -> Vec<u8> {
        let mut b = head.clone();
        b.extend(records[..n].iter().flat_map(framed));
        b
    };
    let mut whole = streamed(records.len());
    whole.extend_from_slice(&0u32.to_le_bytes());
    let two: usize = parts[..2].iter().map(|p| framed(p).len()).sum();
    let ended_early = [&head[..two], &0u32.to_le_bytes()[..]].concat();
    let foreign = [&head[..two], &framed(&DddEndDdd)[..]].concat();
    // Each stream, whether the client lacks the manifest after it, and the records it brought.
    for (case, bytes, version, lacks, brought) in [
        ("whole", whole, BULK_VERSION_MANIFEST, None, records.len()),
        ("nothing", Vec::new(), BULK_VERSION_MANIFEST, Some(true), 0),
        (
            "mid-manifest",
            head[..two + 9].to_vec(),
            BULK_VERSION_MANIFEST,
            Some(true),
            0,
        ),
        (
            "ended-in-the-manifest",
            ended_early,
            BULK_VERSION_MANIFEST,
            Some(true),
            0,
        ),
        (
            "another-message",
            foreign,
            BULK_VERSION_MANIFEST,
            Some(true),
            0,
        ),
        (
            "behind-the-manifest",
            head.clone(),
            BULK_VERSION_MANIFEST,
            Some(false),
            0,
        ),
        (
            "mid-records",
            streamed(15),
            BULK_VERSION_MANIFEST,
            Some(false),
            15,
        ),
        (
            "a-later-version",
            Vec::new(),
            BULK_VERSION_MANIFEST + 1,
            Some(true),
            0,
        ),
    ] {
        let settings = scratch.path().join(format!("{case}-settings"));
        std::fs::create_dir_all(&settings).unwrap();
        let mut app = app(&store, &settings, scratch.path().join(case), true);
        // The patch's clock stands still: nothing here waits out a minute.
        app.patch_clock = crate::bulk_patch::WorkClock::new(|| Duration::ZERO);
        let mut state = DddState::default();
        frame(&mut app, &mut state, &[blob(&DddInterrogation::default())]);
        let asks = answer(&sent(&mut app)).flags;
        for flag in [
            DddInterrogationResponse::FLAG_BULK,
            DddInterrogationResponse::FLAG_MANIFEST_PARTS,
            DddInterrogationResponse::FLAG_MANIFEST_STREAM,
        ] {
            assert_ne!(asks & flag, 0, "{case}: {flag:#x} of {asks:#x}");
        }
        frame(&mut app, &mut state, &[blob(&name), blob(&begin)]);
        let (port, server) = serve_bytes(bytes);
        let offer = DddBulkOffer {
            version,
            ..offer_of(port, &records)
        };
        frame(&mut app, &mut state, &[blob(&offer)]);
        assert_eq!(
            app.bulk.is_some(),
            version == BULK_VERSION_MANIFEST,
            "{case}"
        );
        if app.bulk.is_some() {
            let hello = server.join().unwrap();
            assert_eq!(hello[4..8], BULK_VERSION_MANIFEST.to_le_bytes(), "{case}");
        }
        frames_until_done(&mut app);
        assert_eq!(downloaded(&mut app), brought, "{case}");
        let Some(lacks) = lacks else {
            ends_with(&mut app, &mut state, &records);
            continue;
        };
        let out = sent(&mut app);
        let declined = declines(&out);
        assert_eq!(declined.len(), 1, "{case}");
        assert_eq!(declined[0].manifest, lacks, "{case}");
        let mut named: Vec<u32> = declined[0].pending.iter().map(|p| p.2).collect();
        named.sort_unstable();
        let want: Vec<u32> = if version == BULK_VERSION_MANIFEST {
            records[brought..].iter().map(|d| d.resource_id).collect()
        } else {
            Vec::new()
        };
        assert_eq!(named, want, "{case}: what is pending");
        // The server answers the decline the old way. The records are short and overtake the
        // manifest, whose parts are not the stream's: the patch ends once it is in.
        let rest: Vec<Vec<u8>> = records[brought..].iter().map(blob).collect();
        frame(&mut app, &mut state, &rest);
        if lacks {
            assert!(
                !sent(&mut app)
                    .iter()
                    .any(|b| opcode(b) == DddEndDdd::OPCODE.0),
                "{case}: the 0xF7EA waits for the manifest"
            );
            let parts: Vec<Vec<u8>> = cut(&manifest, 2).iter().map(blob).collect();
            frame(&mut app, &mut state, &parts);
        }
        ends_with(&mut app, &mut state, &records);
    }
}

/// Wait until the stream has read every one of `bytes`, [`GUARD`] at most.
fn all_read(app: &App<NullShell>, bytes: usize) {
    let since = std::time::Instant::now();
    while app.bulk.as_ref().is_some_and(|b| b.queued() < bytes) {
        assert!(since.elapsed() < GUARD, "the stream brings its records");
        std::thread::yield_now();
    }
}

/// Wait until the stream can bring nothing more, [`GUARD`] at most: it has ended, which it says a
/// moment after the last of its bytes is in, and its wait for a manifest begins only then.
fn all_in(app: &App<NullShell>) {
    let since = std::time::Instant::now();
    let held_up = crate::bulk_patch::BulkDownload::held_up;
    while !app.bulk.as_ref().is_some_and(held_up) {
        assert!(
            since.elapsed() < GUARD,
            "the stream brings every record and ends"
        );
        std::thread::yield_now();
    }
}

/// The records the patch screen was told of since the last look.
fn downloaded(app: &mut App<NullShell>) -> usize {
    use dereth_client_contract::pregame::DddEvent;
    std::mem::take(&mut app.pending_ddd)
        .iter()
        .filter(|e| matches!(e, DddEvent::DataDownloaded { .. }))
        .count()
}

/// The portal's iterations in a client's answer.
fn portal_iterations(a: &DddInterrogationResponse) -> i32 {
    a.iters_with_keys
        .iter()
        .chain(&a.iters_without_keys)
        .find(|l| l.dat_file_type == 0 && l.dat_file_id == 1)
        .map(|l| l.iterations.iterations)
        .expect("the portal's iterations")
}

/// Behaviour: net.dat-patch.a-bulk-stream-waits-for-the-manifest
/// The stream's records that arrive before the world's manifest are not applied: they wait,
/// however many frames go by, and are applied once it is in. The patch then completes with every
/// record in the world's overlay and nothing refused, and the client's next login answers with the
/// revision recorded, so it is not sent the patch again.
#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "reads the retail dats: --features retail-dats"
)]
fn a_streamed_patch_whose_manifest_comes_after_the_stream_waits_for_it_and_is_kept() {
    let store = retail_store();
    let scratch = dereth_dat::testing::ScratchDir::new("bulk-late-manifest").expect("scratch");
    let (manifest, begin, records) = world(&store, 40);
    let (port, server) = serve(&records);
    let settings = scratch.path().join("settings");
    std::fs::create_dir_all(&settings).unwrap();
    let folder = scratch.path().join("overlay");
    let mut app = app(&store, &settings, folder.clone(), true);
    let mut state = DddState::default();
    frame(&mut app, &mut state, &[blob(&DddInterrogation::default())]);
    let first = answer(&sent(&mut app));
    // The begin and the offer come; the manifest, sent ahead of them, is still on its way.
    frame(&mut app, &mut state, &[blob(&begin)]);
    frame(&mut app, &mut state, &[blob(&offer_of(port, &records))]);
    assert!(app.bulk.is_some(), "the stream is open");
    server.join().unwrap();
    all_read(&app, records.iter().map(|d| d.data.len()).sum());
    for _ in 0..5 {
        app.apply_bulk_records();
        app.process_logon_event_queue(&mut NullShell, Vec::new());
        assert_eq!(
            downloaded(&mut app),
            0,
            "nothing is applied before the manifest"
        );
    }

    frame(&mut app, &mut state, &[blob(&manifest)]);
    let mut applied = 0;
    while app.bulk.is_some() {
        app.apply_bulk_records();
        app.process_logon_event_queue(&mut NullShell, Vec::new());
        applied += downloaded(&mut app);
    }
    assert_eq!(applied, records.len());
    assert!(
        sent(&mut app)
            .iter()
            .any(|b| opcode(b) == DddEndDdd::OPCODE.0),
        "the client ends the patch"
    );
    frame(&mut app, &mut state, &[blob(&DddEndDdd)]);
    assert!(app.host_state().patch_finished);
    assert_eq!(app.world_refused(), None, "{:?}", app.ddd().notices());
    for d in &records {
        assert_eq!(
            app.store.read_portal(DataId(d.resource_id)).unwrap(),
            d.data,
            "{:#010X}",
            d.resource_id
        );
    }
    drop(app);

    // The next login: the revision is the client's, so the server has nothing to send.
    let settings = scratch.path().join("settings-again");
    std::fs::create_dir_all(&settings).unwrap();
    let mut again = self::app(&store, &settings, folder, true);
    let mut state = DddState::default();
    frame(
        &mut again,
        &mut state,
        &[blob(&DddInterrogation::default())],
    );
    let next = answer(&sent(&mut again));
    assert_eq!(
        portal_iterations(&next),
        portal_iterations(&first) + 1,
        "the revision is recorded"
    );
}

/// Behaviour: net.dat-patch.a-bulk-stream-whose-manifest-never-comes-is-declined
/// A stream that has brought every record while the world's manifest has not come waits for it
/// for a minute by the patch's clock, applying nothing; then it is declined with every record
/// still pending, the server sends them as `0xF7E2`s, and the patch completes with them in the
/// world's overlay.
#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "reads the retail dats: --features retail-dats"
)]
fn a_streamed_patch_whose_manifest_never_comes_is_declined_a_minute_after_the_stream_has_all_it_can_bring(
) {
    use std::sync::atomic::{AtomicU64, Ordering};
    let store = retail_store();
    let scratch = dereth_dat::testing::ScratchDir::new("bulk-lost-manifest").expect("scratch");
    let (_manifest, begin, records) = world(&store, 12);
    let (port, server) = serve(&records);
    let settings = scratch.path().join("settings");
    std::fs::create_dir_all(&settings).unwrap();
    let mut app = app(&store, &settings, scratch.path().join("overlay"), true);
    let millis = Arc::new(AtomicU64::new(0));
    let clock = Arc::clone(&millis);
    app.patch_clock = crate::bulk_patch::WorkClock::new(move || {
        Duration::from_millis(clock.load(Ordering::Relaxed))
    });
    let mut state = DddState::default();
    frame(&mut app, &mut state, &[blob(&DddInterrogation::default())]);
    let _ = sent(&mut app);
    // The begin and the offer come; the manifest, sent ahead of them, never does.
    frame(&mut app, &mut state, &[blob(&begin)]);
    frame(&mut app, &mut state, &[blob(&offer_of(port, &records))]);
    assert!(app.bulk.is_some(), "the stream is open");
    server.join().unwrap();
    all_in(&app);

    // A minute by the patch's clock, less a millisecond: still waiting, nothing applied or sent.
    for at in [0, 1_000, 30_000, 59_999] {
        millis.store(at, Ordering::Relaxed);
        app.apply_bulk_records();
        app.process_logon_event_queue(&mut NullShell, Vec::new());
        assert!(app.bulk.is_some(), "{at} ms: the stream waits");
        assert_eq!(downloaded(&mut app), 0, "{at} ms: nothing is applied");
        assert!(
            declines(&sent(&mut app)).is_empty(),
            "{at} ms: nothing is declined"
        );
    }

    // The minute is up: declined with every record, none of them applied.
    millis.store(60_000, Ordering::Relaxed);
    app.apply_bulk_records();
    app.process_logon_event_queue(&mut NullShell, Vec::new());
    assert!(app.bulk.is_none(), "the stream is done with");
    let mut named: Vec<(u32, u32, u32)> = declines(&sent(&mut app))
        .into_iter()
        .flat_map(|d| d.pending)
        .collect();
    named.sort_unstable();
    let want: Vec<(u32, u32, u32)> = records.iter().map(|d| (0, 1, d.resource_id)).collect();
    assert_eq!(named, want, "every record, once");
    assert_eq!(downloaded(&mut app), 0);

    // The server sends them the old way, and the patch completes.
    let rest: Vec<Vec<u8>> = records.iter().map(blob).collect();
    frame(&mut app, &mut state, &rest);
    assert!(
        sent(&mut app)
            .iter()
            .any(|b| opcode(b) == DddEndDdd::OPCODE.0),
        "the client ends the patch"
    );
    frame(&mut app, &mut state, &[blob(&DddEndDdd)]);
    assert!(app.host_state().patch_finished);
    assert_eq!(app.world_refused(), None, "{:?}", app.ddd().notices());
    for d in &records {
        assert_eq!(
            app.store.read_portal(DataId(d.resource_id)).unwrap(),
            d.data,
            "{:#010X}",
            d.resource_id
        );
    }
}

/// Behaviour: net.dat-patch.a-bulk-stream-whose-manifest-never-comes-is-declined
/// A manifest sent in parts that is slower than the stream isn't given up on while its parts
/// come in: with 50 s between them the stream waits two and a half minutes, and is applied when
/// the last one is there. When that one never comes, the stream is declined a minute after the
/// one before it.
#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "reads the retail dats: --features retail-dats"
)]
fn a_streamed_patch_waits_a_minute_more_for_each_part_of_its_manifest() {
    use std::sync::atomic::{AtomicU64, Ordering};
    let store = retail_store();
    let (manifest, begin, records) = world(&store, 12);
    let parts: Vec<Vec<u8>> = (0..3u32)
        .map(|index| {
            let mut part = manifest.clone();
            let names = manifest.files[0].records.chunks(4).nth(index as usize);
            part.files[0].records = names.expect("a third of the records").to_vec();
            part.part = Some(ManifestPart { index, count: 3 });
            blob(&part)
        })
        .collect();
    for whole in [true, false] {
        let scratch = dereth_dat::testing::ScratchDir::new("bulk-slow-manifest").expect("scratch");
        let (port, server) = serve(&records);
        let settings = scratch.path().join("settings");
        std::fs::create_dir_all(&settings).unwrap();
        let mut app = app(&store, &settings, scratch.path().join("overlay"), true);
        let millis = Arc::new(AtomicU64::new(0));
        let clock = Arc::clone(&millis);
        app.patch_clock = crate::bulk_patch::WorkClock::new(move || {
            Duration::from_millis(clock.load(Ordering::Relaxed))
        });
        let mut state = DddState::default();
        frame(&mut app, &mut state, &[blob(&DddInterrogation::default())]);
        frame(&mut app, &mut state, &[blob(&begin)]);
        frame(&mut app, &mut state, &[blob(&offer_of(port, &records))]);
        server.join().unwrap();
        all_in(&app);
        app.apply_bulk_records();
        let _ = (sent(&mut app), downloaded(&mut app));

        for (part, at) in parts.iter().zip([50_000, 100_000]) {
            millis.store(at, Ordering::Relaxed);
            frame(&mut app, &mut state, std::slice::from_ref(part));
            app.apply_bulk_records();
            assert!(app.bulk.is_some(), "{at} ms: the stream waits");
        }
        let last = if whole { 150_000 } else { 159_999 };
        millis.store(last, Ordering::Relaxed);
        app.apply_bulk_records();
        assert!(app.bulk.is_some(), "{last} ms: the stream still waits");
        assert_eq!(downloaded(&mut app), 0, "nothing is applied");
        assert!(declines(&sent(&mut app)).is_empty(), "nothing is declined");

        if whole {
            frame(&mut app, &mut state, &parts[2..]);
            app.apply_bulk_records();
            assert!(app.bulk.is_none(), "the stream is done with");
            assert!(declines(&sent(&mut app)).is_empty(), "nothing is declined");
            assert_eq!(app.ddd().pending(), 0, "every record is applied");
        } else {
            millis.store(160_000, Ordering::Relaxed);
            app.apply_bulk_records();
            assert!(app.bulk.is_none(), "the stream is given up on");
            let named: usize = declines(&sent(&mut app))
                .iter()
                .map(|d| d.pending.len())
                .sum();
            assert_eq!(named, records.len(), "every record is declined");
        }
    }
}

/// Behaviour: net.dat-patch.a-bulk-stream-whose-manifest-never-comes-is-declined
/// The start of the patch, where it comes behind a manifest sent in parts, has a minute from the
/// manifest's last part, not from the stream's end: a stream that waited two minutes for the parts
/// is applied when the start comes, and one whose start never comes is declined a minute after
/// the last part.
#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "reads the retail dats: --features retail-dats"
)]
fn a_streamed_patch_waits_a_minute_from_the_manifests_last_part_for_the_patchs_start() {
    use std::sync::atomic::{AtomicU64, Ordering};
    let store = retail_store();
    let (manifest, begin, records) = world(&store, 12);
    let parts: Vec<Vec<u8>> = (0..3u32)
        .map(|index| {
            let mut part = manifest.clone();
            let names = manifest.files[0].records.chunks(4).nth(index as usize);
            part.files[0].records = names.expect("a third of the records").to_vec();
            part.part = Some(ManifestPart { index, count: 3 });
            blob(&part)
        })
        .collect();
    for comes in [true, false] {
        let scratch = dereth_dat::testing::ScratchDir::new("bulk-late-start").expect("scratch");
        let (port, server) = serve(&records);
        let settings = scratch.path().join("settings");
        std::fs::create_dir_all(&settings).unwrap();
        let mut app = app(&store, &settings, scratch.path().join("overlay"), true);
        let millis = Arc::new(AtomicU64::new(0));
        let clock = Arc::clone(&millis);
        app.patch_clock = crate::bulk_patch::WorkClock::new(move || {
            Duration::from_millis(clock.load(Ordering::Relaxed))
        });
        let mut state = DddState::default();
        frame(&mut app, &mut state, &[blob(&DddInterrogation::default())]);
        frame(&mut app, &mut state, &[blob(&offer_of(port, &records))]);
        server.join().unwrap();
        all_in(&app);
        app.apply_bulk_records();
        let _ = (sent(&mut app), downloaded(&mut app));

        for (part, at) in parts.iter().zip([40_000, 80_000, 120_000]) {
            millis.store(at, Ordering::Relaxed);
            frame(&mut app, &mut state, std::slice::from_ref(part));
            app.apply_bulk_records();
            assert!(app.bulk.is_some(), "{at} ms: the stream waits");
        }
        millis.store(179_999, Ordering::Relaxed);
        app.apply_bulk_records();
        assert!(app.bulk.is_some(), "the stream still waits for the start");
        assert!(declines(&sent(&mut app)).is_empty(), "nothing is declined");

        if comes {
            frame(&mut app, &mut state, &[blob(&begin)]);
            app.apply_bulk_records();
            assert!(app.bulk.is_none(), "the stream is done with");
            assert!(declines(&sent(&mut app)).is_empty(), "nothing is declined");
            assert_eq!(app.ddd().pending(), 0, "every record is applied");
        } else {
            millis.store(180_000, Ordering::Relaxed);
            app.apply_bulk_records();
            assert!(app.bulk.is_none(), "the stream is given up on");
            assert!(!declines(&sent(&mut app)).is_empty(), "it is declined");
        }
    }
}

/// Behaviour: net.dat-patch.records-that-come-one-at-a-time-are-applied-a-frame-share-at-a-time
/// Records that come as `0xF7E2`s wait for the frame's share of the patch: ten taken in at once
/// are applied three a frame with a 3 ms share and a clock that moves a millisecond at each look,
/// each told to the patch screen, and the end request goes once, after the last. Another of the
/// patch's messages that comes while records wait (the server's end, here) has them all applied
/// first, as each was when it came.
#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "reads the retail dats: --features retail-dats"
)]
fn records_that_come_one_at_a_time_are_applied_a_frames_share_at_a_time() {
    use std::sync::atomic::{AtomicU64, Ordering};
    let store = retail_store();
    let scratch = dereth_dat::testing::ScratchDir::new("records-frame-share").expect("scratch");
    let (manifest, begin, records) = world(&store, 10);
    // The client takes in `records`, all in one batch of the frame's messages, and `then`.
    let taken_in = |name: &str, then: &[Vec<u8>]| {
        let settings = scratch.path().join(format!("{name}-settings"));
        std::fs::create_dir_all(&settings).unwrap();
        let mut app = app(&store, &settings, scratch.path().join(name), false);
        let ticks = Arc::new(AtomicU64::new(0));
        let clock = Arc::clone(&ticks);
        app.patch_clock = crate::bulk_patch::WorkClock::new(move || {
            Duration::from_millis(clock.fetch_add(1, Ordering::Relaxed))
        });
        app.patch_share = Duration::from_millis(3);
        let mut state = DddState::default();
        frame(&mut app, &mut state, &[blob(&DddInterrogation::default())]);
        frame(&mut app, &mut state, &[blob(&manifest), blob(&begin)]);
        let _ = downloaded(&mut app);
        let _ = sent(&mut app);
        let events = records
            .iter()
            .map(blob)
            .chain(then.iter().cloned())
            .map(|b| dispatch(&mut state, &incoming(&b)).event)
            .collect();
        app.process_logon_event_queue(&mut NullShell, events);
        app
    };
    let ends = |app: &mut App<NullShell>| {
        sent(app)
            .iter()
            .filter(|b| opcode(b) == DddEndDdd::OPCODE.0)
            .count()
    };

    let mut app = taken_in("a-backlog", &[]);
    assert_eq!(
        app.waiting_records.len(),
        10,
        "nothing is applied as they come"
    );
    assert_eq!(app.ddd().pending(), 10);
    let mut per_frame = Vec::new();
    let mut ended = Vec::new();
    while !app.waiting_records.is_empty() {
        app.apply_waiting_records();
        per_frame.push(downloaded(&mut app));
        ended.push(ends(&mut app));
    }
    assert_eq!(
        per_frame,
        [3, 3, 3, 1],
        "three a frame, the last frame what is left"
    );
    assert_eq!(
        ended,
        [0, 0, 0, 1],
        "the end request goes after the last record"
    );
    assert_eq!(app.ddd().pending(), 0, "every record is applied");

    // The server's end behind them: they are applied before it, and the patch ends.
    let mut app = taken_in("an-end-behind", &[blob(&DddEndDdd)]);
    assert!(app.waiting_records.is_empty());
    assert_eq!(app.ddd().pending(), 0);
    assert_eq!(downloaded(&mut app), 10);
    assert!(app.host_state().patch_finished);
}

/// Behaviour: net.dat-patch.records-that-come-one-at-a-time-are-applied-a-frame-share-at-a-time
/// A record joined from parts waits its turn with the others: between two records that come
/// whole, its parts join it in the waiting records in the order it came, one is applied a frame
/// with a share that lasts one look, and the patch screen is told its bytes once, part by part as
/// the parts came, never again when it is applied.
#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "reads the retail dats: --features retail-dats"
)]
fn a_record_joined_from_parts_waits_its_turn_with_the_others() {
    use dereth_client_contract::pregame::DddEvent as UiDdd;
    use std::sync::atomic::{AtomicU64, Ordering};
    let store = retail_store();
    let scratch = dereth_dat::testing::ScratchDir::new("parts-wait-their-turn").expect("scratch");
    let (manifest, begin, records) = world(&store, 3);
    let settings = scratch.path().join("settings");
    std::fs::create_dir_all(&settings).unwrap();
    let mut app = app(&store, &settings, scratch.path().join("overlay"), false);
    let ticks = Arc::new(AtomicU64::new(0));
    let clock = Arc::clone(&ticks);
    app.patch_clock = crate::bulk_patch::WorkClock::new(move || {
        Duration::from_millis(clock.fetch_add(1, Ordering::Relaxed))
    });
    app.patch_share = Duration::from_millis(1);
    let mut state = DddState::default();
    frame(&mut app, &mut state, &[blob(&DddInterrogation::default())]);
    frame(&mut app, &mut state, &[blob(&manifest), blob(&begin)]);
    let _ = std::mem::take(&mut app.pending_ddd);
    // The middle record in two parts, between the other two whole.
    let body = write_body(&records[1]).unwrap();
    let half = body.len() / 2;
    let parts: Vec<Vec<u8>> = [&body[..half], &body[half..]]
        .iter()
        .zip(0u32..)
        .map(|(bytes, index)| {
            blob(&DddDataPart {
                dat_file_type: 0,
                dat_file_id: 1,
                resource_id: records[1].resource_id,
                index,
                count: 2,
                bytes: bytes.to_vec(),
            })
        })
        .collect();
    let blobs = [vec![blob(&records[0])], parts, vec![blob(&records[2])]].concat();
    let events = blobs
        .iter()
        .map(|b| dispatch(&mut state, &incoming(b)).event)
        .collect();
    app.process_logon_event_queue(&mut NullShell, events);
    let told = |app: &mut App<NullShell>| -> Vec<u64> {
        std::mem::take(&mut app.pending_ddd)
            .into_iter()
            .filter_map(|e| match e {
                UiDdd::DataDownloaded { bytes } => Some(bytes),
                _ => None,
            })
            .collect()
    };
    assert_eq!(
        app.waiting_records
            .iter()
            .map(|w| (w.record.resource_id, w.joined))
            .collect::<Vec<_>>(),
        records
            .iter()
            .zip([false, true, false])
            .map(|(r, joined)| (r.resource_id, joined))
            .collect::<Vec<_>>(),
        "in the order they came"
    );
    let as_parts = told(&mut app);
    assert_eq!(as_parts, [half as u64, (body.len() - half) as u64]);
    let mut pending = Vec::new();
    let mut applied = Vec::new();
    while !app.waiting_records.is_empty() {
        app.apply_waiting_records();
        pending.push(app.ddd().pending());
        applied.push(told(&mut app));
    }
    assert_eq!(pending, [2, 1, 0], "one a frame");
    assert_eq!(
        applied,
        [
            vec![records[0].data.len() as u64],
            vec![],
            vec![records[2].data.len() as u64]
        ],
        "the joined record's bytes are told once, by its parts"
    );
}

/// Behaviour: net.dat-patch.a-bulk-stream-is-applied-a-frame-share-at-a-time
/// A frame applies the stream's records only for its share of the frame, by the clock it is
/// given, and at least one: with every record already read and a clock that moves a millisecond
/// at each look, a 3 ms share applies three records a frame, each told to the patch screen, until
/// none are left.
#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "reads the retail dats: --features retail-dats"
)]
fn a_streamed_patch_is_applied_a_frames_share_at_a_time() {
    use std::sync::atomic::{AtomicU64, Ordering};
    let store = retail_store();
    let scratch = dereth_dat::testing::ScratchDir::new("bulk-frame-share").expect("scratch");
    let (manifest, begin, records) = world(&store, 10);
    let (port, server) = serve(&records);
    let settings = scratch.path().join("settings");
    std::fs::create_dir_all(&settings).unwrap();
    let mut app = app(&store, &settings, scratch.path().join("overlay"), true);
    let ticks = Arc::new(AtomicU64::new(0));
    let clock = Arc::clone(&ticks);
    app.patch_clock = crate::bulk_patch::WorkClock::new(move || {
        Duration::from_millis(clock.fetch_add(1, Ordering::Relaxed))
    });
    app.patch_share = Duration::from_millis(3);
    let mut state = DddState::default();
    frame(&mut app, &mut state, &[blob(&DddInterrogation::default())]);
    frame(&mut app, &mut state, &[blob(&manifest), blob(&begin)]);
    let _ = downloaded(&mut app);
    frame(&mut app, &mut state, &[blob(&offer_of(port, &records))]);
    server.join().unwrap();
    all_read(&app, records.iter().map(|d| d.data.len()).sum());
    let mut per_frame = Vec::new();
    while app.bulk.is_some() {
        app.apply_bulk_records();
        app.process_logon_event_queue(&mut NullShell, Vec::new());
        per_frame.push(downloaded(&mut app));
    }
    assert_eq!(
        per_frame,
        [3, 3, 3, 1],
        "three a frame, the last frame what is left"
    );
    assert_eq!(app.ddd().pending(), 0, "every record is applied");
}

/// Behaviour: net.dat-patch.a-bulk-stream-is-applied-a-frame-share-at-a-time
/// A stream the page feeds, in the browser, is applied as the desktop's is, three records a frame
/// at a 3 ms share; cut short, it is declined, once its records are applied, with exactly the
/// records still pending.
#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "reads the retail dats: --features retail-dats"
)]
fn a_stream_the_page_feeds_is_applied_a_frames_share_at_a_time_and_declined_if_cut_short() {
    use std::sync::atomic::{AtomicU64, Ordering};
    let store = retail_store();
    let scratch = dereth_dat::testing::ScratchDir::new("bulk-feed").expect("scratch");
    let (manifest, begin, records) = world(&store, 20);
    let settings = scratch.path().join("settings");
    std::fs::create_dir_all(&settings).unwrap();
    let mut app = app(&store, &settings, scratch.path().join("overlay"), true);
    let ticks = Arc::new(AtomicU64::new(0));
    let clock = Arc::clone(&ticks);
    app.patch_clock = crate::bulk_patch::WorkClock::new(move || {
        Duration::from_millis(clock.fetch_add(1, Ordering::Relaxed))
    });
    app.patch_share = Duration::from_millis(3);
    let mut state = DddState::default();
    frame(&mut app, &mut state, &[blob(&DddInterrogation::default())]);
    frame(&mut app, &mut state, &[blob(&manifest), blob(&begin)]);
    let _ = downloaded(&mut app);
    let _ = sent(&mut app);

    // The page's connection brings ten records and part of the next, and closes.
    let streamed = 10usize;
    let mut bytes = Vec::new();
    for d in &records[..=streamed] {
        let body = write_body(d).unwrap();
        bytes.extend_from_slice(&u32::try_from(body.len()).unwrap().to_le_bytes());
        bytes.extend_from_slice(&body);
    }
    let cut = bytes.len() - 10;
    let mut feed = crate::bulk_patch::BulkFeed::new([5; 16], 1);
    for piece in bytes[..cut].chunks(1000) {
        feed.push(piece);
    }
    feed.closed("the connection closed");
    app.bulk_feed = Some(feed);

    let mut per_frame = Vec::new();
    while app.bulk_feed.is_some() {
        app.apply_bulk_records();
        app.process_logon_event_queue(&mut NullShell, Vec::new());
        per_frame.push(downloaded(&mut app));
    }
    assert_eq!(
        per_frame,
        [3, 3, 3, 1],
        "three a frame, the last frame what is left"
    );
    let named: Vec<(u32, u32, u32)> = declines(&sent(&mut app))
        .into_iter()
        .flat_map(|d| d.pending)
        .collect();
    let mut want: Vec<(u32, u32, u32)> = records[streamed..]
        .iter()
        .map(|d| (0, 1, d.resource_id))
        .collect();
    let mut got = named;
    got.sort_unstable();
    want.sort_unstable();
    assert_eq!(got, want, "exactly what is pending");
}

/// Behaviour: net.dat-patch.a-manifests-deletions-are-written-once-whichever-comes-first
/// A patch that only deletes, whose manifest is overtaken by its `0xF7E7`: sent in parts on either
/// side of it, the client's `0xF7EA` waits for the last part, and the records it names read no
/// more once the patch ends; sent whole after the patch's end, the records go when it comes, and
/// the files are read again.
#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "reads the retail dats: --features retail-dats"
)]
fn a_manifest_that_comes_after_the_start_of_the_patch_still_deletes_what_it_names() {
    use dereth_protocol::admin::{ManifestPart, OverlayTombstone};
    let store = retail_store();
    let scratch = dereth_dat::testing::ScratchDir::new("late-manifest-deletions").expect("scratch");
    let (mut manifest, begin, _) = world(&store, 0);
    let iteration = begin.revisions[0].iteration;
    let gone: Vec<DataId> = store
        .portal()
        .iter_ids()
        .filter(|id| id.raw() >> 24 == 0x06)
        .take(2)
        .collect();
    let tombstone = |id: DataId| OverlayTombstone {
        id: id.raw(),
        mask: 0,
        iteration,
    };
    manifest.files[0].revisions = vec![iteration];
    manifest.files[0].tombstones = gone.iter().copied().map(tombstone).collect();
    let mut parts = [manifest.clone(), manifest.clone()];
    parts[0].files[0].tombstones.truncate(1);
    parts[1].files[0].revisions.clear();
    parts[1].files[0].tombstones.remove(0);
    for (index, p) in (0..).zip(&mut parts) {
        p.part = Some(ManifestPart { index, count: 2 });
    }
    let ends = |sent: &[Vec<u8>]| {
        sent.iter()
            .filter(|b| opcode(b) == DddEndDdd::OPCODE.0)
            .count()
    };
    let readable = |app: &App<NullShell>| -> Vec<bool> {
        gone.iter()
            .map(|id| app.store.read_portal(*id).is_ok())
            .collect()
    };

    for late in [false, true] {
        let tag = if late { "after-the-end" } else { "in-parts" };
        let settings = scratch.path().join(format!("{tag}-settings"));
        std::fs::create_dir_all(&settings).unwrap();
        let mut app = app(&store, &settings, scratch.path().join(tag), false);
        let mut state = DddState::default();
        frame(&mut app, &mut state, &[blob(&DddInterrogation::default())]);
        sent(&mut app);
        assert_eq!(readable(&app), [true, true], "{tag}: the base holds both");
        if late {
            frame(&mut app, &mut state, &[blob(&begin)]);
            assert_eq!(ends(&sent(&mut app)), 1, "{tag}: nothing to download");
            frame(&mut app, &mut state, &[blob(&DddEndDdd)]);
            assert!(app.host_state().patch_finished, "{tag}");
            assert_eq!(readable(&app), [true, true], "{tag}: before the manifest");
            frame(&mut app, &mut state, &[blob(&manifest)]);
        } else {
            frame(&mut app, &mut state, &[blob(&parts[1]), blob(&begin)]);
            assert_eq!(ends(&sent(&mut app)), 0, "{tag}: the 0xF7EA waits");
            frame(&mut app, &mut state, &[blob(&parts[0])]);
            assert_eq!(ends(&sent(&mut app)), 1, "{tag}: the last part sends it");
            frame(&mut app, &mut state, &[blob(&DddEndDdd)]);
            assert!(app.host_state().patch_finished, "{tag}");
        }
        assert_eq!(
            app.world_refused(),
            None,
            "{tag}: {:?}",
            app.ddd().notices()
        );
        assert_eq!(readable(&app), [false, false], "{tag}: both are deleted");
    }
}

/// Behaviour: net.dat-patch.a-patch-waits-a-minute-at-most-for-a-manifests-missing-parts
/// A patch whose manifest was sent in parts and one never comes: the client's `0xF7EA` waits for
/// it a minute by the patch's clock, then goes, and the patch ends without the deletions the
/// manifest names, so the player is not left on the patch screen.
#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "reads the retail dats: --features retail-dats"
)]
fn a_patch_whose_manifest_part_never_comes_ends_a_minute_later() {
    use dereth_protocol::admin::{ManifestPart, OverlayTombstone};
    use std::sync::atomic::{AtomicU64, Ordering};
    let store = retail_store();
    let scratch = dereth_dat::testing::ScratchDir::new("stalled-manifest-parts").expect("scratch");
    let (mut manifest, begin, _) = world(&store, 0);
    let iteration = begin.revisions[0].iteration;
    let gone = store
        .portal()
        .iter_ids()
        .find(|id| id.raw() >> 24 == 0x06)
        .expect("a picture");
    manifest.files[0].revisions = vec![iteration];
    manifest.files[0].tombstones = vec![OverlayTombstone {
        id: gone.raw(),
        mask: 0,
        iteration,
    }];
    // The second of two parts; the first never comes.
    manifest.part = Some(ManifestPart { index: 1, count: 2 });
    let settings = scratch.path().join("settings");
    std::fs::create_dir_all(&settings).unwrap();
    let mut app = app(&store, &settings, scratch.path().join("overlay"), false);
    let millis = Arc::new(AtomicU64::new(0));
    let clock = Arc::clone(&millis);
    app.patch_clock = crate::bulk_patch::WorkClock::new(move || {
        Duration::from_millis(clock.load(Ordering::Relaxed))
    });
    let ends = |app: &mut App<NullShell>| {
        sent(app)
            .iter()
            .filter(|b| opcode(b) == DddEndDdd::OPCODE.0)
            .count()
    };
    let mut state = DddState::default();
    frame(&mut app, &mut state, &[blob(&DddInterrogation::default())]);
    sent(&mut app);
    frame(&mut app, &mut state, &[blob(&manifest), blob(&begin)]);
    for at in [0, 30_000, 59_999] {
        millis.store(at, Ordering::Relaxed);
        app.end_patch_whose_manifest_stalls();
        assert_eq!(ends(&mut app), 0, "{at} ms: the 0xF7EA waits");
    }
    millis.store(60_000, Ordering::Relaxed);
    app.end_patch_whose_manifest_stalls();
    assert_eq!(ends(&mut app), 1, "a minute: the 0xF7EA goes");
    millis.store(120_000, Ordering::Relaxed);
    app.end_patch_whose_manifest_stalls();
    assert_eq!(ends(&mut app), 0, "once");
    frame(&mut app, &mut state, &[blob(&DddEndDdd)]);
    assert!(app.host_state().patch_finished);
    assert_eq!(app.world_refused(), None, "{:?}", app.ddd().notices());
    assert!(
        app.store.read_portal(gone).is_ok(),
        "the missing part's deletion is not made"
    );
}
