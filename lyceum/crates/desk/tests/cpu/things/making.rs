//! New things, by themselves and like others.

use egui::{Key, Modifiers};
use lyceum_annals::Read;
use lyceum_desk::{Making, Page};

use crate::small::{
    acts, at, got, inside, on_file, open, open_as, opening_named, opening_seen, press, reads, rest,
    write, Scratch, Window, FORGED, HARVESTED,
};

fn kind(w: &Window, name: &str) -> Option<u8> {
    let room = w.app().room().expect("the world is open");
    let view = room.picture().view();
    view.annals.schema.kind(name)
}

fn text(v: &str) -> Option<toml::Value> {
    Some(v.into())
}

#[test]
fn a_thing_with_a_name_is_made_from_nothing_and_another_like_it() {
    let s = Scratch::new();
    write(&s);
    let mut w = open(&s);
    let saying = kind(&w, "saying");
    let page = Page::Make(Making {
        kind: saying,
        like: None,
    });
    at(&mut w, FORGED, &page);
    // Nothing is made of nothing.
    w.click("Create");
    rest(&mut w);
    assert_eq!(acts(&w), 0);
    w.click("Name").type_text("Old Friend").key(Key::Enter);
    rest(&mut w);
    w.click("Create");
    rest(&mut w);
    assert_eq!(acts(&w), 1);
    // It keeps its capitals, though it goes by its name without them.
    let name = |w: &Window, item: &str, at| reads(w, item, "name", at);
    assert_eq!(name(&w, "saying old friend", FORGED), text("Old Friend"));
    assert_eq!(name(&w, "saying old friend", HARVESTED), text("Old Friend"));
    assert_eq!(name(&w, "saying old friend", 0), None);
    // Another like it is asked for its name, and can't have the same.
    w.key_with(Modifiers::COMMAND | Modifiers::SHIFT, Key::D);
    rest(&mut w);
    assert!(w.has("Duplicate Old Friend"));
    // The form at the right has a name too: the thing just made.
    let left = |w: &Window| {
        let all = w.all("Name").into_iter().map(|r| r.center());
        let left = all.min_by(|a, b| a.x.total_cmp(&b.x));
        left.expect("a field for the name")
    };
    w.click(left(&w)).type_text("OLD friend").key(Key::Enter);
    rest(&mut w);
    assert!(w.has("Old Friend already has this ID"));
    w.click(left(&w))
        .key_with(Modifiers::COMMAND, Key::A)
        .type_text("New Friend")
        .key(Key::Enter);
    rest(&mut w);
    w.click("Create");
    rest(&mut w);
    assert_eq!(name(&w, "saying new friend", FORGED), text("New Friend"));
}

#[test]
fn a_name_that_is_still_being_typed_is_enough_for_the_button() {
    let s = Scratch::new();
    write(&s);
    let mut w = open(&s);
    let saying = kind(&w, "saying");
    let page = Page::Make(Making {
        kind: saying,
        like: None,
    });
    at(&mut w, FORGED, &page);
    w.click("Name").type_text("Old Friend");
    rest(&mut w);
    let asks = |n: &String| n.ends_with("needs a value");
    assert!(!w.names().iter().any(asks), "{:?}", w.names());
    w.click("Create");
    rest(&mut w);
    assert_eq!(acts(&w), 1);
    let made = reads(&w, "saying old friend", "name", FORGED);
    assert_eq!(made, text("Old Friend"));
}

