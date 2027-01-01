//! Changes told alike: a thousand things that changed the same way are one line to read, and the
//! few that didn't stand out.
//!
//! Things are alike when the same fields of theirs changed in the same way ([`Shape`]), whatever
//! the values: *1,513 creatures: Unarmed Combat becomes Light Weapons*. What the values did is
//! counted beside it ([`Alike::values`]), and the few that did otherwise than the rest are pulled
//! out ([`Alike::odd`]): *1,510 keep their number, 3 don't*.

use std::collections::BTreeMap;

use crate::lists::{difference, entries};
use crate::run::Read;
use crate::store::{ItemId, NameId, ValueId};
use crate::value::Val;

/// What changed of one thing at one layer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Changed {
    pub item: ItemId,
    pub at: usize,
    /// Whether it is there before and after.
    pub there: (bool, bool),
    /// Each field that reads otherwise, with what it was and what it is.
    pub fields: Vec<(NameId, Option<ValueId>, Option<ValueId>)>,
}

/// How something of a thing changed.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Shape {
    /// The thing is new.
    New,
    /// It is taken out.
    Gone,
    /// The field has a value, and had none.
    Given(NameId),
    /// The field has another value.
    Other(NameId),
    /// The field has none any more.
    Taken(NameId),
    /// A table's entry is another entry of it now, whatever it says.
    Becomes(NameId, NameId),
    /// Entries put into a list and taken out of it.
    Entries {
        field: NameId,
        put: Vec<Vec<u8>>,
        took: Vec<Vec<u8>>,
    },
}

/// Things that changed alike.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Alike {
    pub kind: u8,
    pub at: usize,
    pub shape: Vec<Shape>,
    /// Which of the changes given they are.
    pub which: Vec<usize>,
}

/// What a field was and is.
pub type Pair = (Option<ValueId>, Option<ValueId>);

/// What the change of one value has in common with another.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Common {
    /// It is as it was, only somewhere else.
    Kept,
    /// It is this now.
    To(ValueId),
    /// It is so much more, or less.
    More(f64),
    /// It is so many times what it was.
    Times(f64),
}

/// How a value changed in most of the things that changed alike, and in which it didn't.
#[derive(Clone, Debug, PartialEq)]
pub struct Odd {
    /// The field it was in, and the one it is in.
    pub fields: (NameId, NameId),
    pub common: Common,
    /// Which of the changes given do otherwise.
    pub which: Vec<usize>,
}

/// So many things have to change alike before a few of them are odd, and the odd ones are at most
/// one in so many.
const LEAST: usize = 8;
const FEW: usize = 8;

/// `changes` told alike, those with the most things first.
#[must_use]
pub fn alike(read: &impl Read, changes: &[Changed]) -> Vec<Alike> {
    let mut by: BTreeMap<(usize, u8, Vec<Shape>), Vec<usize>> = BTreeMap::new();
    for (n, c) in changes.iter().enumerate() {
        let key = (c.at, read.kind_of(c.item), shape(read, c));
        by.entry(key).or_default().push(n);
    }
    let mut out: Vec<Alike> = by
        .into_iter()
        .map(|((at, kind, shape), which)| Alike {
            kind,
            at,
            shape,
            which,
        })
        .collect();
    out.sort_by_key(|a| (a.at, std::cmp::Reverse(a.which.len())));
    out
}

