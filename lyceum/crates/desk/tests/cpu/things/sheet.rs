//! A list inside a thing as a sheet: an entry a row, a part a column.

use egui::{Key, Modifiers};

use crate::small::{
    inside, list, open, press, reads, rest, write, Scratch, Window, FORGED, HARVESTED,
};

const CTRL: Modifiers = Modifiers::COMMAND;
const ALT: Modifiers = Modifiers::ALT;
const SHIFT: Modifiers = Modifiers::SHIFT;

/// The window with the smith's wares, in the month at `month`.
fn wares(s: &Scratch, month: usize) -> Window {
    write(s);
    let mut w = open(s);
    inside(&mut w, month, "thing 3", "wares");
    w
}

/// Chooses the row the cursor is in.
fn whole(w: &mut Window) {
    w.key_with(SHIFT, Key::Space);
}

#[test]
fn parts_are_typed_down_a_column_and_new_entries_at_the_end() {
    let s = Scratch::new();
    let mut w = wares(&s, FORGED);
    w.click("Many, row 1");
    for many in ["12", "3"] {
        w.type_text(many).key(Key::Enter);
    }
    rest(&mut w);
    assert_eq!(list(&w, "wares", FORGED), "[1,many=12,2,many=3]");
    assert_eq!(list(&w, "wares", FORGED - 1), "[1,many=5,2,many=1]");
    // How many of what comes after what.
    w.type_text("4").key(Key::Enter);
    rest(&mut w);
    assert!(
        w.has("a new row must start with its class"),
        "{:?}",
        w.names()
    );
    w.key(Key::Escape).click("Class, row 3");
    // One after the other, whether the first is there by then or not.
    w.type_text("broa").key(Key::Tab);
    w.type_text("7").key(Key::Enter);
    w.type_text("sho").key(Key::Enter);
    rest(&mut w);
    let now = "[1,many=12,2,many=3,4,many=7,1]";
    assert_eq!(list(&w, "wares", FORGED), now);
}

#[test]
fn rows_are_taken_out_put_back_doubled_and_moved() {
    let s = Scratch::new();
    let mut w = wares(&s, HARVESTED);
    // The page that is opened has the keyboard.
    w.key(Key::ArrowDown).key(Key::ArrowUp);
    whole(&mut w);
    w.key(Key::Delete);
    rest(&mut w);
    assert_eq!(list(&w, "wares", HARVESTED), "[2,many=1]");
    press(&mut w, "1 removed");
    press(&mut w, "Restore Short Axe");
    assert_eq!(list(&w, "wares", HARVESTED), "[1,many=5,2,many=1]");
    assert!(!w.has("1 removed"));
    // It is chosen again.
    w.key_with(CTRL, Key::D);
    rest(&mut w);
    assert_eq!(list(&w, "wares", HARVESTED), "[1,many=5,1,many=5,2,many=1]");
    w.key_with(ALT, Key::ArrowDown);
    rest(&mut w);
    w.key(Key::Delete);
    rest(&mut w);
    assert_eq!(list(&w, "wares", HARVESTED), "[1,many=5,2,many=1]");
}

#[test]
fn a_block_of_a_spreadsheet_is_pasted_over_rows_and_past_them() {
    let s = Scratch::new();
    let mut w = wares(&s, FORGED);
    w.click("Class, row 2");
    w.paste("Short Axe\t9\nLong Sword\t8\nBroad Axe\tmany\nBread\t1\n");
    rest(&mut w);
    let now = "[1,many=5,1,many=9,2,many=8,4]";
    assert_eq!(list(&w, "wares", FORGED), now);
    let why = "2 values couldn't be set";
    assert!(w.names().iter().any(|n| n.contains(why)), "{:?}", w.names());
    // It was one act.
    w.key_with(CTRL, Key::Z);
    rest(&mut w);
    assert_eq!(list(&w, "wares", FORGED), "[1,many=5,2,many=1]");
}

#[test]
fn whole_entries_go_from_one_list_into_another() {
    let s = Scratch::new();
    let mut w = wares(&s, FORGED);
    w.click("Class, row 1");
    whole(&mut w);
    w.key_with(CTRL, Key::C);
    let copied = w.copied().to_owned();
    assert_eq!(copied, "Short Axe (1)\t5");
    // Into the list of one that has none, and after the row the cursor is in.
    inside(&mut w, FORGED, "thing 4", "wares");
    w.paste(&copied);
    rest(&mut w);
    let of = |w: &Window, item: &str| reads(w, item, "wares", FORGED).unwrap().to_string();
    assert_eq!(of(&w, "thing 4"), "[{ class = 1, many = 5 }]");
    w.paste("wares = [{ class = 2 }, { class = 3 }]");
    rest(&mut w);
    let now = "[{ class = 1, many = 5 }, { class = 2 }, { class = 3 }]";
    assert_eq!(of(&w, "thing 4"), now);
    w.paste("[{ deed = \"Say\" }]");
    rest(&mut w);
    assert_eq!(of(&w, "thing 4"), now);
    assert!(w.has("There's no field called deed"), "{:?}", w.names());
}

#[test]
fn a_changed_row_is_put_back_from_its_menu_and_an_emptied_one_is_gone() {
    let s = Scratch::new();
    let mut w = wares(&s, HARVESTED);
    w.click("Many, row 2").type_text("3").key(Key::Enter);
    rest(&mut w);
    assert_eq!(list(&w, "wares", HARVESTED), "[1,many=5,2,many=3]");
    w.right_click("Many, row 2");
    press(&mut w, "Revert");
    assert_eq!(list(&w, "wares", HARVESTED), "[1,many=5,2,many=1]");
    // One that nothing is left of is none.
    w.click("Many, row 2").key(Key::Delete);
    rest(&mut w);
    assert_eq!(list(&w, "wares", HARVESTED), "[1,many=5,2]");
    w.click("Class, row 2").key(Key::Delete);
    rest(&mut w);
    assert_eq!(list(&w, "wares", HARVESTED), "[1,many=5]");
}

#[test]
fn the_wares_of_a_thing_that_is_gone_are_only_looked_at() {
    let s = Scratch::new();
    let mut w = wares(&s, FORGED);
    press(&mut w, "Ada the Smith");
    w.key_with(CTRL, Key::Delete);
    rest(&mut w);
    let room = w.app_mut().room_mut().expect("the world is open");
    room.go_to(HARVESTED);
    rest(&mut w);
    let (many, before) = ("Many, row 1", list(&w, "wares", FORGED - 1));
    if w.has(many) {
        w.click(many).type_text("3").key(Key::Enter);
        w.paste("[{ class = 2 }]");
        rest(&mut w);
    }
    assert_eq!(list(&w, "wares", FORGED - 1), before);
    assert_eq!(list(&w, "wares", HARVESTED), "");
}
