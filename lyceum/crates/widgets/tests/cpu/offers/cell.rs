//! Offers under an open cell of a table.

use std::cell::RefCell;

use egui::{pos2, vec2, Event, Key, Rect, Ui, UiBuilder};
use lyceum_widgets::table::{Cell, Column, Table, TableState};

use super::{creatures, kinds, CTRL, KINDS, SHIFT};
use crate::common::Person;

/// Weapons on a rack: the kind and the damage of each, and who carries it, by its number.
struct Rack {
    state: TableState,
    /// Where the table is.
    room: Rect,
    /// Its cells, row by row.
    cells: Vec<[String; 3]>,
    /// What the program was asked for: the row, the column and the text.
    asked: RefCell<Vec<(usize, usize, String)>>,
    /// What came back, act by act.
    took: Vec<Vec<(usize, usize, String)>>,
}

impl Rack {
    fn draw(&mut self, ui: &mut Ui) {
        let columns = [
            Column::new("kind", "Kind"),
            Column::new("damage", "Damage").numbers(),
            Column::new("owner", "Owner").numbers(),
        ];
        let check = |_: usize, column: usize, text: &str| {
            if column == 0 && !KINDS.contains(&text) {
                Err("no kind is called that".to_owned())
            } else {
                Ok(())
            }
        };
        let offers = |row: usize, column: usize, typed: &str| {
            let mut asked = self.asked.borrow_mut();
            asked.push((row, column, typed.to_owned()));
            match column {
                0 => kinds(typed),
                2 => creatures(typed),
                _ => Vec::new(),
            }
        };
        let mut child = ui.new_child(UiBuilder::new().max_rect(self.room));
        let answer = Table::new("rack", &columns, self.cells.len())
            .editable()
            .check(&check)
            .offers(&offers)
            .show(&mut child, &mut self.state, |row, column| {
                Cell::new(&*self.cells[row][column])
            });
        if let Some(edits) = answer.edits {
            let took = edits.cells.into_iter().map(|e| {
                self.cells[e.row][e.column].clone_from(&e.text);
                (e.row, e.column, e.text)
            });
            self.took.push(took.collect());
        }
    }

    /// The last act: its values with their rows and columns.
    fn last(&self) -> Vec<(usize, usize, &str)> {
        let last = self.took.last().into_iter().flatten();
        last.map(|(r, c, t)| (*r, *c, t.as_str())).collect()
    }

    /// The texts the program was asked for since the last time.
    fn asked(&mut self) -> Vec<String> {
        let asked = self.asked.take().into_iter();
        asked.map(|(.., text)| text).collect()
    }
}

/// Someone at a rack of twenty axes in a window as high as this, with the table over all of it.
fn someone_in(height: f32) -> Person<Rack> {
    let rack = Rack {
        state: TableState::default(),
        room: Rect::from_min_size(pos2(0.0, 0.0), vec2(600.0, height)),
        cells: vec![["Axe".into(), "12".into(), "273".into()]; 20],
        asked: RefCell::default(),
        took: Vec::new(),
    };
    Person::new([600.0, height], rack, Rack::draw)
}

fn someone() -> Person<Rack> {
    someone_in(500.0)
}

#[test]
fn the_program_is_asked_for_the_open_cell_alone_and_once_for_a_text() {
    let mut p = someone();
    p.click("Kind, row 3").key(Key::ArrowDown);
    assert!(p.it.asked().is_empty(), "no cell is open");
    p.type_text("bo");
    assert_eq!(
        p.it.asked.take(),
        [(3, 0, "b".to_owned()), (3, 0, "bo".to_owned())]
    );
    p.wait(1.0).move_to(pos2(400.0, 300.0)).key(Key::ArrowDown);
    assert!(p.it.asked().is_empty(), "the text is the same");
    p.key(Key::Backspace);
    assert_eq!(p.it.asked(), ["b"]);
}

#[test]
fn the_first_is_taken_for_a_text_that_is_no_value() {
    for leave in [Key::Enter, Key::Tab] {
        let mut p = someone();
        p.click("Kind, row 3").type_text("bo").key(leave);
        assert_eq!(p.it.last(), [(2, 0, "Bow")], "{leave:?}");
    }
    // After a press elsewhere the only one is, and of several none that wasn't gone to.
    let mut p = someone();
    p.click("Kind, row 3").type_text("cro").click("Kind, row 9");
    assert_eq!(p.it.last(), [(2, 0, "Crossbow")]);
    p.type_text("bo").click("Kind, row 1");
    assert_eq!(p.it.took.len(), 1);
    assert!(p.it.state.is_typing() && p.reads("no kind is called that"));
    p.key(Key::Escape).key(Key::Escape);
    // Closed with Escape they are none of the text any more, and it is told what is wrong with it.
    p.type_text("bo").key(Key::Escape).key(Key::Enter);
    assert_eq!(p.it.took.len(), 1);
    assert!(p.reads("no kind is called that"));
}

