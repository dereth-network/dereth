//! A day's work without the mouse: every part of the window, every field and every menu has a key.

use egui::accesskit::Role;
use egui::{Key, Modifiers};
use lyceum_annals::Read;
use lyceum_desk::Page;
use lyceum_window::At;
use toml::Value;

use crate::small::{acts, asks, at, open, reads, rest, write, Scratch, Window, FORGED};

const CTRL: Modifiers = Modifiers::COMMAND;
const SHIFT: Modifiers = Modifiers::SHIFT;

/// The axes of the forge, with the cursor on the first of them: the broad one.
fn axes(s: &Scratch) -> Window {
    write(s);
    let mut w = open(s);
    at(&mut w, FORGED, &Page::list("weapon skill = axe"));
    assert_eq!(shown(&w), "thing 4");
    w
}

/// The thing the form shows, by its own name.
fn shown(w: &Window) -> String {
    let room = w.app().room().expect("the world is open");
    let view = room.picture().view();
    room.thing()
        .map_or_else(String::new, |i| view.item_name(i).to_owned())
}

/// What the field `field` of `item` reads in the month of the forge, as text.
fn text(w: &Window, item: &str, field: &str) -> Option<String> {
    let v = reads(w, item, field, FORGED)?;
    Some(v.as_str().map_or_else(|| v.to_string(), str::to_owned))
}

#[test]
fn one_key_leads_from_a_list_to_the_form_and_back() {
    let s = Scratch::new();
    let mut w = axes(&s);
    w.key(Key::F4).type_text("Wide Axe").key(Key::Enter);
    rest(&mut w);
    assert_eq!(text(&w, "thing 4", "string.Name").unwrap(), "Wide Axe");
    w.key(Key::F4).key(Key::ArrowDown);
    rest(&mut w);
    assert_eq!(shown(&w), "thing 1");
    // What was typed when it is left is taken, and the form is come back to where it was left.
    w.key(Key::F4).type_text("Curt Axe").key(Key::F4);
    rest(&mut w);
    assert_eq!(text(&w, "thing 1", "string.Name").unwrap(), "Curt Axe");
    w.key(Key::ArrowUp);
    rest(&mut w);
    assert_eq!(shown(&w), "thing 4");
    assert_eq!(acts(&w), 2);
}

#[test]
fn another_leads_to_where_to_go_and_back() {
    let s = Scratch::new();
    let mut w = axes(&s);
    w.key_with(CTRL, Key::B);
    assert!(!w.has("All Changes"));
    w.key_with(SHIFT, Key::F4)
        .key(Key::Home)
        .key(Key::ArrowDown);
    rest(&mut w);
    assert!(w.has("All Changes"), "{:?}", w.names());
    assert_eq!(shown(&w), "thing 4", "the list stayed where it was");
    w.key_with(SHIFT, Key::F4).key(Key::ArrowDown);
    rest(&mut w);
    assert_eq!(shown(&w), "thing 1");
}

#[test]
fn arrows_dont_lead_out_of_the_part_that_has_the_keys() {
    let s = Scratch::new();
    let mut w = axes(&s);
    // What is offered where nothing is found only goes up and down.
    asks(&mut w, "axe zzz");
    for key in [Key::ArrowRight, Key::ArrowRight, Key::ArrowLeft] {
        w.key(key);
    }
    w.key(Key::Enter);
    rest(&mut w);
    let page = w.app().room().expect("the world is open").page();
    assert_eq!(page, Page::list("axe"));
    // The form's first button has nothing but the page to its left.
    w.key(Key::F4).key_with(SHIFT, Key::Tab);
    for _ in 0..4 {
        w.key(Key::ArrowLeft);
    }
    w.key(Key::F4).key(Key::ArrowDown);
    rest(&mut w);
    assert_eq!(shown(&w), "thing 1");
}

