//! Colors for a look that began as only a model.

use dereth_assets::motion::ClothingTable;
use dereth_assets::Decode as _;
use dereth_primitives::DataId;
use egui::{Key, Modifiers};
use lyceum_annals::brought::Says;
use toml::Value;

use super::dressed::{choose, open, toy, with_drudges, CLOAK, DUMMY, SPARE};
use super::files::of;
use super::own_models::blocks;
use super::own_textures::{half, plain};
use crate::small::{acts, nothing, press, put, reads, rest, Scratch, Window, FORGED};

/// The game's look that has the dyes of a chest.
const CHEST: DataId = DataId(0x1000_0055);
const LOOK: &str = "records/drudge.toml";
const TAKEN: &str = "dyes_like = 0x10000055";

fn text(w: &Window, path: &str) -> String {
    let room = w.app().room().expect("the world is open");
    let view = room.picture().view();
    let mut all = view.places(usize::MAX).into_iter();
    let place = all.find(|p| p.path == path);
    let place = place.unwrap_or_else(|| panic!("no {path}"));
    match view.brought(&place) {
        Ok(Some(Says::Text(text))) => text,
        other => panic!("{path}: {other:?}"),
    }
}

fn undo(w: &mut Window) {
    w.key_with(Modifiers::COMMAND, Key::Z);
    rest(w);
}

fn under(w: &Window, item: &str) -> Option<i64> {
    reads(w, item, "did.PaletteBase", FORGED).and_then(|v| Value::as_integer(&v))
}

/// On the page of a look for a drudge, which had only a model. The game's files have a look with the
/// dyes of a chest.
fn started() -> (Scratch, Window) {
    let s = Scratch::new();
    with_drudges(&s);
    let mut toy = toy();
    let of_cloak = toy.records()[0][&CLOAK.0].clone();
    let mut table = ClothingTable::decode_payload(CLOAK, &of_cloak).expect("a look");
    table.id = CHEST;
    toy.put_portal(CHEST, table.encode().expect("a small table"));
    let places = of(&s, &toy);
    let mut w = open(&nothing(), &s, Some(places));
    choose(&mut w, "thing 11");
    press(&mut w, "Edit Look");
    press(&mut w, "Add Look");
    (s, w)
}

#[test]
fn colors_are_added_to_what_is_drawn_as_armor_is_and_then_changed_as_any() {
    let (_s, mut w) = started();
    // The thing says what the colors go over, which the game needs to show them.
    assert_eq!(under(&w, "thing 11"), Some(0x0400_007E));
    assert_eq!(under(&w, "thing 12"), None);
    assert!(w.has("This look has no colors to choose from."));
    let before = text(&w, LOOK);
    press(&mut w, "Add Colors");
    assert!(text(&w, LOOK).contains(TAKEN), "{}", text(&w, LOOK));
    assert!(
        w.has("Gold") && w.has("Deep Sea") && !w.has("Add Colors"),
        "{:?}",
        w.names()
    );
    let taken = text(&w, LOOK);
    press(&mut w, "Deep Sea");
    press(&mut w, "Remove Color");
    assert!(text(&w, LOOK).contains("scheme = 2\nremove = true"));
    press(&mut w, "Reset Color");
    assert_eq!(text(&w, LOOK), taken);
    undo(&mut w);
    undo(&mut w);
    undo(&mut w);
    assert_eq!(text(&w, LOOK), before);
    assert!(w.has("Add Colors"), "{:?}", w.names());
}

#[test]
fn the_first_texture_with_dye_areas_brings_the_colors_in_the_same_step() {
    let (s, mut w) = started();
    let (before, done) = (text(&w, LOOK), acts(&w));
    press(&mut w, "Import Texture…");
    put(&mut w, "File", &plain(&s, "moss.png", (8, 8), [9, 200, 9]));
    put(&mut w, "Dye Areas", &half(&s, "where.png", (8, 8)));
    assert!(w.has("Import"), "{:?}", w.names());
    press(&mut w, "Import");
    assert_eq!(acts(&w), done + 1, "{:?}", w.names());
    assert!(text(&w, LOOK).contains(TAKEN), "{}", text(&w, LOOK));
    assert!(w.has("Gold"), "{:?}", w.names());
    undo(&mut w);
    assert_eq!(text(&w, LOOK), before);
}

