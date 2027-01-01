//! What is sent to the graphics card: only what a frame needs that isn't there yet.

use std::cell::Cell as Count;

use egui::{vec2, Ui};
use lyceum_widgets::table::{Cell, Column, Table, TableState};
use lyceum_window::{App, Frame, Gpu, Waker};

use crate::program::{open, start};

#[test]
fn a_letter_nobody_saw_before_is_one_small_patch() {
    let mut window = open(String::from("Damage"), |text, ui, _| {
        ui.label(text.as_str());
    });
    let before = window.counts();
    window.app_mut().it.push('7');
    window.wake();
    let cost = window.counts() - before;
    assert_eq!((cost.painted, cost.pictures), (1, 1));
    assert!(cost.picture_bytes < 4 * 24 * 24, "{cost:?}");

    let before = window.counts();
    window.app_mut().it.push('7');
    window.wake();
    let cost = window.counts() - before;
    assert_eq!((cost.painted, cost.pictures), (1, 0), "it is known now");
}

#[test]
fn moving_over_400_000_rows_costs_what_is_seen_of_them() {
    struct Sheet {
        columns: Vec<Column<'static>>,
        state: TableState,
        asked: Count<usize>,
    }
    let sheet = Sheet {
        columns: (0..30)
            .map(|c| Column::new(format!("c{c}"), format!("Column {c}")).width(100.0))
            .collect(),
        state: TableState::default(),
        asked: Count::new(0),
    };
    let mut window = open(sheet, |sheet, ui, _| {
        let asked = &sheet.asked;
        Table::new("sheet", &sheet.columns, 400_000).show(ui, &mut sheet.state, |row, column| {
            asked.set(asked.get() + 1);
            Cell::new(format!("{}", row * 30 + column))
        });
    });
    window.move_to((300.0, 200.0));
    let before = window.counts();
    window.app().it.asked.set(0);
    window.move_to((300.0, 260.0));
    let cost = window.counts() - before;
    // 600 points are 27 rows, and 800 are 8 columns, one more of each cut off at the edges.
    let seen = 28 * 9;
    let asked = window.app().it.asked.get();
    assert!(
        asked <= seen * usize::try_from(cost.run).unwrap_or(0),
        "{asked}"
    );
    assert_eq!(cost.painted, 1);
    assert!(cost.vertices < 60 * seen as u64, "{cost:?}");
}

/// A program that draws a texture of its own while it is asked to.
struct Stage {
    turns: bool,
    drawn: u32,
    waker: Option<Waker>,
}

impl App for Stage {
    fn ui(&mut self, ui: &mut Ui, frame: &mut Frame<'_>) {
        self.waker = Some(frame.waker.clone());
        ui.allocate_space(vec2(10.0, 10.0));
    }

    fn draw(&mut self, _: &Gpu, _: &mut wgpu::CommandEncoder) -> bool {
        self.drawn += u32::from(self.turns);
        self.turns
    }
}

#[test]
fn what_the_program_draws_itself_is_shown_though_the_interface_looks_the_same() {
    let mut window = start(|| Stage {
        turns: false,
        drawn: 0,
        waker: None,
    });
    for (turns, painted) in [(false, 0), (true, 1), (false, 0)] {
        window.app_mut().turns = turns;
        let before = window.counts();
        window.wake();
        assert_eq!((window.counts() - before).painted, painted, "{turns}");
    }
    assert_eq!(window.app().drawn, 1);
}

#[test]
fn a_finer_display_has_finer_letters_in_the_same_places() {
    let mut window = open((), |(), ui, _| {
        ui.label("Weight");
    });
    let there = window.find("Weight").expect("it is shown");
    let before = window.counts();
    window.resize([1600, 1200], 2.0);
    let cost = window.counts() - before;
    assert_eq!(cost.painted, 1);
    assert!(cost.pictures > 0, "its letters are drawn anew");
    let finer = window.find("Weight").expect("it is shown");
    // Letters are set on whole pixels, which are half points now.
    assert!((finer.min - there.min).length() <= 1.0);
    assert!(
        (finer.max - there.max).length() <= 1.0,
        "{finer:?} {there:?}"
    );
}