#[test]
fn a_new_thing_is_kept_past_the_world_on_file_by_one_press() {
    let s = Scratch::new();
    write(&s);
    on_file(&s);
    got(&s);
    let mut w = open(&s);
    let saying = kind(&w, "saying");
    let page = Page::Make(Making {
        kind: saying,
        like: None,
    });
    at(&mut w, FORGED, &page);
    w.click("Name").type_text("Old Friend").key(Key::Enter);
    rest(&mut w);
    w.click("Create");
    rest(&mut w);
    let named = |w: &Window| [FORGED, HARVESTED].map(|m| reads(w, "saying old friend", "name", m));
    // The harvest stands on a file that hasn't got it, and nothing gives it yet: no fault.
    assert_eq!(named(&w), [text("Old Friend"), None]);
    let said = |w: &Window, what: &str| w.names().iter().any(|n| n.contains(what));
    assert!(said(&w, "where the reference world doesn't have it"));
    assert!(!said(&w, "This causes a problem"), "{:?}", w.names());
    w.click("Keep in February 2001 Too");
    rest(&mut w);
    assert_eq!(named(&w), [text("Old Friend"), text("Old Friend")]);
    assert_eq!(acts(&w), 1);
    assert!(!said(&w, "Keep in February"));
    // It is a property of the change, which can be taken back on its page.
    at(&mut w, FORGED, &Page::Changes);
    w.click("Keep in reference worlds too");
    rest(&mut w);
    assert_eq!(named(&w), [text("Old Friend"), None]);
    // Its form says so once, not of each of its fields, and keeps it too.
    let until = "Removed in the February 2001 reference world";
    let keep = "Keep in February 2001 Too";
    assert!(w.has(until), "{:?}", w.names());
    assert!(!said(&w, "Until February 2001"));
    // So it does where it is looked at from a month before it comes.
    at(&mut w, 0, &Page::Changes);
    assert!(w.has(until), "{:?}", w.names());
    assert!(!said(&w, "Until February 2001"));
    at(&mut w, FORGED, &Page::Changes);
    w.click(keep);
    rest(&mut w);
    assert_eq!(named(&w), [text("Old Friend"), text("Old Friend")]);
    assert!(acts(&w) == 1 && !w.has(until) && !w.has(keep));
}

#[test]
fn a_new_thing_begins_with_a_number_nothing_has() {
    let s = Scratch::new();
    write(&s);
    let mut w = open(&s);
    at(&mut w, FORGED, &Page::Month);
    w.key_with(Modifiers::COMMAND, Key::N);
    rest(&mut w);
    press(&mut w, "Start from scratch");
    w.click("Type").type_text("Blade").key(Key::Enter);
    w.click("String: Name")
        .type_text("Late Axe")
        .key(Key::Enter);
    rest(&mut w);
    w.click("Create");
    rest(&mut w);
    let room = w.app().room().expect("the world is open");
    let view = room.picture().view();
    let made = view.draft.items();
    let [made] = made[..] else { panic!("{made:?}") };
    let own = view.item_name(made).to_owned();
    assert!(!["thing 1", "thing 2", "thing 3", "thing 4"].contains(&own.as_str()));
    assert_eq!(reads(&w, &own, "string.Name", FORGED), text("Late Axe"));
    assert_eq!(reads(&w, &own, "type", FORGED), text("Blade"));
}

#[test]
fn a_thing_the_changes_made_can_be_looked_at_without_them() {
    let s = Scratch::new();
    write(&s);
    let mut w = open(&s);
    let page = Page::Make(Making {
        kind: kind(&w, "saying"),
        like: None,
    });
    at(&mut w, FORGED, &page);
    w.click("Name").type_text("Old Friend").key(Key::Enter);
    rest(&mut w);
    w.click("Create");
    rest(&mut w);
    let pages = [
        Page::Month,
        Page::list("friend"),
        Page::list("is:new"),
        Page::Changes,
        Page::Send,
    ];
    for page in pages {
        for month in [FORGED, HARVESTED, 0] {
            at(&mut w, month, &page);
            let room = w.app_mut().room_mut().expect("the world is open");
            let new = room.picture().view().item("saying old friend");
            room.choose(new.expect("the new one"));
            rest(&mut w);
            assert!(w.has("Old Friend"), "{page:?}: {:?}", w.names());
            w.hold_key(Key::F6, true);
            rest(&mut w);
            assert!(w.has("Hide Changes"), "{page:?}: {:?}", w.names());
            w.hold_key(Key::F6, false);
            rest(&mut w);
            assert!(w.has("Old Friend"), "{page:?}: {:?}", w.names());
        }
    }
    assert_eq!(acts(&w), 1);
}