#[test]
fn what_fits_is_offered_and_a_value_stays_what_was_typed() {
    let mut p = someone();
    p.click("Owner, row 3").type_text("fen");
    assert!(!p.offers().is_empty());
    assert_eq!(p.chosen(), None, "any text is a value there");
    p.key(Key::Enter);
    assert_eq!(p.it.last(), [(2, 2, "fen")]);
    p.click("Kind, row 3").type_text("bo");
    assert_eq!(p.offers(), ["Bow", "Crossbow"]);
    assert_eq!(p.chosen(), Some("Bow"));
    p.key(Key::ArrowDown);
    assert_eq!(p.chosen(), Some("Crossbow"));
    p.key(Key::ArrowDown);
    assert_eq!(p.chosen(), None, "past the last comes what was typed");
    p.key(Key::ArrowUp);
    assert_eq!(p.chosen(), Some("Crossbow"));
    p.key(Key::ArrowUp).key(Key::ArrowUp);
    assert_eq!(p.chosen(), None, "and past the first as well");
    assert_eq!(p.it.state.cursor(), (2, 0), "the cell is the same");
}

#[test]
fn enter_takes_the_chosen_one_and_leads_down_and_tab_to_the_right() {
    let mut p = someone();
    p.click("Kind, row 3")
        .type_text("bo")
        .key(Key::ArrowDown)
        .key(Key::Enter);
    assert_eq!(p.it.last(), [(2, 0, "Crossbow")]);
    assert_eq!(p.it.state.cursor(), (3, 0));
    assert!(p.offers().is_empty());
    p.type_text("sw").key(Key::Tab);
    assert_eq!(p.it.last(), [(3, 0, "Sword")]);
    assert_eq!(p.it.state.cursor(), (3, 1));
}

#[test]
fn a_chosen_one_goes_into_every_chosen_cell_with_ctrl_enter() {
    let mut p = someone();
    p.click("Kind, row 3").key_with(SHIFT, Key::ArrowDown);
    p.type_text("mac").key_with(CTRL, Key::Enter);
    assert_eq!(p.it.last(), [(2, 0, "Mace"), (3, 0, "Mace")]);
}

#[test]
fn a_number_typed_to_its_end_stays_what_it_is() {
    let mut p = someone();
    p.click("Owner, row 1").type_text("4");
    assert_eq!(p.offers(), ["Marsh Boar", "Lantern Moth", "Cave Crab"]);
    p.key(Key::Enter);
    assert_eq!(p.it.last(), [(0, 2, "4")]);
    p.type_text("44");
    assert_eq!(p.chosen(), Some("Marsh Boar"), "it is this one's number");
    p.key(Key::Enter);
    assert_eq!(p.it.last(), [(1, 2, "44")]);
}

#[test]
fn a_name_typed_to_its_end_becomes_the_number_it_stands_for() {
    let mut p = someone();
    p.click("Owner, row 1").type_text("Fen Hag\n");
    assert!(p.it.took.is_empty(), "273 is there already");
    p.type_text("Marsh Boar");
    assert_eq!(p.chosen(), Some("Marsh Boar"));
    p.key(Key::Enter);
    assert_eq!(p.it.last(), [(1, 2, "44")]);
    // Two are called so, and the person has to say which.
    p.type_text("Cave Crab");
    assert_eq!(p.offers(), ["Cave Crab", "Cave Crab"]);
    assert_eq!(p.chosen(), None);
    p.key(Key::ArrowDown).key(Key::ArrowDown).key(Key::Enter);
    assert_eq!(p.it.last(), [(2, 2, "512")]);
}

