//! A world on a land of its own: with that land, and until it is on this computer without any.

use std::path::Path;

use dereth_dat::overlay::{OverlayDir, OverlayWriter};
use dereth_dat::{DatFile, ModernDat};
use dereth_pack::land::{BuiltLand, WorldLand, LAND_RECORD};
use dereth_primitives::DataId;
use egui::Modifiers;
use lyceum_desk::{Page, Places};

use crate::land::files::village;
use crate::land::map::{show, stands};
use crate::small::{acts, at, open_on, reads, rest, Scratch, Window, FORGED};

const SMITH: &str = "spot 0x71010001";
const NEW: &str = "spot 0x71010800";
const LACKS: &str =
    "his world's own land isn't on this computer. Build it in the launcher's Library";

fn says(w: &Window, words: &str) -> bool {
    w.names().iter().any(|n| n.contains(words))
}

fn asks() -> WorldLand {
    WorldLand {
        format_version: 2,
        key: "small".to_owned(),
        land_format: Some(1),
        converter_args: Vec::new(),
        recipe: [7; 32],
        recipes: None,
    }
}

/// The small world, on a land of its own that is looked for in `library`.
fn own(s: &Scratch) -> Places {
    stands(s);
    let world = s.path().join("small/world.toml");
    let text = std::fs::read_to_string(world).expect("the world");
    s.put(
        "small/world.toml",
        &format!("{text}[land]\nland_format = 1\n"),
    );
    let mut places = village(s);
    let list = places.catalogue.as_mut().expect("a list");
    for set in list.sets.iter_mut().filter(|s| s.id == "end-of-retail") {
        (set.iterations.portal, set.iterations.cell) = (Some(40), Some(30));
    }
    Places {
        land: Some(Ok(asks())),
        libraries: vec![s.path().join("library")],
        ..places
    }
}

/// Builds that land, which is the village's.
fn build(s: &Scratch, at: &Path) {
    std::fs::create_dir_all(at).expect("a folder");
    let over = OverlayDir::new(at).expect("a folder for it");
    let base = ModernDat::Portal.in_dir(&s.path().join("today"));
    let name = base.file_name().and_then(|n| n.to_str()).expect("a name");
    let name = name.to_owned();
    let base = DatFile::open(&base).expect("the village's file");
    let at = over.container(ModernDat::Portal);
    let mut portal = OverlayWriter::open_or_create(&at, &base, &name, "small", 1).expect("a land");
    let built = BuiltLand {
        format: 1,
        revision: 1,
        recipe: asks().recipe_hex(),
        recipe_generation: 1,
        land: 1001,
        world: "small land 1001".to_owned(),
        content: "0".repeat(64),
    };
    let put = portal.put(DataId(LAND_RECORD), &built.record(), 1, 1, 1);
    put.expect("its record");
    portal.flush(1).expect("the file");
}

/// Puts a sword down beside the smith.
fn place(w: &mut Window) {
    show(w, SMITH, FORGED);
    at(w, FORGED, &Page::list("kind:thing long sword"));
    w.right_click("Name, row 1").click("Place on Map");
    rest(w);
    w.hold(Modifiers::NONE);
    let map = w.find("World map").expect("a map is shown");
    w.click(map.center() + egui::vec2(-60.0, 0.0));
    rest(w);
}

#[test]
fn without_its_land_the_map_says_so_and_nothing_is_put_down() {
    let s = Scratch::new();
    let places = own(&s);
    let mut w = open_on(&s, Some(places));
    show(&mut w, SMITH, FORGED);
    assert!(says(&w, LACKS), "{:?}", w.names());
    assert!(!says(&w, "retail") && !says(&w, "Throne of Destiny"));
    place(&mut w);
    assert!(says(&w, "Can't place this: "), "{:?}", w.names());
    assert_eq!((acts(&w), reads(&w, NEW, "class", FORGED)), (0, None));
    // The launcher builds it while the window is open.
    build(&s, &s.path().join("library/mine/overlay"));
    show(&mut w, SMITH, FORGED);
    w.click("Close message");
    rest(&mut w);
    w.click("Check Again");
    rest(&mut w);
    assert!(!says(&w, LACKS), "{:?}", w.names());
    place(&mut w);
    assert_eq!(acts(&w), 1);
}

#[test]
fn on_its_land_a_thing_is_put_down_as_high_as_that_is() {
    let s = Scratch::new();
    let places = own(&s);
    build(&s, &s.path().join("library/mine/overlay"));
    let mut w = open_on(&s, Some(places));
    place(&mut w);
    assert!(!says(&w, LACKS) && !says(&w, "No terrain") && !says(&w, "Showing the"));
    assert_eq!(acts(&w), 1, "{:?}", w.names());
    let at = reads(&w, NEW, "at", FORGED).expect("it stands there");
    let up = at
        .as_array()
        .and_then(|a| a[2].as_float())
        .expect("a height");
    assert!((up - 20.0).abs() < 0.01, "{up}");
}

#[test]
fn its_first_month_is_the_base_and_no_month_changes_data_files() {
    let s = Scratch::new();
    let places = own(&s);
    build(&s, &s.path().join("library/mine"));
    let mut w = open_on(&s, Some(places));
    let room = w.app().room().expect("the world is open");
    let names: Vec<&str> = (room.world().months.iter())
        .map(|m| m.name.as_str())
        .collect();
    assert_eq!(names[..2], ["Base", "January 2001"]);
    for month in [0, FORGED] {
        at(&mut w, month, &Page::Month);
        rest(&mut w);
        assert!(
            !says(&w, "DAT file") && !says(&w, "Launch"),
            "{:?}",
            w.names()
        );
    }
}