#[test]
fn a_new_thing_is_said_to_have_no_model_until_it_has_one() {
    let s = Scratch::new();
    write(&s);
    let mut w = open_as(opening_seen(&s));
    let page = Page::Make(Making {
        kind: kind(&w, "thing"),
        like: None,
    });
    at(&mut w, FORGED, &page);
    press(&mut w, "Start from scratch");
    w.click("String: Name")
        .type_text("Marsh Stalker")
        .key(Key::Enter);
    rest(&mut w);
    press(&mut w, "Create");
    assert_eq!(acts(&w), 1);
    let said = |w: &Window, what: &str| w.names().iter().any(|n| n.contains(what));
    let none = "o model, so it can't appear in the game until its Did: Setup is set";
    // It is what is left to do, not what the change did wrong; so it is after the next change.
    assert!(said(&w, none), "{:?}", w.names());
    assert!(!said(&w, "causes a problem"), "{:?}", w.names());
    let add = |w: &mut Window, field: &str, text: &str| {
        w.click("Add Field").type_text(field).key(Key::Enter);
        w.type_text(text).key(Key::Enter);
        rest(w);
    };
    let room = w.app_mut().room_mut().expect("the world is open");
    room.go_to(HARVESTED);
    rest(&mut w);
    add(&mut w, "Damage", "5");
    assert_eq!(acts(&w), 2);
    assert!(said(&w, none), "{:?}", w.names());
    assert!(!said(&w, "causes a problem"), "{:?}", w.names());
    // The page of what may be wrong has it, of its own kind, until it is mended.
    at(&mut w, FORGED, &Page::Wrong);
    let row = |w: &Window| {
        let its = |n: &String| n.starts_with("Marsh Stalker (") && n.ends_with(')');
        w.names().into_iter().find(its)
    };
    assert!(w.has("No model"), "{:?}", w.names());
    let its = row(&w).unwrap_or_else(|| panic!("{:?}", w.names()));
    press(&mut w, &its);
    add(&mut w, "Setup", "0x02000001");
    press(&mut w, "Refresh");
    assert_eq!(row(&w), None);
}

#[test]
fn a_copy_has_a_name_of_its_own_for_the_game_to_find_it_by() {
    let s = Scratch::new();
    write(&s);
    let mut w = open_as(opening_seen(&s));
    at(&mut w, FORGED, &Page::list("kind:thing"));
    let room = w.app_mut().room_mut().expect("the world is open");
    let axe = room.picture().view().item("thing 1").expect("the axe");
    room.choose(axe);
    rest(&mut w);
    w.key_with(Modifiers::COMMAND | Modifiers::SHIFT, Key::D);
    rest(&mut w);
    let room = w.app().room().expect("the world is open");
    let view = room.picture().view();
    let made = view.draft.items();
    let [made] = made[..] else { panic!("{made:?}") };
    let own = view.item_name(made).to_owned();
    let number = own.strip_prefix("thing ").expect("a number");
    let name = format!("shortaxe-{number}");
    assert_eq!(reads(&w, &own, "string.LongDesc", FORGED), text(&name));
}

#[test]
fn a_new_thing_is_said_to_lack_what_one_of_its_type_needs() {
    let s = Scratch::new();
    write(&s);
    let mut w = open_as(opening_seen(&s));
    let page = Page::Make(Making {
        kind: kind(&w, "thing"),
        like: None,
    });
    at(&mut w, FORGED, &page);
    press(&mut w, "Start from scratch");
    w.click("Type").type_text("Blade").key(Key::Enter);
    w.click("String: Name")
        .type_text("Late Axe")
        .key(Key::Enter);
    rest(&mut w);
    press(&mut w, "Create");
    // In one line with what else is left to do.
    let said = |w: &Window| {
        let all = w.names().into_iter();
        all.filter(|n| n.contains("can't be sold") || n.contains("Can't be sold"))
            .collect::<Vec<_>>()
    };
    let [line] = &said(&w)[..] else {
        panic!("{:?}", w.names())
    };
    let wants = "No model, so it can't appear in the game until its Did: Setup is set. \
                 Can't be sold until its Int: Value is set; breaks until it has a trait.";
    assert!(line.ends_with(wants), "{line}");
    assert!(!line.contains("causes a problem"));
    // That nothing gives it either comes once that is done; the page of problems has it.
    at(&mut w, FORGED, &Page::Wrong);
    assert!(w.has("Unfinished") && w.has("Unused"), "{:?}", w.names());
}

/// The page for a new thing, while `chosen` is looked at.
fn page_for_one(w: &mut Window, chosen: Option<&str>) {
    at(w, FORGED, &Page::Month);
    if let Some(chosen) = chosen {
        let room = w.app_mut().room_mut().expect("the world is open");
        let item = room.picture().view().item(chosen).expect(chosen);
        room.choose(item);
        rest(w);
    }
    w.key_with(Modifiers::COMMAND, Key::N);
    rest(w);
}

