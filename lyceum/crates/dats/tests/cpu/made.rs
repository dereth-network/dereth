//! Behaviour: none (tooling: the data files of a world's months)
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use dereth_dat::overlay::OverlayDir;
use dereth_dat::{ClassicDat, DatFile, ModernDat, ITERATION_LIST};
use dereth_datfetch::INCOMPLETE;
use dereth_primitives::DataId;
use dereth_restore::recipe::{build, Recipe};
use lyceum_dats::{File, Month, Places, State, Whose};

use crate::toy::{all, Records, World, GRAY, IMAGE, INFO, LAND, LAYERS, LAYOUT, OWN_PICTURE, ROOM};

/// The month at `at` as the recipe's own builder makes it: an overlay over the pair, and nothing
/// for a file the recipe doesn't name.
fn built(world: &World, at: usize) -> [Records; 3] {
    let recipe = Recipe::from_json(&toml::from_str(LAYERS[at].1).unwrap()).unwrap();
    let base = |name: &str, iteration: u32| {
        Some(match (name, iteration) {
            ("portal", 12) => ClassicDat::Portal.in_dir(&world.at("classic")),
            ("cell", 11) => ClassicDat::Cell.in_dir(&world.at("classic")),
            ("portal", 40) => ModernDat::Portal.in_dir(&world.at("today")),
            ("cell", 30) => ModernDat::Cell.in_dir(&world.at("today")),
            ("local", 1) => ModernDat::Local.in_dir(&world.at("today")),
            _ => return None,
        })
    };
    let dir = world.at(&format!("built-{at}"));
    std::fs::create_dir_all(&dir).unwrap();
    let image = world.at("captures").join(IMAGE).join("image.jpg");
    let capture = |id: &str| match id {
        IMAGE => image.is_file().then(|| image.clone()),
        _ => Some(world.capture(id)),
    };
    build(&recipe, &base, &capture, &dir, "a month").unwrap();
    let overlay = OverlayDir::new(&dir).unwrap();
    let files = [
        ("portal", ModernDat::Portal),
        ("cell", ModernDat::Cell),
        ("local", ModernDat::Local),
    ];
    files.map(|(name, target)| {
        let Some(file) = recipe.files.get(name) else {
            return Records::new();
        };
        let base = DatFile::open(&base(name, file.base).unwrap()).unwrap();
        let layer = overlay.layer_over(target, &base, None).unwrap().unwrap();
        let month = base.layered(Arc::new(layer));
        let ids = month.iter_ids().filter(|id| *id != ITERATION_LIST);
        ids.map(|id| (id.raw(), month.read(id).unwrap())).collect()
    })
}

#[test]
fn every_month_is_what_its_recipe_makes_of_the_captures() {
    let world = World::new("dats-made");
    let months = world.months(world.places());
    assert_eq!(months.state(0), State::Making { done: 0, of: 3 });
    months.want(&[4, 2, 0, 1, 3]);
    months.wait();
    for at in 0..5 {
        assert_eq!(months.state(at), State::Own, "{at}");
        let month = months.own(at).unwrap().unwrap();
        let expected = built(&world, at);
        for file in File::ALL {
            assert_eq!(all(&month, file), expected[file as usize], "{at} {file:?}");
            let sizes = month
                .sizes(file)
                .map(|(id, size)| (id.raw(), size as usize));
            let records = expected[file as usize].iter();
            assert!(
                sizes.eq(records.map(|(id, r)| (*id, r.len()))),
                "{at} {file:?}"
            );
        }
    }
    // Before Throne of Destiny there is no language file; after it this month's layout shows the
    // month's own picture.
    let read = |at: usize| {
        let month = months.own(at).unwrap().unwrap();
        month.read(File::Local, DataId(LAYOUT))
    };
    let shows = [LAYOUT, OWN_PICTURE].map(u32::to_le_bytes).concat();
    assert_eq!((read(3), read(4)), (None, Some(shows)));
    // The last is a pair as it is, and there is nothing to make.
    assert_eq!(months.state(5), State::Own);
    let last = months.own(5).unwrap().unwrap();
    let stone = last.read(File::Portal, DataId(0x0100_0001));
    assert_eq!(stone.as_deref(), Some(&b"a stone of today"[..]));
    assert!(!last.has(File::Cell, ITERATION_LIST));
}

