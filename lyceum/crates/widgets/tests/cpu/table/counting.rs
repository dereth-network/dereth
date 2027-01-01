//! How much is laid out: what is in view, whatever the table's length.

use egui::{pos2, Key};

use super::{someone, Sheet, CTRL};
use crate::common::Person;

/// More cells than a view of this sheet has: 26 rows and a part of one, 12 columns and a part, and
/// the cell under the pointer once more for its hint.
const IN_VIEW: usize = 28 * 13 + 1;

#[test]
fn only_the_cells_in_view_are_asked_for() {
    let mut p = someone();
    let few = Person::new([1000.0, 600.0], Sheet::of(60, 13), Sheet::draw);
    assert_eq!(
        p.it.asked.get(),
        few.it.asked.get(),
        "as many as for 60 rows"
    );
    assert!(
        (200..=IN_VIEW).contains(&p.it.asked.get()),
        "{}",
        p.it.asked.get()
    );

    p.click("C, row 3").key_with(CTRL, Key::End);
    assert!(
        p.it.asked.get() <= IN_VIEW,
        "at the end {}",
        p.it.asked.get()
    );
    p.wheel(1000.0);
    assert!(p.it.asked.get() <= IN_VIEW, "scrolled {}", p.it.asked.get());
}

#[test]
fn the_pointer_over_the_table_lays_out_what_is_in_view_and_then_nothing_more() {
    let mut p = someone();
    p.move_to(pos2(200.0, 100.0));
    let before = p.frames;
    for i in 0..50u8 {
        p.move_to(pos2(200.0 + 9.0 * f32::from(i), 100.0 + 7.0 * f32::from(i)));
        assert!(p.it.asked.get() <= IN_VIEW, "{}", p.it.asked.get());
    }
    // Egui itself runs two frames more after every event, for what answers a frame late.
    assert!(
        p.frames - before <= 3 * 50,
        "{} frames for 50 moves",
        p.frames - before
    );
}

#[test]
fn a_table_at_rest_asks_for_no_frame() {
    let mut p = someone();
    p.click("C, row 3").type_text("24");
    let before = p.frames;
    // An open cell, its text cursor in it: a minute goes by.
    p.wait(60.0);
    assert!(p.frames - before <= 1, "{} frames", p.frames - before);
}

#[test]
fn choosing_everything_costs_no_more_than_the_view() {
    let mut p = someone();
    p.click("C, row 3").key_with(CTRL, Key::A);
    assert!(p.it.asked.get() <= IN_VIEW);
    p.wheel(-30.0);
    assert!(p.it.asked.get() <= IN_VIEW);
}
