//! What a change takes from the world: told before anything new, for a reader who sees that ten
//! things came must not have to find out that the eleventh is gone.
//!
//! What was only made another isn't lost: an entry that is another now
//! ([`crate::amend::became`]), or a thing that made way in the same month for a new one of its kind
//! and name.

use std::collections::{BTreeMap, BTreeSet};

use rayon::prelude::*;

use crate::amend::became;
use crate::draft::View;
use crate::habits::ListOf;
use crate::patterns::{settled, shape, Alike, Changed, Shape};
use crate::refs::Refs;
use crate::run::Read;
use crate::shapes::Sayer;
use crate::store::{ItemId, NameId};
use crate::sum::Sum;
use crate::tell::{called, count_of};
use crate::value::{encode, Val};
use crate::words::Words;

/// Something the world had, and has no more with a change in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Loss {
    /// The layer it is lost at.
    pub at: usize,
    pub what: Lost,
    /// The things it is of, or that were lost with it: places in [`Sum::did`].
    pub which: Vec<usize>,
}

/// What is lost.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Lost {
    /// Things of this kind, and of this type where their kind has types.
    Things { kind: u8, of: Option<String> },
    /// All that stood in a landblock, or all of one type that did, several of them.
    Place { block: u16, of: Option<String> },
    /// Entries of a list that things of this kind have.
    Entries {
        kind: u8,
        field: NameId,
        took: Vec<Vec<u8>>,
    },
    /// What a field of things of this kind said.
    Value { kind: u8, field: NameId },
}

impl Loss {
    /// It in words: what is lost, and what there is to know of that. One thing is named, several
    /// are counted; `sum` is what it was found in.
    #[must_use]
    pub fn said(&self, say: &Sayer<'_>, sum: &Sum) -> (String, String) {
        let (view, n) = (say.view, self.which.len());
        let first = &sum.did[self.which[0]].changed;
        let who = |kind: u8, of: Option<&str>| match n {
            1 => called(view, say.words, first.item, self.at),
            _ => count_of(&view.annals.schema, n, kind, of),
        };
        let does = |one: &str, many: &str| {
            if n == 1 {
                one.to_owned()
            } else {
                many.to_owned()
            }
        };
        match &self.what {
            Lost::Things { kind, of } => {
                let is = does("is", "are");
                let who = who(*kind, of.as_deref());
                (format!("{who} {is} removed"), String::new())
            }
            Lost::Place { block, of } => {
                let what = of.as_ref().map(|of| format!("No {}", of.to_lowercase()));
                let what = what.unwrap_or_else(|| "Nothing".to_owned());
                let words = format!("{what} left in landblock {block:04X}");
                (words, String::new())
            }
            Lost::Entries { kind, field, took } => {
                let from = say.field(*kind, *field, self.at);
                let words = format!(
                    "{} {} entries from {from}",
                    who(*kind, None),
                    does("loses", "lose")
                );
                (words, say.entries(first.item, self.at, *field, took))
            }
            Lost::Value { kind, field } => {
                let of = say.field(*kind, *field, self.at);
                let words = format!("{} {} {of}", who(*kind, None), does("loses", "lose"));
                let alike = Alike {
                    kind: *kind,
                    at: self.at,
                    shape: vec![Shape::Taken(*field)],
                    which: (0..n).collect(),
                };
                let all = self.which.iter().map(|n| sum.did[*n].changed.clone());
                let all: Vec<Changed> = all.collect();
                let states = [
                    view.annals.state(first.item, self.at),
                    view.state(first.item, self.at),
                ];
                let were = say.were(&alike, &all, &states, *field);
                (words, format!("was {were}"))
            }
        }
    }
}

/// Of which type a thing is at a layer, in the world with the change in, or (`false`) without.
pub type TypeOf<'a> = &'a (dyn Fn(ItemId, usize, bool) -> Option<String> + Sync);

/// What the changes `sum` is of take from the world; `view` is the world with them in, and `refs`
/// and `words` are of that. Things first, then places, entries and values, the most of each first.
#[must_use]
pub fn lost(
    view: &View<'_>,
    refs: &Refs,
    words: &Words,
    sum: &Sum,
    type_of: TypeOf<'_>,
) -> Vec<Loss> {
    let gone = gone(view, words, sum);
    let mut by: BTreeMap<(usize, Lost), Vec<usize>> = BTreeMap::new();
    for n in &gone {
        let c = &sum.did[*n].changed;
        let what = Lost::Things {
            kind: view.kind_of(c.item),
            of: type_of(c.item, c.at, false),
        };
        by.entry((c.at, what)).or_default().push(*n);
    }
    let within: Vec<(usize, usize, Lost)> = sum
        .did
        .par_iter()
        .enumerate()
        .filter(|(_, d)| d.changed.there == (true, true))
        .flat_map_iter(|(n, d)| {
            let all = within(view, &d.changed).into_iter();
            all.map(move |what| (n, d.changed.at, what))
        })
        .collect();
    for (n, at, what) in within {
        by.entry((at, what)).or_default().push(n);
    }
    let mut out: Vec<Loss> = places(view, refs, sum, &gone, type_of);
    out.extend(
        by.into_iter()
            .map(|((at, what), which)| Loss { at, what, which }),
    );
    let order = |l: &Loss| match l.what {
        Lost::Things { .. } => 0,
        Lost::Place { .. } => 1,
        Lost::Entries { .. } => 2,
        Lost::Value { .. } => 3,
    };
    out.sort_by_key(|l| (order(l), std::cmp::Reverse(l.which.len()), l.at));
    out
}

