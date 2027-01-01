//! A thing had earlier than the world has it: what gave it comes too, by one press.

use egui::{Key, Modifiers};
use lyceum_annals::Read;
use lyceum_desk::Page;

use crate::small::{acts, at, list, open, press, rest, write, Scratch, Window, FORGE, FORGED};

/// From the forge on the smith sells the broad axe, and one lies in a field of its own.
fn sold(s: &Scratch) {
    let rows = format!(
        "{FORGE}[[thing]]\nclass = 3\nwares = [{{ class = 1, many = 5 }}, {{ class = 2, many = 1 }}, \
         {{ class = 4, many = 2 }}]\n[[spot]]\nguid = 2\ncell = 0x00020001\nclass = 4\n"
    );
    s.put("small/patches/2001-01-forge/packs/own/rows.toml", &rows);
}

/// The broad axe in the form, in the month before the forge.
fn axe(s: &Scratch) -> Window {
    write(s);
    sold(s);
    let mut w = open(s);
    at(&mut w, 0, &Page::list("is:later Broad Axe"));
    let room = w.app_mut().room_mut().expect("the world is open");
    let item = room.picture().view().item("thing 4").expect("the axe");
    room.choose(item);
    rest(&mut w);
    w
}

fn there(w: &Window, item: &str) -> [bool; 3] {
    let room = w.app().room().expect("the world is open");
    let view = room.picture().view();
    let item = view.item(item).expect("a thing");
    [0, 1, 2].map(|at| view.state(item, at).present)
}

const TOLD: &str = "Related content still in January 2001: 1 spot and an entry in Ada the Smith.";

#[test]
fn what_belongs_to_a_thing_is_brought_with_it() {
    let s = Scratch::new();
    let mut w = axe(&s);
    // Not before it is brought.
    assert!(!w.has(TOLD) && !w.has("Move Related Content Too"));
    press(&mut w, "Move to This Month");
    assert!(w.has(TOLD), "{:?}", w.names());
    assert_eq!(there(&w, "spot 0x0002"), [false, true, true]);
    press(&mut w, "Move Related Content Too");
    assert_eq!(there(&w, "spot 0x0002"), [true; 3]);
    assert_eq!(list(&w, "wares", 0), "[1,many=5,2,many=1,4,many=2]");
    // It is one change with the axe's, and there is nothing more to offer.
    assert_eq!(acts(&w), 1);
    assert!(!w.has("Move Related Content Too"));
    // One step back is all that came with it, the next the axe itself.
    w.key_with(Modifiers::COMMAND, Key::Z);
    rest(&mut w);
    assert_eq!(there(&w, "spot 0x0002"), [false, true, true]);
    assert!(there(&w, "thing 4")[0]);
    assert!(w.has(TOLD));
    w.key_with(Modifiers::COMMAND, Key::Z);
    rest(&mut w);
    assert!(!there(&w, "thing 4")[0]);
}

#[test]
fn what_belongs_to_a_thing_is_looked_at_first() {
    let s = Scratch::new();
    let mut w = axe(&s);
    press(&mut w, "Move to This Month");
    press(&mut w, "View Related Content");
    assert!(w.has("Related to Broad Axe"), "{:?}", w.names());
    assert!(
        w.has("Ada the Smith") && w.has("Broad Axe in 0002"),
        "{:?}",
        w.names()
    );
    // Not while the axe itself isn't here.
    w.key_with(Modifiers::COMMAND, Key::Z);
    rest(&mut w);
    assert!(!there(&w, "thing 4")[0] && !w.has("Move Related Content Too"));
    w.key_with(Modifiers::COMMAND, Key::Y);
    rest(&mut w);
    // It is brought from there as it is from the axe's form.
    assert_eq!(there(&w, "spot 0x0002"), [false, true, true]);
    press(&mut w, "Move Related Content Too");
    assert_eq!(there(&w, "spot 0x0002"), [true; 3]);
    assert_eq!(list(&w, "wares", 0), "[1,many=5,2,many=1,4,many=2]");
    assert_eq!(acts(&w), 1);
    assert!(!w.has("Move Related Content Too"));
    // In its own month it has everything.
    at(&mut w, FORGED, &Page::list("Broad Axe"));
    assert!(!w.has("Move Related Content Too"));
}
