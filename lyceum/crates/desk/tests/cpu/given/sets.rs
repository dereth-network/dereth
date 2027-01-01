//! The person's pieces of work beside the one that is open: those of another copy of the world, those
//! that were put away, and those that are in the world's files.
//!
//! Behaviour: none (tooling)

use std::path::Path;
use std::sync::Arc;

use lyceum_desk::{Desk, Page, Room};
use lyceum_window::At;

use crate::small::*;

const ROWS: &str = "small/patches/2001-01-forge/packs/own/rows.toml";

fn rows(s: &Scratch) -> String {
    std::fs::read_to_string(s.path().join(ROWS)).expect("the rows")
}

/// Whether something that the window shows has these `words` in it.
fn shows(w: &Window, words: &str) -> bool {
    w.names().iter().any(|n| n.contains(words))
}

/// How many change sets are over, and the notes beside them.
fn olds(s: &Scratch) -> usize {
    std::fs::read_dir(s.path().join("own/done")).map_or(0, Iterator::count)
}

fn merge(w: &mut Window) {
    at(w, FORGED, &Page::Send);
    press(w, "Merge into World…");
    press(w, "Merge");
}

/// The window on the world in `s` for the person whose folder is in `own`.
fn open_for(s: &Scratch, own: &Scratch) -> Window {
    let mut opening = opening(s);
    opening.folder = Some(own.path().join("own"));
    open_as(opening)
}

#[test]
fn a_change_set_of_another_copy_is_opened_when_the_person_says_so() {
    let (a, b) = (Scratch::new(), Scratch::new());
    write(&a);
    write(&b);
    seven(&mut open(&a));
    let mut w = open_for(&b, &a);
    assert_eq!(acts(&w), 0, "it is none of this copy's");
    assert!(shows(&w, "Started in "));
    press(&mut w, "1 change in January 2001");
    assert!(shows(&w, "Use this change set here?"));
    press(&mut w, "Cancel");
    assert!(!shows(&w, "Use this change set here?"));
    assert_eq!(acts(&w), 0);
    press(&mut w, "1 change in January 2001");
    press(&mut w, "Use Here");
    assert_eq!(acts(&w), 1);
    drop(w);
    // From then on it is one of this copy's, and no longer of the other's.
    assert_eq!(acts(&open_for(&b, &a)), 1);
    let w = open(&a);
    assert_eq!(acts(&w), 0);
    assert!(shows(&w, "Started in "));
}

#[test]
fn change_sets_come_along_with_a_world_that_was_moved() {
    let s = Scratch::new();
    write(&s);
    seven(&mut open(&s));
    let to = s.path().join("moved");
    std::fs::rename(s.path().join("small"), &to).expect("it is moved");
    let mut opening = opening(&s);
    let world = to.join("world.toml");
    opening.open = Arc::new(move |far| read_at(&world, far));
    opening.root = to;
    let w = open_as(opening);
    assert_eq!(acts(&w), 1);
    assert!(shows(&w, "That folder is gone, so it's here now."));
}

#[test]
fn changes_that_couldnt_be_kept_are_as_soon_as_they_can_be() {
    let s = Scratch::new();
    write(&s);
    let mut w = open(&s);
    let piece = w.app().room().expect("a room").piece().to_owned();
    let file = s.path().join(format!("own/work/{piece}.toml"));
    std::fs::create_dir_all(&file).expect("a folder in the way");
    seven(&mut w);
    let is_unkept = |d: &Desk| d.room().is_some_and(Room::is_unkept);
    w.wait_for("it to be said", is_unkept);
    assert!(shows(&w, "Couldn't save your changes"), "{:?}", w.names());
    // The person does nothing more, and what was in the way is gone.
    std::fs::remove_dir(&file).expect("the folder");
    w.wait_for("them to be kept", |d| !is_unkept(d));
    assert!(!shows(&w, "Couldn't save your changes"));
    assert!(file.is_file());
}

