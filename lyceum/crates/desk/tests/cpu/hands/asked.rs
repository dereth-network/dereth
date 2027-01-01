//! Another program asks for a thing to be shown: the window opens at it, and one that is open
//! already goes there.

use std::sync::mpsc::channel;

use lyceum_annals::Read as _;
use lyceum_desk::{At, Desk, Opening, Page};

use crate::small::{open_as, opening, rest, seven, write, Scratch, Window, FORGED, HARVESTED};

const ROWS: &str = "small/patches/2001-01-forge/packs/own/rows.toml";

fn at(item: &str, month: &str) -> At {
    At {
        item: (!item.is_empty()).then(|| item.to_owned()),
        month: Some(month.to_owned()),
    }
}

/// The thing at the right.
fn shown(w: &Window) -> String {
    let room = w.app().room().expect("the world is open");
    let view = room.picture().view();
    let name = room.thing().map(|t| view.item_name(t).to_owned());
    name.unwrap_or_default()
}

fn says(w: &Window, words: &str) -> bool {
    w.names().iter().any(|n| n.contains(words))
}

#[test]
fn a_window_opens_at_what_was_asked_for_and_goes_to_what_is_asked_for_later() {
    let s = Scratch::new();
    write(&s);
    let (asks, asked) = channel();
    let world = lyceum_desk::Opening {
        asked: Some(asked),
        ..opening(&s)
    };
    let month = |w: &Window, at: usize| {
        let room = w.app().room().expect("the world is open");
        room.world().annals.layers[at].id.clone()
    };
    asks.send(at("thing 1", "2001-01-forge")).unwrap();
    let mut w = open_as(world);
    rest(&mut w);
    assert_eq!(shown(&w), "thing 1");
    let here = |w: &Window| w.app().room().expect("the world is open").at();
    assert_eq!(here(&w), FORGED);
    // What the person did stays.
    seven(&mut w);
    let later = month(&w, HARVESTED);
    asks.send(at("thing 4", &later)).unwrap();
    w.wake();
    rest(&mut w);
    assert_eq!((shown(&w).as_str(), here(&w)), ("thing 4", HARVESTED));
    let room = w.app().room().expect("the world is open");
    assert_eq!(room.picture().work.acts().len(), 1);
    assert_eq!(room.page(), Page::list("thing 4"));
    // Without a thing or a month it only comes forward.
    asks.send(At::default()).unwrap();
    w.wake();
    rest(&mut w);
    assert_eq!((shown(&w).as_str(), here(&w)), ("thing 4", HARVESTED));
}

#[test]
fn a_thing_written_since_the_world_was_read_is_shown_and_one_that_wasnt_is_told() {
    let s = Scratch::new();
    write(&s);
    let (asks, asked) = channel();
    let mut w = open_as(Opening {
        asked: Some(asked),
        ..opening(&s)
    });
    let ask = |w: &mut Window| {
        asks.send(at("thing 77", "2001-01-forge")).unwrap();
        w.wake();
        w.wait_for("what is asked for", |d: &Desk| !d.is_waiting());
        rest(w);
    };
    ask(&mut w);
    assert!(
        says(&w, "The world has no thing 77 yet."),
        "{:?}",
        w.names()
    );
    let rows = std::fs::read_to_string(s.path().join(ROWS)).unwrap();
    s.put(
        ROWS,
        &format!("{rows}[[thing]]\nclass = 77\ntype = \"Blade\"\nstring.Name = \"Late Axe\"\n"),
    );
    ask(&mut w);
    assert_eq!(shown(&w), "thing 77", "{:?}", w.names());
}
