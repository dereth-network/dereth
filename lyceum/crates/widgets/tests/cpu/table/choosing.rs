//! The cursor and the blocks around it, by the keys and by the pointer.

use egui::{pos2, Key, Modifiers};
use lyceum_widgets::table::Chosen;

use super::{keys, someone, CTRL, SHIFT};

/// A block by its first and last row and column.
fn block(rows: (usize, usize), columns: (usize, usize)) -> Chosen {
    Chosen {
        rows,
        columns: (columns.0..=columns.1).collect(),
    }
}

#[test]
fn the_cursor_walks_and_the_view_comes_along() {
    let mut p = someone();
    p.click("C, row 3");
    keys(&mut p, &[Key::ArrowDown, Key::ArrowDown, Key::ArrowRight]);
    assert_eq!(p.it.state.cursor(), (4, 4));
    p.key(Key::Home);
    assert_eq!(p.it.state.cursor(), (4, 0));
    p.key(Key::End);
    assert_eq!(p.it.state.cursor(), (4, 12));
    assert!(p.sees("L, row 5"), "the last column came into view");
    assert!(p.sees("Name, row 5"), "and the first one stayed");
    p.key_with(CTRL, Key::End);
    assert_eq!(p.it.state.cursor(), (399_999, 12));
    assert!(p.sees("L, row 400000"));
    p.key_with(CTRL, Key::Home);
    assert_eq!(p.it.state.cursor(), (0, 0));
    p.key(Key::PageDown);
    let (row, _) = p.it.state.cursor();
    assert!((20..28).contains(&row), "a view's height, not {row}");
    p.key(Key::PageUp);
    assert_eq!(p.it.state.cursor(), (0, 0));
    p.key(Key::ArrowUp);
    assert_eq!(p.it.state.cursor(), (0, 0), "there is nothing above");
}

#[test]
fn shift_grows_the_block() {
    let mut p = someone();
    p.click("B, row 3").hold(SHIFT);
    keys(&mut p, &[Key::ArrowDown, Key::ArrowDown, Key::ArrowRight]);
    assert_eq!(p.it.state.chosen(), [block((2, 4), (2, 3))]);
    assert_eq!(p.it.state.cursor(), (2, 2), "typing goes where it began");
    p.click("D, row 2");
    assert_eq!(p.it.state.chosen(), [block((1, 2), (2, 4))]);
    p.hold(Modifiers::NONE).key(Key::ArrowDown);
    assert_eq!(p.it.state.chosen(), [block((3, 3), (2, 2))]);
}

#[test]
fn ctrl_chooses_apart() {
    let mut p = someone();
    p.click("A, row 1").hold(CTRL).click("C, row 4");
    p.hold(CTRL | SHIFT).click("C, row 6").hold(Modifiers::NONE);
    assert_eq!(
        p.it.state.chosen(),
        [block((0, 0), (1, 1)), block((3, 5), (3, 3))]
    );
    assert_eq!(p.it.state.chosen_rows(), [(0, 0), (3, 5)]);
    p.key(Key::Escape);
    assert_eq!(p.it.state.chosen(), [block((3, 3), (3, 3))]);
}

#[test]
fn ctrl_takes_out_again_what_is_chosen() {
    let mut p = someone();
    p.click("A, row 1").hold(SHIFT).click("C, row 3");
    p.hold(CTRL).click("B, row 2");
    let mut cells: Vec<_> = p.it.state.chosen().iter().flat_map(Chosen::cells).collect();
    cells.sort_unstable();
    let around = [0, 1, 2].map(|r| [1, 2, 3].map(|c| (r, c))).concat();
    let around: Vec<_> = around.into_iter().filter(|c| *c != (1, 2)).collect();
    assert_eq!(cells, around);
    assert_eq!(
        p.it.state.chosen().iter().map(Chosen::count).sum::<usize>(),
        8
    );
    // Drawn on while the button is held, nothing more is chosen.
    let (from, to) = (p.at("A, row 1"), p.at("A, row 9"));
    p.drag(from, to).hold(Modifiers::NONE);
    assert_eq!(
        p.it.state.chosen().iter().map(Chosen::count).sum::<usize>(),
        7
    );
    // The last cell stays: there is always one to type into.
    p.click("D, row 5").hold(CTRL).click("D, row 5");
    assert_eq!(p.it.state.chosen(), [block((4, 4), (4, 4))]);
}

#[test]
fn a_cell_in_two_blocks_is_chosen_once() {
    let mut p = someone();
    p.click("A, row 1").hold(SHIFT).click("B, row 2");
    let (from, to) = (p.at("C, row 1"), p.at("B, row 2"));
    p.hold(CTRL).drag(from, to).hold(Modifiers::NONE);
    let count: usize = p.it.state.chosen().iter().map(Chosen::count).sum();
    assert_eq!(count, 6);
    p.key(Key::Delete);
    assert_eq!(p.it.took()[0].len(), 6, "and emptied once");
}

#[test]
fn what_is_chosen_is_told_by_the_table_s_own_columns() {
    let mut p = someone();
    p.right_click("A").click("Hide Column");
    p.click("B, row 1").hold(SHIFT).click("C, row 2");
    assert_eq!(p.it.state.chosen(), [block((0, 1), (2, 3))]);
}

#[test]
fn a_block_is_drawn_with_the_pointer_and_on_past_the_edge() {
    let mut p = someone();
    let (from, to) = (p.at("A, row 2"), p.at("C, row 5"));
    p.drag(from, to);
    assert_eq!(p.it.state.chosen(), [block((1, 4), (1, 3))]);
    // Held below the table the rows come along, for as long as it is held.
    p.move_to(from).button(egui::PointerButton::Primary, true);
    for _ in 0..30 {
        p.frame(vec![egui::Event::PointerMoved(pos2(300.0, 700.0))]);
    }
    p.button(egui::PointerButton::Primary, false);
    assert!(p.it.state.chosen()[0].rows.1 > 30);
}

#[test]
fn whole_rows_whole_columns_and_everything() {
    let mut p = someone();
    p.click("C, row 3").key_with(SHIFT, Key::Space);
    assert_eq!(p.it.state.chosen(), [block((2, 2), (0, 12))]);
    p.click("C, row 3").key_with(CTRL, Key::Space);
    assert_eq!(p.it.state.chosen(), [block((0, 399_999), (3, 3))]);
    p.key_with(CTRL, Key::A);
    assert_eq!(p.it.state.chosen(), [block((0, 399_999), (0, 12))]);
    assert!(p.it.edits.is_empty(), "a space is not typed");
}

#[test]
fn fewer_rows_leave_the_cursor_on_the_last() {
    let mut p = someone();
    p.click("C, row 9").key_with(CTRL, Key::ArrowDown);
    assert_eq!(p.it.state.cursor(), (399_999, 3));
    p.it.rows = 5;
    p.move_to(pos2(300.0, 60.0));
    assert_eq!(p.it.state.cursor(), (4, 3));
    p.it.rows = 0;
    p.move_to(pos2(300.0, 61.0));
    p.key(Key::ArrowDown).type_text("3");
    assert!(!p.it.state.is_typing());
    assert!(p.it.state.chosen().is_empty(), "there is no cell to choose");
    assert!(p.it.state.chosen_rows().is_empty());
    p.it.rows = 5;
    p.move_to(pos2(300.0, 60.0));
    assert_eq!(p.it.state.chosen_rows(), [(0, 0)]);
}
