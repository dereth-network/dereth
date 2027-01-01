//! Blocks that come from a spreadsheet and go to one, and filling down.

use egui::{Key, Modifiers};
use lyceum_widgets::table::{block, How};

use super::{someone, CTRL, SHIFT};

#[test]
fn a_chosen_block_is_copied_as_a_spreadsheet_has_it() {
    let mut p = someone();
    p.click("A, row 1")
        .hold(SHIFT)
        .click("C, row 2")
        .hold(Modifiers::NONE);
    p.key_with(CTRL, Key::C);
    assert_eq!(p.copied(), "1\t2\t3\r\n11\t12\t13");
    p.key_with(CTRL | SHIFT, Key::C);
    assert_eq!(p.copied(), "A\tB\tC\r\n1\t2\t3\r\n11\t12\t13");
    // Blocks apart are copied with nothing between them.
    p.click("A, row 1")
        .hold(CTRL)
        .click("C, row 3")
        .hold(Modifiers::NONE);
    p.key_with(CTRL, Key::C);
    assert_eq!(p.copied(), "1\t\r\n\t23");
}

#[test]
fn a_block_is_pasted_from_the_cursor_on_and_chosen() {
    let mut p = someone();
    p.click("B, row 4").paste("7\t8\r\n9\t10\r\n");
    assert_eq!(
        p.it.took(),
        [[(3, 2, "7"), (3, 3, "8"), (4, 2, "9"), (4, 3, "10")]]
    );
    assert_eq!(p.it.edits[0].how, How::Pasted);
    let chosen = &p.it.state.chosen()[0];
    assert_eq!((chosen.rows, &chosen.columns[..]), ((3, 4), &[2, 3][..]));
    // Copied from there it is the same block again.
    p.key_with(CTRL, Key::C);
    assert_eq!(p.copied(), "7\t8\r\n9\t10");
}

#[test]
fn one_value_goes_into_every_chosen_cell_and_a_block_as_often_as_it_fits() {
    let mut p = someone();
    p.click("A, row 1")
        .hold(SHIFT)
        .click("B, row 2")
        .hold(Modifiers::NONE);
    p.paste("5");
    assert_eq!(
        p.it.took(),
        [[(0, 1, "5"), (0, 2, "5"), (1, 1, "5"), (1, 2, "5")]]
    );
    p.click("A, row 5")
        .hold(SHIFT)
        .click("A, row 8")
        .hold(Modifiers::NONE);
    p.paste("1\n2");
    assert_eq!(
        p.it.took()[1],
        [(4, 1, "1"), (5, 1, "2"), (6, 1, "1"), (7, 1, "2")]
    );
}

#[test]
fn a_short_row_of_a_block_leaves_the_cells_after_it_alone() {
    let mut p = someone();
    p.click("A, row 1").paste("7\t8\t9\r\n4\r\n\r\n5\t6");
    assert_eq!(
        p.it.took(),
        [[
            (0, 1, "7"),
            (0, 2, "8"),
            (0, 3, "9"),
            (1, 1, "4"),
            (2, 1, ""),
            (3, 1, "5"),
            (3, 2, "6")
        ]]
    );
}

#[test]
fn what_finds_no_place_is_told_with_its_reason() {
    let mut p = someone();
    p.it.rows = 3;
    p.click("Name, row 3").paste("Axe\t12\tmany\r\nBow\t13\t14");
    assert_eq!(p.it.took(), [[(2, 1, "12")]]);
    let why: Vec<(usize, &str)> =
        p.it.refused()
            .iter()
            .map(|r| (r.edit.row, r.why.as_str()))
            .collect();
    assert_eq!(
        why,
        [
            (2, "it can't be edited here"),
            (2, "a number up to 9,999,999"),
            (3, "the pasted data doesn't fit in the table"),
            (3, "the pasted data doesn't fit in the table"),
            (3, "the pasted data doesn't fit in the table"),
        ]
    );
}

#[test]
fn a_value_past_the_last_column_is_meant_for_none_of_them() {
    let mut p = someone();
    p.right_click("A").click("Hide Column");
    p.click("B, row 1").key(Key::End).paste("1\t2");
    assert_eq!(p.it.took(), [[(0, 12, "1")]]);
    assert_eq!(
        p.it.refused()[0].edit.column,
        13,
        "there are 13, from nought"
    );
}

#[test]
fn cutting_copies_and_empties() {
    let mut p = someone();
    p.click("A, row 2").key_with(CTRL, Key::X);
    assert_eq!(p.copied(), "11");
    assert_eq!(p.it.took(), [[(1, 1, "")]]);
}

#[test]
fn the_first_row_of_a_block_fills_those_below() {
    let mut p = someone();
    p.click("A, row 1")
        .hold(SHIFT)
        .click("B, row 3")
        .hold(Modifiers::NONE);
    p.key_with(CTRL, Key::D);
    assert_eq!(
        p.it.took(),
        [[(1, 1, "1"), (2, 1, "1"), (1, 2, "2"), (2, 2, "2")]]
    );
    assert_eq!(p.it.edits[0].how, How::Filled);
    // One cell alone takes the value above it.
    p.click("C, row 5").key_with(CTRL, Key::D);
    assert_eq!(p.it.took()[1], [(4, 3, "33")]);
}

#[test]
fn a_block_of_text_comes_apart_and_together_again() {
    let read = |text: &str| block::read(text);
    assert_eq!(read("a\tb\r\nc\td\r\n"), [["a", "b"], ["c", "d"]]);
    assert_eq!(read("a\n\nb"), [["a"], [""], ["b"]]);
    assert_eq!(read(""), [[""]]);
    // In quotes a cell holds tabs, line ends and quotes; a quote inside a word is a letter.
    assert_eq!(
        read("\"a\tb\r\nc\"\t\"say \"\"no\"\"\""),
        [["a\tb\r\nc", "say \"no\""]]
    );
    assert_eq!(read("6\" pipe\t\"5\" pipe"), [["6\" pipe", "\"5\" pipe"]]);
    // A web page leaves spaces that don't break around its values.
    assert_eq!(read("\u{a0}12\u{a0}\t 13 "), [["12", "13"]]);

    let mut out = block::Writer::default();
    let cells = [["plain", "a\tb"], ["\"quoted\"", "two\nlines"]];
    for row in cells {
        for cell in row {
            out.cell(cell);
        }
        out.end_row();
    }
    assert_eq!(read(&out.finish()), cells);
}
