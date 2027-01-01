//! The strip of months.

use egui::{Key, Modifiers, Ui};
use lyceum_widgets::months::{Month, Months, MonthsState};

use crate::common::Person;

const CTRL: Modifiers = Modifiers::CTRL;

struct Strip {
    months: Vec<Month<'static>>,
    state: MonthsState,
    /// The months that were gone to.
    went: Vec<usize>,
    field: String,
}

impl Strip {
    /// November 1999 to September 2013, with ticks at the 10th, the 40th and the 90th month.
    fn new() -> Self {
        let months = (10..177u16)
            .map(|at| Month {
                year: 1999 + at / 12,
                month: u8::try_from(at % 12 + 1).unwrap(),
                changed: u32::from(at) * 37 % 900,
                here: matches!(at, 20 | 50 | 100),
                special: (at == 73).then(|| "the Long Winter".into()),
                ..Month::default()
            })
            .collect();
        Self {
            months,
            state: MonthsState::at(42),
            went: Vec::new(),
            field: String::new(),
        }
    }

    fn draw(&mut self, ui: &mut Ui) {
        let answer = Months::new("months", &self.months).show(ui, &mut self.state);
        if answer.moved {
            self.went.push(self.state.now);
        }
        ui.text_edit_singleline(&mut self.field);
    }
}

fn someone() -> Person<Strip> {
    Person::new([1000.0, 200.0], Strip::new(), Strip::draw)
}

#[test]
fn a_click_goes_to_a_month_and_drawing_goes_along() {
    let mut p = someone();
    assert_eq!(p.told("Month"), ["May 2003"]);
    p.click("Feb 2005");
    assert_eq!(p.it.went, [63]);
    assert_eq!(p.told("Month"), ["Feb 2005"]);
    let (from, to) = (p.at("Feb 2005"), p.at("Jan 2006"));
    p.drag(from, to);
    assert_eq!(p.it.state.now, 74);
    p.drag(to, egui::pos2(5000.0, 30.0));
    assert_eq!(p.it.state.now, 166, "past the end is the last month");
}

#[test]
fn keys_go_by_month_year_and_tick() {
    let mut p = someone();
    p.click("May 2003");
    for (keys, key, now) in [
        (Modifiers::NONE, Key::ArrowRight, 43),
        (Modifiers::NONE, Key::ArrowLeft, 42),
        (Modifiers::NONE, Key::PageDown, 54),
        (Modifiers::NONE, Key::PageUp, 42),
        (CTRL, Key::ArrowRight, 90),
        (CTRL, Key::ArrowRight, 90),
        (CTRL, Key::ArrowLeft, 40),
        (CTRL, Key::ArrowLeft, 10),
        (Modifiers::NONE, Key::End, 166),
        (Modifiers::NONE, Key::ArrowRight, 166),
        (Modifiers::NONE, Key::Home, 0),
        (Modifiers::NONE, Key::PageUp, 0),
    ] {
        p.key_with(keys, key);
        assert_eq!(p.it.state.now, now, "{key:?}");
    }
}

#[test]
fn the_wheel_goes_a_month_for_a_notch() {
    let mut p = someone();
    p.move_to(p.at("May 2003")).wheel(-1.0);
    assert_eq!(p.it.state.now, 43);
    p.wheel(3.0);
    assert_eq!(p.it.state.now, 40);
    // Half notches of a finer wheel add up.
    p.wheel(-0.5);
    assert_eq!(p.it.state.now, 40);
    p.wheel(-0.5);
    assert_eq!(p.it.state.now, 41);
    p.move_to(egui::pos2(500.0, 180.0)).wheel(-1.0);
    assert_eq!(p.it.state.now, 41, "beside the strip it isn't the strip's");
}

#[test]
fn a_strip_of_no_months_is_no_trouble() {
    let mut p = someone();
    p.it.months.clear();
    p.click_at(egui::pos2(300.0, 40.0)).key(Key::ArrowRight);
    assert!(p.it.went.is_empty());
}
