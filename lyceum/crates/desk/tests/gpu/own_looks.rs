//! A look of the world's own is seen as it is changed, before anything of it is saved.

use egui::{vec2, Key, Modifiers};

use crate::dressed::{choose, open, toy, with_drudges, world, GOLD, PLAIN, SEA};
use crate::files::of;
use crate::looks::{card, of_hue, points_of};
use crate::own_models::blocks;
use crate::own_textures::{half, plain};
use crate::small::{press, put, rest, Scratch, Window};

const MOSS: [u8; 3] = [10, 220, 40];

fn picture(w: &Window, of: &str) -> Vec<[u8; 4]> {
    let at = w.find(&format!("Picture of {of}")).expect("it is seen");
    points_of(w, at.shrink(8.0))
}

fn seen(w: &Window) -> Vec<[u8; 4]> {
    picture(w, "Short Axe")
}

/// How light what is of the hue of the sea is, all together. The gray behind it is a little blue too,
/// and isn't meant.
fn light(points: &[[u8; 4]]) -> u64 {
    let blue = points.iter().filter(|p| p[2] / 2 > p[0].max(p[1]));
    blue.map(|p| u64::from(p[2])).sum()
}

fn dims(w: &mut Window) {
    let words = w.find("Brightness").expect("its line");
    let at = words.right_center() + vec2(60.0, 0.0);
    w.drag(at, at - vec2(30.0, 0.0));
    rest(w);
}

#[test]
fn a_look_is_seen_in_its_colors_as_they_are_changed_and_after_the_window_was_closed() {
    let s = Scratch::new();
    let places = world(&s);
    let mut w = open(&card(), &s, Some(places));
    choose(&mut w, "thing 1");
    press(&mut w, "Edit Look");
    press(&mut w, "Make a Copy");
    let gold = seen(&w);
    assert!(of_hue(&gold, GOLD[0]) > 500 && of_hue(&gold, PLAIN) == 0);
    press(&mut w, "Deep Sea");
    let sea = seen(&w);
    assert!(of_hue(&sea, SEA[0]) > 500 && of_hue(&sea, GOLD[0]) == 0);
    w.close();
    drop(w);
    let mut w = open(&card(), &s, Some(of(&s, &toy())));
    press(&mut w, "Deep Sea");
    assert_eq!(light(&seen(&w)), light(&sea));
    // The first change is seen as any other.
    dims(&mut w);
    let dim = light(&seen(&w));
    assert!(dim < light(&sea) * 3 / 4, "{dim} of {}", light(&sea));
}

#[test]
fn a_picture_of_ones_own_is_seen_on_the_part_it_is_laid_on() {
    let s = Scratch::new();
    let places = world(&s);
    let mut w = open(&card(), &s, Some(places));
    choose(&mut w, "thing 1");
    press(&mut w, "Edit Look");
    press(&mut w, "Make a Copy");
    let before = of_hue(&seen(&w), GOLD[0]);
    press(&mut w, "Import Texture…");
    put(&mut w, "File", &plain(&s, "moss.png", (8, 8), MOSS));
    press(&mut w, "Import");
    let after = seen(&w);
    assert!(of_hue(&after, MOSS) > 500, "{}", of_hue(&after, MOSS));
    // The other part is as it was.
    let gold = of_hue(&after, GOLD[0]);
    assert!(gold > 500 && gold < before, "{gold} of {before}");
    w.key_with(Modifiers::COMMAND, Key::Z);
    rest(&mut w);
    assert_eq!(of_hue(&seen(&w), MOSS), 0);
}

/// On the page of a copy of the axe's look.
fn copied(s: &Scratch) -> Window {
    let mut w = open(&card(), s, Some(world(s)));
    choose(&mut w, "thing 1");
    press(&mut w, "Edit Look");
    press(&mut w, "Make a Copy");
    w
}

