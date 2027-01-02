//! The lists of a world's own artwork: what each is called, what uses it, and how it is renamed and
//! removed.

use egui::{Key, Modifiers};
use lyceum_annals::brought::{Place, Says};

use super::dressed::{choose, open, world};
use super::own_models::blocks;
use super::own_textures::{half, plain};
use crate::small::{acts, nothing, press, put, rest, Scratch, Window};

fn brought(w: &Window) -> Vec<(Place, Says)> {
    let room = w.app().room().expect("the world is open");
    let view = room.picture().view();
    let all = view.places(usize::MAX).into_iter();
    all.filter_map(|p| Some((p.clone(), view.brought(&p).ok()??)))
        .collect()
}

fn paths(w: &Window) -> Vec<String> {
    brought(w).into_iter().map(|b| b.0.path).collect()
}

fn text(w: &Window, path: &str) -> String {
    let found = brought(w).into_iter().find_map(|(p, says)| match says {
        Says::Text(text) if p.path == path => Some(text),
        _ => None,
    });
    found.unwrap_or_else(|| panic!("no {path}"))
}

fn undo(w: &mut Window) {
    w.key_with(Modifiers::COMMAND, Key::Z);
    rest(w);
}

/// The button `remove` does nothing, and says why.
fn stays(w: &mut Window, remove: &str, why: &str) {
    let done = acts(w);
    press(w, remove);
    assert_eq!(acts(w), done);
    w.leave().move_to(remove).wait(2.0);
    assert!(w.has(why), "{:?}", w.names());
}

/// A copy of the axe's look with a picture of its own on it.
fn painted() -> (Scratch, Window) {
    let s = Scratch::new();
    let places = world(&s);
    let mut w = open(&nothing(), &s, Some(places));
    choose(&mut w, "thing 1");
    press(&mut w, "Edit Look");
    press(&mut w, "Make a Copy");
    let file = plain(&s, "war_paint.png", (8, 8), [9, 200, 9]);
    press(&mut w, "Import Texture…");
    put(&mut w, "File", &file);
    press(&mut w, "Import");
    (s, w)
}

#[test]
fn a_texture_is_removed_with_its_picture_once_no_look_has_it() {
    let (_s, mut w) = painted();
    press(&mut w, "Textures");
    assert!(w.has("War paint") && w.has("Used by"), "{:?}", w.names());
    stays(
        &mut w,
        "Remove War paint",
        "Used by Short Axe. Change that first.",
    );
    // The look that has it is one click away, and there it gets another.
    press(&mut w, "Short Axe");
    press(&mut w, "Choose Texture…");
    w.type_text("0x05000011");
    rest(&mut w);
    w.key(Key::Enter);
    rest(&mut w);
    press(&mut w, "Textures");
    assert!(w.has("Not used"), "{:?}", w.names());
    let before = brought(&w);
    let done = acts(&w);
    press(&mut w, "Remove War paint");
    assert_eq!(acts(&w), done + 1);
    assert_eq!(paths(&w), ["records/short-axe.toml"]);
    assert!(w.has("None yet."), "{:?}", w.names());
    undo(&mut w);
    assert_eq!(brought(&w), before);
    assert!(w.has("War paint"), "{:?}", w.names());
}

#[test]
fn what_is_selected_gets_another_look_by_a_command() {
    let s = Scratch::new();
    let places = world(&s);
    let mut w = open(&nothing(), &s, Some(places));
    choose(&mut w, "thing 1");
    for (typed, has) in [
        ("recolor", "Make a Copy"),
        ("import model for", "Apply To"),
        ("borrow look", "Borrow Look"),
    ] {
        w.key_with(Modifiers::COMMAND, Key::K);
        w.type_text(typed).key(Key::Enter);
        rest(&mut w);
        assert!(w.has(has) && w.has("Short Axe"), "{typed}: {:?}", w.names());
    }
}