/// What it would do isn't worked out yet when the keys come that do it.
#[test]
fn many_are_changed_with_what_was_typed_to_its_end() {
    let s = Scratch::new();
    let mut w = axes(&s);
    w.key_with(CTRL, Key::R);
    w.busy(|w| {
        w.type_text("damage + 10").key_with(CTRL, Key::Enter);
    });
    rest(&mut w);
    assert_eq!(acts(&w), 1);
    let damage = |item| reads(&w, item, "int.Damage", FORGED);
    assert_eq!(damage("thing 4"), Some(Value::Integer(24)));
}

/// A page may come while the list of commands lies over it: a press can be on its way when the page
/// before is still being made.
#[test]
fn a_page_that_comes_under_the_commands_leaves_them_the_keys() {
    let s = Scratch::new();
    let mut w = axes(&s);
    w.click("Commands");
    let room = w.app_mut().room_mut().expect("the world is open");
    room.open(&Page::list("weapon skill = axe damage > 1"));
    // It comes to rest: nothing asks for one picture after the other.
    w.wake();
    rest(&mut w);
    w.type_text("era features").key(Key::Enter);
    rest(&mut w);
    let page = |w: &Window| w.app().room().expect("the world is open").page();
    assert!(matches!(page(&w), Page::Game(_)), "{:?}", page(&w));
    // And one that is there when they are closed gets them then.
    w.click("Commands");
    let room = w.app_mut().room_mut().expect("the world is open");
    room.open(&Page::list("weapon skill = axe"));
    w.wake();
    w.key(Key::Escape);
    rest(&mut w);
    assert_eq!(page(&w), Page::list("weapon skill = axe"));
    w.key(Key::Home).key(Key::ArrowDown);
    rest(&mut w);
    assert_eq!(shown(&w), "thing 1");
}

/// Tab comes to a page's main button also while it waits for something: the next one is another's.
#[test]
fn a_change_is_sent_without_the_mouse() {
    let s = Scratch::new();
    let mut w = axes(&s);
    w.key(Key::F4).type_text("Wide Axe").key(Key::Enter);
    w.key_with(CTRL | SHIFT, Key::S);
    rest(&mut w);
    w.key(Key::Tab).type_text("A wide axe").key(Key::Tab);
    w.type_text("It was too broad.");
    for _ in 0..5 {
        w.key(Key::Tab);
    }
    w.key(Key::Enter);
    rest(&mut w);
    assert_eq!(w.focused(), Some("Save Change File"));
    let kept = "Saved as a draft.";
    assert!(!w.has(kept) && w.has("Save Draft"));
    // Before it is what it waits for.
    w.key_with(SHIFT, Key::Tab).key(Key::Space);
    w.key(Key::Tab).key(Key::Enter);
    rest(&mut w);
    assert!(
        w.has("Saved to your computer, ready to send."),
        "{:?}",
        w.names()
    );
}

#[test]
fn a_question_is_typed_over_the_one_before() {
    let s = Scratch::new();
    let mut w = axes(&s);
    // From the page, a second time, and while it is typed.
    for (words, then) in [
        ("smith", Key::Enter),
        ("sword", Key::Enter),
        ("smith", Key::End),
        ("axe", Key::End),
    ] {
        w.key_with(CTRL, Key::F).type_text(words).key(then);
        rest(&mut w);
        let page = w.app().room().expect("the world is open").page();
        assert_eq!(page, Page::list(words));
    }
}

#[test]
fn a_field_is_added_by_what_people_call_it() {
    // By what it holds, by another word for it, and by its name.
    for words in ["text", "description", "desc"] {
        let s = Scratch::new();
        let mut w = axes(&s);
        w.key_with(CTRL | SHIFT, Key::F).type_text(words);
        rest(&mut w);
        // A text may have several lines: Enter begins another, leaving it is the end.
        w.key(Key::Enter).type_text("It is sharp.").key(Key::F4);
        rest(&mut w);
        let said = text(&w, "thing 4", "string.LongDesc");
        assert_eq!(said.as_deref(), Some("It is sharp."), "{words}");
        assert_eq!(acts(&w), 1, "{words}");
    }
}

