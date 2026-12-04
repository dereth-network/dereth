//! A data record the world sends that this client can't read, or won't write, ends the game in this
//! client's own words, as the frame loop runs it (client divergences
//! CD-unreadable-update-ends-the-game and CD-refused-update-ends-the-game), whether it comes whole
//! or in parts; a record that is written ends nothing, and the patch completes.

use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;
use std::sync::Arc;

use dereth_client_net::client_session::{DddEvent, SessionEvent};
use dereth_protocol::admin::{
    DddBeginDdd, DddData, DddDataPart, DddOverlayManifest, OverlayFileManifest, OverlayRecord,
    PatchRevision,
};

use super::*;
use crate::connect_failure::ErrorPopup;
use crate::ddd::{DddEnding, DddPhase};

/// The picture the tests' world adds to the player's portal file, and its bytes.
const PATCHED: u32 = 0x0600_E000;
const PATCHED_BODY: [u8; 64] = [5; 64];
/// Pictures the world sends before the record that ends the game, and after it.
const BEFORE: u32 = PATCHED + 1;
const AFTER: u32 = PATCHED + 2;

/// The picture `id` of the player's portal file at `version`, carrying `data` uncompressed.
fn portal_record(id: u32, version: u32, data: Vec<u8>) -> DddData {
    DddData {
        dat_file_type: 0,
        dat_file_id: 1,
        resource_type: 6,
        resource_id: id,
        iteration: 1,
        compressed: 0,
        version,
        data_size: u32::try_from(data.len() + 4).unwrap(),
        data,
    }
}

/// A run with no server over the retail data, its first frame drawn, keeping the world's records
/// in an overlay in `dir` and every box it shows in the list returned, part way through a patch:
/// the world's manifest names [`PATCHED`] as [`PATCHED_BODY`], and `pending` are still to come.
fn patching(dir: &Path, pending: &[u32]) -> (App<NullShell>, Rc<RefCell<Vec<ErrorPopup>>>) {
    let store = Arc::new(dereth_dat::testing::open_store().unwrap_or_else(|| {
        panic!(
            "the retail dats are this test's oracle and they are not under {}",
            dereth_dat::testing::dat_dir().display()
        )
    }));
    std::fs::create_dir_all(dir).expect("the run's folder");
    let cfg = Config {
        headless: true,
        connect: false,
        sound: false,
        preferences_file: dir.join("UserPreferences.ini"),
        overlay_dat_dir: Some(dir.join("overlay")),
        ..Config::default()
    };
    let shown = Rc::new(RefCell::new(Vec::new()));
    let dialog = super::RecordingDialog(Rc::clone(&shown));
    let mut app = App::<NullShell>::bring_up_with_store(
        cfg,
        Some(Arc::clone(&store)),
        move |_| {
            let mut platform = Platform::headless(64, 64);
            platform.dialog = Box::new(dialog);
            Ok(platform)
        },
        |_, _, _, _| Ok(Box::new(crate::present::NullPresentation::new(64, 64))),
    )
    .expect("bring-up");
    assert!(app.frame(&mut NullShell), "the first frame draws");

    app.ddd.on_interrogation();
    app.ddd.on_manifest(&DddOverlayManifest {
        world_key: "a world".into(),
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
            records: vec![OverlayRecord {
                id: PATCHED,
                iteration: 1,
                size: 64,
                sha256: dereth_dat::overlay::record_hash(&PATCHED_BODY),
            }],
            tombstones: Vec::new(),
        }],
        part: None,
    });
    assert_eq!(app.world_refused(), None, "{:?}", app.ddd().notices());
    let next = dereth_dat::overlay::base_iterations(store.portal())
        .last()
        .copied()
        .unwrap_or(0)
        + 1;
    let (_, action) = app.ddd.on_begin(&DddBeginDdd {
        data_expected: 0,
        revisions: vec![PatchRevision {
            dat_file_type: 0,
            dat_file_id: 1,
            iteration: next,
            ids_to_download: pending.to_vec(),
            ids_to_purge: Vec::new(),
        }],
    });
    assert!(!action.send_end, "the patch waits for its records");
    (app, shown)
}

