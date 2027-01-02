//! A world that starts from a month of another: what the window says of the months that are that
//! one's, and when it is at another release by now.

use std::sync::Arc;

use egui::{Key, Modifiers};
use lyceum_desk::{Opening, Page, Places, Rules};

use crate::common::plays;
use crate::land::files::of;
use crate::played::Stage;
use crate::small::{
    acts, at, open_as, opening, press, read_at, reads, rest, type_seven, write, Scratch, Window,
    FORGED,
};
use crate::toy::Toy;

const MOVED: &str = "This world was started from Small v1.0.0, which is now v1.1.0.";

/// The window on a world with one month of its own over the small one's forge, which was `was` then
/// and is `now` now.
pub fn begun(s: &Scratch, was: &str, now: &str) -> Window {
    begun_on(s, (was, now), None)
}

/// The same, with these data files.
fn begun_on(s: &Scratch, (was, now): (&str, &str), files: Option<Places>) -> Window {
    write(s);
    let small = "small/world.toml";
    let text = std::fs::read_to_string(s.path().join(small)).unwrap();
    s.put(small, &format!("key = \"small\"\n{text}"));
    let release = format!("{{ \"release\": \"{now}\" }}");
    s.put("small/.dereth-fetched.json", &release);
    s.put(
        "mine/world.toml",
        &format!("format_version = 1\nkey = \"mine\"\nlineage = [\"2001-02-mine\"]\n[from]\nworld = \"../small/world.toml\"\nkey = \"small\"\ntitle = \"Small\"\nrelease = \"{was}\"\nmonth = \"2001-01-forge\"\n"),
    );
    s.put(
        "mine/patches/2001-02-mine/patch.toml",
        "id = \"2001-02-mine\"\ntitle = \"Mine\"\ndate = \"2001-02-01\"\nafter = \"2001-01-forge\"\npacks = []\n",
    );
    let from = s.path().join("mine/world.toml");
    open_as(Opening {
        open: Arc::new(move |far| read_at(&from, far)),
        root: s.path().join("mine"),
        files,
        ..opening(s)
    })
}

fn says(w: &Window, what: &str) -> bool {
    w.names().iter().any(|n| n.contains(what))
}

#[test]
fn what_the_worlds_own_month_has_already_comes_along_when_it_is_played() {
    let s = Scratch::new();
    drop(begun(&s, "v1.0.0", "v1.0.0"));
    let month = "mine/patches/2001-02-mine";
    let patch = std::fs::read_to_string(s.path().join(month).join("patch.toml")).unwrap();
    let patch = patch.replace("packs = []", "packs = [\"own\"]");
    s.put(&format!("{month}/patch.toml"), &patch);
    let blade = |class: u32, name: &str, sort: u32| {
        format!("[[thing]]\nclass = {class}\ntype = \"Blade\"\nstring.Name = \"{name}\"\nint.ItemType = {sort}\n")
    };
    let rows = blade(70, "Saved Blade", 1) + &blade(71, "Saved Troll", 16);
    s.put(&format!("{month}/packs/own/rows.toml"), &rows);
    let from = s.path().join("mine/world.toml");
    let mut w = open_as(Opening {
        open: Arc::new(move |far| read_at(&from, far)),
        root: s.path().join("mine"),
        play: plays(&s, &Arc::new(Stage::default())),
        ..opening(&s)
    });
    at(&mut w, 2, &Page::Play);
    assert!(w.has("Saved Blade") && w.has("1 item"), "{:?}", w.names());
    // Nobody carries a creature.
    assert!(!w.has("Saved Troll"));
    // The month before is the other world's: nothing of it comes by itself.
    at(&mut w, FORGED, &Page::Play);
    assert!(!w.has("1 item") && !w.has("Saved Blade"), "{:?}", w.names());
}