#[test]
fn a_months_models_are_read_as_the_client_reads_data_files() {
    let world = World::new("dats-store");
    let months = world.months(world.places());
    months.want(&[0, 1, 2, 3, 4]);
    months.wait();
    for at in 0..5 {
        let month = months.own(at).unwrap().unwrap();
        let store = month.store().unwrap();
        let portal = store.portal_file();
        assert_eq!(portal.era(), month.era(), "{at}");
        let ids = portal.iter_ids().filter(|id| *id != ITERATION_LIST);
        let has: Records = ids.map(|id| (id.raw(), portal.read(id).unwrap())).collect();
        assert_eq!(has, all(&month, File::Portal), "{at}");
    }
    // One of them had something otherwise, and one hadn't something that its pair has.
    let [first, last] = [0, 4].map(|at| months.own(at).unwrap().unwrap());
    let stone = |m: &Month| m.store().unwrap().portal_file().read(DataId(0x0100_0002));
    assert_eq!(stone(&first).unwrap(), b"a tent");
    assert_ne!(stone(&last).unwrap(), b"a tent");
    assert!(first
        .store()
        .unwrap()
        .portal_file()
        .read(DataId(0x0100_0003))
        .is_err());
}

#[test]
fn a_capture_is_read_once_for_all_months() {
    let world = World::new("dats-once");
    let first = world.months(world.places());
    first.want(&[0, 1, 2]);
    first.wait();
    let kept = std::fs::metadata(world.at("store/records")).unwrap().len();
    drop(first);
    world.lose_captures();
    // Another start of the program, and the captures are gone: a month that needs no other is made
    // of what they had, and one that is made is as it was.
    let again = world.months(world.places());
    assert_eq!(again.state(1), State::Own);
    assert_eq!(again.state(3), State::Making { done: 2, of: 3 });
    again.want(&[3]);
    again.wait();
    assert_eq!(again.state(3), State::Own);
    assert_eq!(
        std::fs::metadata(world.at("store/records")).unwrap().len(),
        kept
    );
    let fourth = again.own(3).unwrap().unwrap();
    let house = fourth.read(File::Portal, DataId(0x0100_0002));
    assert_eq!(house.as_deref(), Some(&b"a house"[..]));
    // And one that needs others says how much that is.
    let bytes = world.packed("portal-late") + world.packed("cell-late");
    assert_eq!(again.state(4), State::Needs { bytes });
}

/// The records two months had differently, found by reading all of both.
fn by_reading(a: &Month, b: &Month, file: File) -> Vec<DataId> {
    let (a, b) = (all(a, file), all(b, file));
    let mut ids: Vec<u32> = a.iter().chain(&b).map(|r| r.0).collect();
    ids.sort_unstable();
    ids.dedup();
    let of = |all: &Records, id: u32| all.iter().find(|r| r.0 == id).map(|r| r.1.clone());
    ids.retain(|id| of(&a, *id) != of(&b, *id));
    ids.into_iter().map(DataId).collect()
}

#[test]
fn what_two_months_had_differently_is_known_from_their_lists() {
    let world = World::new("dats-differs");
    let months = world.months(world.places());
    months.want(&[0, 1, 2, 3, 4]);
    months.wait();
    let own = |at: usize| months.own(at).unwrap().unwrap();
    for (a, b) in [(0, 1), (1, 0), (1, 2), (0, 3), (2, 3), (4, 5), (2, 2)] {
        let (one, other) = (own(a), own(b));
        let differ = one.differs(&other).expect("they are of one pair");
        assert_eq!(
            differ.portal,
            by_reading(&one, &other, File::Portal),
            "{a} {b}"
        );
        assert_eq!(differ.cell, by_reading(&one, &other, File::Cell), "{a} {b}");
    }
    assert_eq!(own(3).differs(&own(4)), None);
}

