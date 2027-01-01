//! What can be asked for in the gallery: `kind:Bow material:"Ash wood" changed dawn`.

use std::ops::Range;

use lyceum_widgets::find::Words;
use lyceum_widgets::question::Offers;
use lyceum_widgets::{Chip, Mark, Offer};

use crate::data::{place, Weapon, KINDS, MATERIALS};

/// What a value can be asked for by, and the names it can have.
const KEYS: [(&str, &str, &[&str]); 2] = [
    ("kind:", "Sword, Bow", &KINDS),
    ("material:", "Oak, Silver", &MATERIALS),
];

/// The words that ask for a mark.
const MARKS: [(&str, Mark); 4] = [
    ("new", Mark::New),
    ("changed", Mark::Changed),
    ("gone", Mark::Gone),
    ("later", Mark::Later),
];

/// The names that fit what is typed, the nearest first.
pub fn named(names: &'static [&'static str], typed: &str) -> Vec<&'static str> {
    let near = Words::new(typed).among(names);
    near.into_iter().map(|i| names[i]).collect()
}

/// The parts of a question: there is a space between two, unless it is one between quotes.
fn parts(text: &str) -> Vec<Range<usize>> {
    let (mut parts, mut start, mut quoted) = (Vec::new(), 0, false);
    for (at, c) in text.char_indices() {
        quoted ^= c == '"';
        if c == ' ' && !quoted {
            parts.push(start..at);
            start = at + 1;
        }
    }
    parts.push(start..text.len());
    parts
}

/// What may be meant by the part of the question at this byte.
pub fn offers(text: &str, at: usize) -> Offers<'static> {
    let Some(part) = parts(text).into_iter().find(|p| at <= p.end) else {
        return Offers::default();
    };
    let typed = &text[part.start..at];
    for (key, _, names) in KEYS {
        if let Some(typed) = typed.strip_prefix(key) {
            let offer = |name: &'static str| {
                let offer = Offer::new(name);
                if name.contains(' ') {
                    offer.value(format!("\"{name}\""))
                } else {
                    offer
                }
            };
            return Offers {
                range: part.start + key.len()..part.end,
                list: named(names, typed).into_iter().map(offer).collect(),
                begun: true,
            };
        }
    }
    let keys = KEYS.map(|(key, like, _)| Offer::new(key).note(like));
    let marks = MARKS.map(|(word, mark)| Offer::new(word).chip(Chip::of(mark)));
    let all: Vec<Offer<'_>> = keys.into_iter().chain(marks).collect();
    let words: Vec<&str> = KEYS.iter().map(|k| k.0).chain(MARKS.map(|m| m.0)).collect();
    let near = Words::new(typed).among(words);
    Offers {
        range: part,
        list: near.into_iter().map(|i| all[i].clone()).collect(),
        begun: false,
    }
}

/// What a question asks for.
pub struct Asked {
    kinds: Vec<usize>,
    materials: Vec<usize>,
    marks: Vec<Mark>,
    /// The other words are in the name.
    words: Words,
}

impl Asked {
    pub fn new(text: &str) -> Self {
        let (mut names, mut marks, mut words) = ([Vec::new(), Vec::new()], Vec::new(), Vec::new());
        for part in parts(text) {
            let part = &text[part];
            let mark = MARKS.iter().find(|(word, _)| *word == part);
            let key = KEYS.iter().position(|(key, ..)| part.starts_with(key));
            match (mark, key) {
                (Some((_, mark)), _) => marks.push(*mark),
                (_, Some(i)) => {
                    let (key, _, all) = KEYS[i];
                    names[i].extend(place(all, part[key.len()..].trim_matches('"')));
                }
                _ => words.push(part),
            }
        }
        let [kinds, materials] = names;
        Self {
            kinds,
            materials,
            marks,
            words: Words::new(&words.join(" ")),
        }
    }

    /// One of the values that are asked for in each way.
    pub fn is_for(&self, w: &Weapon) -> bool {
        let changed = w.first.is_some();
        let mark = w.mark.or(changed.then_some(Mark::Changed));
        (self.kinds.is_empty() || self.kinds.contains(&w.kind))
            && (self.materials.is_empty() || self.materials.contains(&w.material))
            && (self.marks.is_empty() || mark.is_some_and(|m| self.marks.contains(&m)))
            && self.words.distance(&w.name).is_some()
    }
}
