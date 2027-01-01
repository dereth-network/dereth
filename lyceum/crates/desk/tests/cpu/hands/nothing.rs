//! A question that finds nothing says which part of it does, and leads on to what finds some.

use egui::{Key, Modifiers};
use lyceum_desk::Page;

use crate::small::{asks, at, open, rest, write, Scratch, Window, FORGED};

/// A list that asks nothing yet, in the month at `month`.
fn list(s: &Scratch, month: usize) -> Window {
    write(s);
    let mut w = open(s);
    at(&mut w, month, &Page::list(""));
    w
}

/// Enter on what the keys are with.
fn enter(w: &mut Window) {
    w.key(Key::Enter);
    rest(w);
}

#[test]
fn the_part_that_leaves_nothing_is_named_and_the_question_without_it_is_a_key_away() {
    let s = Scratch::new();
    let mut w = list(&s, FORGED);
    asks(&mut w, "smith axe");
    let why = "1 result for “smith”, but none match “axe”";
    assert!(w.has(why), "{:?}", w.names());
    // Enter led to what there is to ask instead.
    w.key(Key::ArrowDown);
    enter(&mut w);
    assert!(w.has("Broad Axe") && !w.has(why), "{:?}", w.names());
    // The tab and the box say what is asked now.
    assert!(!w.has("smith axe") && w.has("axe"), "{:?}", w.names());
    // And it can be gone back from, as from any question.
    w.key_with(Modifiers::ALT, Key::ArrowLeft);
    rest(&mut w);
}

#[test]
fn a_word_nothing_is_called_by_is_looked_for_in_what_is_said() {
    let s = Scratch::new();
    let mut w = list(&s, FORGED);
    asks(&mut w, "made this");
    assert!(w.has("No content named “made”"), "{:?}", w.names());
    enter(&mut w);
    assert!(w.has("Ada the Smith"), "{:?}", w.names());
    // Where nothing helps, that is all that is said; and the keys are the page's.
    asks(&mut w, "zzz");
    assert!(w.has("No content named “zzz”"), "{:?}", w.names());
    // Tab goes round, and what only tells something is no stop.
    for _ in 0..16 {
        w.key(Key::Tab);
        assert_ne!(w.focused(), Some("No content named “zzz”"));
    }
    asks(&mut w, "damage > 1000");
    assert!(w.has("No results for “damage > 1000”"), "{:?}", w.names());
}

#[test]
fn what_another_month_has_is_told() {
    let s = Scratch::new();
    let mut w = list(&s, 0);
    asks(&mut w, "broad axe");
    assert!(w.has("No results in Launch"), "{:?}", w.names());
    assert!(w.has("1 entry added later"), "{:?}", w.names());
    enter(&mut w);
    assert!(w.has("Broad Axe"), "{:?}", w.names());
}

#[test]
fn who_stands_in_a_place_is_found_by_what_they_are() {
    let s = Scratch::new();
    let mut w = list(&s, FORGED);
    asks(&mut w, "in:0001 smith");
    assert!(w.has("Ada the Smith"), "{:?}", w.names());
    asks(&mut w, "in:0001 blade");
    assert!(
        w.has("1 result for “in:0001”, but none match “blade”"),
        "{:?}",
        w.names()
    );
}
