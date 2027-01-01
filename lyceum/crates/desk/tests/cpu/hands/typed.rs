//! What was typed is taken, however a person goes on; and what can't be is told.

use egui::{Key, Modifiers};
use lyceum_desk::Page;

use crate::small::{
    acts, at, inside, open, reads, rest, write, Scratch, Window, FORGED, HARVESTED,
};

const CTRL: Modifiers = Modifiers::COMMAND;

/// The axes of the month of the forge in a list, the first of them chosen: the short one.
fn axes(s: &Scratch) -> Window {
    write(s);
    let mut w = open(s);
    at(&mut w, FORGED, &Page::list("weapon skill = axe"));
    w.click("Name, row 2");
    w
}

/// What leads away from what is typed, and where it isn't taken by the way.
fn ways() -> [(Modifiers, Key); 7] {
    [
        (CTRL, Key::T),
        (CTRL, Key::PageDown),
        (CTRL, Key::PageUp),
        (CTRL, Key::Num0),
        (CTRL, Key::N),
        (CTRL, Key::F),
        (CTRL, Key::U),
    ]
}

#[test]
fn a_value_is_taken_where_it_was_typed_when_a_key_leads_elsewhere() {
    let mut wrong = Vec::new();
    for (keys, key) in ways() {
        // Its line in the form, and its cell in the list.
        for name in ["Int: Damage", "Damage, row 2"] {
            let s = Scratch::new();
            let mut w = axes(&s);
            w.click(name).key_with(CTRL, Key::A).type_text("7");
            w.key_with(keys, key);
            rest(&mut w);
            let there = [0, FORGED, HARVESTED].map(|m| reads(&w, "thing 1", "int.Damage", m));
            let there = there.map(|v| v.and_then(|v| v.as_integer()));
            wrong.extend((there != [4, 7, 7].map(Some)).then_some((name, key, there)));
        }
    }
    assert!(wrong.is_empty(), "{wrong:?}");
}

#[test]
fn what_cant_be_taken_is_told_when_the_thing_is_left() {
    let s = Scratch::new();
    let mut w = axes(&s);
    let told = "Couldn't set Int: Damage to “abc”: enter a whole number";
    w.click("Int: Damage").type_text("abc").click("Name, row 1");
    assert!(w.has(told), "{:?}", w.names());
    // A part of an entry stays open with it, and says it there.
    inside(&mut w, FORGED, "thing 3", "talk");
    assert_eq!(acts(&w), 0);
    w.click("Given Short Axe").click("Gift").type_text("nobody");
    w.click("Greeted");
    let told = ["nobody", "there's nothing called nobody"].map(|t| w.has(t));
    assert_eq!(told, [true; 2], "{:?}", w.names());
    assert_eq!(acts(&w), 0);
}