#[test]
fn a_month_of_the_other_world_is_viewed_and_nothing_can_be_typed_there() {
    let s = Scratch::new();
    let mut w = begun(&s, "v1.0.0", "v1.0.0");
    assert!(w.has("Editing") && !says(&w, "can't be changed here"));
    assert!(!says(&w, MOVED));
    at(&mut w, FORGED, &Page::Month);
    assert!(w.has("Viewing") && says(&w, "part of Small, can't be changed here"));
    let damage = |w: &Window| reads(w, "thing 1", "int.Damage", FORGED);
    let was = damage(&w);
    type_seven(&mut w);
    assert!(was.is_some());
    assert_eq!((acts(&w), damage(&w)), (0, was));
    press(&mut w, "Back to February 2001");
    assert!(w.has("Editing"), "{:?}", w.names());
}

#[test]
fn it_says_that_the_other_world_is_at_another_release_until_that_is_dismissed() {
    let s = Scratch::new();
    let mut w = begun(&s, "v1.0.0", "v1.1.0");
    assert!(says(&w, MOVED), "{:?}", w.names());
    press(&mut w, "Dismiss");
    assert!(!says(&w, MOVED));
}

#[test]
fn a_thing_in_a_month_of_the_other_world_can_only_be_read_and_says_where_a_change_goes() {
    let s = Scratch::new();
    let mut w = begun(&s, "v1.0.0", "v1.0.0");
    let changes = ["Add Field", "Duplicate", "Remove", "Revert"];
    at(&mut w, FORGED, &Page::list("weapon skill = axe"));
    press(&mut w, "Name, row 2");
    let whose = "January 2001 is part of Small. Make changes in";
    assert!(w.has(whose), "{:?}", w.names());
    for what in changes {
        assert!(!w.has(what), "{what}");
    }
    assert!(!w.has("Edit All"));
    // What the month changed is told all the same.
    assert!(says(&w, "was 4"), "{:?}", w.names());
    w.click("Int: Damage").type_text("9").key(Key::Enter);
    rest(&mut w);
    assert_eq!(acts(&w), 0);
    press(&mut w, "February 2001");
    assert!(w.has("Editing") && !w.has(whose), "{:?}", w.names());
    for what in ["Add Field", "Duplicate", "Remove", "Edit All"] {
        assert!(w.has(what), "{what}: {:?}", w.names());
    }
}

#[test]
fn a_page_that_makes_something_says_in_a_month_of_the_other_world_where_that_is_done() {
    let s = Scratch::new();
    let mut w = begun(&s, "v1.0.0", "v1.0.0");
    let kind = None;
    let make = Page::Make(lyceum_desk::Making { kind, like: None });
    let whose = "January 2001 is part of Small. Make changes in";
    at(&mut w, FORGED, &make);
    assert!(w.has(whose) && !w.has("Kind"), "{:?}", w.names());
    w.key_with(Modifiers::COMMAND, Key::R);
    rest(&mut w);
    assert!(says(&w, "Bulk Edit…: this month can only be viewed"));
    at(&mut w, FORGED, &Page::Game(Rules::All));
    assert!(w.has("Viewing"));
    let own = 2;
    at(&mut w, own, &make);
    assert!(!w.has(whose) && w.has("Kind"), "{:?}", w.names());
}

#[test]
fn an_update_of_ones_own_changes_no_data_files_and_says_so_at_once() {
    let s = Scratch::new();
    // The files it is played on aren't here.
    let mut files = of(&s, &Toy::village());
    files.pairs.clear();
    files.libraries.clear();
    let mut w = begun_on(&s, ("v1.0.0", "v1.0.0"), Some(files));
    at(&mut w, 2, &Page::Month);
    assert!(w.has("No land changes in this update"), "{:?}", w.names());
    assert!(!says(&w, "aren't known"));
    // Of a month of the other world that isn't known then.
    at(&mut w, FORGED, &Page::Month);
    assert!(says(&w, "aren't known"), "{:?}", w.names());
}
