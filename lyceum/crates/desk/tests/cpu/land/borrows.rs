//! A look borrowed from another month of a world: chosen by its picture, given to a creature in one
//! change, kept in the world's lockfile, and told of among the looks.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use dereth_assets::{Decode as _, Setup};
use dereth_primitives::DataId;
use egui::{Key, Modifiers};
use lyceum_annals::brought::Says;
use lyceum_annals::own::MADE_FROM;
use lyceum_desk::{Page, Places};
use lyceum_window::At;

use super::dressed::{open, toy, with_drudges, CLOAK, SPARE};
use super::files::{before, Closed};
use crate::small::{
    acts, at, got, nothing, on_file, open_as, opening_dressed, press, reads, rest, Scratch, Window,
    FORGED, HARVESTED,
};

/// What the golem looks like until the harvest, which the files have no more from then on.
const GOLEM: DataId = DataId(0x0200_0098);

/// The world with drudges, one of a person's own, where a golem has a model and a cloak of its time.
fn world(s: &Scratch) -> Places {
    let mut places = with_drudges(s);
    let base = "small/base/rows.toml";
    let mut rows = std::fs::read_to_string(s.path().join(base)).expect("the rows");
    for (class, kind) in [(11, 3), (12, 3)] {
        let its = format!("class = {class}\n");
        rows = rows.replace(&its, &format!("{its}int.CreatureType = {kind}\n"));
    }
    rows += &format!(
        "[[thing]]\nclass = 13\ntype = \"Person\"\nstring.Name = \"Golem\"\n\
         int.CreatureType = 13\ndid.Setup = {}\ndid.ClothingBase = {}\n\
         int.PaletteTemplate = 2\nfloat.Shade = 1.0\n",
        GOLEM.0, CLOAK.0
    );
    s.put(base, &rows);
    let mut old = toy();
    let mut body = Setup::decode_payload(SPARE, &old.records()[0][&SPARE.0]).expect("a setup");
    body.id = GOLEM;
    old.put_portal(GOLEM, body.encode());
    before(s, &mut places, &old);
    places.base = s.path().join("small/world.toml");
    s.put(&format!("small/{MADE_FROM}"), "version = \"v0.3.0\"\n");
    places
}

/// Shows the form of `item` in the month of the harvest.
fn choose(w: &mut Window, item: &str) {
    at(w, HARVESTED, &Page::list("kind:thing"));
    let room = w.app_mut().room_mut().expect("the world is open");
    let item = room.picture().view().item(item).expect("it was read");
    room.choose(item);
    rest(w);
}

fn number(w: &Window, item: &str, field: &str) -> Option<i64> {
    reads(w, item, field, HARVESTED)?.as_integer()
}

/// The drudge with the golem's look, and the months it can be from already read.
fn lent(w: &mut Window) {
    choose(w, "thing 11");
    press(w, "Borrow Look");
    // The first is the line of months above.
    w.click(At::nth("Month", 1))
        .type_text("January 2001")
        .key(Key::Enter);
    rest(w);
    press(w, "Golem");
    press(w, "Use This Look");
}

/// The text of each file of records there is.
fn files(w: &Window) -> Vec<(String, String)> {
    let room = w.app().room().expect("the world is open");
    let view = room.picture().view();
    let all = view.places(usize::MAX).into_iter();
    all.filter_map(|p| match view.brought(&p).ok()?? {
        Says::Text(text) => Some((p.path.clone(), text)),
        Says::Bytes(_) => None,
    })
    .collect()
}