/// The only thing the changes made, by its own name.
fn only_made(w: &Window) -> String {
    let room = w.app().room().expect("the world is open");
    let view = room.picture().view();
    let made = view.draft.items();
    let [made] = made[..] else { panic!("{made:?}") };
    view.item_name(made).to_owned()
}

/// Whether the page has `name`, and not only what is told of the thing at its right.
fn asks(w: &Window, name: &str) -> bool {
    const RIGHT: f32 = 1060.0;
    w.all(name).iter().any(|r| r.center().x < RIGHT)
}

#[test]
fn a_new_thing_is_a_copy_of_the_one_that_is_looked_at_unless_another_is_chosen() {
    let s = Scratch::new();
    write(&s);
    let mut w = open_as(opening_seen(&s));
    page_for_one(&mut w, Some("thing 1"));
    // It is filled in.
    assert!(w.has("Copy from") && w.has("Start from scratch"));
    assert!(!w.has("Or start with a copy:"), "{:?}", w.names());
    // The keyboard is in its name, all of which is replaced by what is typed.
    w.type_text("Late Axe").key(Key::Enter);
    rest(&mut w);
    press(&mut w, "Create");
    assert_eq!(acts(&w), 1);
    let own = only_made(&w);
    assert_eq!(reads(&w, &own, "string.Name", FORGED), text("Late Axe"));
    let was = reads(&w, "thing 1", "int.Damage", FORGED);
    assert!(was.is_some());
    assert_eq!(reads(&w, &own, "int.Damage", FORGED), was);
    assert_eq!(reads(&w, &own, "type", FORGED), text("Blade"));
}

#[test]
fn the_one_to_copy_is_found_by_its_name_and_told_by_what_it_is() {
    let s = Scratch::new();
    write(&s);
    let mut w = open_as(opening_seen(&s));
    page_for_one(&mut w, None);
    // Nothing is asked for before that is known, and nothing can be made.
    assert!(!asks(&w, "String: Name") && !asks(&w, "Create"));
    // The keyboard is where it is looked for.
    w.type_text("short");
    rest(&mut w);
    assert!(w.has("Short Axe") && w.has("Blade · 1"), "{:?}", w.names());
    w.key(Key::Enter);
    rest(&mut w);
    assert!(asks(&w, "String: Name"), "{:?}", w.names());
    press(&mut w, "Create");
    let own = only_made(&w);
    assert_eq!(reads(&w, &own, "string.Name", FORGED), text("Short Axe"));
}

#[test]
fn a_things_own_number_and_what_names_a_thing_by_it_have_a_word_each() {
    let s = Scratch::new();
    write(&s);
    let mut w = open_as(opening_named(&s));
    page_for_one(&mut w, Some("thing 1"));
    assert!(asks(&w, "WCID"), "{:?}", w.names());
    assert!(!asks(&w, "Class") && !asks(&w, "Weenie"), "{:?}", w.names());
    // In a list of what stands somewhere, and on the page of one.
    at(&mut w, FORGED, &Page::list("kind:spot weenie = 3"));
    assert!(w.has("Weenie, row 1"), "{:?}", w.names());
    assert!(!w.has("Class, row 1") && !w.has("WCID, row 1"));
    at(&mut w, FORGED, &Page::list("kind:thing wcid = 3"));
    assert!(w.has("Ada the Smith") && w.has("Name, row 1") && !w.has("Name, row 2"));
    // An entry of the smith's wares names a thing, too.
    inside(&mut w, FORGED, "thing 3", "wares");
    assert!(w.names().iter().any(|n| n.starts_with("Weenie, row")));
    assert!(!w.names().iter().any(|n| n.starts_with("Class")));
}

#[test]
fn once_the_one_to_copy_is_chosen_from_the_list_its_name_is_typed_next() {
    let s = Scratch::new();
    write(&s);
    let mut w = open_as(opening_seen(&s));
    page_for_one(&mut w, None);
    w.type_text("short");
    rest(&mut w);
    // By the pointer, which leaves the keyboard where it is.
    w.click("Short Axe");
    rest(&mut w);
    w.type_text("Late Axe").key(Key::Enter);
    rest(&mut w);
    press(&mut w, "Create");
    let own = only_made(&w);
    assert_eq!(reads(&w, &own, "string.Name", FORGED), text("Late Axe"));
}

