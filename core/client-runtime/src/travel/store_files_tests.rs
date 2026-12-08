//! A world's store files on the disk: the portal store and the places beside it are saved over
//! what another client on the same world wrote since, and never over a file that does not read.
//! Fixture: each test's own new folder, the travel's stores in it, places and portal uses made up.

use super::*;
use crate::travel::PlaceSeen;

const WORLD: &str = "Here@127.0.0.1:9000";

/// A new folder of the test's own under the system's temporary folder, never one another test
/// made.
fn new_folder(kind: &str) -> PathBuf {
    for n in 0u32.. {
        let dir = std::env::temp_dir().join(format!(
            "dereth-travel-store-{kind}-{}-{n}",
            std::process::id()
        ));
        match std::fs::create_dir(&dir) {
            Ok(()) => return dir,
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(e) => panic!("a scratch folder: {e}"),
        }
    }
    unreachable!("a free folder name")
}

fn travel_in(dir: &Path) -> Travel {
    Travel::new(StoreFiles {
        dir: Some(dir.to_path_buf()),
        tiles: None,
        hints: None,
        prefix: String::from("navigation-"),
    })
}

fn portals_file(dir: &Path) -> PathBuf {
    dir.join(format!("navigation-{}.tsv", file_name(WORLD)))
}

fn places_file(dir: &Path) -> PathBuf {
    dir.join(format!("navigation-places-{}.tsv", file_name(WORLD)))
}

/// In `WORLD`, the character sees lifestone `n` standing in landblock `block` and uses portal `n`
/// there, and both are saved.
fn learn(t: &mut Travel, n: u32, block: u32) {
    let at = |x: f32| {
        Position::new(
            CellId(block << 16 | 0x0011),
            Frame::new(Vec3::new(x, 20.0, 0.0), Quat::IDENTITY),
        )
    };
    t.note_world(WORLD);
    t.see_object(&PlaceSeen {
        id: ObjectId(n),
        bitfield: 0x4014,
        item_type: 0x1000_0000,
        wcid: 509,
        name: format!("Life Stone {n}"),
        at: Some(at(10.0)),
        useability: None,
        physics_state: 0,
    });
    let portal = PortalSighting {
        wcid: Some(1000 + n),
        name: format!("Portal {n}"),
        position: at(40.0),
        shape: None,
    };
    t.portals.learn_use(&portal, &at(150.0), 100);
    t.save_store();
    t.save_places();
}

fn place_names(t: &Travel) -> Vec<String> {
    let mut names: Vec<String> = t.places().places().iter().map(|p| p.name.clone()).collect();
    names.sort();
    names
}

fn portal_names(t: &Travel) -> Vec<String> {
    let mut names: Vec<String> = t.store().portals().iter().map(|e| e.name.clone()).collect();
    names.sort();
    names
}

/// Behaviour: plugins.nav.a-learned-store-that-does-not-read-is-never-written-over
/// Store files of a later format, and damaged ones (a line that does not read before the last, and
/// not text at all), are left byte for byte after the session learns places and portals and saves
/// them; the session still knows what it learned.
#[test]
fn a_store_file_that_does_not_read_is_left_byte_for_byte_and_the_session_keeps_what_it_learns() {
    let cases: [(&str, &[u8], &[u8]); 2] = [
        (
            "later",
            b"dereth-navigation-store\t99\nworld\tHere\nsomething later\n",
            b"dereth-places-store\t99\nworld\tHere\nsomething later\n",
        ),
        (
            "damaged",
            b"dereth-navigation-store\t4\nworld\tHere\nportal\tbroken\nportal\tlearned\t1001\tPortal",
            b"\xFF\xFE\x00not text\x00",
        ),
    ];
    for (kind, portals, places) in cases {
        let dir = new_folder(kind);
        std::fs::write(portals_file(&dir), portals).expect("the portal store");
        std::fs::write(places_file(&dir), places).expect("the places");
        let mut t = travel_in(&dir);
        learn(&mut t, 1, 0xA9B4);
        learn(&mut t, 2, 0xA9B5);
        assert_eq!(
            std::fs::read(portals_file(&dir)).expect("read"),
            portals,
            "{kind}: the portal store is as it was"
        );
        assert_eq!(
            std::fs::read(places_file(&dir)).expect("read"),
            places,
            "{kind}: the places are as they were"
        );
        assert_eq!(portal_names(&t), ["Portal 1", "Portal 2"], "{kind}");
        assert_eq!(place_names(&t), ["Life Stone 1", "Life Stone 2"], "{kind}");
        assert_eq!(
            std::fs::read_dir(&dir).expect("listed").count(),
            2,
            "{kind}: nothing written beside them"
        );
        std::fs::remove_dir_all(&dir).expect("cleared");
    }
}