#[test]
fn a_cell_that_is_opened_offers_everything_and_has_its_value_chosen() {
    let open: [fn(&mut Person<Rack>); 4] = [
        |p| {
            p.key(Key::F2);
        },
        |p| {
            p.key(Key::Enter);
        },
        |p| {
            p.double_click("Kind, row 3");
        },
        |p| {
            p.key(Key::Backspace);
        },
    ];
    for (i, open) in open.into_iter().enumerate() {
        let mut p = someone();
        p.click("Kind, row 3");
        // A click of its own, not the first of two.
        p.wait(1.0);
        open(&mut p);
        assert_eq!(p.it.asked(), [""], "way {i}");
        assert_eq!(p.offers(), KINDS[..10], "way {i}");
        let emptied = i == 3;
        assert_eq!(p.chosen(), (!emptied).then_some("Axe"), "way {i}");
        p.key(Key::ArrowDown);
        let next = if emptied { "Axe" } else { "Bow" };
        assert_eq!(p.chosen(), Some(next), "way {i}");
    }
}

#[test]
fn a_cell_that_is_opened_and_closed_is_as_it_was() {
    let mut p = someone();
    // The number a creature has is one of the offers, its value typed or not.
    p.it.cells[2][2] = " 44 ".to_owned();
    for cell in ["Kind, row 3", "Owner, row 3"] {
        p.click(cell).key(Key::Enter).key(Key::Enter);
        p.click(cell).key(Key::F2).click("Damage, row 9");
        assert!(p.it.took.is_empty(), "{cell}: {:?}", p.it.took);
    }
}

#[test]
fn escape_closes_the_offers_first_and_then_lets_go_of_the_value() {
    let mut p = someone();
    p.click("Kind, row 3")
        .type_text("bo")
        .key(Key::ArrowDown)
        .key(Key::Escape);
    assert!(p.offers().is_empty());
    assert!(p.it.state.is_typing());
    assert!(p.reads("bo"));
    p.key(Key::Escape);
    assert!(!p.it.state.is_typing());
    assert!(p.it.took.is_empty());
    // Closed, they leave Down to the table. What was chosen in them isn't any more.
    p.click("Owner, row 5").type_text("44").key(Key::Escape);
    p.key(Key::ArrowDown);
    assert_eq!(p.it.last(), [(4, 2, "44")]);
    assert_eq!(p.it.state.cursor(), (5, 2));
}

#[test]
fn typing_on_opens_them_again() {
    let mut p = someone();
    p.click("Kind, row 3").type_text("b").key(Key::Escape);
    p.type_text("o");
    assert_eq!(p.offers(), ["Bow", "Crossbow"]);
}

#[test]
fn without_offers_up_and_down_take_the_value() {
    let mut p = someone();
    p.click("Damage, row 3").type_text("24").key(Key::ArrowDown);
    assert_eq!(p.it.last(), [(2, 1, "24")]);
    assert_eq!(p.it.state.cursor(), (3, 1));
    // Nothing fits, so there are none in this column either.
    p.click("Owner, row 5").type_text("999").key(Key::ArrowUp);
    assert_eq!(p.it.last(), [(4, 2, "999")]);
    assert_eq!(p.it.state.cursor(), (3, 2));
}

#[test]
fn a_click_takes_one_and_the_keyboard_and_the_cursor_stay() {
    let mut p = someone();
    p.click("Kind, row 3").type_text("bo").click("Crossbow");
    assert_eq!(p.it.last(), [(2, 0, "Crossbow")]);
    assert_eq!(p.it.state.cursor(), (2, 0));
    assert!(!p.it.state.is_typing());
    p.type_text("Mace\n");
    assert_eq!(p.it.last(), [(2, 0, "Mace")]);
    // Nothing comes of a press alone, and the typing goes on.
    p.type_text("bo");
    let crossbow = p.at("Crossbow");
    p.move_to(crossbow)
        .button(egui::PointerButton::Primary, true);
    p.move_to(pos2(500.0, 20.0));
    p.button(egui::PointerButton::Primary, false);
    assert_eq!(p.it.took.len(), 2);
    p.type_text("w\n");
    assert_eq!(p.it.last(), [(3, 0, "Bow")]);
}

#[test]
fn a_double_click_on_one_takes_it_and_leaves_what_lies_below_alone() {
    let mut p = someone();
    p.click("Kind, row 3").type_text("bo");
    let crossbow = p.at("Crossbow");
    p.double_click_at(crossbow);
    assert_eq!(p.it.took, [vec![(2, 0, "Crossbow".to_owned())]]);
    assert_eq!(p.it.state.cursor(), (2, 0));
    assert!(!p.it.state.is_typing());
    p.type_text("Mace\n");
    assert_eq!(p.it.last(), [(2, 0, "Mace")], "the keyboard is still there");
    // The next click there is a click on a cell.
    p.click_at(crossbow);
    let (row, column) = p.it.state.cursor();
    assert!(row > 3 && column == 0, "row {row}, column {column}");
}

