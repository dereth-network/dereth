//! Where characters start is told by the rule that says so, and shown on the map.

use std::collections::BTreeMap;

use dereth_assets::tables::{CharGen, StarterArea};
use dereth_primitives::{CellId, DataId, Frame, Position, Quat, Vec3};
use lyceum_desk::{Page, Places, Rules};

use crate::land::files::of;
use crate::small::{at, open_on, rest, write, Scratch, Window};
use crate::toy::{self, Toy};

/// The client's files offer the village and a room beneath it to who makes a character.
fn files(s: &Scratch) -> Places {
    const TABLE: DataId = DataId(0x0E00_0002);
    let area = |name: &str, cells: &[(u32, f32)]| StarterArea {
        name: name.to_owned(),
        locations: cells
            .iter()
            .map(|(cell, x)| {
                Position::new(
                    CellId(*cell),
                    Frame::new(Vec3::new(*x, 40.0, 20.0), Quat::IDENTITY),
                )
            })
            .collect(),
    };
    let table = CharGen {
        help_strings: Vec::new(),
        id: TABLE,
        second_data_id: DataId(0),
        starter_areas: vec![
            area("Ash Vale", &[(0x1010_002A, 140.0), (0x1010_002B, 130.0)]),
            area("The Academy", &[(toy::CHAMBER, 50.0)]),
        ],
        hg_table_marker: 1,
        heritage_order: Vec::new(),
        heritage_groups: BTreeMap::new(),
    };
    let mut toy = Toy::village();
    toy.put_portal(TABLE, table.encode());
    of(s, &toy)
}

/// The world with the rule that says who says it, on its page.
fn ruled(s: &Scratch, rule: &str, places: Option<Places>) -> Window {
    write(s);
    let gate = |class: u32, name: &str, cell: u32| {
        format!(
            "[[thing]]\nclass = {class}\nstring.Name = \"{name}\"\n\
             way.Out = {{ cell = {cell:#010X}, at = [40.0, 40.0, 20.0] }}\n"
        )
    };
    let rows = [
        format!("[[rules]]\nstart = \"{rule}\"\n"),
        gate(20, "Start: Far Camp", 0x8080_0001),
        gate(21, "Start: Far Camp #2", 0x8180_0001),
    ];
    s.put("small/base/starts.toml", &rows.concat());
    let mut w = open_on(s, places);
    at(&mut w, 0, &Page::Game(Rules::All));
    w.click("Start");
    rest(&mut w);
    w
}

fn says(w: &Window, words: &str) -> bool {
    w.names().iter().any(|n| n.contains(words))
}

#[test]
fn the_places_the_files_offer_are_told_and_shown_and_led_to() {
    let s = Scratch::new();
    let places = files(&s);
    let mut w = ruled(&s, "chargen", Some(places));
    assert!(
        w.has("Starting locations: Ash Vale, The Academy"),
        "{:?}",
        w.names()
    );
    let files = "Locations come from the client's DAT files and can't be changed here.";
    assert!(w.has(files), "{:?}", w.names());
    w.click("Show on Map");
    rest(&mut w);
    assert!(
        w.has("Starting locations") && w.has(files),
        "{:?}",
        w.names()
    );
    // A press on one leads there, out of doors or in.
    w.click("Starting location: The Academy");
    rest(&mut w);
    assert!(
        w.has("Dungeon 1010") && !says(&w, "location: Ash Vale"),
        "{:?}",
        w.names()
    );
    w.click("Exit Dungeon");
    rest(&mut w);
    assert!(says(&w, "location: Ash Vale"), "{:?}", w.names());
    w.click("Starting locations");
    rest(&mut w);
    assert!(!says(&w, "Starting location"), "{:?}", w.names());
}

#[test]
fn a_world_that_says_so_has_them_start_at_its_own_points() {
    let s = Scratch::new();
    let places = files(&s);
    let mut w = ruled(&s, "world", Some(places));
    assert!(w.has("Starting locations: Far Camp"), "{:?}", w.names());
    assert!(w.has("Locations come from the world's points of interest."));
    w.click("Show on Map");
    rest(&mut w);
    // It is told once, and not as the name of a place besides.
    assert!(w.has("Starting location: Far Camp") && !w.has("Start: Far Camp"));
}

#[test]
fn it_is_said_when_nothing_at_hand_can_tell() {
    let s = Scratch::new();
    let w = ruled(&s, "chargen", None);
    let words = "Starting locations come from the DAT files, which are missing.";
    assert!(w.has(words), "{:?}", w.names());
    assert!(!w.has("Show on Map"));
}
