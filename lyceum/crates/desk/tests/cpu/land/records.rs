//! What a month changed in the client's files is told on its page, and what a thing names that
//! those files haven't got yet is told with the thing and with the change that did it.

use lyceum_desk::{Page, Places};

use crate::land::files::{before, of, Closed};
use crate::small::{at, open_on, press, put, rest, write, Scratch, Window, FORGED, HARVESTED};
use crate::toy::{self, Toy};

/// A model that first comes with the harvest.
const CASK: u32 = 0x0200_0009;

/// Until the harvest the files lack the cask, and the land to the north is flat; the last month
/// changes nothing. The axe looks like a cask from the forge on.
fn world(s: &Scratch) -> Places {
    write(s);
    let path = "small/patches/2001-01-forge/packs/own/rows.toml";
    let rows = std::fs::read_to_string(s.path().join(path)).expect("the forge's rows");
    s.put(
        path,
        &rows.replace("Damage = 6", &format!("Damage = 6\ndid.Setup = {CASK}")),
    );
    let old = Toy::village();
    let mut new = Toy::village();
    new.put_portal(
        dereth_primitives::DataId(CASK),
        old.records()[0][&toy::TOWER.0].clone(),
    );
    new.put_land(toy::NORTH, |_, _| (12, 0));
    let mut places = of(s, &new);
    before(s, &mut places, &old);
    places
}

fn says(w: &Window, words: &str) -> bool {
    w.names().iter().any(|n| n.contains(words))
}

/// Has the page of the month at `month` look at what it changed.
fn look(w: &mut Window, month: usize) {
    at(w, month, &Page::Month);
    if w.has("This month's DAT file changes aren't known") {
        press(w, "This month's DAT file changes aren't known");
    }
}

#[test]
fn a_month_says_what_it_changed_in_the_files_once_it_is_asked() {
    let s = Scratch::new();
    let mut w = open_on(&s, Some(world(&s)));
    at(&mut w, HARVESTED, &Page::Month);
    // Nobody asked for files: none were made.
    assert!(w.has("DAT file changes") && !s.path().join("store").exists());
    look(&mut w, HARVESTED);
    assert!(w.has("DAT file changes (2)"), "{:?}", w.names());
    assert!(w.has("1 landblock with changed terrain") && w.has("1 model added"));
    // The first leads to the land, the second to what is drawn with the model.
    press(&mut w, "1 landblock with changed terrain");
    assert!(w.has("World map") && w.has("Terrain"));
    assert!(says(&w, "1011"), "{:?}", w.names());
    at(&mut w, HARVESTED, &Page::Month);
    press(&mut w, "1 model added");
    assert!(
        w.has("Short Axe") || says(&w, "Name, row 1"),
        "{:?}",
        w.names()
    );
    // The forge had the files of the month before it, and so has the month after the harvest.
    for month in [FORGED, 3] {
        look(&mut w, month);
        assert!(w.has("No DAT file changes this month"), "{:?}", w.names());
    }
    // The first month is where they begin.
    at(&mut w, 0, &Page::Month);
    assert!(!says(&w, "DAT file changes"));
}

#[test]
fn a_thing_says_what_the_files_of_its_month_havent_got() {
    let s = Scratch::new();
    let mut w = open_on(&s, Some(world(&s)));
    for month in 0..4 {
        look(&mut w, month);
    }
    let wrong = "Not in the DAT files until February 2001: Did: Setup 0x02000009";
    let choose = |w: &mut Window, item: &str, month: usize| {
        let room = w.app_mut().room_mut().expect("the world is open");
        room.go_to(month);
        let item = room.picture().view().item(item).expect("it was read");
        room.choose(item);
        rest(w);
    };
    choose(&mut w, "thing 1", FORGED);
    assert!(w.has(wrong), "{:?}", w.names());
    choose(&mut w, "thing 1", HARVESTED);
    assert!(!says(&w, "Not in the DAT files"));
    choose(&mut w, "thing 1", 0);
    assert!(!says(&w, "Not in the DAT files"));
    // What the world has wrong is its own affair; what a change adds is told with the changes.
    at(&mut w, 0, &Page::Changes);
    assert!(!w.has("Warnings"));
    choose(&mut w, "thing 1", FORGED);
    put(&mut w, "Did: Setup", "0x02000001");
    choose(&mut w, "thing 1", 0);
    at(&mut w, FORGED, &Page::Changes);
    assert!(!says(&w, "in the DAT files"), "{:?}", w.names());
    choose(&mut w, "thing 1", FORGED);
    put(&mut w, "Did: Setup", "0x0200000A");
    at(&mut w, FORGED, &Page::Changes);
    assert!(says(&w, "Never in the DAT files"), "{:?}", w.names());
}

#[test]
fn what_isnt_here_is_asked_for_with_its_size() {
    let s = Scratch::new();
    let mut places = world(&s);
    std::fs::remove_dir_all(s.path().join("captures")).expect("they were there");
    places.net = Closed::way();
    let mut w = open_on(&s, Some(places));
    at(&mut w, HARVESTED, &Page::Month);
    // The harvest's own are the pair; the month before it is what lacks.
    let needs = "Building January 2001's DAT files needs a 5 MB download. Download";
    assert!(w.has(needs), "{:?}", w.names());
    press(&mut w, "This month's DAT file changes aren't known");
    assert!(says(&w, "Couldn't build January 2001's DAT files: ") && says(&w, "Try Again"));
}