#[test]
fn a_press_that_is_let_go_of_elsewhere_leaves_the_chosen_one() {
    let mut p = someone();
    p.click("Kind, row 3").type_text("bo");
    p.move_to(p.at("Crossbow"))
        .button(egui::PointerButton::Primary, true);
    p.move_to(pos2(500.0, 20.0));
    p.button(egui::PointerButton::Primary, false);
    assert_eq!(p.chosen(), Some("Bow"));
    p.key(Key::Enter);
    assert_eq!(p.it.last(), [(2, 0, "Bow")]);
}

#[test]
fn a_click_doesn_t_end_a_row_that_is_typed_along() {
    let mut p = someone();
    p.click("Kind, row 5").type_text("Bow\t7\t");
    p.type_text("fen").click("Fen Hag").key(Key::ArrowLeft);
    p.key(Key::ArrowRight);
    assert_eq!(p.it.state.cursor(), (4, 2));
    p.click("Kind, row 5").type_text("Mace\t8\t");
    p.type_text("moth").click("Lantern Moth").type_text("44\n");
    assert_eq!(p.it.state.cursor(), (5, 0), "Enter leads to where it began");
}

#[test]
fn a_press_elsewhere_takes_what_was_chosen() {
    let mut p = someone();
    p.click("Kind, row 3").type_text("bo").key(Key::ArrowDown);
    p.click("Damage, row 9");
    assert_eq!(p.it.last(), [(2, 0, "Crossbow")]);
    assert_eq!(p.it.state.cursor(), (8, 1));
    p.click("Owner, row 3").type_text("44").click("Damage");
    assert_eq!(p.it.last(), [(2, 2, "44")], "a press on a title too");
}

#[test]
fn strokes_that_come_in_one_frame_are_meant_for_the_offers_of_their_text() {
    let mut p = someone();
    p.click("Kind, row 3");
    let mut events: Vec<Event> = Vec::new();
    for (key, text) in [
        (Key::B, Some("b")),
        (Key::O, Some("o")),
        (Key::ArrowDown, None),
        (Key::Enter, None),
        (Key::Backspace, None),
        (Key::ArrowDown, None),
        (Key::ArrowDown, None),
        (Key::Tab, None),
        (Key::Num7, Some("7")),
        (Key::ArrowDown, None),
    ] {
        events.extend(p.strokes(key, text));
    }
    p.frame(events);
    p.settle();
    let took = p.it.took.concat();
    let took: Vec<_> = took.iter().map(|(r, c, t)| (*r, *c, &**t)).collect();
    assert_eq!(took, [(2, 0, "Crossbow"), (3, 0, "Bow"), (3, 1, "7")]);
    assert_eq!(p.it.state.cursor(), (4, 1));
}

#[test]
fn what_cannot_be_taken_is_said_in_the_open_list() {
    let mut p = someone();
    // Up from the first is the text as it was typed.
    p.click("Kind, row 3").type_text("bo").key(Key::ArrowUp);
    p.key(Key::Enter);
    assert!(p.it.state.is_typing());
    assert_eq!(p.offers(), ["Bow", "Crossbow"]);
    let said = p.written("no kind is called that");
    assert_eq!(said.len(), 1, "once, and not under the list");
    let offered = p.offered();
    assert!(said[0].max.y <= offered[0].1.min.y, "above the offers");
    p.key(Key::ArrowDown).key(Key::Enter);
    assert_eq!(p.it.last(), [(2, 0, "Bow")]);
    // With nothing to offer it is said below the cell as ever.
    p.type_text("zz\n");
    assert!(p.offers().is_empty());
    assert!(p.reads("no kind is called that"));
}

