//! What outlines show in the gallery: what a creature says and does, as a script, and what a
//! weapon is made from, as a list in its form.

use std::cell::Cell;

use egui::Ui;
use lyceum_widgets::field::{Field, FormState};
use lyceum_widgets::find::Words;
use lyceum_widgets::outline::{Ask, Gap, Line, Outline, OutlineState};
use lyceum_widgets::question::Offers;
use lyceum_widgets::value::Whole;
use lyceum_widgets::{Mark, Offer};

/// What something is about.
#[derive(Clone, Copy, PartialEq)]
enum About {
    Words,
    Thing,
    Nothing,
}

const DEEDS: [(&str, About); 8] = [
    ("Says", About::Words),
    ("Whispers", About::Words),
    ("Gives", About::Thing),
    ("Takes", About::Thing),
    ("Walks to", About::Words),
    ("Turns away", About::Nothing),
    ("Waves", About::Nothing),
    ("Goes on with", About::Words),
];

const HEADS: [(&str, About); 5] = [
    ("When somebody comes near", About::Nothing),
    ("When it is given", About::Thing),
    ("When it is asked about", About::Words),
    ("When it is attacked", About::Nothing),
    ("When it goes on with", About::Words),
];

pub const THINGS: [&str; 12] = [
    "Ash Haft",
    "Bottle of Lamp Oil",
    "Broken Lantern",
    "Coil of Wire",
    "Iron Bar",
    "Leather Strap",
    "Old Key",
    "Salt Cake",
    "Silver Rivet",
    "Steel Ingot",
    "Toll Token",
    "Whetstone",
];

/// A line of either.
#[derive(Clone)]
struct Item {
    /// What is done, or when; by its place among those there are.
    sort: usize,
    head: bool,
    text: String,
    /// So many seconds later; or so many of a thing.
    many: i64,
    note: &'static str,
    mark: Option<Mark>,
    /// The person's own.
    yours: bool,
}

impl Item {
    fn new(sort: usize, text: &str) -> Self {
        Self {
            sort,
            head: false,
            text: text.to_owned(),
            many: 0,
            note: "",
            mark: None,
            yours: false,
        }
    }

    fn mark(self, mark: Mark) -> Self {
        Self {
            mark: Some(mark),
            ..self
        }
    }

    fn many(self, many: i64) -> Self {
        Self { many, ..self }
    }
}

/// Lines and where a person is in them.
struct Rows {
    lines: Vec<Item>,
    state: OutlineState,
    form: FormState,
}

impl Rows {
    fn of(lines: Vec<Item>) -> Self {
        Self {
            lines,
            state: OutlineState::default(),
            form: FormState::default(),
        }
    }

    /// Does what was asked. `read` makes a line of what was typed.
    fn act(&mut self, ui: &Ui, ask: Ask, read: impl Fn(&Gap, &str) -> Result<Item, String>) {
        let next = |gap: &Gap| gap.after.map_or(0, |n| n + 1);
        match ask {
            Ask::Add(gap, text) => match read(&gap, &text) {
                Ok(item) => {
                    let mark = Some(Mark::New);
                    let own = Item {
                        mark,
                        yours: true,
                        ..item
                    };
                    self.lines.insert(next(&gap), own);
                    self.state.added(next(&gap));
                }
                Err(why) => self.state.refuse(why),
            },
            Ask::Paste(gap, text) => {
                let new = text.lines().filter_map(|t| read(&gap, t).ok());
                let new: Vec<Item> = new.collect();
                let (at, many) = (next(&gap), new.len());
                self.lines.splice(at..at, new);
                self.state.choose(at, (at + many).saturating_sub(1));
            }
            Ask::Take(rows) | Ask::Cut(rows) => {
                for n in rows {
                    self.lines[n].mark = Some(Mark::Gone);
                }
            }
            Ask::PutBack(rows) => rows.into_iter().for_each(|n| self.lines[n].mark = None),
            Ask::Again(rows) => {
                let same: Vec<Item> = rows.iter().map(|n| self.lines[*n].clone()).collect();
                let at = rows.last().map_or(0, |n| n + 1);
                self.state.choose(at, at + same.len() - 1);
                self.lines.splice(at..at, same);
            }
            Ask::Move(rows, down) => {
                let (first, last) = (rows[0], rows[rows.len() - 1]);
                if down && last + 1 < self.lines.len() {
                    self.lines[first..=last + 1].rotate_right(1);
                    self.state.choose(first + 1, last + 1);
                } else if !down && first > 0 {
                    self.lines[first - 1..=last].rotate_left(1);
                    self.state.choose(first - 1, last - 1);
                }
            }
            Ask::Copy(rows) => {
                let text = rows.iter().map(|n| self.lines[*n].text.as_str());
                ui.copy_text(text.collect::<Vec<_>>().join("\n"));
            }
            Ask::Go(_) | Ask::GoTo(..) | Ask::Through(_) => {}
        }
        ui.ctx().request_repaint();
    }
}

