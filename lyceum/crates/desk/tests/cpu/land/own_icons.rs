//! Pictures of a person's own, brought in as icons: for an item, and for the colors of a look.

use dereth_assets::motion::ClothingTable;
use dereth_assets::Decode as _;
use dereth_primitives::DataId;
use egui::{Key, Modifiers};
use lyceum_annals::brought::{Place, Says};
use toml::Value;

use super::dressed::{choose, open, toy, world, CLOAK};
use super::files::{of, picture};
use super::own_textures::plain;
use crate::small::{acts, nothing, press, put, reads, rest, Scratch, Window, FORGED};

/// The icon of what is golden; what is as the sea has its own.
const GOLDEN: u32 = 0x0600_1111;
const SPARE: u32 = 0x0600_2222;
const LOOK: &str = "records/short-axe.toml";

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

/// The number the icon `name` has.
fn number(w: &Window, name: &str) -> i64 {
    let room = w.app().room().expect("a world is open");
    let numbers = room.picture().view().numbers();
    let all = &numbers["render-surface"];
    let of = all.iter().find(|n| n.0.ends_with(&format!(":{name}")));
    i64::from(*of.expect("it has a number").1)
}

fn icon(w: &Window, item: &str) -> Option<i64> {
    reads(w, item, "did.Icon", FORGED).and_then(|v| Value::as_integer(&v))
}

/// The axe in a golden cloak, whose look gives what is golden an icon.
fn golden() -> (Scratch, Window) {
    let s = Scratch::new();
    world(&s);
    let mut toy = toy();
    let of_cloak = toy.records()[0][&CLOAK.0].clone();
    let mut table = ClothingTable::decode_payload(CLOAK, &of_cloak).expect("a look");
    table.palette_templates.get_mut(&1).expect("gold").icon = DataId(GOLDEN);
    toy.put_portal(CLOAK, table.encode().expect("a small table"));
    for id in [GOLDEN, SPARE].map(DataId) {
        toy.put_portal(id, picture(id, 32, [200, 60, 60]));
    }
    let places = of(&s, &toy);
    let mut w = open(&nothing(), &s, Some(places));
    choose(&mut w, "thing 1");
    (s, w)
}

/// On the page of a copy of its look.
fn copied() -> (Scratch, Window) {
    let (s, mut w) = golden();
    press(&mut w, "Edit Look");
    press(&mut w, "Make a Copy");
    (s, w)
}

#[test]
fn a_picture_is_brought_in_as_the_icon_of_an_item_in_one_step_and_listed() {
    let (s, mut w) = golden();
    let had = icon(&w, "thing 1");
    w.key_with(Modifiers::COMMAND, Key::K);
    w.type_text("change icon").key(Key::Enter);
    rest(&mut w);
    press(&mut w, "Import Icon…");
    assert!(w.has("Short Axe"), "{:?}", w.names());
    put(
        &mut w,
        "File",
        &plain(&s, "fire_axe.png", (64, 48), [9, 200, 9]),
    );
    assert!(w.has("64 × 48 pixels"), "{:?}", w.names());
    press(&mut w, "Import");
    assert_eq!(acts(&w), 1, "{:?}", w.names());
    assert_eq!(paths(&w), ["art/fire-axe.png", "records/fire-axe.toml"]);
    let new = number(&w, "fire-axe");
    assert_eq!(icon(&w, "thing 1"), Some(new));
    // It is among the world's icons, and stays while the axe has it.
    press(&mut w, "Icons");
    assert!(w.has("Fire axe") && w.has("Used by"), "{:?}", w.names());
    press(&mut w, "Remove Fire axe");
    assert_eq!(acts(&w), 1);
    undo(&mut w);
    assert_eq!((icon(&w, "thing 1"), paths(&w)), (had, Vec::new()));
}

