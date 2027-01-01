//! The columns: their order, their widths, what is hidden, what stays, and sorting by a title.

use egui::{pos2, vec2, Key};
use lyceum_widgets::table::{Column, Columns, Sort};

use super::{someone, Sheet, CTRL};
use crate::common::Person;

/// How the titles stand from left to right.
fn titles(p: &Person<Sheet>) -> Vec<String> {
    let mut all: Vec<(f32, String)> =
        p.it.columns
            .iter()
            .filter_map(|c| Some((p.all(c.title()).first()?.min.x, c.title().to_owned())))
            .collect();
    all.sort_by(|a, b| a.0.total_cmp(&b.0));
    all.into_iter().map(|(_, t)| t).collect()
}

#[test]
fn a_title_sorts_up_then_down_then_not_at_all() {
    let mut p = someone();
    let sort = |down| {
        Some(Sort {
            key: "B".to_owned(),
            down,
        })
    };
    p.click("B");
    assert_eq!(p.it.state.sort, sort(false));
    p.wait(1.0).click("B");
    assert_eq!(p.it.state.sort, sort(true));
    p.wait(1.0).click("B");
    assert_eq!(p.it.state.sort, None);
    assert_eq!(p.it.sorted, 3);
}

#[test]
fn an_edge_is_drawn_wider_and_fitted_by_a_double_click() {
    let mut p = someone();
    let before = p.all("B")[0];
    let edge = before.right_center();
    p.drag(edge, edge + vec2(40.0, 0.0));
    let after = p.all("B")[0];
    assert!(
        (after.width() - before.width() - 40.0).abs() < 1.5,
        "{after}"
    );
    assert_eq!(
        p.it.sorted, 0,
        "drawing at an edge is no press on the title"
    );
    p.wait(1.0).click_at(after.right_center());
    p.button(egui::PointerButton::Primary, true)
        .button(egui::PointerButton::Primary, false);
    let fitted = p.all("B")[0].width();
    assert!(
        (25.0..60.0).contains(&fitted),
        "as wide as its numbers: {fitted}"
    );
}

#[test]
fn a_title_is_drawn_to_another_place() {
    let mut p = someone();
    assert_eq!(titles(&p)[..5], ["Name", "A", "B", "C", "D"]);
    p.click("C, row 2");
    let (from, to) = (p.at("B"), p.all("D")[0]);
    p.drag(from, to.right_center() - vec2(6.0, 0.0));
    assert_eq!(titles(&p)[..5], ["Name", "A", "C", "D", "B"]);
    assert_eq!(
        p.it.state.cursor(),
        (1, 3),
        "the cursor stays in its column"
    );
    assert_eq!(p.it.sorted, 0);
}

#[test]
fn columns_are_hidden_and_put_back_from_the_menu() {
    let mut p = someone();
    p.right_click("B").click("Hide Column");
    assert_eq!(titles(&p)[..4], ["Name", "A", "C", "D"]);
    p.wait(1.0).click("Columns").click("Reset Columns");
    assert_eq!(titles(&p)[..4], ["Name", "A", "B", "C"]);
}

#[test]
fn several_columns_are_hidden_from_one_opening_of_the_menu() {
    let mut p = someone();
    p.click("Columns");
    for column in ["B", "D"] {
        // The title comes first, the line of the menu after it.
        let line = p.all(column)[1].center();
        p.click_at(line);
        assert!(!p.ticked(column));
    }
    let (back, line) = (p.all("Reset Columns")[0], p.all("Name")[1]);
    assert_eq!(back.height(), line.height(), "it has its words in one line");
    assert_eq!(titles(&p)[..3], ["Name", "A", "C"]);
}

#[test]
fn the_first_columns_stay_while_the_others_move() {
    let mut p = someone();
    let name = p.all("Name")[0];
    p.click("A, row 1").key(Key::End);
    assert_eq!(p.all("Name")[0], name);
    assert!(!p.sees("A, row 1"));
    p.right_click("Name").click("Unfreeze Columns");
    p.click("L, row 1").key(Key::End);
    let left = p.all("Name, row 1")[0].width();
    assert!(
        left < name.width() / 2.0,
        "most of it is out of view, not {left}"
    );
}

#[test]
fn what_was_arranged_is_kept_and_new_columns_find_their_place() {
    let mut p = someone();
    let (from, to) = (p.at("B"), p.all("D")[0]);
    p.drag(from, to.right_center() - vec2(6.0, 0.0));
    p.right_click("A").click("Hide Column");
    let kept: Columns =
        serde_json::from_str(&serde_json::to_string(&p.it.state.columns).unwrap()).unwrap();

    // The next version of the program has a column more after C, and none called D.
    let mut sheet = Sheet::of(10, 5);
    sheet.columns[4] = Column::new("new", "New").width(80.0);
    sheet.state.columns = kept;
    let p = Person::new([1000.0, 600.0], sheet, Sheet::draw);
    assert_eq!(titles(&p), ["Name", "C", "New", "B"]);
}

#[test]
fn digits_stand_in_columns_two_ones_too() {
    let mut p = someone();
    p.it.typed.insert((0, 1), "30010".to_owned());
    p.it.typed.insert((1, 1), "30011".to_owned());
    p.move_to(pos2(300.0, 300.0));
    let (a, b) = (p.written("30010")[0], p.written("30011")[0]);
    assert_eq!(
        a.x_range(),
        b.x_range(),
        "the typeface draws two ones together"
    );
}

#[test]
fn a_text_without_room_ends_in_dots_and_is_read_whole_in_its_hint() {
    let mut p = someone();
    let name = "Winter Quarterstaff of the Drowned King";
    p.it.typed.insert((2, 0), name.to_owned());
    p.move_to(p.at("Name, row 3")).wait(1.0);
    assert_eq!(p.written(name).len(), 2, "in the cell and in the hint");
    let cell = p.all("Name, row 3")[0];
    let text = p
        .written(name)
        .into_iter()
        .find(|t| cell.intersects(*t))
        .unwrap();
    assert!(text.max.x <= cell.max.x, "{text} in {cell}");
}

#[test]
fn a_narrow_window_lets_the_columns_that_stayed_move() {
    let mut p = Person::new([220.0, 300.0], Sheet::of(50, 6), Sheet::draw);
    p.click_at(pos2(60.0, 60.0)).key_with(CTRL, Key::End);
    assert!(p.sees("E, row 50"), "the last cell can be reached");
}