#[test]
fn who_closes_the_window_is_told_that_their_changes_arent_kept() {
    let s = Scratch::new();
    write(&s);
    let mut w = open(&s);
    let piece = w.app().room().expect("a room").piece().to_owned();
    let file = s.path().join(format!("own/work/{piece}.toml"));
    std::fs::create_dir_all(&file).expect("a folder in the way");
    seven(&mut w);
    w.close();
    assert!(!w.is_closed());
    assert!(shows(&w, "Close again to discard your unsaved changes."));
    // Once they are kept that isn't said any more, and the window closes at once.
    std::fs::remove_dir(&file).expect("the folder");
    w.wait_for("them to be kept", |d| {
        !d.room().is_some_and(Room::is_unkept)
    });
    assert!(!shows(&w, "Close again"));
    w.close();
    assert!(w.is_closed());
}

#[test]
fn a_merge_is_undone_where_it_was_made_and_in_the_list() {
    for listed in [false, true] {
        let s = Scratch::new();
        write(&s);
        let was = rows(&s);
        let mut w = open(&s);
        seven(&mut w);
        merge(&mut w);
        assert_ne!(rows(&s), was);
        assert_eq!(acts(&w), 0);
        if listed {
            drop(w);
            w = open(&s);
            press(&mut w, "All Change Sets");
            assert!(shows(&w, "Merged"));
            assert!(!shows(&w, "Restore"));
        }
        press(&mut w, "Undo Merge");
        assert_eq!(rows(&s), was);
        assert_eq!(acts(&w), 1, "it is gone on with");
        // They are shown what they have again, and told.
        assert!(shows(
            &w,
            "Merge undone. Your changes are back in the list."
        ));
        assert!(w.has("Send for Review") && w.has("1 change to 1 entry"));
        assert_eq!(olds(&s), 0);
        assert_eq!(damage(&w, "thing 1")[FORGED], Some(7));
        // And merged again as if it had never been.
        merge(&mut w);
        assert_ne!(rows(&s), was);
        assert_eq!(acts(&w), 0);
    }
}

#[test]
fn a_merge_isnt_undone_once_its_files_have_changed() {
    let s = Scratch::new();
    write(&s);
    let mut w = open(&s);
    seven(&mut w);
    merge(&mut w);
    let now = format!("{}\n# by hand\n", rows(&s));
    s.put(ROWS, &now);
    drop(w);
    let mut w = open(&s);
    press(&mut w, "All Change Sets");
    press(&mut w, "Undo Merge");
    assert_eq!(rows(&s), now);
    assert_eq!(acts(&w), 0);
    assert!(!shows(&w, "Merge undone"));
}

#[test]
fn a_change_set_the_world_lacks_is_archived_when_the_person_says_so_and_restored() {
    let s = Scratch::new();
    write(&s);
    let was = rows(&s);
    let mut w = open(&s);
    seven(&mut w);
    let ask = |w: &mut Window| {
        w.key_with(egui::Modifiers::COMMAND, egui::Key::K);
        w.type_text("Archive Change Set").key(egui::Key::Enter);
        rest(w);
    };
    ask(&mut w);
    let question = "Archive this change set? Its changes aren't in the world's files.";
    assert!(shows(&w, question), "{:?}", w.names());
    press(&mut w, "Cancel");
    assert_eq!(acts(&w), 1);
    ask(&mut w);
    press(&mut w, "Archive");
    assert_eq!(acts(&w), 0);
    assert!(shows(
        &w,
        "Archived. You can restore it from the list of change sets."
    ));
    press(&mut w, "All Change Sets");
    assert!(!shows(&w, "Undo Merge"));
    press(&mut w, "Restore");
    assert_eq!(acts(&w), 1);
    assert_eq!(olds(&s), 0);
    assert_eq!(damage(&w, "thing 1")[FORGED], Some(7));
    assert_eq!(rows(&s), was);
}

