//! How a thing looks is chosen from pictures of it, and it is said why there is no picture.

use egui::{Key, Modifiers};
use toml::Value;

use crate::land::dressed::{choose, open, toy, world, CLOAK, COAT, DUMMY, SPARE};
use crate::land::files::before;
use crate::small::{acts, nothing, press, reads, rest, Scratch, Window, FORGED};

fn whole(w: &Window, item: &str, field: &str) -> Option<i64> {
    reads(w, item, field, FORGED).and_then(|v| Value::as_integer(&v))
}

fn undo(w: &mut Window) {
    w.key_with(Modifiers::COMMAND, Key::Z);
    rest(w);
}

/// Opens the pictures by the command `name`, as someone without a mouse does.
fn command(w: &mut Window, name: &str) {
    w.key_with(Modifiers::COMMAND, Key::K);
    w.type_text(name).key(Key::Enter);
    rest(w);
}

#[test]
fn a_color_is_chosen_from_pictures_in_one_change_that_one_undo_takes_back() {
    let s = Scratch::new();
    let places = world(&s);
    let mut w = open(&nothing(), &s, Some(places));
    choose(&mut w, "thing 1");
    press(&mut w, "Change Int: Palette Template");
    // Those its clothes have, by their names, and no other.
    assert!(w.has("Gold") && w.has("Deep Sea") && !w.has("Ash"));
    // It begins at the one there is.
    w.key(Key::ArrowRight).key(Key::Enter);
    rest(&mut w);
    assert!(!w.has("Gold"), "the sheet is closed");
    assert_eq!(whole(&w, "thing 1", "int.PaletteTemplate"), Some(2));
    assert_eq!(acts(&w), 1);
    undo(&mut w);
    let now = whole(&w, "thing 1", "int.PaletteTemplate");
    assert_eq!((now, acts(&w)), (Some(1), 0));
}

#[test]
fn a_model_is_chosen_among_all_the_files_have_and_clothes_among_those_that_fit_it() {
    let s = Scratch::new();
    let places = world(&s);
    let mut w = open(&nothing(), &s, Some(places));
    choose(&mut w, "thing 2");
    command(&mut w, "change clothing");
    // Two fit; the third is for another model, whatever has it.
    let large = |w: &Window, name: &str| {
        w.all(name)
            .iter()
            .any(|r| r.width() > 60.0 && r.height() > 60.0)
    };
    assert!(large(&w, "Long Sword") && large(&w, "Short Axe and 1 more"));
    assert!(!large(&w, "Hat"), "{:?}", w.names());
    w.type_text("axe");
    rest(&mut w);
    w.key(Key::Enter);
    rest(&mut w);
    let clothes = |w: &Window| whole(w, "thing 2", "did.ClothingBase");
    assert_eq!(clothes(&w), Some(CLOAK.0.into()));
    undo(&mut w);
    assert_eq!(clothes(&w), Some(COAT.0.into()));
    command(&mut w, "change model");
    assert!(w.has("Unused"), "{:?}", w.names());
    w.type_text("0007");
    rest(&mut w);
    w.key(Key::Enter);
    rest(&mut w);
    let model = |w: &Window| whole(w, "thing 2", "did.Setup");
    assert_eq!((model(&w), acts(&w)), (Some(SPARE.0.into()), 1));
    undo(&mut w);
    assert_eq!(model(&w), Some(DUMMY.0.into()));
}

#[test]
fn each_shade_that_looks_different_is_one_picture() {
    let s = Scratch::new();
    let places = world(&s);
    let mut w = open(&nothing(), &s, Some(places));
    choose(&mut w, "thing 1");
    command(&mut w, "change shade");
    // The two palettes of the color, each at the middle of its shades: 0 to 0.5, and from 0.51 on.
    let names = w.names();
    let shade = |n: &&String| n.len() == 4 && n.starts_with("0.");
    let shades: Vec<&String> = names.iter().filter(shade).collect();
    assert_eq!(shades, ["0.25", "0.76"]);
    w.key(Key::ArrowRight).key(Key::Enter);
    rest(&mut w);
    let shade = reads(&w, "thing 1", "float.Shade", FORGED);
    assert_eq!((shade, acts(&w)), (Some(Value::Float(0.76)), 1));
}

#[test]
fn no_files_are_made_for_a_thing_without_a_model() {
    let s = Scratch::new();
    let mut places = world(&s);
    before(&s, &mut places, &toy());
    let mut w = open(&nothing(), &s, Some(places));
    let made = |s: &Scratch| s.path().join("store").exists();
    choose(&mut w, "thing 3");
    assert!(!made(&s));
    choose(&mut w, "thing 1");
    assert!(made(&s) && w.has(PICTURE), "{:?}", w.names());
}

const PICTURE: &str = "Picture of Short Axe";

#[test]
fn a_thing_without_a_model_says_so_where_its_picture_would_be() {
    let s = Scratch::new();
    let places = world(&s);
    let mut w = open(&nothing(), &s, Some(places));
    choose(&mut w, "thing 1");
    assert!(w.has(PICTURE) && !w.has("This thing has no model"));
    choose(&mut w, "thing 3");
    assert!(w.has("This thing has no model"), "{:?}", w.names());
    assert!(!w.names().iter().any(|n| n.starts_with("Picture of ")));
}

#[test]
fn a_month_without_files_says_what_is_missing_and_offers_no_pictures() {
    let s = Scratch::new();
    let mut places = world(&s);
    places.pairs.clear();
    let mut w = open(&nothing(), &s, Some(places));
    choose(&mut w, "thing 1");
    let says = |n: &String| n.contains("needs DAT files that aren't on this computer");
    assert!(w.names().iter().any(says), "{:?}", w.names());
    assert!(!w.has(PICTURE) && !w.has("Change Did: Setup"));
    // The numbers can be typed as ever.
    assert!(w.has("Did: Setup"));
    // Where nobody gave any files there is nothing to say.
    let mut w = open(&nothing(), &s, None);
    choose(&mut w, "thing 1");
    assert!(!w.names().iter().any(says) && !w.has(PICTURE));
}

#[test]
fn the_picture_can_be_hidden_and_stays_so_for_the_next_thing() {
    let s = Scratch::new();
    let places = world(&s);
    let mut w = open(&nothing(), &s, Some(places));
    choose(&mut w, "thing 1");
    press(&mut w, "Hide Picture");
    assert!(!w.has(PICTURE));
    choose(&mut w, "thing 2");
    assert!(!w.has("Picture of Long Sword"));
    press(&mut w, "Show Picture");
    assert!(w.has("Picture of Long Sword"));
}