#[test]
fn ten_are_in_view_and_the_others_come_with_the_keys_and_the_wheel() {
    let mut p = someone();
    p.click("Kind, row 3").key(Key::F2);
    assert_eq!(p.offers(), KINDS[..10]);
    p.key(Key::ArrowUp);
    assert_eq!(p.chosen(), None);
    p.key(Key::ArrowUp);
    assert_eq!(p.chosen(), Some("Sword"), "the last");
    assert_eq!(p.offers(), KINDS[4..]);
    p.key(Key::PageUp);
    assert_eq!(p.chosen(), Some("Dagger"));
    p.key(Key::PageUp);
    assert_eq!(p.chosen(), Some("Axe"));
    let view = p.it.state.clone();
    p.move_to(p.at("Mace")).wheel(-1.0);
    assert!(p.sees("Staff") && !p.sees("Axe, row 1"));
    assert_eq!(p.chosen(), None, "the chosen one is out of view");
    p.click("Staff");
    assert_eq!(p.it.last(), [(2, 0, "Staff")]);
    assert_eq!(p.it.state.cursor(), view.cursor(), "the table stood still");
}

/// Around all that is offered.
fn around(p: &Person<Rack>) -> Rect {
    let places = p.offered().into_iter().map(|(_, place, _)| place);
    places.reduce(Rect::union).expect("something is offered")
}

#[test]
fn they_are_never_over_the_cell_and_open_above_it_where_there_is_no_room_below() {
    let mut p = someone();
    for row in [1, 3, 8, 12, 16, 20] {
        let name = format!("Kind, row {row}");
        let cell = p.at(&name);
        p.click(&name).key(Key::F2);
        assert_eq!(p.offers().len(), 10, "row {row}");
        let list = around(&p);
        let up = list.max.y < cell.y;
        assert_eq!(up, row >= 12, "row {row}: {list:?} at {cell:?}");
        assert!(list.max.y < cell.y - 11.0 || list.min.y > cell.y + 11.0);
        assert!(
            list.min.y > 0.0 && list.max.y < 500.0,
            "row {row}: {list:?}"
        );
        // One offer is on the same side as ten.
        p.type_text("");
        p.key_with(CTRL, Key::A).type_text("cross");
        assert_eq!(p.offers(), ["Crossbow"]);
        assert_eq!(around(&p).max.y < cell.y, up, "row {row}");
        p.key(Key::Escape).key(Key::Escape);
    }
}

#[test]
fn they_stand_still_while_the_value_grows() {
    let mut p = someone();
    // A number stands at the right and grows to the left.
    p.click("Owner, row 3").type_text("cave crab");
    let (cell, list) = (p.at("Owner, row 4").x, around(&p));
    p.type_text(" cave crab cave crab cave crab");
    assert_eq!(p.offers(), ["Cave Crab", "Cave Crab"]);
    assert_eq!(around(&p), list);
    assert!(list.min.x < cell && list.max.x > cell, "{list:?} at {cell}");
}

#[test]
fn a_small_window_has_fewer_in_view() {
    let mut p = someone_in(180.0);
    p.click("Kind, row 3").key(Key::F2);
    let offers = p.offers().len();
    assert!((3..=4).contains(&offers), "{offers}");
    let list = around(&p);
    assert!(list.max.y < 180.0 && list.min.y > p.at("Damage, row 3").y);
    p.key(Key::ArrowUp).key(Key::ArrowUp).key(Key::Enter);
    assert_eq!(p.it.last(), [(2, 0, "Sword")]);
}

#[test]
fn they_go_with_the_cell_that_is_scrolled_out_of_view() {
    let mut p = someone();
    p.it.cells.resize(400, Default::default());
    p.click("Kind, row 3").type_text("bo");
    p.move_to(pos2(500.0, 400.0)).wheel(-20.0);
    assert!(p.offers().is_empty());
    assert!(p.it.state.is_typing());
    // The next stroke brings both back.
    p.key(Key::ArrowDown);
    assert_eq!(p.chosen(), Some("Crossbow"));
}

#[test]
fn an_open_list_at_rest_asks_for_no_frame() {
    let mut p = someone();
    p.click("Kind, row 3").type_text("bo").wait(1.0);
    let before = p.frames;
    p.wait(20.0);
    // The text cursor stands still, so there is nothing to draw.
    assert_eq!(p.frames, before);
}

#[test]
fn a_table_that_loses_the_keyboard_has_none_open() {
    let mut p = someone();
    p.it.room.max.y = 300.0;
    p.settle();
    p.click("Kind, row 3").type_text("bo").key(Key::ArrowUp);
    p.key(Key::Enter);
    assert_eq!(p.offers().len(), 2);
    // The value can't be taken, so its cell stays open.
    p.click_at(pos2(300.0, 400.0));
    assert!(p.it.state.is_typing());
    assert!(p.offers().is_empty());
    assert!(p.reads("no kind is called that"));
}