#[test]
fn a_creature_gets_another_months_look_in_one_change_that_is_saved_with_the_world() {
    let s = Scratch::new();
    let places = world(&s);
    let mut w = open(&nothing(), &s, Some(places.clone()));
    let done = acts(&w);
    lent(&mut w);
    assert_eq!(acts(&w), done + 1, "{:?}", w.names());
    let model = number(&w, "thing 11", "did.Setup").expect("a model");
    assert_ne!(model, i64::from(GOLEM.0));
    assert_ne!(model, i64::from(SPARE.0));
    // The color it stands in there goes with it.
    assert_eq!(number(&w, "thing 11", "int.PaletteTemplate"), Some(2));
    let [(path, text)] = &files(&w)[..] else {
        panic!("{:?}", files(&w));
    };
    assert_eq!(path, "records/golem.toml");
    assert!(text.contains("[[borrowed]]"), "{text}");
    w.key_with(Modifiers::COMMAND, Key::Z);
    rest(&mut w);
    assert!(files(&w).is_empty());
    assert_eq!(number(&w, "thing 11", "did.Setup"), Some(SPARE.0.into()));
    press(&mut w, "Redo");
    assert_eq!(number(&w, "thing 11", "did.Setup"), Some(model));
    w.key_with(Modifiers::COMMAND, Key::S);
    w.wait_for("the world to be read again", |d| {
        let room = d.room();
        !d.is_waiting() && room.is_some_and(|r| r.picture().work.acts().len() == 0)
    });
    rest(&mut w);
    let lock = std::fs::read_to_string(s.path().join("small/world.lock")).expect("a lockfile");
    assert!(lock.contains("[borrowed."), "{lock}");
    assert!(lock.contains("portal-old"), "{lock}");
    drop(w);
    // It is there when the world is opened again, and it can go once nothing has it.
    let mut w = open(&nothing(), &s, Some(places));
    assert_eq!(number_at(&mut w), Some(model));
    press(&mut w, "Looks");
    assert!(
        w.names().iter().any(|n| n.contains("From ")),
        "{:?}",
        w.names()
    );
    press(&mut w, "Remove Golem");
    assert!(w.has("Golem"), "{:?}", w.names());
    press(&mut w, "Undo");
}

/// The drudge's model, in a world that was just opened.
fn number_at(w: &mut Window) -> Option<i64> {
    choose(w, "thing 11");
    number(w, "thing 11", "did.Setup")
}

#[test]
fn a_look_that_was_copied_stays_while_its_copy_is_there() {
    let s = Scratch::new();
    let places = world(&s);
    let mut w = open(&nothing(), &s, Some(places));
    lent(&mut w);
    choose(&mut w, "thing 11");
    press(&mut w, "Edit Look");
    press(&mut w, "Make a Copy");
    assert_eq!(files(&w).len(), 2);
    press(&mut w, "Looks");
    let done = acts(&w);
    press(&mut w, "Remove Golem");
    assert_eq!(acts(&w), done, "{:?}", w.names());
}

#[test]
fn the_pictures_of_models_lead_to_those_of_another_month() {
    let s = Scratch::new();
    let places = world(&s);
    let mut w = open(&nothing(), &s, Some(places));
    choose(&mut w, "thing 11");
    w.key_with(Modifiers::COMMAND, Key::K);
    w.type_text("Change Model").key(Key::Enter);
    rest(&mut w);
    press(&mut w, "From Another Month…");
    assert!(w.has("Drudge: Borrow Look"), "{:?}", w.names());
}

#[test]
fn a_month_whose_files_arent_here_says_how_large_they_are_and_asks() {
    let s = Scratch::new();
    let mut places = world(&s);
    places.net = Closed::way();
    // They were kept, and are on this computer no more.
    std::fs::remove_dir_all(s.path().join("captures")).expect("they are removed");
    let mut w = open(&nothing(), &s, Some(places));
    choose(&mut w, "thing 11");
    press(&mut w, "Borrow Look");
    w.click(At::nth("Month", 1))
        .type_text("January 2001")
        .key(Key::Enter);
    rest(&mut w);
    let says = |n: &String| n.contains("January 2001's DAT files needs a 5 MB download");
    assert!(w.names().iter().any(says), "{:?}", w.names());
    w.click("Download");
    rest(&mut w);
    let failed = |n: &String| n.contains("Couldn't build January 2001's DAT files");
    assert!(w.names().iter().any(failed), "{:?}", w.names());
    assert!(w.has("Try Again"), "{:?}", w.names());
}

