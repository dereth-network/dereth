//! Behaviour: none (a world behind a relay, whose server sends only what is new since the iteration
//! the client's answer named, as the frame loop runs its patch).
//!
//! The test speaks for the relay: its messages go through the client's own queue-5 dispatcher, and
//! what the client answers is read back off its session.

use std::path::Path;
use std::sync::Arc;

use dereth_client_contract::pregame::DddEvent as UiDdd;
use dereth_client_net::client_session::DddState;
use dereth_dat::overlay::{base_iterations, fingerprint, record_hash, OverlayDir};
use dereth_dat::{ModernDat, RetailDatStore};
use dereth_primitives::DataId;
use dereth_protocol::admin::{
    DddBeginDdd, DddData, DddEndDdd, DddInterrogation, DddInterrogationResponse,
    DddOverlayManifest, OverlayFileManifest, OverlayRecord, PatchRevision,
};

use super::bulk_patch::{answer, app, blob, frame, retail_store, sent};
use super::*;

const WORLD: &str = "a relayed world";
/// Pictures the world adds to the portal file.
const PICTURES: [u32; 3] = [0x0600_E000, 0x0600_E001, 0x0600_E002];
/// The world's own iteration, past any the file has.
const ITERATION: u32 = 100_007;

/// The picture `id` as the relay sends it, holding its id over and over.
fn picture(id: u32) -> DddData {
    let data = id.to_le_bytes().repeat(25);
    DddData {
        dat_file_type: 0,
        dat_file_id: 1,
        resource_type: 0,
        resource_id: id,
        iteration: ITERATION,
        compressed: 0,
        version: 1,
        data_size: u32::try_from(data.len() + 4).unwrap(),
        data,
    }
}

/// The relay's manifest of `ids`, new since the iteration `held`, and the start of their patch.
fn push(store: &RetailDatStore, held: u32, ids: &[u32]) -> (DddOverlayManifest, DddBeginDdd) {
    let records: Vec<DddData> = ids.iter().map(|id| picture(*id)).collect();
    let bytes = records.iter().map(|d| d.data.len()).sum::<usize>();
    let total = u32::try_from(bytes).unwrap();
    let manifest = DddOverlayManifest {
        world_key: WORLD.into(),
        total_bytes: total,
        files: vec![OverlayFileManifest {
            dat_file_type: 0,
            dat_file_id: 1,
            base_name: "portal.dat".into(),
            base_fingerprint: fingerprint(store.portal()),
            base_records: None,
            base_iterations: held,
            exact_iterations: true,
            revisions: vec![ITERATION],
            records: records
                .iter()
                .map(|d| OverlayRecord {
                    id: d.resource_id,
                    iteration: ITERATION,
                    size: u32::try_from(d.data.len()).unwrap(),
                    sha256: record_hash(&d.data),
                })
                .collect(),
            tombstones: Vec::new(),
        }],
        part: None,
    };
    let begin = DddBeginDdd {
        data_expected: total,
        revisions: vec![PatchRevision {
            dat_file_type: 0,
            dat_file_id: 1,
            iteration: ITERATION,
            ids_to_download: ids.to_vec(),
            ids_to_purge: Vec::new(),
        }],
    };
    (manifest, begin)
}

/// A run playing a world through a relay, keeping its records in `dir`.
fn relayed(store: &Arc<RetailDatStore>, dir: &Path) -> App<NullShell> {
    let settings = dir.join("settings");
    std::fs::create_dir_all(&settings).unwrap();
    let mut app = app(store, &settings, dir.join("overlay"), true);
    app.cfg.overlay_address = Some(("world.example".into(), 9110));
    app
}

/// The newest iteration of the portal file the client's answer names.
fn portal_iteration(answer: &DddInterrogationResponse) -> u32 {
    let list = &answer.iters_with_keys[0];
    assert_eq!((list.dat_file_type, list.dat_file_id), (0, 1));
    let list = &list.iterations;
    let bytes: Vec<u8> = std::iter::once(&list.iterations)
        .chain(&list.ints)
        .flat_map(|i| i.to_le_bytes())
        .collect();
    let all = dereth_dat::iteration::decode(&bytes).unwrap();
    all.into_iter().max().unwrap()
}

/// A copy an earlier client left with one record of a push, the rest dropped, is answered for as
/// the file alone; the world sends everything, and from the next login on the answer names the
/// world's iteration and only what is new comes.
#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "reads the retail dats: --features retail-dats"
)]
fn a_copy_left_short_is_fetched_whole_once() {
    let store = retail_store();
    let scratch = dereth_dat::testing::ScratchDir::new("relayed-short").expect("scratch");
    let own = *base_iterations(store.portal()).iter().max().unwrap();
    {
        let dir = OverlayDir::new(&scratch.path().join("overlay")).unwrap();
        let mut w = dir
            .writer(ModernDat::Portal, store.portal(), "portal.dat", WORLD, 1)
            .unwrap();
        let mut list = base_iterations(store.portal());
        list.push(ITERATION);
        w.set_exact_iterations(&list, 1).unwrap();
        let left = picture(PICTURES[2]);
        w.put(DataId(PICTURES[2]), &left.data, 1, ITERATION, 1)
            .unwrap();
    }
    let mut app = relayed(&store, scratch.path());
    let mut state = DddState::default();
    let ask = blob(&DddInterrogation::default());
    frame(&mut app, &mut state, std::slice::from_ref(&ask));
    assert_eq!(portal_iteration(&answer(&sent(&mut app))), own);

    let (manifest, begin) = push(&store, own, &PICTURES);
    let mut all = vec![blob(&manifest), blob(&begin)];
    all.extend(PICTURES.map(|id| blob(&picture(id))));
    frame(&mut app, &mut state, &all);
    frame(&mut app, &mut state, &[blob(&DddEndDdd)]);
    assert_eq!(app.world_refused(), None, "{:?}", app.ddd().notices());
    for id in PICTURES {
        let read = app.store.read_portal(DataId(id)).unwrap();
        assert_eq!(read, picture(id).data, "{id:#010X}");
    }
    drop(app);

    // The next run.
    let mut app = relayed(&store, scratch.path());
    let mut state = DddState::default();
    frame(&mut app, &mut state, &[ask]);
    assert_eq!(portal_iteration(&answer(&sent(&mut app))), ITERATION);
}

