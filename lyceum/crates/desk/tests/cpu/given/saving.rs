//! A world of one's own has Save, which puts the changes into it; an official release takes none.

use egui::{Key, Modifiers};
use lyceum_annals::own::MADE_FROM;
use lyceum_annals::repository::RELEASE;
use lyceum_desk::{Desk, Page};

use super::reviewing::{about, came, made, says};
use crate::small::{
    acts, at, damage, open, open_as, opening, press, rest, seven, write, Scratch, Window, FORGED,
};

const SAVE: (Modifiers, Key) = (Modifiers::COMMAND, Key::S);
const ROWS: &str = "small/patches/2001-01-forge/packs/own/rows.toml";

fn rows(s: &Scratch) -> String {
    std::fs::read_to_string(s.path().join(ROWS)).expect("the month's rows")
}

fn page(w: &Window) -> Page {
    w.app().room().expect("the world is open").page()
}

/// The world in `s` as somebody's own copy of a release.
fn own(s: &Scratch) -> Window {
    write(s);
    s.put(&format!("small/{MADE_FROM}"), "version = \"v0.3.0\"\n");
    open(s)
}

/// The same as an official release that was fetched.
fn release(s: &Scratch) {
    write(s);
    let says = "{ \"release\": \"v0.3.0\" }";
    s.put("small/.dereth-fetched.json", says);
}

/// Waits until the world is read again.
fn again(w: &mut Window, changes: usize) {
    w.wait_for("the world to be read again", |d: &Desk| {
        let room = d.room();
        !d.is_waiting() && room.is_some_and(|r| r.picture().work.acts().len() == changes)
    });
    rest(w);
}

fn asks_for(w: &mut Window, command: &str) {
    w.click("Commands").type_text(command).key(Key::Enter);
    rest(w);
}

#[test]
fn save_puts_the_changes_into_a_world_of_ones_own_and_one_goes_on_where_one_was() {
    let s = Scratch::new();
    let mut w = own(&s);
    seven(&mut w);
    let (was, before) = (page(&w), rows(&s));
    // Pressed twice, it is saved once.
    w.key_with(SAVE.0, SAVE.1).key_with(SAVE.0, SAVE.1);
    again(&mut w, 0);
    assert!(rows(&s).contains("int.Damage = 7"), "{}", rows(&s));
    assert_eq!(damage(&w, "thing 1"), [4, 7, 7, 7].map(Some));
    assert_eq!(page(&w), was);
    assert!(says(&w, "Saved. Changed 1 file."), "{:?}", w.names());
    // It can be taken back.
    asks_for(&mut w, "undo last save");
    again(&mut w, 1);
    assert_eq!(rows(&s), before);
    // The button does the same.
    press(&mut w, "Save");
    again(&mut w, 0);
    w.key_with(SAVE.0, SAVE.1);
    rest(&mut w);
    assert!(says(&w, "Save: no changes yet"), "{:?}", w.names());
    assert!(rows(&s).contains("int.Damage = 7"));
}

#[test]
fn what_is_still_being_typed_is_saved_too() {
    let s = Scratch::new();
    let mut w = own(&s);
    seven(&mut w);
    // In the list, and in the details beside it: alone, and with another change.
    for (place, typed) in [
        ("Damage, row 2", "8"),
        ("Int: Damage", "9"),
        ("Int: Damage", "10"),
    ] {
        if typed == "10" {
            w.click("Value, row 1").type_text("56").key(Key::Enter);
            rest(&mut w);
            w.click("Name, row 2");
            rest(&mut w);
        }
        w.click(place).key_with(Modifiers::COMMAND, Key::A);
        w.type_text(typed);
        w.key_with(SAVE.0, SAVE.1);
        let is = format!("int.Damage = {typed}");
        w.wait_for(&format!("{place} to be saved"), |d: &Desk| {
            !d.is_waiting() && rows(&s).contains(&is)
        });
        again(&mut w, 0);
    }
    // With the button too.
    w.click("Int: Damage").type_text("11").click("Save");
    w.wait_for("the button to save", |_: &Desk| {
        rows(&s).contains("int.Damage = 11")
    });
    again(&mut w, 0);
    // What can't be a value isn't let go of.
    w.click("Int: Damage").type_text("abc");
    w.key_with(SAVE.0, SAVE.1);
    rest(&mut w);
    assert!(says(&w, "Not saved: a value you typed"), "{:?}", w.names());
    assert!(w.has("abc"), "{:?}", w.names());
    assert!(rows(&s).contains("int.Damage = 11"));
}

#[test]
fn what_the_server_would_refuse_is_shown_before_it_is_saved() {
    let s = Scratch::new();
    let mut w = own(&s);
    let before = rows(&s);
    // The smith sells it.
    at(&mut w, FORGED, &Page::list("damage = 9"));
    asks_for(&mut w, "delete");
    assert_eq!(acts(&w), 1, "{:?}", w.names());
    w.key_with(SAVE.0, SAVE.1);
    rest(&mut w);
    assert_eq!((acts(&w), page(&w)), (1, Page::Send));
    assert_eq!(rows(&s), before, "nothing was saved");
    assert!(says(&w, "The server can't load the world because of it."));
    press(&mut w, "Save Anyway");
    again(&mut w, 0);
    assert_eq!(damage(&w, "thing 2")[FORGED], None);
}

#[test]
fn an_official_release_takes_no_changes_and_says_what_to_do_instead() {
    let s = Scratch::new();
    release(&s);
    let mut w = open(&s);
    seven(&mut w);
    let before = rows(&s);
    at(&mut w, FORGED, &Page::Send);
    assert!(says(&w, RELEASE), "{:?}", w.names());
    assert!(w.has("Save Change File"));
    for button in ["Merge into World…", "Save", "Save…"] {
        assert!(!w.has(button), "{button}");
    }
    w.key_with(SAVE.0, SAVE.1);
    // The commands say why not.
    for (command, why) in [
        ("merge into world", RELEASE),
        ("import from older", "Open your own world to import into it"),
    ] {
        at(&mut w, FORGED, &Page::Changes);
        assert!(!says(&w, why));
        w.click("Commands").type_text(command);
        rest(&mut w);
        assert!(says(&w, why), "{:?}", w.names());
        w.key(Key::Enter).key(Key::Escape);
        rest(&mut w);
        assert_eq!(page(&w), Page::Changes);
    }
    assert_eq!((acts(&w), rows(&s)), (1, before));
}

#[test]
fn a_review_in_an_official_release_ends_with_the_answer() {
    let s = Scratch::new();
    release(&s);
    let sent = made(
        &s,
        "in January 2001\n\n# Blades\nfor thing 1\nDamage = 7\n",
        about("Blades"),
    );
    let path = came(&s, "blades.world-change.zip", &sent);
    let mut w = open_as(lyceum_desk::Opening {
        file: Some(path),
        ..opening(&s)
    });
    w.resize([1600, 2000], 1.0);
    rest(&mut w);
    press(&mut w, "Accept the Rest");
    at(&mut w, FORGED, &Page::Send);
    assert!(says(&w, RELEASE), "{:?}", w.names());
    assert!(!w.has("Merge into World…"));
}
