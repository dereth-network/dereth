//! What a person may mean by what they type, offered under a cell, a line and a question.

mod cell;
mod line;
mod lines;
mod question;

use egui::Modifiers;
use lyceum_widgets::find::Words;
use lyceum_widgets::Offer;

const CTRL: Modifiers = Modifiers::CTRL;
const SHIFT: Modifiers = Modifiers::SHIFT;

/// More kinds of weapons than a list has in view.
const KINDS: [&str; 14] = [
    "Axe", "Bow", "Club", "Crossbow", "Dagger", "Flail", "Halberd", "Hammer", "Javelin", "Mace",
    "Sling", "Spear", "Staff", "Sword",
];

/// Creatures by their numbers. Two have the same name.
const CREATURES: [(&str, u32); 5] = [
    ("Fen Hag", 273),
    ("Marsh Boar", 44),
    ("Lantern Moth", 440),
    ("Cave Crab", 441),
    ("Cave Crab", 512),
];

/// The kinds that fit what is typed, the nearest first.
fn kinds(typed: &str) -> Vec<Offer<'static>> {
    let near = Words::new(typed).among(KINDS);
    near.into_iter().map(|i| Offer::new(KINDS[i])).collect()
}

/// The creatures whose names fit, or whose numbers begin so: what is taken is the number.
fn creatures(typed: &str) -> Vec<Offer<'static>> {
    let words = Words::new(typed);
    let fits = |(name, number): &&(&str, u32)| {
        words.distance(name).is_some() || number.to_string().starts_with(typed)
    };
    let offer = |(name, number): &(&'static str, u32)| {
        let number = number.to_string();
        Offer::new(*name).value(number.clone()).note(number)
    };
    CREATURES.iter().filter(fits).map(offer).collect()
}
