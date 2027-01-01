//! Behaviour: none (tooling: the data files of a world's months)
use std::path::{Path, PathBuf};

use dereth_dat::overlay::{OverlayDir, OverlayWriter};
use dereth_dat::{DatFile, ModernDat};
use dereth_pack::land::{BuiltLand, WorldLand, LAND_RECORD};
use dereth_primitives::DataId;
use lyceum_dats::{File, Months, Places, State, Whose};

use crate::toy::{World, LAND};

/// The land the world asks for, made by the recipe of this number.
fn asks(recipe: u8) -> WorldLand {
    WorldLand {
        format_version: 2,
        key: "a-world".to_owned(),
        land_format: Some(1),
        converter_args: Vec::new(),
        recipe: [recipe; 32],
        recipes: None,
    }
}

/// A land in the folder `at` over today's files: the home landblock is another, and one of the
/// files' own is gone.
fn build(world: &World, at: &Path, recipe: u8) {
    std::fs::create_dir_all(at).unwrap();
    let over = OverlayDir::new(at).unwrap();
    let writer = |file: ModernDat| {
        let base = file.in_dir(&world.at("today"));
        let name = base.file_name().unwrap().to_str().unwrap().to_owned();
        let base = DatFile::open(&base).unwrap();
        OverlayWriter::open_or_create(&over.container(file), &base, &name, "a-world", 1).unwrap()
    };
    let mut cell = writer(ModernDat::Cell);
    cell.put(DataId(LAND), b"a land of its own", 1, 1, 1)
        .unwrap();
    cell.tombstone(DataId(0x1234_0100), u32::MAX, 1).unwrap();
    cell.flush(1).unwrap();
    let built = BuiltLand {
        format: 1,
        revision: 1,
        recipe: asks(recipe).recipe_hex(),
        recipe_generation: 1,
        land: 1001,
        world: "a-world land 1001".to_owned(),
        content: "0".repeat(64),
    };
    let mut portal = writer(ModernDat::Portal);
    portal
        .put(DataId(LAND_RECORD), &built.record(), 1, 1, 1)
        .unwrap();
    portal.flush(1).unwrap();
}

/// The months of the world on its own land, with the files in `library`.
fn months(world: &World, library: PathBuf) -> Months {
    let mut places = world.places();
    let list = places.catalogue.as_mut().unwrap();
    for set in list.sets.iter_mut().filter(|s| s.id == "end-of-retail") {
        (set.iterations.portal, set.iterations.cell) = (Some(40), Some(30));
    }
    world.months(Places {
        land: Some(Ok(asks(7))),
        libraries: vec![library],
        ..places
    })
}

#[test]
fn a_world_on_a_land_of_its_own_is_shown_with_that_or_with_none() {
    let world = World::new("dats-own");
    let library = world.at("library");
    // What isn't its land is no stand-in: one of another recipe, and one that isn't finished.
    build(&world, &library.join("another").join("overlay"), 6);
    build(&world, &library.join(".building").join("overlay"), 7);
    let months = months(&world, library.clone());
    assert!(months.is_own_land());
    for at in 0..6 {
        assert_eq!(months.state(at), State::NoLand);
        assert!(months.nearest(at).is_err());
        assert!(months.own(at).unwrap().is_none());
    }
    let before = months.made();
    build(&world, &library.join("mine").join("overlay"), 7);
    months.look_again();
    assert_ne!(months.made(), before);
    for at in 0..6 {
        assert_eq!(months.state(at), State::Own);
        let (month, whose) = months.nearest(at).unwrap();
        assert_eq!(whose, Whose::Own);
        let read = |file, id| month.read(file, DataId(id));
        assert_eq!(read(File::Cell, LAND).unwrap(), b"a land of its own");
        assert_eq!(
            read(File::Portal, 0x0100_0001).unwrap(),
            b"a stone of today"
        );
        assert!(!month.has(File::Cell, DataId(0x1234_0100)));
        assert!(!month.all(File::Cell).any(|id| id.raw() == 0x1234_0100));
    }
}

#[test]
fn no_month_changes_a_land_of_the_world_s_own() {
    let world = World::new("dats-own-same");
    let library = world.at("library");
    build(&world, &library.join("mine"), 7);
    let months = months(&world, library);
    // Whatever its layers say of files is of no use there.
    months.wait();
    months.want(&[0]);
    months.wait();
    let index = months.index();
    for at in 1..6 {
        let did = index.month(at).expect("known");
        assert!(File::ALL.iter().all(|f| did.of(*f).is_empty()), "{at}");
    }
}

#[test]
fn a_world_whose_land_does_not_read_says_so_and_shows_none() {
    let world = World::new("dats-own-wrong");
    let months = world.months(Places {
        land: Some(Err("its [land] is wrong".to_owned())),
        ..world.places()
    });
    assert_eq!(
        months.state(0),
        State::Never("its [land] is wrong".to_owned())
    );
    assert!(months.nearest(0).is_err());
}

#[test]
fn a_world_that_begins_in_another_is_on_the_land_of_that_one() {
    let world = World::new("dats-own-begun");
    let put = |within: &str, text: &str| {
        let file = world.at(within);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, text).unwrap();
        file
    };
    let land = "[land]\nland_format = 1\nrecipes = \"recipes.tsv\"\n";
    let head = "format_version = 2\nkey = \"isle\"\n";
    put("isle/world.toml", &format!("{head}{land}"));
    let from = "[from]\nworld = \"../isle/world.toml\"\nkey = \"isle\"\nmonth = \"2026-12-dawn\"\n";
    let own = put("own/world.toml", &format!("format_version = 1\n{from}"));
    let places = |of: &Path| Places::new(of, &[], &world.at("cache"), &world.at("kept"));
    let asks = places(&own).land.expect("a land of its own").unwrap();
    assert_eq!((asks.key.as_str(), asks.land_format), ("isle", Some(1)));
    let retail = put("retail/world.toml", "[land]\nportal_iteration = 2072\n");
    assert!(places(&retail).land.is_none());
}
