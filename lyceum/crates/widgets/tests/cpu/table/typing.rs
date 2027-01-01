//! Typing into cells: what is taken, when, and what is not.

use egui::{pos2, Event, Key};
use lyceum_widgets::table::How;

use super::{keys, someone, CTRL, SHIFT};

#[test]
fn what_is_typed_takes_the_cells_place_and_enter_leads_down() {
    let mut p = someone();
    p.click("C, row 3").type_text("24");
    assert!(p.it.state.is_typing());
    assert!(p.it.edits.is_empty(), "no letter is a change");
    p.key(Key::Enter);
    assert_eq!(p.it.took(), [[(2, 3, "24")]]);
    assert_eq!(p.it.edits[0].how, How::Typed);
    assert_eq!(p.it.state.cursor(), (3, 3));
    assert!(!p.it.state.is_typing());
    p.type_text("5").key_with(SHIFT, Key::Enter);
    assert_eq!(p.it.state.cursor(), (2, 3), "with Shift it leads up");
}

#[test]
fn two_hundred_values_are_typed_one_below_the_other() {
    let mut p = someone();
    p.click("A, row 1");
    let before = p.frames;
    let mut letters = 0;
    for n in 0..200 {
        let text = format!("{}\n", 5000 + n);
        letters += text.len();
        p.type_text(&text);
    }
    let took: Vec<_> = p.it.took().into_iter().flatten().collect();
    assert_eq!(took.len(), 200);
    for (n, (row, column, text)) in took.into_iter().enumerate() {
        assert_eq!((row, column), (n, 1));
        assert_eq!(text, (5000 + n).to_string());
    }
    // A stroke is a key down and a key up, and after each egui runs two frames more.
    let frames = p.frames - before;
    assert!(
        frames <= letters * 7,
        "{frames} frames for {letters} strokes"
    );
}

#[test]
fn strokes_that_come_in_one_frame_are_all_taken_in_order() {
    let mut p = someone();
    p.click("A, row 1");
    let mut events: Vec<Event> = Vec::new();
    for c in ["1", "2", "\n", "3", "\t", "4", "\n"] {
        events.extend(match c {
            "\n" => p.strokes(Key::Enter, None),
            "\t" => p.strokes(Key::Tab, None),
            c => p.strokes(Key::from_name(c).unwrap(), Some(c)),
        });
    }
    p.frame(events);
    p.settle();
    assert_eq!(p.it.took(), [[(0, 1, "12")], [(1, 1, "3")], [(1, 2, "4")]]);
    assert_eq!(p.it.state.cursor(), (2, 1));
}

#[test]
fn a_value_that_isnt_one_keeps_its_cell_open_and_says_why() {
    let mut p = someone();
    p.click("C, row 3").type_text("a lot\n");
    assert!(p.it.edits.is_empty());
    assert!(p.it.state.is_typing());
    assert!(p.reads("a number up to 9,999,999"));
    assert_eq!(p.it.state.cursor(), (2, 3));
    // A press on another cell doesn't get away with it either.
    p.click("D, row 9");
    assert!(p.it.state.is_typing());
    assert_eq!(p.it.state.cursor(), (2, 3));
    // Typing goes on at once, in the place of what was wrong.
    p.type_text("7\n");
    assert_eq!(p.it.took(), [[(2, 3, "7")]]);
}

#[test]
fn a_row_is_typed_along_with_tab_and_the_next_begins_where_it_did() {
    let mut p = someone();
    p.click("B, row 5").type_text("1\t2\t3\n4\t5\n");
    assert_eq!(
        p.it.took(),
        [
            [(4, 2, "1")],
            [(4, 3, "2")],
            [(4, 4, "3")],
            [(5, 2, "4")],
            [(5, 3, "5")]
        ]
    );
    assert_eq!(p.it.state.cursor(), (6, 2));
    p.key_with(SHIFT, Key::Tab);
    assert_eq!(p.it.state.cursor(), (6, 1));
}

#[test]
fn escape_lets_go_of_what_was_typed() {
    let mut p = someone();
    p.click("C, row 3").type_text("24").key(Key::Escape);
    assert!(!p.it.state.is_typing());
    p.key(Key::ArrowDown);
    assert!(p.it.edits.is_empty());
    assert_eq!(p.it.state.cursor(), (3, 3));
}

#[test]
fn a_value_typed_as_it_was_is_no_change() {
    let mut p = someone();
    p.click("C, row 3").type_text("23\n");
    assert!(p.it.edits.is_empty());
    assert_eq!(p.it.state.cursor(), (3, 3));
}

#[test]
fn a_cell_that_is_only_opened_and_closed_is_no_change() {
    let mut p = someone();
    p.it.typed.insert((2, 3), " 24 ".to_owned());
    p.click("C, row 3").key(Key::Enter).key(Key::Enter);
    assert!(p.it.edits.is_empty(), "{:?}", p.it.took());
}

#[test]
fn an_opened_cell_has_its_value_to_change() {
    let mut p = someone();
    // Row 3 holds 23 in C. With F2 the text cursor stands behind it.
    p.click("C, row 3").key(Key::F2).type_text("4\n");
    assert_eq!(p.it.took(), [[(2, 3, "234")]]);
    // With Enter or a double click all of it is chosen, and typing takes its place.
    p.click("C, row 5").key(Key::Enter).type_text("9\n");
    assert_eq!(p.it.took()[1], [(4, 3, "9")]);
    p.double_click("C, row 7").type_text("8\n");
    assert_eq!(p.it.took()[2], [(6, 3, "8")]);
}