/// What the world sends that ends the game: a record whole, as an update message, or cut into
/// parts, each a message of its own.
enum Sent {
    Whole(DddData),
    Parts(Vec<DddDataPart>),
}

/// `body` cut into two parts of the record [`PATCHED`], in index order.
fn patched_parts(body: &[u8]) -> Sent {
    Sent::Parts(
        (0u32..)
            .zip(body.chunks(body.len().div_ceil(2)))
            .map(|(index, bytes)| DddDataPart {
                dat_file_type: 0,
                dat_file_id: 1,
                resource_id: PATCHED,
                index,
                count: 2,
                bytes: bytes.to_vec(),
            })
            .collect(),
    )
}

/// The picture `id`, whole, waiting to be written.
fn waiting(id: u32) -> WaitingRecord {
    WaitingRecord {
        record: Box::new(portal_record(id, 1, PATCHED_BODY.to_vec())),
        joined: false,
    }
}

/// Each of `cases` ends a patch of its own under `dir` in this client's own words: one box saying
/// the world sent data the game can't read, the loop ends on that frame, and the run keeps the
/// ending and the refusal for its error exit. Nothing is written after it: a whole record is
/// applied ahead of [`AFTER`], which stays waiting; parts come as messages while [`BEFORE`] waits,
/// which stays, and [`AFTER`], whole, comes after them and is not taken.
fn assert_each_ends_the_run_in_its_own_words(dir: &Path, cases: Vec<(&str, Sent)>) {
    for (name, sent) in cases {
        let (mut app, shown) = patching(&dir.join(name), &[PATCHED, BEFORE, AFTER]);
        match sent {
            Sent::Whole(m) => {
                app.waiting_records.push_back(WaitingRecord {
                    record: Box::new(m),
                    joined: false,
                });
                app.waiting_records.push_back(waiting(AFTER));
            }
            Sent::Parts(parts) => {
                app.waiting_records.push_back(waiting(BEFORE));
                let net =
                    crate::net::ClientNetwork::new("127.0.0.1", 9000, "builder", "password", 1)
                        .expect("an endpoint");
                assert!(app.attach_replay_network(net).is_ok());
                let mut events: Vec<SessionEvent> = parts
                    .into_iter()
                    .map(|p| SessionEvent::Ddd(DddEvent::DataPart(Box::new(p))))
                    .collect();
                events.push(SessionEvent::Ddd(DddEvent::Data(Box::new(portal_record(
                    AFTER,
                    1,
                    PATCHED_BODY.to_vec(),
                )))));
                app.process_logon_event_queue(&mut NullShell, events);
            }
        }
        assert!(
            !app.frame(&mut NullShell),
            "{name}: the loop ends on the frame the record came"
        );
        assert_eq!(app.state, AppState::ShuttingDown, "{name}");
        let (ending, why) = app.ended_on_record().expect(name);
        assert_eq!(ending, DddEnding::Unreadable, "{name}: {why}");
        assert_eq!(
            ending.exit_message(why),
            format!("the world sent a data record the game can't read: {why}")
        );
        assert_eq!(
            app.waiting_records.len(),
            1,
            "{name}: nothing after it is taken"
        );
        assert_eq!(app.ddd.applied(), 0, "{name}: nothing after it is written");
        let popups = shown.borrow().clone();
        assert_eq!(popups.len(), 1, "{name}: one box: {popups:?}");
        assert_eq!(popups[0].caption, crate::corestrings::CAPTION_ERROR);
        assert_eq!(
            popups[0].text,
            "This world sent data the game can't read. The game will now end."
        );
    }
}