#[test]
fn a_field_it_has_is_gone_to_by_its_name() {
    let s = Scratch::new();
    let mut w = axes(&s);
    w.key_with(CTRL | SHIFT, Key::F).type_text("damage");
    rest(&mut w);
    assert!(
        w.has("Current value: 14"),
        "what it is now: {:?}",
        w.names()
    );
    w.key(Key::Enter).type_text("15").key(Key::Enter);
    rest(&mut w);
    assert_eq!(
        reads(&w, "thing 4", "int.Damage", FORGED),
        Some(Value::Integer(15))
    );
}

#[test]
fn a_yes_or_no_that_was_added_has_the_keys() {
    let s = Scratch::new();
    let mut w = axes(&s);
    w.key_with(CTRL | SHIFT, Key::F).type_text("attackable");
    rest(&mut w);
    w.key(Key::Enter);
    rest(&mut w);
    let is = |w: &Window| reads(w, "thing 4", "bool.Attackable", FORGED);
    assert_eq!(is(&w), Some(Value::Boolean(true)));
    w.key(Key::Space);
    rest(&mut w);
    assert_eq!(is(&w), Some(Value::Boolean(false)));
}

#[test]
fn the_menu_of_the_chosen_thing_comes_by_key_in_a_list_and_in_the_form() {
    let s = Scratch::new();
    let mut w = axes(&s);
    // Its last line takes the thing out: the list has the keys again after it.
    w.key_with(SHIFT, Key::F10);
    assert!(w.has("Copy ID"), "{:?}", w.names());
    w.key(Key::End).key(Key::Enter);
    rest(&mut w);
    assert!(!w.has("Copy ID"));
    assert_eq!(text(&w, "thing 4", "int.Damage"), None);
    w.key_with(CTRL, Key::Z);
    rest(&mut w);
    w.key(Key::ArrowDown);
    rest(&mut w);
    assert_eq!(shown(&w), "thing 1");
    // In the form the line has them again that had them.
    w.key(Key::F4).key_with(SHIFT, Key::F10);
    assert!(w.has("Copy ID"), "{:?}", w.names());
    w.key(Key::Escape).type_text("Curt Axe").key(Key::Enter);
    rest(&mut w);
    assert!(!w.has("Copy ID"));
    assert_eq!(text(&w, "thing 1", "string.Name").unwrap(), "Curt Axe");
}

#[test]
fn the_right_button_opens_the_menu_of_a_thing_on_its_title() {
    let s = Scratch::new();
    let mut w = axes(&s);
    assert_eq!(shown(&w), "thing 4");
    let title = text(&w, "thing 4", "string.Name").expect("it has a name");
    w.right_click(At::role(Role::Label, title));
    assert!(w.has("Copy ID"), "{:?}", w.names());
}

#[test]
fn the_commands_say_their_keys() {
    let s = Scratch::new();
    let mut w = axes(&s);
    for (words, keys) in [
        ("go to field", "Ctrl+Shift+F"),
        ("focus details", "F4"),
        ("focus sidebar", "Shift+F4"),
        ("place on map", "Ctrl+G"),
    ] {
        let keys = if cfg!(target_os = "macos") {
            keys.replace("Ctrl", "Cmd")
        } else {
            keys.to_owned()
        };
        w.key_with(CTRL, Key::K).type_text(words);
        assert!(w.has(&keys), "{words}: {:?}", w.names());
        w.key(Key::Escape);
    }
}

#[test]
fn keys_that_do_nothing_now_say_why_and_what_is_typed_next_goes_nowhere_else() {
    let s = Scratch::new();
    write(&s);
    let mut w = open(&s);
    at(&mut w, FORGED, &Page::Month);
    w.key_with(CTRL | SHIFT, Key::D);
    let why = "Duplicate: nothing selected";
    assert!(w.has(why), "{:?}", w.names());
    // Nor do they do what the same keys without Shift are for: ask the world a question.
    w.key_with(CTRL | SHIFT, Key::F).type_text("zzz");
    let why = "Add or Go to Field…: nothing selected in this month";
    assert!(w.has(why) && !w.has("zzz"), "{:?}", w.names());
}