#[test]
fn arrows_leave_a_cell_typed_over_and_walk_in_an_opened_one() {
    let mut p = someone();
    p.click("C, row 3").type_text("24").key(Key::ArrowRight);
    assert_eq!(p.it.took(), [[(2, 3, "24")]]);
    assert_eq!(p.it.state.cursor(), (2, 4));
    // 24 again, opened: one to the left, and a 7 between the two.
    p.key(Key::ArrowDown).key(Key::ArrowUp).key(Key::F2);
    keys(&mut p, &[Key::ArrowLeft]);
    p.type_text("7\n");
    assert_eq!(p.it.took()[1], [(2, 4, "274")]);
}

#[test]
fn a_locked_cell_opens_its_row() {
    let mut p = someone();
    p.click("Name, row 3").type_text("x");
    assert!(!p.it.state.is_typing());
    p.key(Key::Enter);
    p.double_click("Name, row 6");
    assert_eq!(p.it.opened, [2, 5]);
}

#[test]
fn a_press_elsewhere_takes_what_was_typed() {
    let mut p = someone();
    p.click("C, row 3").type_text("24").click("D, row 9");
    assert_eq!(p.it.took(), [[(2, 3, "24")]]);
    assert_eq!(p.it.state.cursor(), (8, 4));
    // Below the last row there is no cell to go to, but the typing is over as well.
    p.it.rows = 6;
    p.wait(1.0).click("C, row 2").type_text("7");
    p.click_at(pos2(500.0, 500.0));
    assert_eq!(p.it.took()[1], [(1, 3, "7")]);
    assert!(!p.it.state.is_typing());
}

#[test]
fn the_titles_and_the_scroll_bar_leave_the_keyboard_with_the_table() {
    let mut p = someone();
    p.click("C, row 3").click("D");
    assert_eq!(p.it.sorted, 1);
    p.click_at(pos2(995.0, 300.0));
    p.type_text("5\n");
    assert_eq!(p.it.took(), [[(2, 3, "5")]], "typed where the cursor is");
}

/// The rows may be others after it.
#[test]
fn a_press_on_a_title_takes_what_was_typed_before_it_sorts() {
    let mut p = someone();
    p.click("C, row 3").type_text("24");
    p.move_to(p.at("D"));
    p.button(egui::PointerButton::Primary, true);
    assert_eq!(p.it.took(), [[(2, 3, "24")]]);
    assert_eq!(p.it.sorted, 0);
    p.button(egui::PointerButton::Primary, false);
    assert_eq!(p.it.sorted, 1);
    // What isn't a value stays where it is, and so do the rows.
    p.click("C, row 5").type_text("a lot").click("D");
    assert!(p.it.state.is_typing());
    assert_eq!(p.it.sorted, 1);
}

#[test]
fn a_press_and_the_strokes_after_it_can_come_in_one_frame() {
    let mut p = someone();
    p.click("C, row 3").type_text("24");
    p.move_to(p.at("D, row 9"));
    let mut events = vec![Event::PointerButton {
        pos: p.at("D, row 9"),
        button: egui::PointerButton::Primary,
        pressed: true,
        modifiers: egui::Modifiers::NONE,
    }];
    events.extend(p.strokes(Key::Num7, Some("7")));
    events.extend(p.strokes(Key::Enter, None));
    p.frame(events);
    p.settle();
    assert_eq!(p.it.took(), [[(2, 3, "24")], [(8, 4, "7")]]);
}

#[test]
fn delete_empties_the_chosen_cells_and_backspace_one_to_type_into() {
    let mut p = someone();
    p.click("A, row 1");
    p.key_with(SHIFT, Key::ArrowDown).key(Key::Delete);
    assert_eq!(p.it.took(), [[(0, 1, ""), (1, 1, "")]]);
    assert_eq!(p.it.edits[0].how, How::Emptied);
    p.click("B, row 1").key(Key::Backspace).type_text("3\n");
    assert_eq!(p.it.took()[1], [(0, 2, "3")]);
}

#[test]
fn ctrl_enter_types_into_every_chosen_cell() {
    let mut p = someone();
    p.click("Name, row 2");
    p.hold(SHIFT).click("B, row 3").hold(egui::Modifiers::NONE);
    // The cursor is in the name, which can't be changed: Tab leads to one that can.
    p.key(Key::Tab).type_text("5").key_with(CTRL, Key::Enter);
    assert_eq!(
        p.it.took(),
        [[(1, 1, "5"), (1, 2, "5"), (2, 1, "5"), (2, 2, "5")]]
    );
    assert!(p.it.refused().is_empty(), "the names are passed over");
}

#[test]
fn enter_and_tab_go_around_in_a_chosen_block() {
    let mut p = someone();
    p.click("A, row 1").hold(SHIFT).click("B, row 2");
    p.hold(egui::Modifiers::NONE).type_text("6\n7\n8\n9\n");
    assert_eq!(
        p.it.took(),
        [[(0, 1, "6")], [(1, 1, "7")], [(0, 2, "8")], [(1, 2, "9")]]
    );
    assert_eq!(p.it.state.cursor(), (0, 1), "around to the first");
    assert_eq!(p.it.state.chosen()[0].rows, (0, 1), "the block stays");
}

#[test]
fn a_cell_scrolled_out_of_view_comes_back_when_it_is_typed_in() {
    let mut p = someone();
    p.click("C, row 3").type_text("2").wheel(-40.0);
    assert!(!p.sees("C, row 3"));
    p.type_text("4");
    assert!(p.sees("C, row 3"));
    p.key(Key::Enter);
    assert_eq!(p.it.took(), [[(2, 3, "24")]]);
}
