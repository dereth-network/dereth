//! What a creature's row has as tables a person reads and types as one number: in its form and in a
//! list.

use egui::Key;
use lyceum_desk::Page;

use crate::small::{acts, alive, at, open, put, reads, rest, write, Scratch, Window, FORGED};

/// Ada the Smith in the form.
fn ada(s: &Scratch) -> Window {
    write(s);
    alive(s);
    let mut w = open(s);
    at(&mut w, FORGED, &Page::list("type = smith"));
    let room = w.app().room().expect("the world is open");
    assert!(room.picture().view().item("thing 3").is_some());
    w.click("Ada the Smith");
    rest(&mut w);
    w
}

fn wrote(w: &Window, field: &str) -> String {
    reads(w, "thing 3", field, FORGED).map_or_else(String::new, |v| v.to_string())
}

#[test]
fn life_and_might_are_typed_as_one_number() {
    let s = Scratch::new();
    let mut w = ada(&s);
    // What it was before hangs on how tough she was then: five of her own and half of fifty.
    assert!(w.has("50") && w.has("was 30"), "{:?}", w.names());
    put(&mut w, "Might", "80");
    assert_eq!(wrote(&w, "trait.Might"), "{ own = 80 }");
    put(&mut w, "Life", "150");
    assert_eq!(wrote(&w, "pool.MostLife"), "{ now = 150, own = 115 }");
    // As it reads already is no change.
    let before = acts(&w);
    put(&mut w, "Life", "150");
    assert_eq!(acts(&w), before);
    // Less than what makes her tough gives her can't be.
    w.click("Life")
        .key_with(egui::Modifiers::COMMAND, Key::A)
        .type_text("34")
        .key(Key::Enter);
    rest(&mut w);
    let least = "must be at least 35, which its Grit already gives";
    assert!(
        w.names().iter().any(|n| n.contains(least)),
        "{:?}",
        w.names()
    );
    w.key(Key::Escape);
    rest(&mut w);
    assert_eq!(wrote(&w, "pool.MostLife"), "{ now = 150, own = 115 }");
    // Tougher, she has more of it.
    put(&mut w, "Grit", "90");
    assert!(w.has("160"), "{:?}", w.names());
}

#[test]
fn a_list_asks_for_and_takes_the_number() {
    let s = Scratch::new();
    write(&s);
    alive(&s);
    let mut w = open(&s);
    at(&mut w, FORGED, &Page::list("Life > 50"));
    assert!(!w.has("Life, row 1"), "{:?}", w.names());
    at(&mut w, FORGED, &Page::list("Life > 40"));
    w.click("Life, row 1").type_text("90").key(Key::Enter);
    rest(&mut w);
    assert_eq!(wrote(&w, "pool.MostLife"), "{ now = 90, own = 55 }");
    assert!(w.has("90"), "{:?}", w.names());
}
