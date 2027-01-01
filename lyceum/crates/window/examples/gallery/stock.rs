//! What the merchant at a gate sells: a table a person adds rows to, takes them out of and moves
//! them in.

use egui::Ui;
use lyceum_widgets::find::Words;
use lyceum_widgets::table::{Cell, Column, Edit, Rows, Table, TableState};
use lyceum_widgets::value::Whole;
use lyceum_widgets::{Mark, Offer};

use crate::lines::THINGS;

/// Something that is sold: which, how many at a time, for how much, and what is said of it.
#[derive(Clone, Default)]
struct Ware {
    parts: [String; 4],
    mark: Option<Mark>,
}

pub struct Stock {
    wares: Vec<Ware>,
    state: TableState,
}

fn columns() -> [Column<'static>; 4] {
    [
        Column::new("what", "What").width(210.0),
        Column::new("many", "Many").width(64.0).numbers(),
        Column::new("price", "Price").width(72.0).numbers(),
        Column::new("says", "What is said of it").width(420.0),
    ]
    .map(Column::unsorted)
}

/// Why `text` can't be in the column `column`.
fn check(column: usize, text: &str) -> Result<(), String> {
    match column {
        0 if !THINGS.contains(&text) => Err(format!("nothing is called {text}")),
        1 | 2 if !text.is_empty() => Whole::new().within(1..=9999).read(text).map(drop),
        _ => Ok(()),
    }
}

impl Stock {
    pub fn new() -> Self {
        let wares = [
            (
                1,
                "3",
                "12",
                "Enough for one winter, if you go to bed early.",
                None,
            ),
            (3, "20", "5", "", None),
            (
                5,
                "2",
                "8",
                "Off the harness of a mule that is no more.",
                None,
            ),
            (7, "10", "2", "", None),
            (8, "50", "1", "Every one of them counted.", Some(Mark::New)),
            (11, "1", "15", "", Some(Mark::New)),
            (2, "1", "4", "It was whole when it came to me.", None),
        ];
        let wares = wares.map(|(what, many, price, says, mark)| Ware {
            parts: [THINGS[what], many, price, says].map(str::to_owned),
            mark,
        });
        Self {
            wares: wares.into(),
            state: TableState::default(),
        }
    }

    pub fn show(&mut self, ui: &mut Ui) {
        let offers = |_: usize, column: usize, typed: &str| {
            let all = if column == 0 { &THINGS[..] } else { &[] };
            let near = Words::new(typed).among(all);
            near.into_iter().map(|i| Offer::new(THINGS[i])).collect()
        };
        let answer = Table::new("stock", &columns(), self.wares.len())
            .grows("Add: type a name")
            .stuck(1)
            .marks(&|row| self.wares[row].mark)
            .check(&|_, column, text| check(column, text))
            .offers(&offers)
            .show(ui, &mut self.state, |row, column| {
                Cell::new(self.wares[row].parts[column].as_str())
            });
        for edit in answer.edits.into_iter().flat_map(|e| e.cells) {
            self.put(edit);
        }
        match answer.rows {
            Some(Rows::Take(rows)) => {
                for row in rows.iter().rev() {
                    self.wares.remove(*row);
                }
                let next = rows[0].min(self.wares.len());
                self.state.choose_rows(next, next);
            }
            Some(Rows::Again(rows)) => {
                let like: Vec<Ware> = rows.iter().map(|r| self.again(*r)).collect();
                let at = rows[rows.len() - 1] + 1;
                self.state.choose_rows(at, at + like.len() - 1);
                self.wares.splice(at..at, like);
            }
            Some(Rows::Move(rows, down)) => {
                let (first, last) = (rows[0], rows[rows.len() - 1]);
                if down && last + 1 < self.wares.len() {
                    self.wares[first..=last + 1].rotate_right(1);
                    self.state.choose_rows(first + 1, last + 1);
                } else if !down && first > 0 {
                    self.wares[first - 1..=last].rotate_left(1);
                    self.state.choose_rows(first - 1, last - 1);
                }
            }
            None => {}
        }
    }

    fn again(&self, row: usize) -> Ware {
        Ware {
            mark: Some(Mark::New),
            ..self.wares[row].clone()
        }
    }

    fn put(&mut self, edit: Edit) {
        if edit.row >= self.wares.len() {
            let new = Ware {
                mark: Some(Mark::New),
                ..Ware::default()
            };
            self.wares.resize(edit.row + 1, new);
        }
        let ware = &mut self.wares[edit.row];
        ware.parts[edit.column] = edit.text;
        ware.mark.get_or_insert(Mark::Changed);
    }
}