/// The names that fit the part of a text that is typed.
fn named<'a>(
    names: impl Iterator<Item = (&'a str, bool)>,
    from: usize,
    text: &str,
    at: usize,
) -> Offers<'a> {
    let names: Vec<(&str, bool)> = names.collect();
    let near = Words::new(&text[from..at]).among(names.iter().map(|n| n.0));
    let offer = |i: usize| match names[i] {
        (name, true) => Offer::new(name).whole(),
        (name, false) => Offer::new(name).value(format!("{name} ")),
    };
    Offers {
        range: from..text.len(),
        list: near.into_iter().map(offer).collect(),
        begun: false,
    }
}

/// What `text` begins with, and where the rest of it does.
fn begins(all: &[(&str, About)], text: &str) -> Option<(usize, usize)> {
    let of = |(name, _): &(&str, About)| {
        let start = text.get(..name.len())?;
        let ends = text[name.len()..].is_empty() || text[name.len()..].starts_with(' ');
        (ends && start.eq_ignore_ascii_case(name)).then_some(name.len())
    };
    let mut found = (0..all.len()).filter_map(|i| Some((i, of(&all[i])?)));
    let (i, end) = found.next()?;
    Some((i, (end + 1).min(text.len())))
}

/// What a creature says and does.
pub struct Talk {
    rows: Rows,
}

impl Talk {
    pub fn new() -> Self {
        let head = |sort, text: &str, note| Item {
            head: true,
            note,
            ..Item::new(sort, text)
        };
        Self {
            rows: Rows::of(vec![
                head(0, "", "three times in four"),
                Item::new(0, "Mind the step. The third one is not there."),
                Item::new(0, "If the lamp above the gate is lit you may go through. If it isn't, somebody has taken the oil again, and I will have to ask you to wait here with me until morning. I have a chair. It is a good chair.").many(3),
                head(0, "", "or else"),
                Item::new(6, ""),
                head(1, "Broken Lantern", ""),
                Item::new(5, ""),
                Item::new(1, "Where did you find this?").many(2),
                Item::new(0, "It was my sister's. She kept the light at Low Tide.").many(4).mark(Mark::Changed),
                Item::new(3, "Broken Lantern"),
                Item::new(2, "Toll Token").mark(Mark::New),
                Item::new(2, "Salt Cake").mark(Mark::Gone),
                Item::new(7, "the story of the lamp").many(5),
                head(2, "the Ninth Gate", ""),
                Item::new(0, "Nobody has come through it since the Long Winter."),
                Item::new(0, "I would know. I counted.").many(2),
                head(4, "the story of the lamp", ""),
                Item::new(0, "She said the sea would bring it back one day, and that I shouldn't worry. So I didn't, and it did."),
                Item::new(4, "the window"),
            ]),
        }
    }

    pub fn show(&mut self, ui: &mut Ui) {
        fn offers(gap: &Gap, text: &str, at: usize) -> Offers<'static> {
            let all: &'static [(&str, About)] = if gap.head { &HEADS } else { &DEEDS };
            match begins(all, text).filter(|(_, rest)| *rest <= at && !text.is_empty()) {
                Some((sort, rest)) if all[sort].1 == About::Thing => {
                    named(THINGS.iter().map(|t| (*t, true)), rest, text, at)
                }
                Some((_, rest)) if rest < text.len() || text.ends_with(' ') => Offers::default(),
                _ => {
                    let all = all
                        .iter()
                        .map(|(name, about)| (*name, *about == About::Nothing));
                    named(all, 0, text, at)
                }
            }
        }
        let lines: Vec<Line<'_>> = self.rows.lines.iter().map(talk_line).collect();
        let changed = Cell::new(None);
        let (items, form) = (&self.rows.lines, &mut self.rows.form);
        let answer = Outline::new("talk", &lines)
            .wrapped()
            .adds("Add what it does: say, give, wave", &|gap, text, at| {
                offers(gap, text, at)
            })
            .heads("Add when it does something else")
            .show(ui, &mut self.rows.state, |ui, n, comes| {
                changed.set(talk_parts(ui, form, n, &items[n], comes).map(|item| (n, item)));
            });
        drop(lines);
        if let Some((n, item)) = changed.take() {
            self.rows.lines[n] = Item {
                yours: true,
                mark: item.mark.or(Some(Mark::Changed)),
                ..item
            };
        }
        if let Some(ask) = answer.ask {
            self.rows.act(ui, ask, |gap, text| {
                let all: &[(&str, About)] = if gap.head { &HEADS } else { &DEEDS };
                let Some((sort, rest)) = begins(all, text) else {
                    return Err("begin with what is done, such as Says".to_owned());
                };
                let rest = text[rest..].trim();
                if all[sort].1 != About::Nothing && rest.is_empty() {
                    return Err(format!("{} what?", all[sort].0));
                }
                Ok(Item {
                    head: gap.head,
                    ..Item::new(sort, rest)
                })
            });
        }
    }
}