#[test]
fn a_texture_goes_with_its_dye_areas() {
    let s = Scratch::new();
    let places = world(&s);
    let mut w = open(&nothing(), &s, Some(places));
    plain(&s, "moss.png", (8, 8), [9, 200, 9]);
    w.drop_file(s.path().join("moss.png"));
    rest(&mut w);
    put(&mut w, "Dye Areas", &half(&s, "where.png", (8, 8)));
    press(&mut w, "Import");
    let all = ["art/moss-dye.png", "art/moss.png", "records/moss.toml"];
    assert_eq!(paths(&w), all);
    press(&mut w, "Remove Moss");
    assert!(paths(&w).is_empty(), "{:?}", paths(&w));
}

#[test]
fn a_look_is_renamed_where_it_is_listed_and_says_which_thing_has_it() {
    let (_s, mut w) = painted();
    press(&mut w, "Looks");
    stays(
        &mut w,
        "Remove Short Axe",
        "In use. Give Short Axe another look first.",
    );
    // One types at once, and one who doesn't want to after all leaves it as it was.
    press(&mut w, "Rename Short Axe");
    for key in [Key::Escape, Key::Enter] {
        assert!(w.has("Name"), "{:?}", w.names());
        w.key(key);
        rest(&mut w);
        assert!(!w.has("Name") && acts(&w) == 2, "{:?}", w.names());
        press(&mut w, "Rename Short Axe");
    }
    w.key_with(Modifiers::COMMAND, Key::A);
    w.type_text("Axe of Moss");
    w.key(Key::Enter);
    rest(&mut w);
    assert!(!w.has("Name"), "{:?}", w.names());
    assert!(
        w.has("Axe of Moss") && w.has("Rename Axe of Moss"),
        "{:?}",
        w.names()
    );
    let look = text(&w, "records/short-axe.toml");
    assert!(
        look.contains("title = \"Axe of Moss\"") && look.contains("name = \"short-axe\""),
        "{look}"
    );
    // The texture's line says it too.
    press(&mut w, "Textures");
    press(&mut w, "Axe of Moss");
    assert!(w.has("Choose Texture…"), "{:?}", w.names());
    undo(&mut w);
    press(&mut w, "Looks");
    assert!(!w.has("Axe of Moss"), "{:?}", w.names());
    press(&mut w, "Edit Short Axe");
    assert!(w.has("Choose Texture…"), "{:?}", w.names());
}

#[test]
fn a_long_name_of_what_uses_one_ends_before_the_buttons_of_its_line() {
    let (_s, mut w) = painted();
    press(&mut w, "Looks");
    press(&mut w, "Rename Short Axe");
    w.key_with(Modifiers::COMMAND, Key::A);
    let long = "Axe of Moss ".repeat(20);
    let long = long.trim_end();
    w.type_text(long).key(Key::Enter);
    rest(&mut w);
    press(&mut w, "Textures");
    let buttons = w.find("Rename War paint").expect("its button");
    let link = w.find(long).expect("the look that uses it");
    assert!(link.max.x <= buttons.min.x, "{link:?} {buttons:?}");
    // What there is of it still leads there.
    press(&mut w, long);
    assert!(w.has("Choose Texture…"), "{:?}", w.names());
}

#[test]
fn a_model_says_what_has_it_and_goes_with_its_file() {
    let s = Scratch::new();
    let places = world(&s);
    plain(&s, "iron.png", (8, 8), [90, 90, 110]);
    let mut w = open(&nothing(), &s, Some(places));
    choose(&mut w, "thing 1");
    let file = blocks(&s, "war_anvil", &[("base", 0.5)], "iron.png");
    press(&mut w, "Import Model");
    put(&mut w, "File", &file);
    press(&mut w, "Import");
    press(&mut w, "Models");
    assert!(w.has("War anvil") && w.has("Used by"), "{:?}", w.names());
    stays(
        &mut w,
        "Remove War anvil",
        "Used by Short Axe. Change that first.",
    );
    press(&mut w, "Short Axe");
    undo(&mut w);
    // By itself nothing has it.
    w.drop_file(&file);
    rest(&mut w);
    press(&mut w, "Import");
    press(&mut w, "Models");
    assert!(w.has("Not used"), "{:?}", w.names());
    assert_eq!(paths(&w).len(), 2, "{:?}", paths(&w));
    press(&mut w, "Remove War anvil");
    assert_eq!(paths(&w), [""; 0]);
}
