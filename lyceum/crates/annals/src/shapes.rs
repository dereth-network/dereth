//! How things that changed alike ([`Alike`]) changed, in words: *Skill: Axe becomes Heavy Weapons,
//! as it was* ([`Sayer::say`]), or shorter, for one who looks over many of them ([`Sayer::brief`]).

use crate::draft::View;
use crate::meaning::fold;
use crate::patterns::{Alike, Changed, Shape};
use crate::run::{Read, State};
use crate::store::{ItemId, NameId, ValueId};
use crate::tell::{cut, line, number, some, FEW};
use crate::value::Val;
use crate::words::{Spot, Words};

/// How many fields are named in a few words, and how many letters a value has there at most.
const NAMED: usize = 4;
const LETTERS: usize = 60;

/// Says how things changed.
#[derive(Clone, Copy, Debug)]
pub struct Sayer<'a> {
    pub view: &'a View<'a>,
    pub words: &'a Words,
    /// Whether a field's name stands out as Markdown has it.
    pub marked: bool,
}

impl Sayer<'_> {
    /// A field as a person says it.
    #[must_use]
    pub fn field(&self, kind: u8, f: NameId, at: usize) -> String {
        let said = self.words.field(self.view, kind, self.view.name(f), at);
        if self.marked {
            format!("`{said}`")
        } else {
            said
        }
    }

    /// Entries of the list `field` of things like `item`: by what each names, or, where names stand
    /// out, whole and each on the line, their numbers by what they say.
    #[must_use]
    pub fn entries(&self, item: ItemId, at: usize, field: NameId, all: &[Vec<u8>]) -> String {
        let (kind, name) = (self.view.kind_of(item), self.view.name(field));
        let state = self.view.state(item, at);
        let row = |f: &str| {
            let s = state.get(self.view.name_id(f)?)?;
            Some(self.view.value(s.value))
        };
        let entry = |e: &Vec<u8>| {
            let v = Val::read(e);
            let Some(t) = v.table() else {
                return cut(&line(v), 90);
            };
            if !self.marked {
                // Of the entry's life, not the row's.
                let row = |f: &str| row(f);
                let spot = Spot::whole(kind, name);
                return cut(&self.words.entry(self.view, spot, t, &row, at), LETTERS);
            }
            let parts = t.iter().map(|(k, v)| {
                let spot = Spot {
                    kind,
                    name,
                    path: &[fold(k)],
                    beside: Some(t),
                };
                let word = self.words.value(self.view, spot, v, &row, at);
                match word {
                    Some(w) if w.text != line(v) => format!("{k} = {} ({})", w.text, line(v)),
                    _ => format!("{k} = {}", line(v)),
                }
            });
            cut(
                &format!("{{ {} }}", parts.collect::<Vec<_>>().join(", ")),
                120,
            )
        };
        some(&all.iter().map(entry).collect::<Vec<_>>(), FEW)
    }

    /// How the things of `a`, some of `all`, changed; `states` are the first of them before and
    /// after.
    #[must_use]
    pub fn say(&self, a: &Alike, all: &[Changed], states: &[State; 2]) -> Vec<String> {
        let each = a.shape.iter();
        each.map(|s| self.shape(s, a, all, states)).collect()
    }

    /// What the fields of the things of `a`, some of `all`, say now, whatever they said before.
    pub(crate) fn values(&self, a: &Alike, all: &[Changed], states: &[State; 2]) -> String {
        let each = a.shape.iter().map(|s| match s {
            Shape::Given(f) => self.pairs(a, all, states, (*f, *f), s),
            s => self.shape(s, a, all, states),
        });
        each.collect::<Vec<_>>().join("; ")
    }

    /// How the things of `a`, some of `all`, changed, in a few words, and what that did to their
    /// values, what most of them share first: *Weapon Skill changes; Weapon Type is added*, and
    /// *Weapon Skill: Bow becomes Missile Weapons (149), Axe becomes Heavy Weapons (120) and 22
    /// more*. The second is empty when each has values of its own.
    #[must_use]
    pub fn brief(&self, a: &Alike, all: &[Changed], states: &[State; 2]) -> (String, String) {
        let mut said = Vec::new();
        let (mut other, mut given, mut taken) = (Vec::new(), Vec::new(), Vec::new());
        let mut telling: Vec<(usize, usize, String)> = Vec::new();
        for (place, s) in a.shape.iter().enumerate() {
            let (was, now) = match s {
                Shape::New => return ("new".to_owned(), String::new()),
                Shape::Gone => return ("taken out".to_owned(), String::new()),
                Shape::Becomes(f, g) => {
                    let (was, whole) = (self.names(a, &[*f]), self.field(a.kind, *g, a.at));
                    if was == whole {
                        // Two that are called the same are told apart by their own names.
                        let own = |f: NameId| {
                            let name = self.view.name(f);
                            name.rsplit('.').next().unwrap_or(name).to_owned()
                        };
                        said.push(format!("{was} ({}) becomes {}", own(*f), own(*g)));
                    } else {
                        let own = whole.split_once(": ").map(|w| w.1.to_owned());
                        said.push(format!("{was} becomes {}", own.unwrap_or(whole)));
                    }
                    (*f, *g)
                }
                Shape::Other(f) => {
                    other.push(*f);
                    (*f, *f)
                }
                Shape::Given(f) => {
                    given.push(*f);
                    (*f, *f)
                }
                Shape::Taken(f) => {
                    taken.push(*f);
                    continue;
                }
                Shape::Entries { field, .. } => {
                    other.push(*field);
                    let what = self.shape(s, a, all, states);
                    telling.push((0, place, what));
                    continue;
                }
            };
            let each = a.values(all, was, now);
            let as_it_was = |(p, _): &(crate::patterns::Pair, usize)| {
                p.0.zip(p.1).is_some_and(|(a, b)| self.view.same(a, b))
            };
            let own = a.which.len() > 1 && each[0].1 == 1;
            // What reads as it did is nothing to tell of.
            let reads_so = |(p, _): &(crate::patterns::Pair, usize)| {
                self.value(a, &states[0], was, p.0) == self.value(a, &states[1], now, p.1)
            };
            let same = each.iter().all(as_it_was) || each.iter().take(FEW).all(reads_so);
            if own || same {
                continue;
            }
            let rank = match s {
                Shape::Other(_) => each.len(),
                // What is added or moved tells less than what is made something else.
                _ => 1_000_000 + each.len(),
            };
            telling.push((rank, place, self.pairs(a, all, states, (was, now), s)));
        }
        let mut add = |fields: &[NameId], one: &str, many: &str| {
            if !fields.is_empty() {
                let does = if fields.len() == 1 { one } else { many };
                said.push(format!("{} {does}", self.names(a, fields)));
            }
        };
        add(&other, "changes", "change");
        add(&given, "is added", "are added");
        add(&taken, "is removed", "are removed");
        telling.sort();
        let telling: Vec<String> = telling.into_iter().map(|t| t.2).collect();
        (said.join("; "), telling.join("; "))
    }

    /// Fields by their names, a table that several are of said once: *Skill: Axe, Bow and Mace*.
    fn names(&self, a: &Alike, fields: &[NameId]) -> String {
        let mut table: Option<String> = None;
        let mut all: Vec<String> = Vec::new();
        for f in fields {
            let whole = self.field(a.kind, *f, a.at);
            match whole.split_once(": ") {
                Some((of, own)) if table.as_deref() == Some(of) => all.push(own.to_owned()),
                Some((of, _)) => {
                    table = Some(of.to_owned());
                    all.push(whole);
                }
                None => {
                    table = None;
                    all.push(whole);
                }
            }
        }
        if all.len() > NAMED {
            let more = number(all.len() - NAMED + 1);
            all.truncate(NAMED - 1);
            return format!("{} and {more} more", all.join(", "));
        }
        match all.pop() {
            Some(last) if !all.is_empty() => format!("{} and {last}", all.join(", ")),
            last => last.unwrap_or_default(),
        }
    }

    /// What the value `v` of the field `f` says in a row that reads as `state`.
    fn value(&self, a: &Alike, state: &State, f: NameId, v: Option<ValueId>) -> String {
        let Some(v) = v else {
            return "nothing".to_owned();
        };
        let row = |f: &str| {
            let s = state.get(self.view.name_id(f)?)?;
            Some(self.view.value(s.value))
        };
        let spot = Spot::whole(a.kind, self.view.name(f));
        let word = (self.words).shown(self.view, spot, self.view.value(v), &row, a.at);
        let quoted = word.item.is_none() && matches!(self.view.value(v), Val::Text(_));
        let text = cut(&word.text.replace(['\n', '\r'], " "), LETTERS);
        if quoted {
            format!("“{text}”")
        } else {
            text
        }
    }

    /// The values the fields `was` and `now` have in the things of `a`, as the shape `s` has them,
    /// what most of them have first.
    fn pairs(
        &self,
        a: &Alike,
        all: &[Changed],
        states: &[State; 2],
        (was, now): (NameId, NameId),
        s: &Shape,
    ) -> String {
        let said = self.each(a, all, states, (was, now), s);
        format!("{}: {said}", self.field(a.kind, now, a.at))
    }

    /// What the field `f` said that is gone from the things of `a`, some of `all`.
    #[must_use]
    pub fn were(&self, a: &Alike, all: &[Changed], states: &[State; 2], f: NameId) -> String {
        self.each(a, all, states, (f, f), &Shape::Taken(f))
    }

    fn each(
        &self,
        a: &Alike,
        all: &[Changed],
        states: &[State; 2],
        (was, now): (NameId, NameId),
        s: &Shape,
    ) -> String {
        // What a value says is read off the first of the things, as it was and as it is.
        let before = |v| self.value(a, &states[0], was, v);
        let after = |v| self.value(a, &states[1], now, v);
        let say = |(x, y): crate::patterns::Pair| match s {
            Shape::Given(_) => after(y),
            Shape::Taken(_) => before(x),
            _ => {
                let (x, y) = (before(x), after(y));
                if x == y {
                    format!("{x}, written otherwise")
                } else {
                    format!("{x} becomes {y}")
                }
            }
        };
        let each = a.values(all, was, now);
        // Each its own: one shows what they are like.
        if each.len() > FEW && each[0].1 * 10 < a.which.len() {
            let (of, such) = (number(each.len()), say(each[0].0));
            return match s {
                Shape::Given(_) | Shape::Taken(_) => format!("one of {of} values, such as {such}"),
                _ => format!("{of} ways, such as {such}"),
            };
        }
        // Several may read the same, and differ in what is no matter here.
        let mut said: Vec<(String, usize)> = Vec::new();
        for (pair, n) in &each {
            let words = say(*pair);
            match said.iter_mut().find(|s| s.0 == words) {
                Some(same) => same.1 += n,
                None => said.push((words, *n)),
            }
        }
        // All alike: how many is said of the things already.
        if let [(words, _)] = &said[..] {
            return words.clone();
        }
        let one = |(words, n): (String, usize)| match n {
            1 => words,
            n => format!("{words} ({})", number(n)),
        };
        some(&said.into_iter().map(one).collect::<Vec<_>>(), FEW)
    }

    fn shape(&self, s: &Shape, a: &Alike, all: &[Changed], states: &[State; 2]) -> String {
        let field = |f: &NameId| self.field(a.kind, *f, a.at);
        let one = &all[a.which[0]];
        let was = |f: NameId, v| self.value(a, &states[0], f, v);
        let is = |f: NameId, v| self.value(a, &states[1], f, v);
        match s {
            Shape::New => "new".to_owned(),
            Shape::Gone => "taken out".to_owned(),
            Shape::Given(f) => format!("{}, added", self.pairs(a, all, states, (*f, *f), s)),
            Shape::Taken(f) => format!("{}, removed", self.pairs(a, all, states, (*f, *f), s)),
            Shape::Other(f) => self.pairs(a, all, states, (*f, *f), s),
            Shape::Becomes(f, g) => {
                let each = a.values(all, *f, *g);
                let same = |(a, b): &(Option<ValueId>, Option<ValueId>)| {
                    a.zip(*b).is_some_and(|(a, b)| self.view.same(a, b))
                };
                let kept: usize = each.iter().filter(|(p, _)| same(p)).map(|(_, n)| n).sum();
                let odd: Vec<String> = each
                    .iter()
                    .filter(|(p, _)| !same(p))
                    .map(|((a, b), n)| {
                        format!("{} becomes {} ({})", was(*f, *a), is(*g, *b), number(*n))
                    })
                    .collect();
                let as_it_was = match (kept, odd.is_empty()) {
                    (_, true) => ", as it was".to_owned(),
                    (0, _) => format!(": {}", some(&odd, FEW)),
                    (k, _) => format!(", {} as it was; {}", number(k), some(&odd, FEW)),
                };
                format!("{} becomes {}{as_it_was}", field(f), field(g))
            }
            Shape::Entries {
                field: f,
                put,
                took,
            } => {
                let mut said = Vec::new();
                let all = |all: &[Vec<u8>]| self.entries(one.item, a.at, *f, all);
                if !put.is_empty() {
                    said.push(format!("gets {}", all(put)));
                }
                if !took.is_empty() {
                    said.push(format!("loses {}", all(took)));
                }
                format!("{} {}", field(f), said.join(" and "))
            }
        }
    }
}
