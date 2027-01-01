//! What is said while the world is read for the first map, and while a month is counted.

use lyceum_desk::Page;
use lyceum_window::At;

use crate::land::files::village;
use crate::land::map::{map, stands};
use crate::small::{at, open_on, rest, Scratch, Window, FORGED, HARVESTED};

#[test]
fn the_first_map_says_what_is_being_read_and_how_much_of_it_is_there() {
    let s = Scratch::new();
    stands(&s);
    let mut w = open_on(&s, Some(village(&s)));
    at(&mut w, 0, &Page::Month);
    let room = w.app_mut().room_mut().expect("the world is open");
    room.open(&map(""));
    w.once();
    let words = "Loading 0 of 9 placements";
    assert!(w.has(words), "{:?}", w.names());
    // The first frame that shows what stands is before the land under it was read.
    while !w.has("World map") {
        assert!(!w.has("The map can't be drawn because of a graphics card error."));
        std::thread::yield_now();
        w.once();
    }
    assert!(
        !w.has(words) && w.has("Loading terrain…"),
        "{:?}",
        w.names()
    );
    rest(&mut w);
    assert!(!w.has("Loading terrain…"), "{:?}", w.names());
}

#[test]
fn no_number_of_another_month_is_shown_as_this_months() {
    let s = Scratch::new();
    stands(&s);
    let mut w = open_on(&s, Some(village(&s)));
    // Besides the list of where to go there is the list's own line, and the map's.
    for (page, here) in [
        (Page::list("weapon skill = axe"), "In February 2001"),
        (map(""), "Unchanged"),
    ] {
        let names = [At::nth("Added", 0), At::nth("Things", 0), At::nth(here, 0)];
        let numbers = |w: &Window| {
            let all = names.iter().map(|n| w.reads(n.clone()).map(str::to_owned));
            all.collect::<Vec<_>>()
        };
        at(&mut w, FORGED, &page);
        let was = numbers(&w);
        // The one frame that is seen before the month is counted, or just when it is.
        let room = w.app_mut().room_mut().expect("the world is open");
        room.go_to(HARVESTED);
        w.once();
        let first = numbers(&w);
        rest(&mut w);
        let all = numbers(&w);
        assert!(all.iter().all(Option::is_some) && all != was, "{all:?}");
        let is = first.iter().zip(&all).all(|(f, a)| f.is_none() || f == a);
        assert!(is, "{first:?} before {all:?}, after {was:?}");
    }
}
