//! Behaviour: none (tooling: the world builder's save beside another program's changes)

use std::path::{Path, PathBuf};

use dereth_primitives::DataId;
use lyceum_foundry::edit::{Op, Session};
use lyceum_foundry::lock::Lock;
use lyceum_foundry::source::{Height, Place, Rotation};
use lyceum_foundry::symbol::Kind;

use crate::common::{Fixture, HOME, SETUP};

fn open(f: &Fixture, world: &Path) -> Session {
    Session::open(world, &f.dats(), None).unwrap()
}

/// A static placed in `landblock`: a change of that landblock's own file.
fn place(s: &mut Session, landblock: u16) {
    s.apply(&Op::PlaceStatic {
        landblock,
        model: DataId(SETUP),
        at: Place {
            x: 12.0,
            y: 34.5,
            z: Height::At(56.0),
        },
        rotation: Rotation::Heading(90.0),
        name: None,
    })
    .unwrap();
}

fn text(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap()
}

/// A world with a saved static in landblock 0x0102, open, with one more placed there and one in
/// [`HOME`], neither saved; the two landblocks' files; and another program's change of the first.
fn changed_in_both(f: &Fixture) -> (Session, PathBuf, PathBuf, String) {
    let world = f.world();
    let mut first = open(f, &world);
    place(&mut first, 0x0102);
    let written = first.save().unwrap();
    let both = written
        .into_iter()
        .find(|p| p.ends_with("0102.toml"))
        .expect("the landblock's file");
    let mut s = open(f, &world);
    place(&mut s, 0x0102);
    place(&mut s, HOME);
    let theirs = text(&both).replace("12.0", "13.0");
    assert_ne!(theirs, text(&both));
    std::fs::write(&both, &theirs).unwrap();
    let mine = both.with_file_name("0101.toml");
    (s, both, mine, theirs)
}

#[test]
fn a_save_leaves_a_file_another_program_changed_alone_and_names_it_and_saves_the_rest() {
    let f = Fixture::new("safe-save");
    let (mut s, both, mine, theirs) = changed_in_both(&f);
    let refused = s.save();
    assert_eq!(text(&both), theirs, "their change is still there");
    let why = refused.unwrap_err().to_string();
    assert!(why.contains("0102.toml") && !why.contains("0101"), "{why}");
    assert!(mine.is_file(), "the other file is saved");
    assert!(s.unsaved(), "what wasn't written is still to be saved");
}

#[test]
fn mine_kept_is_written_over_what_is_on_disk_by_the_next_save() {
    let f = Fixture::new("safe-save-mine");
    let (mut s, both, _, theirs) = changed_in_both(&f);
    s.save().unwrap_err();
    assert_eq!(
        s.changed_elsewhere().iter().collect::<Vec<_>>(),
        [&both],
        "what is asked about"
    );
    s.keep_mine();
    assert_eq!(s.save().unwrap(), std::slice::from_ref(&both));
    assert_ne!(text(&both), theirs);
    assert!(text(&both).contains("static-2"));
    assert!(!s.unsaved() && s.changed_elsewhere().is_empty());
}

#[test]
fn theirs_taken_is_what_the_session_has_and_undo_can_not_bring_mine_back() {
    let f = Fixture::new("safe-save-theirs");
    let (mut s, both, _, theirs) = changed_in_both(&f);
    s.save().unwrap_err();
    let touched = s.take_disk().unwrap();
    assert!(touched.landblocks.contains(&0x0102));
    assert!(!s.unsaved() && s.changed_elsewhere().is_empty());
    assert_eq!(s.history(), (0, 0));
    let statics = s.packs()[0].edits.iter().find(|e| e.landblock == 0x0102);
    assert_eq!(statics.unwrap().statics.len(), 1, "theirs has one");
    // From here on it is a file like any other: changed and saved over theirs.
    place(&mut s, 0x0102);
    assert!(s.save().unwrap().contains(&both));
    assert!(text(&both).contains("13.0") && text(&both) != theirs);
}

#[test]
fn a_file_on_disk_that_does_not_read_is_not_taken_and_nothing_is_lost() {
    let f = Fixture::new("safe-save-broken");
    let (mut s, both, _, _) = changed_in_both(&f);
    std::fs::write(&both, "[[static]]\n<<<<<<< mine\n").unwrap();
    s.save().unwrap_err();
    s.take_disk().unwrap_err();
    assert!(s.unsaved() && s.changed_elsewhere().contains(&both));
    assert_eq!(s.history(), (2, 0), "the changes can still be undone");
}

#[test]
fn ids_another_program_gave_stay_in_the_lockfile_and_an_id_is_never_given_twice() {
    let f = Fixture::new("safe-save-ids");
    let world = f.world();
    let mut s = open(&f, &world);
    let path = s.world().lock_path();
    let id = |l: &Lock, name: &str| l.get(Kind::Wcid, name);
    let mine = s.new_weenie_file("guard").unwrap();
    s.apply(&Op::WriteSql {
        file: mine.0,
        text: Some(
            "INSERT INTO `weenie` (`class_Id`, `class_Name`, `type`)\nVALUES ({{wcid:guard}}, 'guard', 10);\n"
                .into(),
        ),
    })
    .unwrap();
    let given = id(&s.compiled().lock, &mine.1).expect("numbered");
    let mut theirs = Lock::read(&path).unwrap();
    theirs.insert(Kind::Wcid, "other:smith", given + 5);
    std::fs::write(&path, theirs.render()).unwrap();
    s.save().unwrap();
    let now = Lock::read(&path).unwrap();
    assert_eq!(id(&now, "other:smith"), Some(given + 5));
    assert_eq!(id(&now, &mine.1), Some(given));
    // Saved again, theirs is still there.
    place(&mut s, HOME);
    s.save().unwrap();
    assert_eq!(Lock::read(&path).unwrap(), now);
    // The number the session gave was given to another there: theirs keeps it.
    let mut theirs = Lock::default();
    theirs.insert(Kind::Wcid, "other:smith", given);
    std::fs::write(&path, theirs.render()).unwrap();
    s.save().unwrap();
    let now = Lock::read(&path).unwrap();
    assert_eq!(id(&now, "other:smith"), Some(given));
    assert_eq!(id(&now, &mine.1), None, "the next build numbers it");
}