#[test]
fn a_texture_of_ones_own_is_in_the_color_of_the_dye_where_its_dye_areas_are_white() {
    let s = Scratch::new();
    let mut w = copied(&s);
    press(&mut w, "Import Texture…");
    put(&mut w, "File", &plain(&s, "moss.png", (8, 8), MOSS));
    let without = of_hue(&picture(&w, "Texture"), MOSS);
    assert!(without > 500, "{without}");
    // Before it is imported. The boxes show one place of their picture.
    put(
        &mut w,
        "Dye Areas",
        &plain(&s, "where.png", (8, 8), [255; 3]),
    );
    assert_eq!(of_hue(&picture(&w, "Texture"), MOSS), 0);
    press(&mut w, "Import");
    let gold = of_hue(&seen(&w), GOLD[0]);
    assert!(gold > 500 && of_hue(&seen(&w), MOSS) == 0, "{gold}");
    press(&mut w, "Deep Sea");
    let after = seen(&w);
    assert!(of_hue(&after, GOLD[0]) == 0 && of_hue(&after, MOSS) == 0);
    assert!(of_hue(&after, SEA[0]) > 500);
}

#[test]
fn a_look_that_starts_as_a_model_is_seen_with_what_is_laid_on_it() {
    let s = Scratch::new();
    let places = with_drudges(&s);
    let mut w = open(&card(), &s, Some(places));
    choose(&mut w, "thing 11");
    let before = of_hue(&picture(&w, "Drudge"), PLAIN);
    press(&mut w, "Edit Look");
    press(&mut w, "Add Look");
    let same = of_hue(&picture(&w, "Drudge"), PLAIN);
    assert!(before > 500 && same > 500, "{before} and {same}");
    press(&mut w, "Import Texture…");
    put(&mut w, "File", &plain(&s, "moss.png", (8, 8), MOSS));
    assert!(of_hue(&picture(&w, "Texture"), MOSS) > 500);
    press(&mut w, "Import");
    let after = picture(&w, "Drudge");
    assert!(of_hue(&after, MOSS) > 500 && of_hue(&after, PLAIN) > 500);
}

#[test]
fn another_color_changes_the_dye_areas_of_a_model_and_leaves_the_rest_of_it() {
    let s = Scratch::new();
    let mut w = copied(&s);
    plain(&s, "moss.png", (8, 8), MOSS);
    let nodes = [("part_00", 0.5), ("part_01", 3.5)];
    press(&mut w, "Import Model…");
    put(&mut w, "File", &blocks(&s, "plate", &nodes, "moss.png"));
    let without = of_hue(&picture(&w, "Model"), MOSS);
    put(&mut w, "Dye Areas", &half(&s, "where.png", (8, 8)));
    let moss = of_hue(&picture(&w, "Model"), MOSS);
    assert!(moss > 200 && moss < without * 9 / 10, "{moss} of {without}");
    press(&mut w, "Import");
    let gold = seen(&w);
    let moss = of_hue(&gold, MOSS);
    assert!(moss > 200 && of_hue(&gold, GOLD[0]) > 200);
    press(&mut w, "Deep Sea");
    let sea = seen(&w);
    assert!(of_hue(&sea, SEA[0]) > 200 && of_hue(&sea, GOLD[0]) == 0);
    let after = of_hue(&sea, MOSS);
    assert!(after.abs_diff(moss) < moss / 20, "{after} and {moss}");
}

#[test]
fn a_model_of_ones_own_is_seen_before_it_is_imported_and_on_the_thing_after() {
    let s = Scratch::new();
    let places = world(&s);
    plain(&s, "moss.png", (8, 8), MOSS);
    let file = blocks(&s, "block", &[("base", 0.5)], "moss.png");
    let mut w = open(&card(), &s, Some(places));
    choose(&mut w, "thing 1");
    assert_eq!(of_hue(&seen(&w), MOSS), 0);
    press(&mut w, "Import Model");
    put(&mut w, "File", &file);
    let tried = picture(&w, "Model");
    assert!(of_hue(&tried, MOSS) > 500, "{}", of_hue(&tried, MOSS));
    press(&mut w, "Import");
    choose(&mut w, "thing 1");
    let after = seen(&w);
    assert!(of_hue(&after, MOSS) > 500, "{}", of_hue(&after, MOSS));
    w.key_with(Modifiers::COMMAND, Key::Z);
    rest(&mut w);
    assert_eq!(of_hue(&seen(&w), MOSS), 0);
}

