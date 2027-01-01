//! How likely the entries of a list are, read and typed as percentages: what is stored stays in the
//! list's own numbers. And what a loot table gives, rolled by a server.

use std::sync::Arc;

use egui::Key;
use lyceum_desk::{Opening, Page};
use lyceum_play::Stage as At;

use crate::common::plays;
use crate::played::Stage;
use crate::small::{
    at, chances, inside, open, open_as, opening, press, reads, rest, write, Scratch, Window, FORGED,
};

const SMITH: &str = "thing 3";

/// The window with the list `field` of the smith.
fn of(s: &Scratch, field: &str) -> Window {
    write(s);
    chances(s);
    let mut w = open(s);
    inside(&mut w, FORGED, SMITH, field);
    w
}

fn stored(w: &Window, field: &str, part: &str) -> Vec<String> {
    let list = reads(w, SMITH, field, FORGED).expect("the list");
    let part = |e: &toml::Value| e.get(part).map_or("-".into(), ToString::to_string);
    list.as_array().expect("a list").iter().map(part).collect()
}

fn types(w: &mut Window, cell: &str, what: &str) {
    w.click(cell).type_text(what).key(Key::Enter);
    rest(w);
}

#[test]
fn a_running_total_is_typed_as_a_share_and_the_others_keep_theirs() {
    let s = Scratch::new();
    let mut w = of(&s, "spawns");
    for share in ["20%", "30%", "50%"] {
        assert!(w.has(share), "{:?}", w.names());
    }
    types(&mut w, "Chance, row 1", "60");
    // What was 30 to 50 stays 3 to 5 of what is left.
    assert_eq!(stored(&w, "spawns", "upto"), ["0.6", "0.75", "1.0"]);
    for share in ["60%", "15%", "25%"] {
        assert!(w.has(share), "{:?}", w.names());
    }
}

#[test]
fn the_sets_of_running_totals_are_shown_where_there_is_more_than_one() {
    let s = Scratch::new();
    let w = of(&s, "spawns");
    assert!(!w.has("Set"), "{:?}", w.names());
    let two = "spawns = [{ class = 1, upto = 0.5 }, { class = 2, upto = 0.1 }, { class = 1, upto = 0.5 }]";
    let text = std::fs::read_to_string(s.path().join("small/base/rows.toml")).unwrap();
    let from = text.find("spawns = [").unwrap();
    let to = from + text[from..].find("}]").unwrap() + 2;
    s.put(
        "small/base/rows.toml",
        &format!("{}{two}{}", &text[..from], &text[to..]),
    );
    let mut w = open(&s);
    inside(&mut w, FORGED, SMITH, "spawns");
    assert!(w.has("Set") && w.has("Set, row 3"), "{:?}", w.names());
    assert!(
        w.has("50%") && w.has("10%") && w.has("40%"),
        "{:?}",
        w.names()
    );
    // The refusal speaks of the sets that are there to see.
    types(&mut w, "Chance, row 2", "90");
    let why = "that would merge set 2 into set 1";
    assert!(w.names().iter().any(|n| n.contains(why)), "{:?}", w.names());
}

#[test]
fn a_share_goes_with_its_row_when_that_is_taken_out_or_moved() {
    let s = Scratch::new();
    let mut w = of(&s, "spawns");
    w.click("Class, row 2");
    w.key_with(egui::Modifiers::ALT, Key::ArrowUp);
    rest(&mut w);
    assert_eq!(stored(&w, "spawns", "class"), ["2", "1", "1"]);
    assert_eq!(stored(&w, "spawns", "upto"), ["0.3", "0.5", "1.0"]);
    w.key_with(egui::Modifiers::SHIFT, Key::Space);
    w.key(Key::Delete);
    rest(&mut w);
    // Two and five are left, of seven.
    assert!(w.has("28.57%"), "{:?}", w.names());
    assert!(w.has("71.43%"), "{:?}", w.names());
}

#[test]
fn what_fills_a_set_up_is_nothing_and_follows_what_is_typed() {
    let s = Scratch::new();
    let mut w = of(&s, "drops");
    let has = |w: &Window, what: &str| assert!(w.has(what), "{what}: {:?}", w.names());
    has(&w, "Nothing");
    has(&w, "75%");
    // An entry that isn't drawn comes always.
    has(&w, "Always");
    types(&mut w, "Chance, row 1", "40%");
    assert_eq!(stored(&w, "drops", "often"), ["0.4", "0.6", "0.5"]);
    types(&mut w, "Chance, row 1", "120");
    has(&w, "must be more than 0% and at most 100%");
    assert_eq!(stored(&w, "drops", "often"), ["0.4", "0.6", "0.5"]);
    // One that came always is drawn from now on, in a set of its own, whose rest needs no row.
    w.key(Key::Escape);
    types(&mut w, "Chance, row 3", "10");
    assert_eq!(stored(&w, "drops", "often"), ["0.4", "0.6", "0.1"]);
    assert_eq!(stored(&w, "drops", "bits"), ["8", "8", "9"]);
}

/// The window on programs that only note what they are asked, on the page `page` of `item`.
fn rolling(s: &Scratch, item: &str) -> (Window, Arc<Stage>) {
    write(s);
    chances(s);
    let stage = Arc::new(Stage::default());
    let mut w = open_as(Opening {
        play: plays(s, &stage),
        ..opening(s)
    });
    let room = w.app().room().expect("the world is open");
    let item = room.picture().view().item(item).expect("the table");
    at(&mut w, FORGED, &Page::Roll(item));
    (w, stage)
}

fn over(w: &mut Window) {
    w.wait_for("the rolls", |d| {
        let room = d.room();
        room.is_some_and(|r| r.is_done() && r.tried().is_some_and(|t| t.stage == At::Idle))
    });
}

#[test]
fn a_table_is_rolled_by_the_server_of_the_month() {
    let s = Scratch::new();
    let (mut w, stage) = rolling(&s, "loot 7");
    assert!(w.has("50% chance of 1 to 3 blades"), "{:?}", w.names());
    assert!(stage.take().is_empty(), "nothing is rolled unasked");
    press(&mut w, "Roll 10 Times");
    over(&mut w);
    let made = ["host 2001-01-forge ", "serve", "roll 7 10 times"];
    assert_eq!(stage.take(), made);
    let has = |w: &Window, what: &str| assert!(w.has(what), "{what}: {:?}", w.names());
    has(&w, "Rolled 10 times: 10 items, and nothing 5 times");
    has(&w, "in 5 rolls, 10 in all");
    has(&w, "in 5 rolls");
    // The server that runs rolls again.
    press(&mut w, "Roll Once");
    over(&mut w);
    assert_eq!(stage.take(), ["roll 7 1 times"]);
    has(&w, "Rolled once: 2 items");
    press(&mut w, "Short Axe");
    assert!(w.has("Thing 1 ·"), "{:?}", w.names());
}

#[test]
fn a_table_that_another_hides_from_the_server_is_not_rolled() {
    let s = Scratch::new();
    let (mut w, _) = rolling(&s, "chest 7");
    assert!(w.has("This table can't be rolled:"), "{:?}", w.names());
    assert!(!w.has("Roll Once"));
    let chest = w.app().room().unwrap().picture().view().item("chest 9");
    at(&mut w, FORGED, &Page::Roll(chest.expect("the chest")));
    assert!(w.has("Roll Once"), "{:?}", w.names());
}
