//! The world's lists as the frame loop reads them (client divergence CD-world-lists): asked of a
//! server that said it publishes them, once the world has named itself and the patch is over,
//! taken into the travel and kept; a server that never says so, ACE and GDLE among them, sees one
//! more flag in the client's answer and nothing else.
//!
//! The test speaks for the server, as the patch stream's does.

use std::path::Path;
use std::sync::Arc;

use dereth_client_net::client_session::testing::{Corpus, Direction};
use dereth_client_net::client_session::{DddState, SessionEvent};
use dereth_dat::overlay::record_hash;
use dereth_dat::RetailDatStore;
use dereth_navigation::EdgeSource;
use dereth_primitives::NetQueue;
use dereth_protocol::admin::{
    DddEndDdd, DddInterrogation, DddInterrogationResponse, ExtensionOffer, WorldList,
    WorldListAnswer, WorldListQuery, WorldListStatus,
};
use dereth_protocol::{read_body, Message};

use super::bulk_patch::{answer, app, blob, frame, retail_store, sent};
use super::*;
use crate::travel::Kept;

const PORTALS: &str = "dereth-navigation-store\t3\nworld\tServer\n\
portal\tpublished\t999\tPlain Portal\t0xA9B40021 86.000 8.000 94.000\t0xC6A9000D 30.000 100.000 12.500\t0\t0\t0\t-\t-\t-\t-\t-\n";
const PLACES: &str = "dereth-places-store\t1\nworld\tServer\n\
place\tlifestone\tpublished\t509\tLife Stone\t0xA9B40011 10.000 10.000 0.000\t0\t0\t-\t-\n";

fn text(list: WorldList) -> &'static str {
    match list {
        WorldList::Portals => PORTALS,
        WorldList::Places => PLACES,
    }
}

/// `text` as a zlib stream of one stored block.
fn packed(text: &str) -> Vec<u8> {
    let n = u16::try_from(text.len()).unwrap();
    let (mut a, mut b) = (1u32, 0u32);
    for c in text.bytes() {
        a = (a + u32::from(c)) % 65_521;
        b = (b + a) % 65_521;
    }
    let mut out = vec![0x78, 0x01, 0x01];
    out.extend(n.to_le_bytes());
    out.extend((!n).to_le_bytes());
    out.extend(text.bytes());
    out.extend((b << 16 | a).to_be_bytes());
    out
}

/// The server's answer to `query`, its lists cut into parts of 100 bytes.
fn served(query: &WorldListQuery) -> WorldListAnswer {
    let text = text(query.list);
    let sha256 = record_hash(text.as_bytes());
    if query.index == 0 && query.sha256 == sha256 {
        return WorldListAnswer::without_part(query, WorldListStatus::Unchanged);
    }
    let packed = packed(text);
    WorldListAnswer {
        list: query.list,
        index: query.index,
        status: WorldListStatus::Part,
        count: u32::try_from(packed.len().div_ceil(100)).unwrap(),
        size: u32::try_from(text.len()).unwrap(),
        sha256,
        bytes: packed
            .chunks(100)
            .nth(query.index as usize)
            .unwrap()
            .to_vec(),
    }
}

fn queries(sent: &[Vec<u8>]) -> Vec<WorldListQuery> {
    sent.iter()
        .filter(|b| b[..4] == WorldListQuery::OPCODE.0.to_le_bytes())
        .map(|b| read_body(&b[4..]).unwrap())
        .collect()
}

/// A client keeping its copies in `dir`, that a server interrogated and offered `offer`; the
/// world not named and the patch not over yet.
fn offered(store: &Arc<RetailDatStore>, dir: &Path, offer: u32) -> (App<NullShell>, DddState) {
    let mut app = app(store, dir, dir.join("overlay"), true);
    app.world_lists.kept = Some(Kept::in_folder(dir.join("world-lists")));
    let mut state = DddState::default();
    let hello = [
        blob(&DddInterrogation::default()),
        blob(&ExtensionOffer { flags: offer }),
    ];
    frame(&mut app, &mut state, &hello);
    (app, state)
}

/// The world's name, as the server says it with the character list.
fn named() -> SessionEvent {
    SessionEvent::WorldInfo {
        name: "Server".into(),
        connections: 1,
        max_connections: 10,
    }
}

/// The world names itself and the patch ends.
fn in_the_world(app: &mut App<NullShell>, state: &mut DddState) {
    app.process_logon_event_queue(&mut NullShell, vec![named()]);
    frame(app, state, &[blob(&DddEndDdd)]);
    assert!(app.host_state().patch_finished);
}

/// The most a wait for the reading off the frame may take: a guard against a hang.
const GUARD: std::time::Duration = std::time::Duration::from_secs(60);