#[test]
fn all_that_is_ones_own_has_a_picture_in_its_list_wherever_a_model_stands() {
    let s = Scratch::new();
    let places = world(&s);
    let moss = plain(&s, "moss.png", (8, 8), MOSS);
    let file = blocks(&s, "block", &[("base", 30.5)], "moss.png");
    let mut w = open(&card(), &s, Some(places));
    choose(&mut w, "thing 1");
    press(&mut w, "Edit Look");
    press(&mut w, "Make a Copy");
    w.drop_file(&file);
    rest(&mut w);
    press(&mut w, "Import");
    w.drop_file(&moss);
    rest(&mut w);
    press(&mut w, "Import");
    let of = |w: &mut Window, list: &str, own: &str| {
        press(w, list);
        picture(w, own)
    };
    for (list, own) in [("Textures", "Moss"), ("Models", "Block")] {
        let seen = of(&mut w, list, own);
        let moss = of_hue(&seen, MOSS);
        assert!(moss > seen.len() / 8, "{own}: {moss} of {}", seen.len());
    }
    press(&mut w, "Looks");
    press(&mut w, "Rename Short Axe");
    put(&mut w, "Name", "Red Axe");
    // In its first color, whatever the thing has.
    assert!(of_hue(&of(&mut w, "Looks", "Red Axe"), PLAIN) > 20);
}

#[test]
fn artwork_has_its_picture_also_while_nothing_is_selected() {
    let s = Scratch::new();
    let places = world(&s);
    plain(&s, "moss.png", (8, 8), MOSS);
    let file = blocks(&s, "block", &[("base", 0.5)], "moss.png");
    let mut w = open(&card(), &s, Some(places));
    press(&mut w, "Models");
    w.drop_file(&file);
    rest(&mut w);
    press(&mut w, "Import");
    press(&mut w, "Models");
    let seen = picture(&w, "Block");
    let moss = of_hue(&seen, MOSS);
    assert!(moss > seen.len() / 8, "{moss} of {}", seen.len());
}

#[test]
fn the_parts_of_a_model_are_seen_on_the_body_as_each_is_said() {
    let s = Scratch::new();
    let places = world(&s);
    plain(&s, "moss.png", (8, 8), MOSS);
    let nodes = [("part_01", 3.5), ("Cuirass", 0.5)];
    let file = blocks(&s, "plate", &nodes, "moss.png");
    let mut w = open(&card(), &s, Some(places));
    choose(&mut w, "thing 1");
    press(&mut w, "Edit Look");
    press(&mut w, "Make a Copy");
    press(&mut w, "Import Model…");
    put(&mut w, "File", &file);
    let one = picture(&w, "Model");
    let (moss, gold) = (of_hue(&one, MOSS), of_hue(&one, GOLD[0]));
    assert!(moss > 500 && gold > 100, "{moss} and {gold}");
    press(&mut w, "Cuirass");
    press(&mut w, "Part 0");
    let both = picture(&w, "Model");
    assert_eq!(of_hue(&both, GOLD[0]), 0);
    press(&mut w, "Import");
    let after = seen(&w);
    assert!(of_hue(&after, MOSS) > 500 && of_hue(&after, GOLD[0]) == 0);
}

#[test]
fn there_is_no_picture_of_a_model_with_more_parts_than_the_body() {
    let s = Scratch::new();
    let places = world(&s);
    plain(&s, "moss.png", (8, 8), MOSS);
    let nodes = [("one", 0.5), ("two", 1.5), ("three", 2.5)];
    let many = blocks(&s, "many", &nodes, "moss.png");
    let mut w = open(&card(), &s, Some(places));
    choose(&mut w, "thing 1");
    press(&mut w, "Edit Look");
    press(&mut w, "Make a Copy");
    press(&mut w, "Import Model…");
    put(&mut w, "File", &many);
    let has = |of: &str| w.find(&format!("Picture of {of}")).is_some();
    assert!(!has("Model") && has("Short Axe"));
}
