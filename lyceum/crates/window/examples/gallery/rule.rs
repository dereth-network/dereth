//! A rule for many weapons at once, a line for each value it changes: `Damage = 12`.

use egui::Ui;
use lyceum_widgets::find::Words;
use lyceum_widgets::lines::Lines;
use lyceum_widgets::question::{Offers, QuestionState};
use lyceum_widgets::table::Column;
use lyceum_widgets::{theme, Look, Offer};

use crate::data::{columns, Weapon};

/// What can be done to a value.
const HOWS: [(&str, &str); 4] = [
    ("= ", "is so many"),
    ("+ ", "so many more"),
    ("- ", "so many less"),
    ("\u{d7} ", "so many times as many"),
];

pub struct Rule {
    text: String,
    state: QuestionState,
}

/// The values that are numbers, by the names they are typed by.
fn values() -> Vec<Column<'static>> {
    columns().into_iter().skip(3).take(8).collect()
}

/// The value a line begins with, and the byte what is done to it begins at.
fn value(line: &str) -> Option<(usize, usize)> {
    let all = values();
    let is = |c: &Column<'_>| {
        let start = line.get(..c.title().len())?;
        let is = start.eq_ignore_ascii_case(c.title()) && line[start.len()..].starts_with(' ');
        is.then_some(start.len() + 1)
    };
    let mut found = (0..all.len()).filter_map(|i| Some((i, is(&all[i])?)));
    found.next()
}

/// Why a line can't be read.
fn wrong(line: &str) -> Option<String> {
    if line.trim().is_empty() {
        return None;
    }
    let Some((column, from)) = value(line) else {
        let first = line.split(' ').next().unwrap_or(line);
        return Some(format!("no value is called {first}"));
    };
    let deed = &line[from..];
    let Some((how, _)) = HOWS.iter().find(|(how, _)| deed.starts_with(how)) else {
        return Some("after the value comes =, +, - or \u{d7}".to_owned());
    };
    let number = deed[how.len()..].trim();
    match Weapon::numbers_of(column + 3) {
        Some(kind) if !how.starts_with('\u{d7}') => kind.read(number).err(),
        _ => number
            .parse::<f64>()
            .err()
            .map(|_| "how many times?".to_owned()),
    }
}

/// What may be meant where the person types.
fn offers(text: &str, at: usize) -> Offers<'static> {
    let start = text[..at].rfind('\n').map_or(0, |n| n + 1);
    let end = text[at..].find('\n').map_or(text.len(), |n| at + n);
    let typed = &text[start..at];
    if let Some((_, from)) = value(typed) {
        let rest = &typed[from..];
        let near = HOWS.iter().filter(|(how, _)| how.starts_with(rest));
        return Offers {
            range: start + from..end,
            list: near
                .filter(|(how, _)| *how != rest)
                .map(|(how, note)| Offer::new(*how).note(*note))
                .collect(),
            begun: false,
        };
    }
    let all = values();
    let near = Words::new(typed).among(all.iter().map(Column::title));
    Offers {
        range: start..end,
        list: near
            .into_iter()
            .map(|i| all[i].title().to_owned())
            .map(|name| Offer::new(name.clone()).value(format!("{name} ")))
            .collect(),
        begun: false,
    }
}

impl Rule {
    pub fn new() -> Self {
        Self {
            text: "Damage \u{d7} 1.1\nWeigth - 20\nReach = 4000\n".to_owned(),
            state: QuestionState::default(),
        }
    }

    pub fn show(&mut self, ui: &mut Ui) {
        let look = Look::of(ui);
        ui.label(egui::RichText::new("What changes").font(theme::bold()));
        ui.add_space(4.0);
        let lines = self.text.split('\n').enumerate();
        let why: Vec<(usize, String)> = lines.filter_map(|(n, l)| Some((n, wrong(l)?))).collect();
        let marks: Vec<(usize, &str)> = why.iter().map(|(n, why)| (*n, &**why)).collect();
        Lines::new("rule")
            .hint("Damage \u{d7} 1.1\nValue = 300")
            .offers(&|text, at| offers(text, at))
            .wrong(&marks)
            .show(ui, &mut self.text, &mut self.state);
        ui.add_space(6.0);
        let words = "A line for each value. Ctrl+Enter shows what comes of it.";
        ui.label(egui::RichText::new(words).color(look.weak));
    }
}
