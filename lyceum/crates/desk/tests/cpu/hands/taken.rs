//! What is chosen when something is taken out: rows, or a cell; one thing, or several.

use egui::{Key, Modifiers};
use lyceum_desk::Page;

use crate::small::{at, inside, list, open, reads, rest, write, Scratch, Window, FORGED};

const CTRL: Modifiers = Modifiers::COMMAND;
const SHIFT: Modifiers = Modifiers::SHIFT;

/// The smith's wares in the month of the forge.
fn wares(s: &Scratch) -> Window {
    write(s);
    let mut w = open(s);
    inside(&mut w, FORGED, "thing 3", "wares");
    w
}

/// The two axes of the month of the forge, in a list.
fn axes(s: &Scratch) -> Window {
    write(s);
    let mut w = open(s);
    at(&mut w, FORGED, &Page::list("weapon skill = axe"));
    w
}

/// Which of the axes the month of the forge has.
fn there(w: &Window) -> [bool; 2] {
    ["thing 1", "thing 4"].map(|t| reads(w, t, "string.Name", FORGED).is_some())
}

#[test]
fn delete_takes_chosen_wares_out_and_empties_one_cell() {
    let s = Scratch::new();
    let mut w = wares(&s);
    let all = "[1,many=5,2,many=1]";
    for whole in [false, true] {
        w.click("Class, row 1");
        if whole {
            w.key_with(SHIFT, Key::Space);
        }
        w.key_with(SHIFT, Key::ArrowDown).key(Key::Delete);
        rest(&mut w);
        assert_eq!(list(&w, "wares", FORGED), "", "{whole}");
        w.key_with(CTRL, Key::Z);
        rest(&mut w);
        assert_eq!(list(&w, "wares", FORGED), all, "{whole}");
    }
    w.click("Class, row 1").key(Key::Delete);
    rest(&mut w);
    assert_eq!(list(&w, "wares", FORGED), "[many=5,2,many=1]");
    w.key_with(CTRL, Key::Z);
    rest(&mut w);
    assert_eq!(list(&w, "wares", FORGED), all);
}

#[test]
fn delete_takes_chosen_things_out_and_empties_one_cell() {
    let s = Scratch::new();
    let mut w = axes(&s);
    for whole in [false, true] {
        w.click("Name, row 1");
        if whole {
            w.key_with(SHIFT, Key::Space);
        }
        w.key_with(SHIFT, Key::ArrowDown).key(Key::Delete);
        rest(&mut w);
        assert_eq!(there(&w), [false; 2], "{whole}");
        w.key_with(CTRL, Key::Z);
        rest(&mut w);
        assert_eq!(there(&w), [true; 2], "{whole}");
    }
    w.click("Damage, row 2").key(Key::Delete);
    rest(&mut w);
    assert_eq!(reads(&w, "thing 1", "int.Damage", FORGED), None);
    assert_eq!(there(&w), [true; 2]);
}

#[test]
fn a_command_is_for_all_that_is_chosen_where_the_keys_are() {
    let s = Scratch::new();
    let mut w = axes(&s);
    w.click("Name, row 1").key_with(SHIFT, Key::ArrowDown);
    w.key_with(CTRL, Key::K).type_text("selected entries from");
    assert!(w.has("Remove 2 Selected Entries from This Month Onward"));
    w.key(Key::Escape).key_with(CTRL, Key::Delete);
    rest(&mut w);
    assert_eq!(there(&w), [false; 2]);
    w.key_with(CTRL, Key::Z);
    rest(&mut w);
    // From the form it is for the thing that is read there.
    w.click("Name, row 1").key_with(SHIFT, Key::ArrowDown);
    w.click("Int: Damage").key_with(CTRL, Key::K);
    w.type_text("remove selection from").key(Key::Enter);
    rest(&mut w);
    assert_eq!(there(&w).iter().filter(|t| **t).count(), 1);
}
