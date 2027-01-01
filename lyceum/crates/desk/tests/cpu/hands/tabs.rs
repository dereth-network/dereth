//! One rule for the whole window: keys go where the person went last by hand.

use egui::{Key, Modifiers};
use lyceum_annals::Read;
use lyceum_desk::Page;

use crate::small::{acts, at, open, rest, write, Scratch, Window, FORGED};

/// The thing the form shows, by its own name.
fn shown(w: &Window) -> String {
    let room = w.app().room().expect("the world is open");
    let view = room.picture().view();
    room.thing()
        .map_or_else(String::new, |i| view.item_name(i).to_owned())
}

fn page(w: &Window) -> Page {
    w.app().room().expect("the world is open").page()
}

#[test]
fn a_new_tab_takes_what_is_typed_however_it_was_opened() {
    let s = Scratch::new();
    write(&s);
    for plus in [true, false] {
        let mut w = open(&s);
        at(&mut w, FORGED, &Page::list("weapon skill = axe"));
        w.click("Name, row 1");
        assert_eq!(shown(&w), "thing 4");
        match plus {
            true => w.click("New Tab"),
            false => w.key_with(Modifiers::COMMAND, Key::T),
        };
        assert_eq!(shown(&w), "", "a new tab has nothing chosen");
        w.type_text("sword").key(Key::Enter);
        rest(&mut w);
        assert_eq!(page(&w), Page::list("sword"));
        assert_eq!(shown(&w), "thing 2");
        assert_eq!(acts(&w), 0, "nothing was typed into the other list");
        // Each tab has its own thing, and the keys go to the one that is turned to.
        w.key_with(Modifiers::COMMAND, Key::Tab);
        rest(&mut w);
        assert_eq!(page(&w), Page::list("weapon skill = axe"));
        assert_eq!(shown(&w), "thing 4");
        w.key(Key::ArrowDown);
        rest(&mut w);
        assert_eq!(shown(&w), "thing 1");
        w.key_with(Modifiers::COMMAND, Key::W);
        rest(&mut w);
        assert_eq!(shown(&w), "thing 2");
        w.key_with(Modifiers::COMMAND, Key::W);
    }
}

#[test]
fn enter_in_the_box_gives_the_keys_to_the_page_that_answers() {
    let s = Scratch::new();
    write(&s);
    let mut w = open(&s);
    // From a page that is no list, and from a map.
    for from in [Page::Month, Page::Changes, Page::list("")] {
        at(&mut w, FORGED, &from);
        w.key_with(Modifiers::COMMAND, Key::F);
        w.type_text("axe").key(Key::Enter);
        rest(&mut w);
        assert_eq!(page(&w), Page::list("axe"), "{from:?}");
        assert_eq!(shown(&w), "thing 4", "{from:?}");
        w.key(Key::ArrowDown);
        rest(&mut w);
        assert_eq!(shown(&w), "thing 1", "{from:?}");
    }
}

#[test]
fn going_back_shows_the_thing_that_was_looked_at_there() {
    let s = Scratch::new();
    write(&s);
    let mut w = open(&s);
    at(&mut w, FORGED, &Page::list("weapon skill = axe"));
    w.click("Name, row 2");
    assert_eq!(shown(&w), "thing 1");
    w.key_with(Modifiers::COMMAND, Key::U);
    rest(&mut w);
    // What uses it has the keys, and its first is chosen.
    assert_eq!(shown(&w), "thing 3");
    w.key_with(Modifiers::ALT, Key::ArrowLeft);
    rest(&mut w);
    assert_eq!(shown(&w), "thing 1");
    w.key(Key::ArrowUp);
    rest(&mut w);
    assert_eq!(shown(&w), "thing 4");
}

#[test]
fn the_form_shows_what_is_chosen_on_any_page_the_keys_lead_to() {
    let s = Scratch::new();
    write(&s);
    let mut w = open(&s);
    at(&mut w, FORGED, &Page::list("weapon skill = axe"));
    w.key(Key::F4).type_text("Wide Axe").key(Key::Enter);
    rest(&mut w);
    // Another is looked at, and the changes are gone to.
    w.key(Key::F4).key(Key::ArrowDown);
    rest(&mut w);
    assert_eq!(shown(&w), "thing 1");
    w.key_with(Modifiers::COMMAND | Modifiers::SHIFT, Key::Y);
    rest(&mut w);
    assert_eq!((page(&w), shown(&w).as_str()), (Page::Changes, "thing 4"));
}

#[test]
fn a_press_on_where_to_go_leaves_them_there_and_enter_leads_into_the_page() {
    let s = Scratch::new();
    write(&s);
    let mut w = open(&s);
    at(&mut w, FORGED, &Page::list("weapon skill = axe"));
    w.click("Name, row 1").click("   Smiths");
    rest(&mut w);
    assert_eq!(page(&w), Page::list("kind:thing type = \"Smith\""));
    // Letters mean nothing there, and rename nobody on the page that was opened.
    w.type_text("Oops").key(Key::Enter);
    rest(&mut w);
    assert_eq!((acts(&w), shown(&w).as_str()), (0, "thing 3"));
    // Now they are the page's.
    w.type_text("Bea").key(Key::Enter);
    rest(&mut w);
    assert_eq!(acts(&w), 1);
}

#[test]
fn escape_in_the_form_leads_back_to_the_row() {
    let s = Scratch::new();
    write(&s);
    let mut w = open(&s);
    at(&mut w, FORGED, &Page::list("weapon skill = axe"));
    w.click("Name, row 2").click("Int: Damage");
    w.key(Key::Escape).key(Key::ArrowUp);
    rest(&mut w);
    assert_eq!(shown(&w), "thing 4");
    // Out of the list too they stay with the page, where letters mean nothing, until an arrow.
    w.key(Key::Escape).type_text("Oops").key(Key::Enter);
    rest(&mut w);
    assert_eq!(acts(&w), 0);
    w.key(Key::Escape).key(Key::ArrowDown).key(Key::ArrowDown);
    rest(&mut w);
    assert_eq!((acts(&w), shown(&w).as_str()), (0, "thing 1"));
}