/// Behaviour: plugins.nav.two-clients-on-one-world-keep-what-both-learned
/// Two clients on one world over one folder, each learning its own places and portals and saving
/// in turn, leave files that hold what both learned, read back whole by a third.
#[test]
fn two_clients_on_one_world_saving_in_turn_leave_files_holding_what_both_learned() {
    let dir = new_folder("two-clients");
    let mut first = travel_in(&dir);
    let mut second = travel_in(&dir);
    first.note_world(WORLD);
    second.note_world(WORLD);
    learn(&mut first, 1, 0xA9B4);
    learn(&mut second, 2, 0xA9B5);
    learn(&mut first, 3, 0xA9B6);
    let mut next = travel_in(&dir);
    next.note_world(WORLD);
    assert_eq!(
        portal_names(&next),
        ["Portal 1", "Portal 2", "Portal 3"],
        "{}",
        std::fs::read_to_string(portals_file(&dir)).unwrap_or_default()
    );
    assert_eq!(
        place_names(&next),
        ["Life Stone 1", "Life Stone 2", "Life Stone 3"],
        "{}",
        std::fs::read_to_string(places_file(&dir)).unwrap_or_default()
    );
    std::fs::remove_dir_all(&dir).expect("cleared");
}

/// Behaviour: plugins.nav.a-learned-store-cut-short-mid-line-reads-its-whole-lines
/// Store files whose last line was cut off part way (no line break after it, and it does not
/// read, even mid-character) are read up to that line, and saved whole with what the session
/// learns: a later session reads both what the files held and what was learned.
#[test]
fn a_store_file_cut_short_mid_line_reads_its_whole_lines_and_is_saved_with_what_is_learned() {
    let dir = new_folder("cut-short");
    std::fs::write(
        portals_file(&dir),
        "dereth-navigation-store\t4\nworld\tHere\n\
         portal\tlearned\t1009\tPortal 9\t0xA9B90011 40.000 20.000 0.000\t0xA9B90011 150.000 20.000 0.000\t100\t1\t0\t-\t-\t-\t-\t-\n\
         portal\tlearned\t1008\tPor",
    )
    .expect("the portal store");
    let places: &[u8] = b"dereth-places-store\t1\nworld\tHere\n\
        place\tlifestone\tlearned\t509\tLife Stone 9\t0xA9B90011 10.000 20.000 0.000\t10\t20\t-\t-\n\
        place\tlifestone\tlearned\t509\tLife Stone \xC3";
    std::fs::write(places_file(&dir), places).expect("the places");
    let mut t = travel_in(&dir);
    learn(&mut t, 1, 0xA9B4);
    assert_eq!(portal_names(&t), ["Portal 1", "Portal 9"]);
    assert_eq!(place_names(&t), ["Life Stone 1", "Life Stone 9"]);
    for file in [portals_file(&dir), places_file(&dir)] {
        let text = std::fs::read_to_string(&file).expect("saved as text");
        assert!(text.ends_with('\n'), "saved whole: {text}");
    }
    let mut next = travel_in(&dir);
    next.note_world(WORLD);
    assert_eq!(portal_names(&next), ["Portal 1", "Portal 9"]);
    assert_eq!(place_names(&next), ["Life Stone 1", "Life Stone 9"]);
    std::fs::remove_dir_all(&dir).expect("cleared");
}