/// What the patch screen heard since the last look.
fn heard(app: &mut App<NullShell>) -> Vec<UiDdd> {
    std::mem::take(&mut app.pending_ddd)
}

/// The relay's word that `left` bytes of the patch have still to come.
fn coming(left: u32) -> Vec<u8> {
    blob(&DddOverlayManifest {
        world_key: WORLD.into(),
        total_bytes: left,
        ..DddOverlayManifest::default()
    })
}

/// Behaviour: net.dat-patch.a-relays-patch-fills-the-bar-once-as-it-comes
#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "reads the retail dats: --features retail-dats"
)]
fn a_patch_a_relay_is_still_receiving_fills_the_bar_as_it_comes_and_only_once() {
    let store = retail_store();
    let scratch = dereth_dat::testing::ScratchDir::new("relayed-coming").expect("scratch");
    let mut app = relayed(&store, scratch.path());
    let mut state = DddState::default();
    frame(&mut app, &mut state, &[blob(&DddInterrogation::default())]);
    let asked = answer(&sent(&mut app));
    assert_ne!(asked.flags & DddInterrogationResponse::FLAG_STILL_COMING, 0);
    assert_eq!(heard(&mut app), [UiDdd::PatchtimeInterrogation]);

    // The relay's own download: one start, then what each word of it brought. A word that says
    // more is left than the last one did takes nothing back.
    frame(&mut app, &mut state, &[coming(1000)]);
    assert_eq!(heard(&mut app), [UiDdd::PatchtimeBegin { expected: 1000 }]);
    frame(
        &mut app,
        &mut state,
        &[coming(700), coming(700), coming(800), coming(100)],
    );
    assert_eq!(
        heard(&mut app),
        [
            UiDdd::DataDownloaded { bytes: 300 },
            UiDdd::DataDownloaded { bytes: 600 }
        ]
    );
    assert_eq!(app.world_refused(), None);

    // The patch itself: the bar is full, and the hand-over does not start it again.
    let own = *base_iterations(store.portal()).iter().max().unwrap();
    let (manifest, begin) = push(&store, own, &PICTURES);
    let mut all = vec![blob(&manifest), blob(&begin)];
    all.extend(PICTURES.map(|id| blob(&picture(id))));
    frame(&mut app, &mut state, &all);
    assert_eq!(
        heard(&mut app),
        [UiDdd::DataDownloaded { bytes: 100 }],
        "the rest of the thousand, and no more"
    );
    frame(&mut app, &mut state, &[blob(&DddEndDdd)]);
    assert_eq!(heard(&mut app), [UiDdd::PatchtimeEnd]);
    for id in PICTURES {
        let read = app.store.read_portal(DataId(id)).unwrap();
        assert_eq!(read, picture(id).data, "{id:#010X}");
    }
}

/// Behaviour: net.dat-patch.a-relays-patch-fills-the-bar-once-as-it-comes
#[test]
#[cfg_attr(
    not(feature = "retail-dats"),
    ignore = "reads the retail dats: --features retail-dats"
)]
fn a_patch_nobody_announced_fills_the_bar_as_its_records_are_applied() {
    let store = retail_store();
    let scratch = dereth_dat::testing::ScratchDir::new("relayed-silent").expect("scratch");
    let mut app = relayed(&store, scratch.path());
    let mut state = DddState::default();
    frame(&mut app, &mut state, &[blob(&DddInterrogation::default())]);
    let _ = heard(&mut app);
    let own = *base_iterations(store.portal()).iter().max().unwrap();
    let (manifest, begin) = push(&store, own, &PICTURES);
    // Word of the relay's own download that arrives after the manifest, or after the start, is
    // old: it starts nothing.
    let mut all = vec![blob(&manifest), coming(200), blob(&begin), coming(100)];
    all.extend(PICTURES.map(|id| blob(&picture(id))));
    all.push(blob(&DddEndDdd));
    frame(&mut app, &mut state, &all);
    assert_eq!(
        heard(&mut app),
        [
            UiDdd::PatchtimeBegin { expected: 300 },
            UiDdd::DataDownloaded { bytes: 100 },
            UiDdd::DataDownloaded { bytes: 100 },
            UiDdd::DataDownloaded { bytes: 100 },
            UiDdd::PatchtimeEnd
        ]
    );
}
