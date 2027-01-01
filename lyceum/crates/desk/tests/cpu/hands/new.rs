//! What is typed after a thing is made is for the new thing.

use egui::{Key, Modifiers};
use lyceum_annals::Read;
use lyceum_desk::{Making, Page};

use crate::small::{at, open, press, reads, rest, write, Scratch, Window, FORGED};

/// What `item` is called in the month of the forge.
fn name(w: &Window, item: &str) -> String {
    let name = reads(w, item, "string.Name", FORGED);
    name.map_or_else(String::new, |v| v.as_str().unwrap_or_default().to_owned())
}

/// The thing the form shows, by its own name.
fn shown(w: &Window) -> String {
    let room = w.app().room().expect("the world is open");
    let view = room.picture().view();
    room.thing()
        .map_or_else(String::new, |i| view.item_name(i).to_owned())
}

/// The one thing that was made, by its own name.
fn made(w: &Window) -> String {
    let room = w.app().room().expect("the world is open");
    let view = room.picture().view();
    let all = view.draft.items().into_iter();
    let mut all = all.map(|i| view.item_name(i).to_owned());
    let own = ["thing 1", "thing 2", "thing 3", "thing 4"];
    all.find(|n| !own.contains(&n.as_str()))
        .expect("a new thing")
}

const ANOTHER: Modifiers = Modifiers::COMMAND.plus(Modifiers::SHIFT);

#[test]
fn a_name_typed_at_once_is_the_copys_and_not_the_originals() {
    // Whether the question finds the copy or not.
    for text in ["type = blade", "\"thing 1\"", "1"] {
        let s = Scratch::new();
        write(&s);
        let mut w = open(&s);
        at(&mut w, FORGED, &Page::list(text));
        w.click("Name, row 1").key(Key::Home);
        while shown(&w) != "thing 1" {
            w.key(Key::ArrowDown);
        }
        w.key_with(ANOTHER, Key::D);
        w.type_text("Curved Axe").key(Key::Enter);
        rest(&mut w);
        let new = made(&w);
        assert_eq!(name(&w, "thing 1"), "Short Axe", "{text}");
        assert_eq!(name(&w, &new), "Curved Axe", "{text}");
        assert_eq!(shown(&w), new, "{text}");
        // Back in the list the cursor is on the new one, and what is typed is still its.
        w.key(Key::Escape).type_text("Bent Axe").key(Key::Enter);
        rest(&mut w);
        assert_eq!(name(&w, "thing 1"), "Short Axe", "{text}");
        assert_eq!(name(&w, &new), "Bent Axe", "{text}");
    }
}

#[test]
fn what_is_typed_while_the_copy_is_made_waits_for_it() {
    let s = Scratch::new();
    write(&s);
    let mut w = open(&s);
    at(&mut w, FORGED, &Page::list("weapon skill = axe"));
    w.click("Name, row 2");
    assert_eq!(shown(&w), "thing 1");
    w.busy(|w| {
        w.key_with(ANOTHER, Key::D)
            .type_text("Curved Axe")
            .key(Key::Enter);
    });
    rest(&mut w);
    assert_eq!(name(&w, "thing 1"), "Short Axe");
    assert_eq!(name(&w, &made(&w)), "Curved Axe");
}

#[test]
fn what_was_made_on_the_page_for_it_is_gone_on_with() {
    let s = Scratch::new();
    write(&s);
    let mut w = open(&s);
    at(&mut w, FORGED, &Page::list("weapon skill = axe"));
    w.click("Name, row 2");
    w.key_with(Modifiers::COMMAND, Key::N);
    rest(&mut w);
    press(&mut w, "Start from scratch");
    w.click("Type").type_text("Blade").key(Key::Enter);
    w.click("String: Name").type_text("Axe").key(Key::Enter);
    rest(&mut w);
    w.click("Create");
    rest(&mut w);
    let new = made(&w);
    assert_eq!(shown(&w), new);
    w.type_text("Late Axe").key(Key::Enter);
    rest(&mut w);
    assert_eq!(name(&w, &new), "Late Axe");
    // One that goes by its name is asked for that at once.
    let room = w.app().room().expect("the world is open");
    let saying = room.world().annals.schema.kind("saying");
    let page = Page::Make(Making {
        kind: saying,
        like: None,
    });
    at(&mut w, FORGED, &page);
    w.type_text("Old Friend").key(Key::Enter);
    rest(&mut w);
    let asks = |n: &String| n.ends_with("needs a value");
    assert!(!w.names().iter().any(asks), "{:?}", w.names());
}