#[test]
fn it_is_known_what_each_month_changed_once_it_and_the_one_before_are_here() {
    let world = World::new("dats-learned");
    let months = world.months(world.places());
    months.want(&[1]);
    months.wait();
    assert_eq!(months.index().known(), 0);
    months.want(&[0, 2, 3, 4]);
    months.wait();
    let index = months.index();
    assert_eq!(index.known(), 6);
    let ids = |n: &lyceum_dats::Numbers| n.iter().map(DataId::raw).collect::<Vec<_>>();
    // The first month has all of its files new.
    let first = index.month(0).unwrap();
    assert_eq!(ids(&first.of(File::Portal).new), [0x0100_0001, 0x0100_0002]);
    let second = index.month(1).unwrap();
    assert_eq!(ids(&second.of(File::Portal).new), [0x0100_0009, GRAY]);
    assert!(second.of(File::Cell).new.is_empty());
    assert_eq!(ids(&second.of(File::Cell).changed), [ROOM + 1, LAND]);
    let fourth = index.month(3).unwrap();
    assert_eq!(ids(&fourth.of(File::Portal).gone), [0x0100_0009, GRAY]);
    // Where the layout changes, only landblocks can be told to have changed.
    let fifth = index.month(4).unwrap();
    assert!(fifth.anew && !fourth.anew);
    assert_eq!(ids(&fifth.of(File::Cell).changed), [0x1235_FFFF]);
    assert_eq!(ids(&fifth.of(File::Portal).gone), [0x0100_0003]);
    assert!(fifth.of(File::Portal).changed.is_empty());
    assert_eq!(ids(&fifth.of(File::Local).new), [LAYOUT, 0x2300_0001]);
    let sixth = index.month(5).unwrap();
    assert_eq!(ids(&sixth.of(File::Local).changed), [LAYOUT]);
    let tree = DataId(0x0100_0009);
    assert_eq!(index.had(File::Portal, tree), Some(vec![(1, 3)]));
    let creature = DataId(0x0200_0001);
    assert_eq!(index.had(File::Portal, creature), Some(vec![(5, 6)]));
    // The next start of the program knows it at once.
    drop(months);
    let again = world.months(world.places());
    assert_eq!(again.index(), index);
}

#[test]
fn a_month_is_shown_with_the_nearest_files_there_are() {
    let world = World::new("dats-nearest");
    let months = world.months(world.places());
    let whose = |at: usize| months.nearest(at).unwrap().1;
    let classic = dereth_dat::ContainerEra::Classic;
    assert_eq!(whose(1), Whose::Pair(classic));
    // One of the other layout is no month's nearest while there is one of its own.
    assert_eq!(whose(4), Whose::Month(5));
    months.want(&[0]);
    months.wait();
    assert_eq!(
        (whose(0), whose(1), whose(3)),
        (Whose::Own, Whose::Month(0), Whose::Month(0))
    );
    months.want(&[3]);
    months.wait();
    assert_eq!((whose(1), whose(2)), (Whose::Month(0), Whose::Month(3)));
    // Two who ask see the same files, so that nothing is read twice.
    let [a, b] = [1, 0].map(|at| months.nearest(at).unwrap().0);
    assert!(Arc::ptr_eq(&a, &b));
    // With only today's files every month is shown on those.
    let mut places = world.places();
    (places.store, places.pairs) = (world.at("other"), vec![world.at("today")]);
    let today = world.months(places.clone());
    assert_eq!(today.nearest(0).unwrap().1, Whose::Month(5));
    assert_eq!(
        today.state(0),
        State::NoPair {
            portal: 12,
            cell: 11,
            local: None
        }
    );
    places.pairs.clear();
    assert!(world.months(places).nearest(0).is_err());
}

#[test]
fn what_lies_beside_a_folder_is_found_as_in_the_launchers_library() {
    let world = World::new("beside");
    let named = [world.at("today")];
    let of = world.at("world").join("world.toml");
    let places = Places::new(&of, &named, &world.at("cache"), &world.at("kept"));
    // The list of captures the program knows isn't the little world's.
    let places = Places {
        catalogue: world.places().catalogue,
        net: None,
        ..places
    };
    let months = world.months(places.clone());
    months.want(&[0]);
    months.wait();
    assert_eq!([0, 5].map(|at| months.state(at)), [State::Own, State::Own]);
    assert_eq!(
        all(&months.own(0).unwrap().unwrap(), File::Cell),
        built(&world, 0)[1]
    );
    // The folder that has them all may be the one that is named.
    let whole = [world.at("today").parent().unwrap().to_owned()];
    let of_whole = Places::new(&of, &whole, &world.at("cache"), &world.at("kept"));
    let of_whole = Places {
        catalogue: world.places().catalogue,
        net: None,
        ..of_whole
    };
    let found = world.months(of_whole);
    found.want(&[0]);
    found.wait();
    assert_eq!([0, 5].map(|at| found.state(at)), [State::Own, State::Own]);
    drop(found);
    // What was learned is the world's own, and what was made is every world's.
    assert!(world.at("kept").join("restore.index").is_file());
    assert!(places.store.starts_with(world.at("cache")) && places.store.is_dir());
    // One that the world brings is as good.
    drop(months);
    let index = world.at("world").join("restore.index");
    std::fs::rename(world.at("kept").join("restore.index"), index).unwrap();
    std::fs::remove_dir_all(world.at("cache")).unwrap();
    world.lose_captures();
    let months = world.months(places);
    assert!(months.index().month(0).is_some());
    assert_ne!(months.state(0), State::Own);
}