#[test]
fn a_merge_that_was_stopped_is_ended_and_one_that_never_began_is_not_made() {
    for began in [false, true] {
        let s = Scratch::new();
        write(&s);
        let mut w = open(&s);
        seven(&mut w);
        let name = w.app().room().expect("a room").piece().to_owned();
        drop(w);
        let was = rows(&s);
        let now = was.replace("int.Damage = 6", "int.Damage = 7");
        let within = Path::new(ROWS).strip_prefix("small").expect("in the world");
        let note = serde_json::json!({"format": 1, "files": [
            {"path": within, "was": was, "now": now},
            {"path": "patches/second.txt", "was": null, "now": "two"},
        ]});
        s.put(&format!("own/work/{name}.writing"), &note.to_string());
        if began {
            s.put(ROWS, &now);
        }
        let mut w = open(&s);
        let second = s.path().join("small/patches/second.txt");
        assert_eq!(second.is_file(), began);
        assert_eq!(rows(&s), if began { now } else { was.clone() });
        assert_eq!(acts(&w), usize::from(!began));
        assert_eq!(shows(&w, "has been merged"), began);
        if began {
            // It can be taken back like any other.
            press(&mut w, "All Change Sets");
            press(&mut w, "Undo Merge");
            assert_eq!((rows(&s), second.exists()), (was, false));
            assert_eq!(acts(&w), 1);
        }
    }
}

#[test]
fn an_undo_that_was_stopped_is_ended() {
    let s = Scratch::new();
    write(&s);
    let was = rows(&s);
    let mut w = open(&s);
    seven(&mut w);
    let name = w.app().room().expect("a room").piece().to_owned();
    merge(&mut w);
    let now = rows(&s);
    drop(w);
    // Its one file was back, and the change set wasn't.
    let within = Path::new(ROWS).strip_prefix("small").expect("in the world");
    let note = serde_json::json!({"format": 1, "files": [
        {"path": within, "was": now, "now": was},
    ]});
    s.put(&format!("own/work/{name}.undoing"), &note.to_string());
    s.put(ROWS, &was);
    let w = open(&s);
    assert_eq!(rows(&s), was);
    assert_eq!(acts(&w), 1);
    assert!(shows(&w, "has been undone."));
}

/// A merge that a later one stands on can be undone, for its own files are as it left them: what
/// is missing then is told of.
#[test]
fn what_a_later_merge_needs_of_an_undone_one_is_a_possible_problem() {
    let s = Scratch::new();
    write(&s);
    let sets = [
        "month = '2001-01-forge'\n[act.make]\nitem = 'thing 77'\nlike = 'thing 1'\n",
        "month = '2001-02-harvest'\n[act.set]\nitem = 'spot 0x0001'\n\
         fields = [{ field = 'class', was = 3, now = 77 }]\n",
    ];
    for (n, act) in sets.iter().enumerate() {
        let text = format!("format = 1\n[[act]]\n{act}");
        s.put(&format!("own/work/wc-{n}.toml"), &text);
        let mut w = open(&s);
        assert_eq!(acts(&w), 1, "{:?}", w.names());
        merge(&mut w);
        assert_eq!(acts(&w), 0);
    }
    let mut w = open(&s);
    let missing = |w: &mut Window| {
        at(w, HARVESTED, &Page::Wrong);
        shows(w, "refers to thing 77, which doesn't exist")
    };
    assert!(!missing(&mut w));
    // The older is below.
    at(&mut w, HARVESTED, &Page::Shelf);
    w.click(At::nth("Undo Merge", 1));
    rest(&mut w);
    assert_eq!(acts(&w), 1);
    // The change set is open again, and has what it made.
    assert!(!missing(&mut w));
    press(&mut w, "New Change Set");
    assert!(missing(&mut w), "{:?}", w.names());
}
