//! A table whose rows a person adds, takes out, doubles and moves: what a smith makes, and from
//! what.

use egui::{Key, Modifiers, Ui};
use lyceum_widgets::table::{Cell, Column, Rows, Table, TableState};
use lyceum_widgets::Offer;

use super::{CTRL, SHIFT};
use crate::common::Person;

const ALT: Modifiers = Modifiers::ALT;
const TITLES: [&str; 3] = ["Of", "Many", "Kept"];

#[derive(Default)]
struct Smithy {
    rows: Vec<[String; 3]>,
    state: TableState,
    /// The program needs so many frames to do what it is asked for.
    slow: usize,
    todo: Vec<(usize, Todo)>,
    asked: Vec<Rows>,
}

enum Todo {
    Cell(usize, usize, String),
    Rows(Rows),
}

impl Smithy {
    fn does(&mut self, todo: Todo) {
        match todo {
            Todo::Cell(row, column, text) => {
                while self.rows.len() <= row {
                    self.rows.push(Default::default());
                }
                self.rows[row][column] = text;
            }
            Todo::Rows(Rows::Take(rows)) => {
                for r in rows.iter().rev() {
                    self.rows.remove(*r);
                }
                self.state.go_to_row(rows[0]);
            }
            Todo::Rows(Rows::Again(rows)) => {
                let same: Vec<_> = rows.iter().map(|r| self.rows[*r].clone()).collect();
                let at = rows[rows.len() - 1] + 1;
                self.state.choose_rows(at, at + same.len() - 1);
                self.rows.splice(at..at, same);
            }
            Todo::Rows(Rows::Move(rows, down)) => {
                let (first, last) = (rows[0], rows[rows.len() - 1]);
                if down {
                    self.rows[first..=last + 1].rotate_right(1);
                    self.state.choose_rows(first + 1, last + 1);
                } else {
                    self.rows[first - 1..=last].rotate_left(1);
                    self.state.choose_rows(first - 1, last - 1);
                }
            }
        }
    }

    fn draw(&mut self, ui: &mut Ui) {
        for t in &mut self.todo {
            t.0 = t.0.saturating_sub(1);
        }
        while self.todo.first().is_some_and(|t| t.0 == 0) {
            let (_, todo) = self.todo.remove(0);
            self.does(todo);
        }
        let columns = TITLES.map(|t| Column::new(t, t).unsorted());
        let [of, many, kept] = columns;
        let columns = [of, many.numbers(), kept.aside()];
        let busy = !self.todo.is_empty();
        let mut state = std::mem::take(&mut self.state);
        let marks = |row: usize| {
            assert!(row < self.rows.len(), "the empty row has no mark");
            None
        };
        let check = |_: usize, column: usize, text: &str| match column {
            0 if (1..4).contains(&text.len()) => Err("nothing is called that".to_owned()),
            1 => text.parse::<u32>().map(drop).map_err(|e| e.to_string()),
            _ => Ok(()),
        };
        let offers = |_: usize, column: usize, text: &str| {
            let hafts = ["Ash Haft", "Oak Haft"].into_iter().filter(|_| column == 0);
            let fits = hafts.filter(|h| h.to_lowercase().contains(text));
            fits.map(Offer::from).collect()
        };
        let answer = Table::new("made from", &columns, self.rows.len())
            .grows("Add what it is made from")
            .marks(&marks)
            .check(&check)
            .offers(&offers)
            .busy(busy)
            .show(ui, &mut state, |row, column| {
                Cell::new(self.rows[row][column].as_str())
            });
        self.state = state;
        let slow = self.slow + 1;
        for e in answer.edits.into_iter().flat_map(|e| e.cells) {
            self.todo.push((slow, Todo::Cell(e.row, e.column, e.text)));
        }
        if let Some(rows) = answer.rows {
            self.asked.push(rows.clone());
            self.todo.push((slow, Todo::Rows(rows)));
        }
        if !self.todo.is_empty() {
            ui.ctx().request_repaint();
        }
    }

    fn all(&self) -> String {
        let rows = self.rows.iter().map(|r| r.join(" ").trim().to_owned());
        rows.collect::<Vec<_>>().join(", ")
    }
}

fn someone(rows: &[(&str, &str)], slow: usize) -> Person<Smithy> {
    let row = |r: &(&str, &str)| [r.0.to_owned(), r.1.to_owned(), String::new()];
    let it = Smithy {
        rows: rows.iter().map(row).collect(),
        slow,
        ..Smithy::default()
    };
    Person::new([600.0, 400.0], it, Smithy::draw)
}

#[test]
fn rows_are_typed_one_after_the_other_at_the_end() {
    // Whether the program keeps up or not.
    for slow in [0, 3] {
        let mut p = someone(&[("Iron Bar", "2")], slow);
        assert!(p.sees("Add what it is made from"));
        p.click("Of, row 2");
        for (of, many) in [("Ash Haft", "1"), ("Rivet", "6")] {
            p.type_text(of).key(Key::Tab);
            p.type_text(many).key(Key::Enter);
        }
        p.wait(1.0);
        assert_eq!(p.it.all(), "Iron Bar 2, Ash Haft 1, Rivet 6", "slow {slow}");
        // Enter led back to where the row began, in the next that isn't there yet.
        assert_eq!(p.it.state.cursor(), (3, 0));
    }
}