/// How `c` changed.
#[must_use]
pub fn shape(read: &impl Read, c: &Changed) -> Vec<Shape> {
    match c.there {
        (false, true) => return vec![Shape::New],
        (true, false) => return vec![Shape::Gone],
        _ => {}
    }
    // Of each table, the entries it lost and those it got.
    let mut moved: BTreeMap<&str, (Vec<NameId>, Vec<NameId>)> = BTreeMap::new();
    let mut out = Vec::new();
    for (name, was, now) in &c.fields {
        let table = read.name(*name).split_once('.').map(|t| t.0);
        match (table, was, now) {
            (Some(t), Some(_), None) => moved.entry(t).or_default().0.push(*name),
            (Some(t), None, Some(_)) => moved.entry(t).or_default().1.push(*name),
            (_, a, b) => out.push(one(read, read.kind_of(c.item), *name, (*a, *b))),
        }
    }
    for (lost, got) in moved.into_values() {
        if let ([a], [b]) = (&lost[..], &got[..]) {
            out.push(Shape::Becomes(*a, *b));
        } else {
            out.extend(lost.into_iter().map(Shape::Taken));
            out.extend(got.into_iter().map(Shape::Given));
        }
    }
    out.sort_unstable();
    out
}

/// How one field of a thing of `kind` changed.
fn one(read: &impl Read, kind: u8, field: NameId, (was, now): Pair) -> Shape {
    let whole = read.annals().schema.is_one(kind, read.name(field));
    let list = |v: Option<ValueId>| {
        v.map(|v| read.value(v))
            .filter(|v| matches!(v, Val::List(_)) && !whole)
            .map(entries)
    };
    match (list(was), list(now), was, now) {
        // A list that comes or goes whole is its entries put in or taken out.
        (Some(a), b, _, None) | (Some(a), b @ Some(_), ..) => {
            between(field, &a, &b.unwrap_or_default())
        }
        (None, Some(b), None, _) => between(field, &[], &b),
        (_, _, None, _) => Shape::Given(field),
        (_, _, _, None) => Shape::Taken(field),
        _ => Shape::Other(field),
    }
}

/// The entries `all`, some of a list, so that they are the same ones wherever they stood in it.
/// Plain values stay in their order, by which whoever knows the list knows them.
pub(crate) fn settled(mut all: Vec<Vec<u8>>) -> Vec<Vec<u8>> {
    if all.iter().any(|e| Val::read(e).table().is_some()) {
        all.sort_unstable();
    }
    all
}

/// The entries that differ.
fn between(field: NameId, was: &[&[u8]], now: &[&[u8]]) -> Shape {
    let (mut put, mut took) = (Vec::new(), Vec::new());
    for h in difference(was, now) {
        took.extend(was[h.from..h.from + h.took].iter().map(|e| e.to_vec()));
        put.extend(now[h.to..h.to + h.gave].iter().map(|e| e.to_vec()));
    }
    // One that only moved is neither.
    took.retain(|e| match put.iter().position(|p| p == e) {
        Some(i) => {
            put.remove(i);
            false
        }
        None => true,
    });
    let (put, took) = (settled(put), settled(took));
    if put.is_empty() && took.is_empty() {
        return Shape::Other(field);
    }
    Shape::Entries { field, put, took }
}

impl Shape {
    /// The field it is about, as that is now; `None`, the thing as a whole.
    #[must_use]
    pub const fn field(&self) -> Option<NameId> {
        match self {
            Self::New | Self::Gone => None,
            Self::Given(f) | Self::Other(f) | Self::Taken(f) | Self::Becomes(_, f) => Some(*f),
            Self::Entries { field, .. } => Some(*field),
        }
    }
}

impl Alike {
    /// What the field `now` was (as the field `was` had it, for an entry that became another) and
    /// is in each of the things: each pair with how many have it, the most first.
    #[must_use]
    pub fn values(&self, changes: &[Changed], was: NameId, now: NameId) -> Vec<(Pair, usize)> {
        let mut count: BTreeMap<Pair, usize> = BTreeMap::new();
        for n in &self.which {
            let of = |f: NameId| changes[*n].fields.iter().find(|(n, ..)| *n == f);
            let pair = (of(was).and_then(|f| f.1), of(now).and_then(|f| f.2));
            *count.entry(pair).or_default() += 1;
        }
        let mut out: Vec<(Pair, usize)> = count.into_iter().collect();
        out.sort_by_key(|(_, n)| std::cmp::Reverse(*n));
        out
    }