#[test]
fn a_look_for_a_model_of_ones_own_names_it_so_that_the_files_find_it() {
    let (s, mut w) = started();
    choose(&mut w, "thing 12");
    plain(&s, "moss.png", (8, 8), [9, 200, 9]);
    press(&mut w, "Import Model");
    put(
        &mut w,
        "File",
        &blocks(&s, "post", &[("post", 0.5)], "moss.png"),
    );
    press(&mut w, "Import");
    choose(&mut w, "thing 12");
    press(&mut w, "Edit Look");
    press(&mut w, "Add Look");
    let look = text(&w, "records/drudge-chief.toml");
    assert!(
        look.contains("setup = \"post\"") && look.contains("model = \"post-part-0-lod-0\""),
        "{look}"
    );
    let wrong = |w: &Window| w.names().iter().any(|n| n.contains("not in the files"));
    assert!(w.has("Part 0") && !wrong(&w), "{:?}", w.names());
    // And its parts are changed as those of any other.
    press(&mut w, "Import Texture…");
    put(
        &mut w,
        "File",
        &s.path().join("moss.png").display().to_string(),
    );
    press(&mut w, "Import");
    let look = text(&w, "records/drudge-chief.toml");
    assert!(look.contains("\"moss\"]]"), "{look}");
    assert_eq!(look.matches("setup = ").count(), 1, "{look}");
    assert!(!wrong(&w), "{:?}", w.names());
    // As is one in the place of it, made for it, that can be dyed.
    press(&mut w, "Import Model…");
    put(
        &mut w,
        "File",
        &blocks(&s, "shell", &[("part_00", 0.5)], "moss.png"),
    );
    put(&mut w, "Dye Areas", &half(&s, "where.png", (8, 8)));
    press(&mut w, "Import");
    assert!(text(&w, "records/shell.toml").contains("body = \"post\""));
    let look = text(&w, "records/drudge-chief.toml");
    assert!(look.contains(TAKEN) && w.has("Gold"), "{:?}", w.names());
}

/// A creature with a palette of its own under it has the colors of its look from there, which what
/// is imported isn't drawn in.
#[test]
fn where_the_colors_of_a_look_change_no_imported_artwork_that_is_said() {
    let s = Scratch::new();
    with_drudges(&s);
    let rows = "small/base/rows.toml";
    let text = std::fs::read_to_string(s.path().join(rows)).expect("the rows");
    let name = "string.Name = \"Drudge\"\n";
    let own = format!(
        "{name}did.PaletteBase = 0x04000010\ndid.ClothingBase = {}\nint.PaletteTemplate = 1\n",
        CHEST.0
    );
    s.put(rows, &text.replace(name, &own));
    let mut toy = toy();
    let of_cloak = toy.records()[0][&CLOAK.0].clone();
    let mut table = ClothingTable::decode_payload(CLOAK, &of_cloak).expect("a look");
    table.id = CHEST;
    let on = table.clothing_bases[&DUMMY].clone();
    table.clothing_bases = [(SPARE, on)].into();
    toy.put_portal(CHEST, table.encode().expect("a small table"));
    let mut w = open(&nothing(), &s, Some(of(&s, &toy)));
    choose(&mut w, "thing 11");
    press(&mut w, "Edit Look");
    press(&mut w, "Make a Copy");
    let why = "The colors of this look don't change imported artwork.";
    press(&mut w, "Import Texture…");
    put(&mut w, "File", &plain(&s, "moss.png", (8, 8), [9, 200, 9]));
    assert!(w.has(why) && w.has("Import"), "{:?}", w.names());
    press(&mut w, "Import");
    // A texture of one's own has its name there.
    assert!(w.has("Moss") && !w.has("Texture"), "{:?}", w.names());
    press(&mut w, "Import Model…");
    let file = blocks(&s, "shell", &[("part_00", 0.5)], "moss.png");
    put(&mut w, "File", &file);
    assert!(w.has(why) && w.has("Import"), "{:?}", w.names());
}

#[test]
fn a_model_brings_colors_only_with_dye_areas() {
    let (s, mut w) = started();
    plain(&s, "moss.png", (8, 8), [9, 200, 9]);
    let file = blocks(
        &s,
        "shell",
        &[("part_00", 0.5), ("part_01", 1.5)],
        "moss.png",
    );
    press(&mut w, "Import Model…");
    let says = |w: &Window, what: &str| w.names().iter().any(|n| n.contains(what));
    assert!(says(&w, "where the one it replaces is") && !says(&w, "standing body"));
    put(&mut w, "File", &file);
    press(&mut w, "Import");
    assert!(!text(&w, LOOK).contains("dyes_like"), "{}", text(&w, LOOK));
    // Nothing of it is colored now, and the page says how it would be.
    let how = "To add colors, import a model with dye areas.";
    assert!(w.has(how) && !w.has("Add Colors"), "{:?}", w.names());
    press(&mut w, "Import Texture…");
    put(
        &mut w,
        "File",
        &s.path().join("moss.png").display().to_string(),
    );
    let why = "This model can't be dyed. Import a model with dye areas instead.";
    assert!(w.has(why) && w.has("Import"), "{:?}", w.names());
    press(&mut w, "Back");
    press(&mut w, "Import Model…");
    put(&mut w, "File", &file);
    put(&mut w, "Dye Areas", &half(&s, "where.png", (8, 8)));
    press(&mut w, "Import");
    assert!(text(&w, LOOK).contains(TAKEN), "{}", text(&w, LOOK));
    assert!(w.has("Gold") && !w.has(how), "{:?}", w.names());
}
