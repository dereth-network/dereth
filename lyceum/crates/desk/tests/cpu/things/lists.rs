//! A list of things is asked for in words, and typed into.

use egui::{Key, Modifiers};
use lyceum_desk::Page;

use crate::small::{at, open, reads, rest, write, Scratch, Window, FORGED, HARVESTED};

#[test]
fn what_is_typed_into_a_list_is_changed_in_the_month_being_worked_in() {
    let s = Scratch::new();
    write(&s);
    let mut w = open(&s);
    at(&mut w, FORGED, &Page::list("weapon skill = axe"));
    assert!(w.has("Short Axe") && w.has("Broad Axe") && !w.has("Long Sword"));
    // Its damage is typed over: the months from here on read it, the one before doesn't.
    w.click("Damage, row 2").type_text("7").key(Key::Enter);
    rest(&mut w);
    let damage = |at| reads(&w, "thing 1", "int.Damage", at).and_then(|v| v.as_integer());
    assert_eq!([0, 1, 2, 3].map(damage), [4, 7, 7, 7].map(Some));
}

#[test]
fn what_is_taken_out_is_gone_from_the_month_on() {
    let s = Scratch::new();
    write(&s);
    let mut w = open(&s);
    at(&mut w, HARVESTED, &Page::list("smith"));
    w.click("Name, row 1")
        .key_with(Modifiers::COMMAND, Key::Delete);
    rest(&mut w);
    let there = |w: &_| [0, 1, 2, 3].map(|at| reads(w, "thing 3", "string.Name", at).is_some());
    assert_eq!(there(&w), [true, true, false, false]);
    w.key_with(Modifiers::COMMAND, Key::Z);
    rest(&mut w);
    assert_eq!(there(&w), [true; 4]);
}

#[test]
fn a_question_and_a_value_are_offered_while_they_are_typed() {
    let s = Scratch::new();
    write(&s);
    let mut w = open(&s);
    // The field's name is taken from the offers, then the likeliest of its words.
    w.key_with(Modifiers::COMMAND, Key::F).type_text("weap");
    w.key(Key::ArrowDown).key(Key::Enter);
    w.type_text("a").key(Key::Enter);
    rest(&mut w);
    assert!(w.has("Weapon Skill = Axe"), "{:?}", w.names());
    assert!(
        w.has("Short Axe") && !w.has("Long Sword"),
        "{:?}",
        w.names()
    );
    // The list has the keyboard then; a craft is taken from the offers under its cell.
    at(&mut w, FORGED, &Page::list("weapon skill = axe"));
    w.click("Weapon Skill, row 2")
        .type_text("he")
        .key(Key::Enter);
    rest(&mut w);
    let craft = reads(&w, "thing 1", "int.WeaponSkill", FORGED);
    assert_eq!(craft.and_then(|v| v.as_integer()), Some(3));
}

#[test]
fn how_to_ask_is_shown_by_examples_and_what_leaves_nothing_out_is_told() {
    let s = Scratch::new();
    write(&s);
    let mut w = open(&s);
    w.click("?");
    rest(&mut w);
    let what = "Search syntax: select an example to try it";
    assert!(w.has(what), "{:?}", w.names());
    // The chosen one is asked at once.
    w.type_text("ID is 7").key(Key::Enter);
    rest(&mut w);
    assert!(
        !w.has(what) && w.has("No content named “7”"),
        "{:?}",
        w.names()
    );
    at(&mut w, FORGED, &Page::list("type = blade not sword"));
    let idle = |w: &Window, of: &str| w.has(&format!("This filter has no effect: Not “{of}”"));
    assert!(w.has("Short Axe") && !w.has("Long Sword") && !idle(&w, "sword"));
    at(&mut w, FORGED, &Page::list("type = blade not spear"));
    assert!(w.has("Long Sword") && idle(&w, "spear"), "{:?}", w.names());
}