fn talk_line(item: &Item) -> Line<'_> {
    let names: &[(&str, About)] = if item.head { &HEADS } else { &DEEDS };
    let (name, about) = names[item.sort];
    let mut line = Line::new(&*item.text).label(name).note(item.note);
    if item.many > 0 {
        line = line.more(format!("after {} s", item.many));
    }
    if item.head {
        line = line.head();
    }
    if about == About::Thing {
        line = line.leads();
    }
    if item.yours {
        line = line.strong();
    }
    match item.mark {
        Some(mark) => line.mark(mark),
        None => line,
    }
}

/// The parts of a line, and what it is when one was changed.
fn talk_parts(
    ui: &mut Ui,
    form: &mut FormState,
    n: usize,
    item: &Item,
    comes: bool,
) -> Option<Item> {
    form.about(n);
    (form.names, form.from) = (110.0, 0.0);
    let all: &[(&str, About)] = if item.head { &HEADS } else { &DEEDS };
    let names: Vec<&str> = all.iter().map(|(name, _)| *name).collect();
    let mut new = item.clone();
    let field = Field::new("sort", if item.head { "Status" } else { "Does" });
    let about = all[item.sort].1;
    let field = if comes && about == About::Nothing {
        field.focus()
    } else {
        field
    };
    let mut set = false;
    if let Some(sort) = field.one_of(ui, form, item.sort, &names).set {
        (new.sort, set) = (sort, true);
    }
    let mut field = Field::new("text", "What").brief();
    if comes {
        field = field.focus();
    }
    let offers = |typed: &str| {
        let near = Words::new(typed).among(THINGS);
        near.into_iter().map(|i| Offer::new(THINGS[i])).collect()
    };
    let text = match about {
        About::Nothing => None,
        About::Thing => field.offers(&offers).thing(ui, form, &item.text).set,
        About::Words => field.long_text(ui, form, &item.text).set,
    };
    if let Some(text) = text {
        (new.text, set) = (text, true);
    }
    if !item.head {
        let seconds = Whole::new().unit("s").within(0..=60);
        let after = Field::new("after", "Waits first").whole(ui, form, item.many, &seconds);
        if let Some(many) = after.set {
            (new.many, set) = (many, true);
        }
    }
    set.then_some(new)
}

/// What a weapon is made from.
pub struct Smithy {
    rows: Rows,
}

impl Smithy {
    pub fn new() -> Self {
        Self {
            rows: Rows::of(vec![
                Item::new(4, "").many(2),
                Item::new(0, "").many(1),
                Item::new(5, "").many(2).mark(Mark::New),
                Item::new(8, "").many(6).mark(Mark::Gone),
                Item::new(11, "").many(1),
            ]),
        }
    }

    pub fn len(&self) -> usize {
        let lines = self.rows.lines.iter();
        lines.filter(|l| l.mark != Some(Mark::Gone)).count()
    }

    pub fn show(&mut self, ui: &mut Ui) {
        fn offers(_: &Gap, text: &str, at: usize) -> Offers<'static> {
            named(THINGS.iter().map(|t| (*t, true)), 0, text, at)
        }
        let line = |item: &Item| {
            let mut line = Line::new(THINGS[item.sort]).leads();
            if item.many > 1 {
                line = line.more(format!("{} of it", item.many));
            }
            if item.yours {
                line = line.strong();
            }
            match item.mark {
                Some(mark) => line.mark(mark),
                None => line,
            }
        };
        let lines: Vec<Line<'_>> = self.rows.lines.iter().map(line).collect();
        let (items, form, mut many) = (&self.rows.lines, &mut self.rows.form, None);
        let answer = Outline::new("smithy", &lines)
            .adds("Add what it is made from", &|gap, text, at| {
                offers(gap, text, at)
            })
            .show(ui, &mut self.rows.state, |ui, n, comes| {
                form.about(n);
                (form.names, form.from) = (90.0, 0.0);
                let field = Field::new("many", "Amount");
                let field = if comes { field.focus() } else { field };
                let kind = Whole::new().within(1..=99);
                let set = field.whole(ui, form, items[n].many, &kind).set;
                many = set.map(|many| (n, many));
            });
        if let Some((n, many)) = many {
            let item = &mut self.rows.lines[n];
            (item.many, item.yours) = (many, true);
            item.mark.get_or_insert(Mark::Changed);
        }
        if let Some(ask) = answer.ask {
            self.rows.act(ui, ask, |_, text| {
                let same = |t: &&str| t.eq_ignore_ascii_case(text.trim());
                match THINGS.iter().position(same) {
                    Some(sort) => Ok(Item::new(sort, "").many(1)),
                    None => Err(format!("nothing is called {text}")),
                }
            });
        }
    }
}