#[test]
fn a_few_letters_and_enter_add_a_row() {
    let mut p = someone(&[("Iron Bar", "2")], 0);
    p.click("Of, row 2").type_text("ha");
    assert_eq!(p.chosen(), Some("Ash Haft"));
    p.key(Key::Enter).type_text("oak").key(Key::Tab);
    assert_eq!(p.it.all(), "Iron Bar 2, Ash Haft, Oak Haft");
    // In a row that is there it is no other.
    p.click("Of, row 1").type_text("ha").key(Key::Enter);
    assert_eq!(p.it.all(), "Ash Haft 2, Ash Haft, Oak Haft");
}

#[test]
fn an_empty_table_has_a_row_to_begin_with() {
    let mut p = someone(&[], 0);
    p.click("Of, row 1");
    p.type_text("Iron Bar").key(Key::Enter);
    p.wait(1.0);
    assert_eq!(p.it.all(), "Iron Bar");
}

#[test]
fn a_value_that_is_none_makes_no_row() {
    let mut p = someone(&[("Iron Bar", "2")], 0);
    p.click("Many, row 2").type_text("some").key(Key::Enter);
    assert!(p.it.state.is_typing());
    assert!(p.sees("invalid digit found in string"));
    p.key(Key::Escape);
    assert_eq!(p.it.all(), "Iron Bar 2");
    // An empty row is nothing to copy, to double or to take out.
    for key in [Key::Delete, Key::D] {
        p.hold(SHIFT).key(Key::Space).hold(Modifiers::NONE);
        p.key(key);
    }
    p.key_with(CTRL, Key::C);
    assert_eq!((p.it.asked.len(), p.copied()), (0, ""));
}

#[test]
fn a_block_goes_on_past_the_last_row_and_into_the_columns_it_names() {
    let mut p = someone(&[("Iron Bar", "2"), ("Ash Haft", "1")], 0);
    p.click("Of, row 2")
        .paste("Oak Haft\t2\r\nRivet\t6\r\nWire\t1");
    p.wait(1.0);
    assert_eq!(p.it.all(), "Iron Bar 2, Oak Haft 2, Rivet 6, Wire 1");
    assert_eq!(p.it.state.chosen_rows(), [(1, 3)]);
    // With its titles, in another order, and for a column that isn't shown.
    assert!(!p.sees("Kept"));
    p.click("Of, row 5")
        .paste("kept\tmany\tof\r\nyes\t3\tSalt\r\n\t4\tSand");
    p.wait(1.0);
    assert!(
        p.it.all().ends_with("Wire 1, Salt 3 yes, Sand 4"),
        "{}",
        p.it.all()
    );
    assert!(p.sees("Kept"), "it is now");
}

#[test]
fn whole_rows_are_moved_doubled_and_taken_out() {
    let mut p = someone(&[("Iron Bar", "2"), ("Ash Haft", "1"), ("Rivet", "6")], 0);
    // To move one its row needn't be chosen whole.
    p.click("Many, row 3").key_with(ALT, Key::ArrowUp);
    assert_eq!(p.it.all(), "Iron Bar 2, Rivet 6, Ash Haft 1");
    p.key_with(CTRL, Key::D);
    assert_eq!(p.it.all(), "Iron Bar 2, Rivet 6, Rivet 6, Ash Haft 1");
    p.key(Key::Delete);
    assert_eq!(p.it.all(), "Iron Bar 2, Rivet 6, Ash Haft 1");
    p.key_with(SHIFT, Key::Space).key_with(CTRL, Key::X);
    assert_eq!(p.copied(), "Ash Haft\t1");
    p.wait(1.0);
    assert_eq!(p.it.all(), "Iron Bar 2, Rivet 6");
    // One cell alone is emptied, not its row.
    p.click("Of, row 1").key(Key::Delete);
    p.wait(1.0);
    assert_eq!(p.it.all(), "2, Rivet 6");
}

#[test]
fn the_names_of_several_rows_stand_for_the_rows() {
    let three = [("Iron Bar", "2"), ("Ash Haft", "1"), ("Rivet", "6")];
    let mut p = someone(&three, 0);
    p.click("Of, row 1").key_with(SHIFT, Key::ArrowDown);
    p.key(Key::Delete);
    assert_eq!(p.it.all(), "Rivet 6");
    // What else they say is no row.
    let mut p = someone(&three, 0);
    p.click("Many, row 1").key_with(SHIFT, Key::ArrowDown);
    p.key(Key::Delete);
    assert!(p.it.asked.is_empty(), "{:?}", p.it.asked);
    // They are copied as they are taken out.
    p.click("Of, row 3").key_with(SHIFT, Key::ArrowUp);
    p.key_with(CTRL, Key::X);
    assert_eq!(p.copied(), "Ash Haft\t1\r\nRivet\t6");
    p.wait(1.0);
    assert_eq!(p.it.all(), "Iron Bar 2");
}
