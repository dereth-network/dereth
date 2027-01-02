//! Behaviour: none (tooling: an update added to a world of one's own, from the strip of months)

use egui::{Key, Modifiers};
use lyceum_desk::Page;

use super::begun::begun;
use crate::small::{acts, open, press, put, reads, rest, write, Scratch, Window, FORGED};

const BUTTON: &str = "+ New Update";
const OWN: usize = 2;

fn own(s: &Scratch) -> Window {
    begun(s, "v1.0.0", "v1.0.0")
}

/// What the world file of one's own says, and the updates whose folders are there.
fn files(s: &Scratch) -> (String, Vec<String>) {
    let text = std::fs::read_to_string(s.path().join("mine/world.toml")).unwrap();
    let all = std::fs::read_dir(s.path().join("mine/patches")).unwrap();
    let mut all: Vec<String> = all
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    all.sort();
    (text, all)
}

/// The names of the months of the open world, and the one worked in.
fn months(w: &Window) -> (Vec<String>, usize) {
    let room = w.app().room().unwrap();
    let all = room.world().months.iter().map(|m| m.name.clone());
    (all.collect(), room.at())
}

/// Makes the blade do 7 damage in the month of one's own.
fn change(w: &mut Window) {
    crate::small::at(w, OWN, &Page::list("weapon skill = axe"));
    w.click("Damage, row 2").type_text("7").key(Key::Enter);
    rest(w);
    assert_eq!(acts(w), 1);
}

#[test]
fn an_update_is_added_after_the_last_month_and_the_person_stands_in_it_with_their_changes() {
    let s = Scratch::new();
    let mut w = own(&s);
    change(&mut w);
    press(&mut w, BUTTON);
    w.type_text("Winter Festival");
    press(&mut w, "Create Update");
    let (all, now) = months(&w);
    assert_eq!(
        (all.last().map(String::as_str), now),
        (Some("March 2001"), 3),
        "{:?}",
        w.names()
    );
    assert!(w.has("Added Winter Festival. You are now in March 2001."));
    assert!(!w.has("Create Update"));
    assert_eq!(files(&s).1, ["2001-02-mine", "2001-03-winter-festival"]);
    // The change is there, isn't saved, can be undone, and holds in the new month too.
    assert_eq!(acts(&w), 1);
    let damage = reads(&w, "thing 1", "int.Damage", 3);
    assert_eq!(damage, Some(toml::Value::Integer(7)));
    w.key_with(Modifiers::COMMAND, Key::Z);
    rest(&mut w);
    assert_eq!(acts(&w), 0);
}

#[test]
fn what_is_changed_in_the_new_update_is_saved_there() {
    let s = Scratch::new();
    let mut w = own(&s);
    press(&mut w, BUTTON);
    w.type_text("Winter").key(Key::Enter);
    rest(&mut w);
    crate::small::at(&mut w, 3, &Page::list("weapon skill = axe"));
    w.click("Damage, row 2").type_text("7").key(Key::Enter);
    rest(&mut w);
    press(&mut w, "Save");
    let pack = s.path().join("mine/patches/2001-03-winter/packs/winter");
    assert!(pack.join("pack.toml").is_file(), "{:?}", w.names());
    let first = s.path().join("mine/patches/2001-02-mine");
    assert!(!first.join("packs").exists());
}

#[test]
fn a_month_before_the_last_is_refused_in_words_and_nothing_is_written() {
    let s = Scratch::new();
    let mut w = own(&s);
    let before = files(&s);
    press(&mut w, BUTTON);
    w.type_text("Early");
    put(&mut w, "Month", "January 2001");
    let why = "The last update is in February 2001. Choose that month or a later one";
    assert!(w.has(why), "{:?}", w.names());
    press(&mut w, "Create Update");
    assert!(w.has(why) && w.has("Create Update"));
    put(&mut w, "Month", "soon");
    assert!(w.has("Type a month and a year, such as August 2003"));
    assert_eq!(files(&s), before);
    // Nobody types there now: it closes at once.
    w.key(Key::Escape);
    rest(&mut w);
    assert!(!w.has("Create Update"), "{:?}", w.names());
    press(&mut w, BUTTON);
    w.type_text("Early");
    put(&mut w, "Month", "dec");
    assert_eq!(w.reads("Month"), Some("December 2001"));
    put(&mut w, "Month", "feb 2001");
    press(&mut w, "Create Update");
    assert_eq!(files(&s).1, ["2001-02-early", "2001-02-mine"]);
}

#[test]
fn without_a_name_nothing_is_made_and_cancel_and_escape_leave_everything_as_it_is() {
    let s = Scratch::new();
    let mut w = own(&s);
    let before = files(&s);
    for cancel in [true, false] {
        press(&mut w, BUTTON);
        w.key(Key::Enter);
        press(&mut w, "Create Update");
        assert!(w.has("Create Update"));
        w.click("Name").type_text("Never");
        if cancel {
            press(&mut w, "Cancel");
        } else {
            // What is typed is let go of first.
            w.key(Key::Escape);
            rest(&mut w);
            assert!(w.has("Create Update"), "{:?}", w.names());
            w.key(Key::Escape);
            rest(&mut w);
        }
        assert!(!w.has("Create Update"), "{:?}", w.names());
        assert_eq!(files(&s), before);
    }
}

#[test]
fn when_it_cant_be_written_the_form_says_why_and_keeps_what_was_typed() {
    let s = Scratch::new();
    let mut w = own(&s);
    let before = files(&s);
    press(&mut w, BUTTON);
    w.type_text("Winter");
    let held = dereth_pack::turns::hold(&s.path().join("mine")).unwrap();
    press(&mut w, "Create Update");
    let busy = "Another window is saving to this world. Try again in a moment.";
    assert!(w.has(busy), "{:?}", w.names());
    assert_eq!(files(&s), before);
    drop(held);
    press(&mut w, "Create Update");
    assert_eq!(files(&s).1, ["2001-02-mine", "2001-03-winter"]);
}

#[test]
fn only_a_world_of_ones_own_gets_updates_here() {
    let s = Scratch::new();
    write(&s);
    let mut w = open(&s);
    assert!(!w.has(BUTTON));
    w.key_with(Modifiers::COMMAND, Key::K)
        .type_text("new update");
    assert!(!w.has("New Update…"), "{:?}", w.names());
    drop(w);
    let s = Scratch::new();
    let mut w = own(&s);
    // Also while a month of the other world is looked at.
    crate::small::at(&mut w, FORGED, &Page::Month);
    assert!(w.has(BUTTON));
    w.key_with(Modifiers::COMMAND, Key::K)
        .type_text("new update");
    w.key(Key::Enter);
    rest(&mut w);
    assert!(w.has("Create Update"), "{:?}", w.names());
}
