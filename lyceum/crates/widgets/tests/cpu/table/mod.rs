//! The table: a sheet of weapons as long as the longest in the world, and a person who types.

mod choosing;
mod clipboard;
mod columns;
mod counting;
mod growing;
mod typing;
mod washed;

use std::cell::Cell as Count;
use std::collections::HashMap;

use egui::{Key, Modifiers, Ui};
use lyceum_widgets::table::{Cell, Column, Edits, Refused, Table, TableState};

use crate::common::Person;

pub const CTRL: Modifiers = Modifiers::CTRL;
pub const SHIFT: Modifiers = Modifiers::SHIFT;

/// Numbers in columns named after letters; the first column is a name that can't be changed.
pub struct Sheet {
    pub rows: usize,
    pub columns: Vec<Column<'static>>,
    pub state: TableState,
    pub typed: HashMap<(usize, usize), String>,
    /// What came back, act by act.
    pub edits: Vec<Edits>,
    pub opened: Vec<usize>,
    pub sorted: usize,
    /// How often a cell was asked for in the last frame.
    pub asked: Count<usize>,
}

impl Sheet {
    pub fn of(rows: usize, columns: usize) -> Self {
        let mut all = vec![Column::new("name", "Name").width(160.0)];
        all.extend((1..columns).map(|c| {
            let name = char::from(b'A' + u8::try_from(c).unwrap() - 1).to_string();
            Column::new(name.clone(), name).numbers().width(80.0)
        }));
        Self {
            rows,
            columns: all,
            state: TableState::default(),
            typed: HashMap::new(),
            edits: Vec::new(),
            opened: Vec::new(),
            sorted: 0,
            asked: Count::new(0),
        }
    }

    /// What a cell holds.
    pub fn holds(&self, row: usize, column: usize) -> String {
        match self.typed.get(&(row, column)) {
            Some(text) => text.clone(),
            None if column == 0 => format!("Weapon {}", row + 1),
            None => (row * 10 + column).to_string(),
        }
    }

    pub fn draw(&mut self, ui: &mut Ui) {
        self.asked.set(0);
        let check = |_: usize, _: usize, text: &str| match text.parse::<i64>() {
            _ if text.is_empty() => Ok(()),
            Ok(n) if n <= 9_999_999 => Ok(()),
            _ => Err("a number up to 9,999,999".to_owned()),
        };
        let mut state = std::mem::take(&mut self.state);
        let answer = Table::new("weapons", &self.columns, self.rows)
            .editable()
            .stuck(1)
            .check(&check)
            .show(ui, &mut state, |row, column| {
                self.asked.set(self.asked.get() + 1);
                let cell = Cell::new(self.holds(row, column));
                if column == 0 {
                    cell.locked()
                } else {
                    cell
                }
            });
        self.state = state;
        self.sorted += usize::from(answer.sorted);
        self.opened.extend(answer.opened);
        if let Some(edits) = answer.edits {
            for e in &edits.cells {
                self.typed.insert((e.row, e.column), e.text.clone());
            }
            self.edits.push(edits);
        }
    }

    /// The values that came back, act by act: row, column, text, counted from nought.
    pub fn took(&self) -> Vec<Vec<(usize, usize, &str)>> {
        self.edits
            .iter()
            .map(|e| {
                e.cells
                    .iter()
                    .map(|c| (c.row, c.column, c.text.as_str()))
                    .collect()
            })
            .collect()
    }

    /// The values that found no place, and why.
    pub fn refused(&self) -> Vec<&Refused> {
        self.edits.iter().flat_map(|e| &e.refused).collect()
    }
}

/// Someone at a sheet of 400,000 weapons with 13 columns.
pub fn someone() -> Person<Sheet> {
    Person::new([1000.0, 600.0], Sheet::of(400_000, 13), Sheet::draw)
}

/// The keys pressed one after the other.
pub fn keys(p: &mut Person<Sheet>, keys: &[Key]) {
    for key in keys {
        p.key(*key);
    }
}