#[test]
fn a_block_says_how_many_of_its_rooms_the_month_hasnt() {
    let world = World::new("dats-rooms");
    let months = world.months(world.places());
    months.want(&[0, 1, 2]);
    months.wait();
    let rooms = |at: usize, block: u16| months.own(at).unwrap().unwrap().rooms(block);
    let home = u16::try_from(INFO >> 16).unwrap();
    // Those that no file has are the ones that are lacking.
    assert_eq!((rooms(0, home), rooms(1, home)), ((4, 1), (4, 1)));
    assert_eq!((rooms(2, 0x1235), rooms(0, 0x1235)), ((1, 0), (0, 0)));
}

#[test]
fn a_months_own_picture_comes_with_its_image_file_and_nobody_gets_that() {
    let world = World::new("dats-image");
    let host = world.host();
    let places = Places {
        net: Some(Arc::clone(&host) as _),
        ..world.places()
    };
    let picture = |months: &lyceum_dats::Months| {
        months.want(&[4]);
        months.wait();
        assert_eq!(months.state(4), State::Own);
        let month = months.own(4).unwrap().unwrap();
        month.read(File::Portal, DataId(OWN_PICTURE)).unwrap()
    };
    // Without it the month shows the picture its recipe names instead, under the same number.
    let months = world.months(places.clone());
    months.get(4);
    let instead = [OWN_PICTURE, 6, 0].map(u32::to_le_bytes).concat();
    assert_eq!(picture(&months), instead);
    assert_eq!(host.asked(), 0);
    drop(months);
    // Once the file is here the month is made with it, and that one is kept beside the other.
    world.put_image();
    let months = world.months(places.clone());
    assert!(matches!(months.state(4), State::Making { .. }));
    let own = picture(&months);
    assert_eq!(own[..8], instead[..8]);
    let image = std::fs::read(world.at("captures").join(IMAGE).join("image.jpg")).unwrap();
    assert_eq!(own[24..], image);
    drop(months);
    world.lose_captures();
    assert_eq!(world.months(places).state(4), State::Own);
}

#[test]
fn a_month_with_a_step_of_a_later_version_is_told_of_and_the_others_are_as_they_were() {
    let world = World::new("dats-later");
    let recipe = world.at("world/1").join("restore.toml");
    let text = LAYERS[1].1.replace("adds =", "paints =");
    std::fs::write(recipe, text).unwrap();
    let months = world.months(world.places());
    months.want(&[0, 1, 2, 3, 4]);
    months.wait();
    let why = "restore.toml: this version doesn't know step 2 of the portal file (paints)";
    assert_eq!(months.state(1), State::Never(why.to_owned()));
    for at in [0, 2, 3, 4, 5] {
        assert_eq!(months.state(at), State::Own, "{at}");
    }
    // It is shown with the files of the month before it, and what it changed is told of the next.
    assert_eq!(months.nearest(1).unwrap().1, Whose::Month(0));
    let index = months.index();
    assert!(index.month(1).is_none() && index.known() == 5);
    let tree = DataId(0x0100_0009);
    assert!(index.month(2).unwrap().of(File::Portal).new.has(tree));
    assert_eq!(index.had(File::Portal, tree), Some(vec![(2, 3)]));
    // With nothing made yet it is shown with files of the layout it is of.
    let mut places = world.places();
    places.store = world.at("other");
    places.pairs.reverse();
    let classic = dereth_dat::ContainerEra::Classic;
    let months = world.months(places);
    assert_eq!(months.nearest(1).unwrap().1, Whose::Pair(classic));
}