#[test]
fn the_one_to_copy_is_looked_for_among_those_of_a_type() {
    let s = Scratch::new();
    write(&s);
    let mut w = open_as(opening_seen(&s));
    page_for_one(&mut w, Some("thing 1"));
    let copies = |w: &Window| w.has("Short Axe (1)");
    assert!(copies(&w), "{:?}", w.names());
    // It isn't one of these, and nothing else is looked at.
    w.click("Type").type_text("Smith").key(Key::Enter);
    rest(&mut w);
    assert!(!copies(&w) && w.has("Search by name"), "{:?}", w.names());
    w.click("Copy from").type_text("s");
    rest(&mut w);
    let offered = |w: &Window, what: &str| w.names().iter().any(|n| n.starts_with(what));
    assert!(offered(&w, "Smith · "), "{:?}", w.names());
    assert!(!offered(&w, "Blade · "), "{:?}", w.names());
    // Among all of them it is the one that is looked at again.
    w.key(Key::Escape).key(Key::Escape);
    w.click("Type").type_text("All").key(Key::Enter);
    rest(&mut w);
    assert!(copies(&w), "{:?}", w.names());
}

#[test]
fn a_name_that_was_typed_is_kept_when_another_is_chosen_to_copy() {
    let s = Scratch::new();
    write(&s);
    let mut w = open_as(opening_seen(&s));
    page_for_one(&mut w, Some("thing 1"));
    w.type_text("Late Axe").key(Key::Enter);
    rest(&mut w);
    let room = w.app_mut().room_mut().expect("the world is open");
    let other = room.picture().view().item("thing 2").expect("another");
    room.choose(other);
    rest(&mut w);
    press(&mut w, "Create");
    let own = only_made(&w);
    assert_eq!(reads(&w, &own, "string.Name", FORGED), text("Late Axe"));
    let was = reads(&w, "thing 2", "int.Damage", FORGED);
    assert_ne!(was, reads(&w, "thing 1", "int.Damage", FORGED));
    assert_eq!(reads(&w, &own, "int.Damage", FORGED), was);
}

#[test]
fn a_new_thing_is_begun_from_scratch_by_who_wants_that() {
    let s = Scratch::new();
    write(&s);
    let mut w = open_as(opening_seen(&s));
    page_for_one(&mut w, Some("thing 1"));
    press(&mut w, "Start from scratch");
    assert!(!w.has("Copy from"), "{:?}", w.names());
    assert!(asks(&w, "String: Name"), "{:?}", w.names());
    // And back.
    press(&mut w, "Start from a copy");
    assert!(w.has("Copy from"), "{:?}", w.names());
    // A kind that is easily made from nothing doesn't ask.
    let page = Page::Make(Making {
        kind: kind(&w, "saying"),
        like: None,
    });
    at(&mut w, FORGED, &page);
    assert!(!w.has("Copy from") && !w.has("Start from scratch"));
    assert!(asks(&w, "Name"));
}

#[test]
fn from_scratch_the_type_is_chosen_from_a_list_and_is_the_one_of_the_page_before() {
    let s = Scratch::new();
    write(&s);
    let mut w = open_as(opening_seen(&s));
    page_for_one(&mut w, None);
    w.click("Type").type_text("Smith").key(Key::Enter);
    rest(&mut w);
    press(&mut w, "Start from scratch");
    // The list has every type, and none that stands for all of them.
    w.click("Type");
    assert!(w.has("Blade") && !w.has("All"), "{:?}", w.names());
    w.key(Key::Escape);
    w.click("String: Name").type_text("Ivo").key(Key::Enter);
    rest(&mut w);
    press(&mut w, "Create");
    let own = only_made(&w);
    assert_eq!(reads(&w, &own, "type", FORGED), text("Smith"));
}

#[test]
fn a_list_lets_go_of_what_was_made_elsewhere_once_that_is_undone() {
    let s = Scratch::new();
    write(&s);
    let mut w = open(&s);
    at(&mut w, FORGED, &Page::list("weapon skill = axe"));
    press(&mut w, "Name, row 2");
    let rows = |w: &Window| (1..9).filter(|n| w.has(&format!("Name, row {n}"))).count();
    let before = rows(&w);
    press(&mut w, "Duplicate");
    // Asked anew it finds the copy by itself.
    at(&mut w, FORGED, &Page::list("weapon skill = axe, axe"));
    assert_eq!(rows(&w), before + 1);
    w.key_with(Modifiers::COMMAND, Key::Z);
    rest(&mut w);
    assert_eq!(rows(&w), before, "{:?}", w.names());
}