/// A data record the client can't read (a payload shorter or longer than it says, a compressed
/// flag other than 0 or 1) ends the game in this client's own words, where the final client
/// dropped it and waited forever; so do the parts of a record sent in parts that, every one come,
/// make another record or none.
///
/// Behaviour: net.dat-patch.a-record-the-client-cannot-read-ends-the-game
#[test]
#[cfg_attr(not(feature = "retail-dats"), ignore = "reads retail data")]
fn a_record_the_client_cannot_read_ends_the_run_in_its_own_words() {
    let scratch =
        dereth_dat::testing::ScratchDir::new("app-unreadable-record").expect("scratch directory");
    let named = portal_record(PATCHED, 1, PATCHED_BODY.to_vec());
    assert_each_ends_the_run_in_its_own_words(
        scratch.path(),
        vec![
            (
                "short",
                Sent::Whole(DddData {
                    data_size: named.data_size + 1,
                    ..named.clone()
                }),
            ),
            (
                "long",
                Sent::Whole(DddData {
                    data_size: named.data_size - 1,
                    ..named.clone()
                }),
            ),
            (
                "flag",
                Sent::Whole(DddData {
                    compressed: 2,
                    ..named
                }),
            ),
            (
                "parts-another",
                patched_parts(
                    &dereth_protocol::write_body(&portal_record(
                        PATCHED + 3,
                        1,
                        PATCHED_BODY.to_vec(),
                    ))
                    .expect("a body"),
                ),
            ),
            ("parts-unreadable", patched_parts(&[1, 2, 3, 4, 5])),
        ],
    );
}

/// A data record the final client would have saved but this client won't write (a stream that
/// does not inflate, a compressed record under the floor, an id that belongs in another file, one
/// of the overlay's own records, a version too large for the entry, bytes the world's manifest
/// does not name) ends the game in this client's own words.
///
/// Behaviour: net.dat-patch.a-record-the-client-will-not-write-ends-the-game
#[test]
#[cfg_attr(not(feature = "retail-dats"), ignore = "reads retail data")]
fn a_record_the_client_will_not_write_ends_the_run_in_its_own_words() {
    let scratch =
        dereth_dat::testing::ScratchDir::new("app-refused-record").expect("scratch directory");
    let compressed = |data: Vec<u8>| DddData {
        compressed: 1,
        ..portal_record(PATCHED, 1, data)
    };
    // An inflated length, then twenty bytes that are no zlib stream.
    let mut corrupt = vec![0x60, 0, 0, 0, 0x78, 0xDA];
    corrupt.extend([0xFF; 20]);
    assert_each_ends_the_run_in_its_own_words(
        scratch.path(),
        vec![
            ("inflate", compressed(corrupt)),
            ("floor", compressed(vec![0x60, 0, 0, 0, 1, 2])),
            ("file", portal_record(0x2100_0001, 1, PATCHED_BODY.to_vec())),
            (
                "reserved",
                portal_record(
                    dereth_dat::overlay::TOMBSTONES.raw(),
                    1,
                    PATCHED_BODY.to_vec(),
                ),
            ),
            (
                "version",
                portal_record(PATCHED, 70_000, PATCHED_BODY.to_vec()),
            ),
            ("manifest", portal_record(PATCHED, 1, vec![6; 64])),
        ]
        .into_iter()
        .map(|(name, m)| (name, Sent::Whole(m)))
        .collect(),
    );
}

/// A data record that is written ends nothing: the frame that applies the patch's last download
/// writes it and sends the end of the patch, shows no box, and the loop goes on.
///
/// Behaviour: net.dat-patch.a-record-that-cannot-be-saved-ends-the-game
#[test]
#[cfg_attr(not(feature = "retail-dats"), ignore = "reads retail data")]
fn a_record_that_is_written_ends_nothing_and_completes_the_patch() {
    let scratch =
        dereth_dat::testing::ScratchDir::new("app-written-record").expect("scratch directory");
    let (mut app, shown) = patching(scratch.path(), &[PATCHED]);
    app.waiting_records.push_back(WaitingRecord {
        record: Box::new(portal_record(PATCHED, 1, PATCHED_BODY.to_vec())),
        joined: false,
    });
    assert!(app.frame(&mut NullShell), "the loop goes on");
    assert_ne!(app.state, AppState::ShuttingDown);
    assert_eq!(app.ddd.applied(), 1, "{:?}", app.ddd.notices());
    assert_eq!(app.ddd.pending(), 0);
    assert_eq!(
        app.ddd.phase(),
        DddPhase::EndSent,
        "the patch's end goes once its last download is in"
    );
    assert_eq!(app.ended_on_record(), None);
    assert!(shown.borrow().is_empty(), "{:?}", shown.borrow());
}