    /// The few that don't do what the rest have in common, for each field that has such.
    #[must_use]
    pub fn odd(&self, read: &impl Read, changes: &[Changed]) -> Vec<Odd> {
        if self.which.len() < LEAST {
            return Vec::new();
        }
        let of = |s: &Shape| match s {
            Shape::Given(f) | Shape::Other(f) => Some((*f, *f)),
            Shape::Becomes(f, g) => Some((*f, *g)),
            _ => None,
        };
        let fields = self.shape.iter().filter_map(of);
        fields
            .filter_map(|(was, now)| {
                let of = |n: &usize, f: NameId| {
                    let all = changes[*n].fields.iter();
                    all.clone().find(|(n, ..)| *n == f).map(|f| (f.1, f.2))
                };
                let pairs = self.which.iter().map(|n| {
                    let (a, b) = (of(n, was)?.0, of(n, now)?.1);
                    Some((a, b?))
                });
                let pairs: Vec<Option<_>> = pairs.collect();
                let common = common(read, &pairs)?;
                let odd = |p: &Option<_>| p.is_none_or(|p| !does(read, p, common));
                let odd = self.which.iter().zip(&pairs).filter(|(_, p)| odd(p));
                let which: Vec<usize> = odd.map(|(n, _)| *n).collect();
                let few = !which.is_empty() && which.len() * FEW <= self.which.len();
                few.then_some(Odd {
                    fields: (was, now),
                    common,
                    which,
                })
            })
            .collect()
    }
}

/// Whether `pair` changed as `common` says.
fn does(read: &impl Read, (was, now): (Option<ValueId>, ValueId), common: Common) -> bool {
    let near = |a: f64, b: f64| (a - b).abs() <= 1e-6 * a.abs().max(1.0);
    let numbers = || Some((read.value(was?).number()?, read.value(now).number()?));
    match common {
        Common::Kept => was.is_some_and(|w| read.same(w, now)),
        Common::To(v) => read.same(v, now),
        Common::More(by) => numbers().is_some_and(|(a, b)| near(b - a, by)),
        Common::Times(by) => numbers().is_some_and(|(a, b)| near(b, a * by)),
    }
}

/// What most of `pairs` have in common.
fn common(read: &impl Read, pairs: &[Option<(Option<ValueId>, ValueId)>]) -> Option<Common> {
    // What each could be one of: the most frequent of a sort is looked for among those.
    let mut to: BTreeMap<ValueId, usize> = BTreeMap::new();
    let mut by: BTreeMap<[u64; 2], usize> = BTreeMap::new();
    for (was, now) in pairs.iter().flatten() {
        *to.entry(*now).or_default() += 1;
        let numbers = was.and_then(|w| Some((read.value(w).number()?, read.value(*now).number()?)));
        if let Some((a, b)) = numbers.filter(|(a, b)| a != b) {
            *by.entry([0, (b - a).to_bits()]).or_default() += 1;
            if a != 0.0 {
                *by.entry([1, (b / a).to_bits()]).or_default() += 1;
            }
        }
    }
    let most = |sort: u64| {
        let all = by.iter().filter(|(k, _)| k[0] == sort);
        all.max_by_key(|(_, n)| **n)
            .map(|(k, _)| f64::from_bits(k[1]))
    };
    let to = to
        .into_iter()
        .max_by_key(|(_, n)| *n)
        .map(|t| Common::To(t.0));
    let all = [
        Some(Common::Kept),
        to,
        most(0).map(Common::More),
        most(1).map(Common::Times),
    ];
    let count = |c: Common| {
        pairs
            .iter()
            .flatten()
            .filter(|p| does(read, **p, c))
            .count()
    };
    // Of two that fit as many, the plainer.
    let fits = all.into_iter().flatten().map(|c| (count(c), c)).rev();
    fits.max_by_key(|(n, _)| *n).map(|(_, c)| c)
}