#[test]
fn files_that_are_downloaded_later_are_taken_once_they_are_whole() {
    let world = World::new("dats-later");
    let library = world.at("library");
    std::fs::create_dir_all(&library).unwrap();
    let tells = Arc::new(AtomicUsize::new(0));
    let tell = Arc::clone(&tells);
    let places = Places {
        pairs: Vec::new(),
        libraries: vec![library.clone()],
        ..world.places()
    };
    let months = world.months_told(places, move || {
        tell.fetch_add(1, Ordering::SeqCst);
    });
    months.want(&[0]);
    months.wait();
    assert!(matches!(months.state(0), State::NoPair { .. }));
    assert!(months.nearest(0).is_err());
    let (made, at) = (months.made(), library.join("classic"));
    // It is being downloaded: its files are there, and nobody knows whether they are all right.
    std::fs::write(world.at("classic").join(INCOMPLETE), "").unwrap();
    std::fs::rename(world.at("classic"), &at).unwrap();
    months.look_again();
    assert!(matches!(months.state(0), State::NoPair { .. }));
    assert_eq!(tells.load(Ordering::SeqCst), 0);
    std::fs::remove_file(at.join(INCOMPLETE)).unwrap();
    months.look_again();
    // What was wanted before is made by itself, and whoever shows the month sees that it is.
    months.wait();
    assert_eq!(months.state(0), State::Own);
    assert_ne!(months.made(), made);
    assert!(tells.load(Ordering::SeqCst) > 0);
    assert!(months.nearest(0).is_ok());
}

#[test]
fn data_files_are_found_two_folders_below_a_named_one() {
    let world = World::new("dats-deep");
    let games = world.at("games");
    std::fs::create_dir_all(games.join("dats")).unwrap();
    std::fs::create_dir_all(games.join("one/more")).unwrap();
    std::fs::rename(world.at("today"), games.join("dats/today")).unwrap();
    std::fs::rename(world.at("classic"), games.join("one/more/classic")).unwrap();
    let months = world.months(Places {
        pairs: vec![games],
        ..world.places()
    });
    assert_eq!(months.state(5), State::Own);
    // Three are too many.
    assert!(matches!(months.state(0), State::NoPair { .. }));
}

#[test]
fn a_month_that_is_its_files_as_they_are_names_their_language_file_too() {
    let world = World::new("dats-language");
    let patch = world.at("world/5").join("patch.toml");
    let named = |n: u32| {
        let text =
            format!("portal_iteration = 40\ncell_iteration = 30\nlocal_English_iteration = {n}\n");
        std::fs::write(&patch, text).unwrap();
        let mut places = world.places();
        places.store = world.at(&format!("store-{n}"));
        world.months(places).state(5)
    };
    assert_eq!(named(1), State::Own);
    let (portal, cell, local) = (40, 30, Some(2));
    assert_eq!(
        named(2),
        State::NoPair {
            portal,
            cell,
            local
        }
    );
}

#[test]
fn a_first_month_that_only_its_world_file_speaks_for_is_shown() {
    let world = World::new("dats-first");
    let first = world.at("world/0");
    std::fs::remove_file(first.join("restore.toml")).unwrap();
    assert!(matches!(
        world.months(world.places()).state(0),
        State::Never(_)
    ));
    let base = first.join("world.toml");
    std::fs::write(
        &base,
        "[land]\nportal_iteration = 12\ncell_iteration = 11\n",
    )
    .unwrap();
    let months = world.months(Places {
        base: base.clone(),
        ..world.places()
    });
    assert_eq!(months.state(0), State::Own);
    // So is one of a world that begins in it: that one's file speaks for it.
    let begun = world.at("begun").join("world.toml");
    std::fs::create_dir_all(world.at("begun")).unwrap();
    let from = "[from]\nworld = \"../world/0/world.toml\"\nkey = \"isle\"\nmonth = \"base\"\n";
    std::fs::write(&begun, from).unwrap();
    let places = Places::new(&begun, &[], &world.at("cache"), &world.at("kept"));
    assert_eq!(places.base, base);
}