#[test]
fn a_color_gets_an_icon_of_ones_own_that_every_color_can_have() {
    let (s, mut w) = copied();
    let first = text(&w, LOOK);
    press(&mut w, "Import Icon…");
    let gold = plain(&s, "gold.png", (32, 32), [200, 180, 9]);
    put(&mut w, "File", &gold);
    press(&mut w, "Import");
    // Back at the look, whose first color has it.
    assert!(w.has("Choose Icon…"), "{:?}", w.names());
    let one = text(&w, LOOK);
    assert!(one.contains("scheme = 1\nicon = \"gold\""), "{one}");
    assert!(!one.contains("scheme = 2"), "{one}");
    press(&mut w, "Change icon of all 2 colors");
    press(&mut w, "Choose Icon…");
    assert!(w.has("Artwork") && w.has("Gold"), "{:?}", w.names());
    w.type_text("gold").key(Key::Enter);
    rest(&mut w);
    let all = text(&w, LOOK);
    assert_eq!(all.matches("icon = \"gold\"").count(), 2, "{all}");
    press(&mut w, "Icons");
    press(&mut w, "Remove Gold");
    assert!(text(&w, LOOK) == all && w.has("Short Axe"), "a look has it");
    undo(&mut w);
    assert_eq!(text(&w, LOOK), one);
    undo(&mut w);
    assert_eq!(text(&w, LOOK), first);
    assert_eq!(paths(&w), [LOOK]);
}

#[test]
fn the_icons_of_a_looks_colors_are_one_line_until_they_are_asked_for() {
    let (s, mut w) = copied();
    for (color, file) in [("Gold", "sun.png"), ("Deep Sea", "wave.png")] {
        press(&mut w, color);
        press(&mut w, "Import Icon…");
        put(&mut w, "File", &plain(&s, file, (32, 32), [200, 180, 9]));
        press(&mut w, "Import");
    }
    press(&mut w, "Icons");
    assert!(w.has("2 icons") && w.has("Short Axe"), "{:?}", w.names());
    assert!(!w.has("Sun") && !w.has("Wave"), "{:?}", w.names());
    press(&mut w, "Show Icons Short Axe");
    assert!(w.has("Sun") && w.has("Wave"), "{:?}", w.names());
    press(&mut w, "Hide Icons Short Axe");
    assert!(!w.has("Sun"), "{:?}", w.names());
    // One is found by its name as it is, and all of them by that of the look.
    let seek = |w: &mut Window, name: &str| {
        put(w, "Search by name", name);
        ["Sun", "Wave", "No results"].map(|n| w.has(n))
    };
    assert_eq!(seek(&mut w, "WAV"), [false, true, false]);
    assert_eq!(seek(&mut w, "short"), [true, true, false]);
    assert_eq!(seek(&mut w, "moon"), [false, false, true]);
}

#[test]
fn a_colors_icon_is_cleared_and_reset() {
    let (_s, mut w) = copied();
    let first = text(&w, LOOK);
    let all = w.names();
    let picture = all.iter().find(|n| n.starts_with("Icon in "));
    assert!(picture.is_some() && !w.has("The item's own"), "{all:?}");
    assert!(!w.has("Reset Icon"));
    press(&mut w, "Clear Icon");
    assert!(w.has("The item's own") && !w.has("Clear Icon"));
    assert!(
        text(&w, LOOK).contains("icon = 0x00000000"),
        "{}",
        text(&w, LOOK)
    );
    press(&mut w, "Reset Icon");
    assert_eq!(text(&w, LOOK), first);
    // The other color has none, and gets one of the game's.
    press(&mut w, "Deep Sea");
    assert!(w.has("The item's own"), "{:?}", w.names());
    press(&mut w, "Choose Icon…");
    w.type_text("2222");
    rest(&mut w);
    w.key(Key::Enter);
    rest(&mut w);
    let now = text(&w, LOOK);
    assert!(now.contains("scheme = 2\nicon = 0x06002222"), "{now}");
}

#[test]
fn a_picture_let_go_of_on_its_page_is_an_icon_and_what_a_texture_is_made_of_is_none() {
    let (s, mut w) = golden();
    plain(&s, "moss.png", (8, 8), [9, 200, 9]);
    w.drop_file(s.path().join("moss.png"));
    rest(&mut w);
    press(&mut w, "Import");
    assert!(w.has("Textures") && w.has("Moss"), "{:?}", w.names());
    press(&mut w, "Icons");
    assert!(w.has("None yet."), "{:?}", w.names());
    press(&mut w, "Import Icon…");
    plain(&s, "leaf.png", (8, 8), [9, 200, 9]);
    w.drop_file(s.path().join("leaf.png"));
    rest(&mut w);
    press(&mut w, "Import");
    let rows = text(&w, "records/leaf.toml");
    assert!(
        rows.contains("[[render-surface]]") && !rows.contains("texture"),
        "{rows}"
    );
    assert!(w.has("Leaf") && !w.has("Moss"), "{:?}", w.names());
    press(&mut w, "Remove Leaf");
    assert_eq!(paths(&w), ["art/moss.png", "records/moss.toml"]);
}