/// The client asks and the server answers until it asks no more: the questions.
fn read_all(app: &mut App<NullShell>, state: &mut DddState) -> Vec<WorldListQuery> {
    let mut all = Vec::new();
    let until = std::time::Instant::now() + GUARD;
    while app.world_lists.at_work() {
        assert!(std::time::Instant::now() < until, "the lists never come");
        std::thread::yield_now();
        app.timer.local_time += 0.1;
        app.read_world_lists();
        let asked = queries(&sent(app));
        assert!(asked.len() <= 1, "one question at a time");
        for q in asked {
            frame(app, state, &[blob(&served(&q))]);
            all.push(q);
        }
    }
    all
}

/// Behaviour: net.world-lists.the-lists-a-server-publishes-are-read-once-and-kept
#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "reads the retail dats: --features retail-dats"
)]
fn the_lists_a_server_publishes_are_read_into_the_travel_and_kept_until_they_change() {
    let store = retail_store();
    let scratch = dereth_dat::testing::ScratchDir::new("world-lists-read").expect("scratch");
    let (mut app, mut state) = offered(&store, scratch.path(), ExtensionOffer::LISTS);
    app.read_world_lists();
    assert!(
        queries(&sent(&mut app)).is_empty(),
        "not before the world names itself and the patch is over"
    );
    in_the_world(&mut app, &mut state);
    let asked = read_all(&mut app, &mut state);
    assert_eq!(
        asked.iter().map(|q| (q.list, q.index)).collect::<Vec<_>>(),
        [
            (WorldList::Portals, 0),
            (WorldList::Portals, 1),
            (WorldList::Places, 0),
            (WorldList::Places, 1)
        ],
        "a part at a time, one list after the other"
    );
    let names = |app: &App<NullShell>| {
        let portals = app.travel.store().portals();
        let places = app.travel.places().places();
        assert!(portals.iter().all(|e| e.source == EdgeSource::Published));
        let names = portals.iter().map(|e| e.name.clone());
        let places = places.iter().map(|p| p.name.clone());
        names.chain(places).collect::<Vec<_>>()
    };
    assert_eq!(names(&app), ["Plain Portal", "Life Stone"]);

    // They are written after they are taken in.
    let kept = Kept::in_folder(scratch.path().join("world-lists"));
    let world = app.travel_world().expect("named");
    let until = std::time::Instant::now() + GUARD;
    while WorldList::ALL
        .iter()
        .any(|l| kept.read(&world, *l).is_none())
    {
        assert!(std::time::Instant::now() < until, "a list is not kept");
        std::thread::yield_now();
    }

    // The next run asks once for each list and is told its copies are the lists.
    let (mut app, mut state) = offered(&store, scratch.path(), ExtensionOffer::LISTS);
    in_the_world(&mut app, &mut state);
    let asked = read_all(&mut app, &mut state);
    assert_eq!(
        asked.iter().map(|q| (q.list, q.index)).collect::<Vec<_>>(),
        [(WorldList::Portals, 0), (WorldList::Places, 0)]
    );
    assert_eq!(names(&app), ["Plain Portal", "Life Stone"]);
}

/// Behaviour: net.world-lists.a-server-that-publishes-no-lists-sees-only-the-flag
/// ACE (its recorded sessions), GDLE (its exchange), and an Empyrean that says it answers for
/// recipes alone, an older one or one that publishes nothing.
#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "reads the retail dats: --features retail-dats"
)]
fn a_server_that_never_offers_its_lists_sees_only_the_flag() {
    let store = retail_store();
    let scratch = dereth_dat::testing::ScratchDir::new("world-lists-none").expect("scratch");
    let recorded = |name: &str| -> Vec<Vec<u8>> {
        let corpus = Corpus::shared(name);
        let to_client = corpus
            .blobs
            .iter()
            .filter(|b| b.dir == Direction::ServerToClient && b.queue == NetQueue::ClientCache);
        to_client.map(|b| b.payload.clone()).collect()
    };
    let end = || blob(&DddEndDdd);
    let hello = || blob(&DddInterrogation::default());
    let recipes = blob(&ExtensionOffer {
        flags: ExtensionOffer::RECIPES,
    });
    for (name, blobs) in [
        ("ACE", recorded("first-login-walk-jump")),
        ("GDLE", vec![hello(), end()]),
        ("Empyrean", vec![hello(), recipes, end()]),
    ] {
        let dir = scratch.path().join(name);
        std::fs::create_dir_all(&dir).unwrap();
        let mut app = app(&store, &dir, dir.join("overlay"), true);
        app.world_lists.kept = Some(Kept::in_folder(dir.join("world-lists")));
        let mut state = DddState::default();
        frame(&mut app, &mut state, &blobs);
        app.process_logon_event_queue(&mut NullShell, vec![named()]);
        assert!(app.host_state().patch_finished, "{name}");
        let said = answer(&sent(&mut app));
        assert_ne!(
            said.flags & DddInterrogationResponse::FLAG_LISTS,
            0,
            "{name}"
        );
        for _ in 0..200 {
            app.timer.local_time += 0.1;
            app.read_world_lists();
        }
        assert!(sent(&mut app).is_empty(), "{name}: nothing asked");
        assert!(app.travel.store().portals().is_empty(), "{name}");
        assert!(!dir.join("world-lists").exists(), "{name}: nothing kept");
    }
}
