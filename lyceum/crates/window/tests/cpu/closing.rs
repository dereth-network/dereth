//! A window is closed by a person, by the program, or by the program after a question.

use egui::accesskit::Role;
use egui::{Ui, ViewportCommand};
use lyceum_widgets::field::{Field, FormState};
use lyceum_widgets::table::{Cell, Column, How, Table, TableState};
use lyceum_widgets::value::Whole;
use lyceum_window::{App, At, Frame};

use crate::program::{open, start};

/// A program with changes that were not sent.
#[derive(Default)]
struct Editor {
    asks: bool,
}

impl App for Editor {
    fn ui(&mut self, ui: &mut Ui, frame: &mut Frame<'_>) {
        if ui.button("Close").clicked() {
            ui.ctx().send_viewport_cmd(ViewportCommand::Close);
        }
        if self.asks {
            if ui.button("Stay").clicked() {
                self.asks = false;
            }
            if ui.button("Leave").clicked() {
                frame.close();
            }
        }
    }

    fn closing(&mut self) -> bool {
        self.asks = true;
        false
    }
}

#[test]
fn a_program_with_a_question_stays_until_it_is_answered() {
    let mut window = start(Editor::default);
    window.close();
    assert!(!window.is_closed());
    window.click("Stay");
    assert!(!window.has("Leave"));
    // The program closes it as a person would, and is asked too.
    window.click("Close");
    assert!(!window.is_closed());
    window.click("Leave");
    assert!(window.is_closed());
    assert_eq!(window.error(), None);
    let before = window.counts();
    window.wake();
    assert_eq!(window.counts(), before, "a closed window runs nothing");
}

#[test]
fn a_number_half_typed_into_a_form_is_taken_when_the_window_is_closed() {
    let mut window = open((FormState::default(), 12), |(form, damage), ui, _| {
        let kind = Whole::new().within(0..=999);
        let answer = Field::new("damage", "Damage").whole(ui, form, *damage, &kind);
        if let Some(value) = answer.set {
            *damage = value;
        }
    });
    window
        .click(At::role(Role::TextInput, "Damage"))
        .type_text("35");
    assert_eq!(window.app().it.1, 12, "not while it is typed");
    window.close();
    assert_eq!(window.app().it.1, 35);
    assert!(window.is_closed());
}

#[test]
fn a_value_half_typed_into_a_table_is_taken_when_the_window_is_closed() {
    struct Sheet {
        columns: [Column<'static>; 1],
        state: TableState,
        cells: Vec<String>,
    }
    let sheet = Sheet {
        columns: [Column::new("damage", "Damage")],
        state: TableState::default(),
        cells: vec!["12".to_owned(), "24".to_owned()],
    };
    let mut window = open(sheet, |sheet, ui, _| {
        let cells = &sheet.cells;
        let answer = Table::new("sheet", &sheet.columns, cells.len())
            .editable()
            .show(ui, &mut sheet.state, |row, _| Cell::new(&*cells[row]));
        if let Some(edits) = answer.edits {
            assert_eq!(edits.how, How::Typed);
            for e in edits.cells {
                sheet.cells[e.row] = e.text;
            }
        }
    });
    window.click("Damage, row 1").type_text("99");
    assert_eq!(window.app().it.cells[0], "12");
    // What came in just before is told before the window closes.
    window.busy(|w| {
        w.type_text("5\n36").close();
    });
    assert!(window.is_closed());
    assert_eq!(window.app().it.cells, ["995", "36"]);
}