/// Whether a look can be borrowed from March.
fn march(w: &mut Window) -> bool {
    w.click(At::nth("Month", 1)).type_text("2001");
    rest(w);
    let has = w.has("March 2001");
    w.key(Key::Escape);
    rest(w);
    has
}

#[test]
fn later_months_that_lack_their_database_are_downloaded_where_a_look_is_borrowed() {
    let s = Scratch::new();
    let places = world(&s);
    on_file(&s);
    let (to, tried) = (s.lent(), AtomicBool::new(false));
    let other = s.path().join("small/world.toml");
    let mut opening = opening_dressed(&s);
    opening.files = Some(places);
    opening.gets = Some(Arc::new(move |world, _| {
        assert_eq!(world, other);
        if !tried.swap(true, Ordering::Relaxed) {
            return Err("there is no connection".to_owned());
        }
        got(&to);
        Ok(())
    }));
    let mut w = open_as(opening);
    at(&mut w, FORGED, &Page::list("kind:thing"));
    let room = w.app_mut().room_mut().expect("the world is open");
    let drudge = room.picture().view().item("thing 11").expect("it was read");
    room.choose(drudge);
    rest(&mut w);
    press(&mut w, "Borrow Look");
    let says = |w: &Window, what: &str| w.all(what).len();
    // The window says it of the world itself too.
    let why = "The 2 months from February 2001 onward are missing: February 2001 needs a database \
               that isn't on this computer.";
    assert_eq!(says(&w, why), 2, "{:?}", w.names());
    assert!(!march(&mut w));
    w.click(At::nth("Download", 1));
    rest(&mut w);
    assert_eq!(says(&w, "Couldn't download it: there is no connection."), 1);
    w.click(At::nth("Download", 1));
    w.wait_for("the months", |d| !d.is_waiting());
    rest(&mut w);
    assert_eq!(says(&w, why), 1, "{:?}", w.names());
    assert!(march(&mut w), "{:?}", w.names());
}

#[test]
fn the_look_of_the_first_month_is_called_as_that_month_is() {
    let s = Scratch::new();
    let places = world(&s);
    let mut w = open(&nothing(), &s, Some(places));
    choose(&mut w, "thing 11");
    press(&mut w, "Borrow Look");
    w.click(At::nth("Month", 1))
        .type_text("Launch")
        .key(Key::Enter);
    rest(&mut w);
    press(&mut w, "Golem");
    press(&mut w, "Use This Look");
    let room = w.app().room().expect("the world is open");
    let act = room.picture().work.act(0).expect("a change");
    assert_eq!(act.title, "Look from Launch: Golem");
    press(&mut w, "Looks");
    assert!(w.has("· From Launch"), "{:?}", w.names());
}

/// What is held is in a slot as well as what is worn.
#[test]
fn what_goes_in_the_same_slot_is_told_from_the_rest() {
    let s = Scratch::new();
    let places = world(&s);
    let rows = "small/base/rows.toml";
    let text = std::fs::read_to_string(s.path().join(rows)).expect("the rows");
    let more = format!(
        "[[thing]]\nclass = 14\ntype = \"Coat\"\nstring.Name = \"Cape\"\ndid.Setup = {}\n\
         did.ClothingBase = {}\nint.ValidLocations = 1024\n",
        SPARE.0, CLOAK.0
    );
    s.put(rows, &(text + &more));
    let mut w = open(&nothing(), &s, Some(places));
    choose(&mut w, "thing 6");
    press(&mut w, "Borrow Look");
    w.click(At::nth("Month", 1))
        .type_text("Launch")
        .key(Key::Enter);
    rest(&mut w);
    assert!(
        w.has("Same slot") && w.has("Other slots"),
        "{:?}",
        w.names()
    );
}