/// The things taken out for which no new one of their kind and name came at the same layer.
fn gone(view: &View<'_>, words: &Words, sum: &Sum) -> Vec<usize> {
    let before = view.annals.words();
    let named = |there: (bool, bool), title: &(dyn Fn(&Changed) -> String + Sync)| {
        let all = sum.did.par_iter().enumerate();
        let all = all.filter(|(_, d)| d.changed.there == there);
        let named = all.map(|(n, d)| {
            let c = &d.changed;
            ((c.at, view.kind_of(c.item), title(c)), n)
        });
        named.collect::<Vec<_>>()
    };
    let gone = named((true, false), &|c| before.title(view.annals, c.item, c.at));
    if gone.is_empty() {
        return Vec::new();
    }
    let mut new: BTreeMap<_, usize> = BTreeMap::new();
    for (key, _) in named((false, true), &|c| words.title(view, c.item, c.at)) {
        *new.entry(key).or_default() += 1;
    }
    let stays = |(key, n): ((usize, u8, String), usize)| match new.get_mut(&key) {
        Some(more) if *more > 0 => {
            *more -= 1;
            None
        }
        _ => Some(n),
    };
    gone.into_iter().filter_map(stays).collect()
}

/// What of a thing that stays is gone: entries that are none any more, and fields that say nothing.
fn within(view: &View<'_>, c: &Changed) -> Vec<Lost> {
    let kind = view.kind_of(c.item);
    let habits = view.annals.habits();
    let lost = |s: Shape| match s {
        Shape::Taken(field) => Some(Lost::Value { kind, field }),
        Shape::Entries { field, took, .. } if !took.is_empty() => {
            let (_, was, now) = *c.fields.iter().find(|f| f.0 == field)?;
            let was = view.value(was?);
            let Some(now) = now else {
                return Some(Lost::Entries { kind, field, took });
            };
            let of = ListOf::new(kind, view.name(field));
            let became = became(&view.annals.schema, habits, &of, was, view.value(now));
            let all: Vec<Val<'_>> = was.list()?.iter().collect();
            let kept = |v: &Val<'_>| {
                let mut out = Vec::new();
                encode(&v.to_toml(), &mut out);
                out
            };
            let gone = became.gone.iter().filter_map(|(n, _)| all.get(*n));
            let took = settled(gone.map(kept).collect());
            (!took.is_empty()).then_some(Lost::Entries { kind, field, took })
        }
        _ => None,
    };
    shape(view, c).into_iter().filter_map(lost).collect()
}

/// The landblocks something is gone from in which nothing stands any more, or nothing of a type of
/// which several did.
fn places(
    view: &View<'_>,
    refs: &Refs,
    sum: &Sum,
    gone: &[usize],
    type_of: TypeOf<'_>,
) -> Vec<Loss> {
    let mut from: BTreeMap<(usize, u16), Vec<usize>> = BTreeMap::new();
    for n in gone {
        let c = &sum.did[*n].changed;
        if let Some(block) = block(view.annals, c.item, c.at) {
            from.entry((c.at, block)).or_default().push(*n);
        }
    }
    let each = from.into_par_iter().flat_map_iter(|((at, b), which)| {
        let name = format!("landblock {b:04X}");
        let stands = |i: &ItemId| view.annals.schema.stands(view.kind_of(*i)).is_some();
        // What stands there by type: before, of what is gone, and what is left.
        let mut left: BTreeSet<Option<String>> = BTreeSet::new();
        let uses = refs.uses_of(view, &name, at).into_iter().map(|u| u.item);
        let there: BTreeSet<ItemId> = uses
            .filter(stands)
            .filter(|i| view.state(*i, at).present)
            .collect();
        left.extend(there.iter().map(|i| type_of(*i, at, true)));
        let mut by: BTreeMap<Option<String>, Vec<usize>> = BTreeMap::new();
        for n in &which {
            let item = sum.did[*n].changed.item;
            by.entry(type_of(item, at, false)).or_default().push(*n);
        }
        let place = |of, which| Loss {
            at,
            what: Lost::Place { block: b, of },
            which,
        };
        if there.is_empty() {
            return vec![place(None, which)];
        }
        by.into_iter()
            .filter(|(of, all)| of.is_some() && all.len() > 1 && !left.contains(of))
            .map(|(of, all)| place(of, all))
            .collect()
    });
    each.collect()
}

/// The landblock `item` stands in at layer `at`.
fn block(read: &impl Read, item: ItemId, at: usize) -> Option<u16> {
    let schema = &read.annals().schema;
    let kind = read.kind_of(item);
    schema.stands(kind)?;
    let (field, down) = schema.land(kind)?;
    let state = read.state(item, at);
    let cell = read.value(state.get(read.find_name(field)?)?.value).int()?;
    u16::try_from(cell >> down & 0xFFFF).ok()
}
