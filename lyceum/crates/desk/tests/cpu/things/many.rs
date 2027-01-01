//! A rule for many things, written a line for each thing it does.

use egui::{Key, Modifiers};
use lyceum_desk::{Many, Page};

use crate::small::{at, damage, open, rest, write, Scratch, Window, FORGED};

/// Something in view is called so, or begins with it.
fn says(w: &Window, words: &str) -> bool {
    w.names().iter().any(|n| n.starts_with(words))
}

/// Behaviour: none (tooling: the world editor)
#[test]
fn a_rule_is_written_with_what_is_offered_and_says_which_line_is_wrong() {
    let s = Scratch::new();
    write(&s);
    let mut w = open(&s);
    let blades = Many {
        of: "type = blade".to_owned(),
        ..Many::default()
    };
    at(&mut w, FORGED, &Page::Rule(blades));
    // The lines have the keyboard: the question is there already.
    w.type_text("wigth = 3\ndam");
    rest(&mut w);
    assert!(
        says(&w, "2 lines to fix. Problems are shown beside the text."),
        "{:?}",
        w.names()
    );
    assert!(says(&w, "Line 1: ") && says(&w, "Line 2: "));
    // What is taken brings the sign along that comes next.
    w.click("Damage").type_text("7");
    rest(&mut w);
    assert!(says(&w, "Line 1: ") && !says(&w, "Line 2: "));
    // Enter begins the next line, and with a wrong one in it nothing is done.
    w.key_with(Modifiers::COMMAND, Key::Enter);
    rest(&mut w);
    assert_eq!(damage(&w, "thing 1"), [4, 6, 6, 6].map(Some));
    w.key(Key::ArrowUp).key(Key::Home);
    w.key_with(Modifiers::SHIFT, Key::End).key(Key::Delete);
    rest(&mut w);
    w.key_with(Modifiers::COMMAND, Key::Enter);
    rest(&mut w);
    assert_eq!(damage(&w, "thing 1"), [4, 7, 7, 7].map(Some));
    assert_eq!(damage(&w, "thing 4"), [None, Some(7), None, None]);
}

/// Behaviour: none (tooling: the world editor)
#[test]
fn the_numbers_beside_the_names_keep_up_with_a_rule_for_more_than_a_frame_can_count() {
    let s = Scratch::new();
    write(&s);
    let kegs: String = (100..400)
        .map(|n| format!("[[thing]]\nclass = {n}\nstring.Name = \"Keg {n}\"\nint.Value = {n}\n"))
        .collect();
    s.put("small/base/kegs.toml", &kegs);
    let mut w = open(&s);
    let kegs = Many {
        of: "name ~ keg".to_owned(),
        ..Many::default()
    };
    // How many are changed that month, as the page of the month leaves it to be read.
    let changed = |w: &mut Window| {
        at(w, FORGED, &Page::Month);
        let beside = w.find("Changed").expect("a line").y_range();
        let numbers = ["1", "2", "301", "302"].into_iter();
        let numbers = numbers.filter(|n| w.all(n).iter().any(|r| beside.contains(r.center().y)));
        numbers.collect::<Vec<_>>()
    };
    assert_eq!(changed(&mut w), ["1"]);
    at(&mut w, FORGED, &Page::Rule(kegs));
    w.type_text("value = 7");
    // It is done once it was seen what it does.
    rest(&mut w);
    w.key_with(Modifiers::COMMAND, Key::Enter);
    rest(&mut w);
    assert_eq!(changed(&mut w), ["301"]);
    // One more is counted with them, and all are counted out again.
    at(&mut w, FORGED, &Page::list("weapon skill = sword"));
    w.click("Weapon Skill, row 1").type_text("axe");
    w.key(Key::Enter);
    assert_eq!(changed(&mut w), ["302"]);
    w.key_with(Modifiers::COMMAND, Key::Z);
    w.key_with(Modifiers::COMMAND, Key::Z);
    assert_eq!(changed(&mut w), ["1"]);
}

#[test]
fn what_is_said_of_the_chosen_rows_is_done_to_them_alone() {
    let s = Scratch::new();
    write(&s);
    let mut w = open(&s);
    at(&mut w, FORGED, &Page::list("type = blade"));
    w.click("Name, row 1")
        .key_with(Modifiers::SHIFT, Key::ArrowDown);
    rest(&mut w);
    assert!(w.has("2 of 3 results selected"), "{:?}", w.names());
    w.click("Edit Selected");
    rest(&mut w);
    // They are named already: the lines have the keyboard.
    w.type_text("Damage = 7");
    rest(&mut w);
    w.key_with(Modifiers::COMMAND, Key::Enter);
    rest(&mut w);
    assert_eq!(damage(&w, "thing 4"), [None, Some(7), None, None]);
    assert_eq!(damage(&w, "thing 2"), [9, 7, 7, 7].map(Some));
    assert_eq!(damage(&w, "thing 1"), [4, 6, 6, 6].map(Some));
}
