//! Where a thing can be met in a month: at its own place when it is one that stands somewhere, and
//! for a class wherever one of it does, or something that brings one forth. And which place a value
//! says that is one.

use std::collections::{BTreeMap, HashSet};

use rayon::prelude::*;

use crate::draft::View;
use crate::meaning::{fold, PointOf};
use crate::refs::{Refs, Use};
use crate::run::{Read, State};
use crate::store::ItemId;
use crate::value::Val;
use crate::words::Spot;

/// A point of the world.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Point {
    pub cell: u32,
    /// Where it is, in the meters of the cell's landblock.
    pub at: [f64; 3],
}

impl Point {
    /// The landblock it is in.
    // LINT-OK: a cell's landblock is its high half.
    #[allow(clippy::cast_possible_truncation)]
    #[must_use]
    pub const fn block(self) -> u16 {
        (self.cell >> 16) as u16
    }

    /// Whether it is in a room, of a house or a dungeon.
    #[must_use]
    pub const fn is_inside(self) -> bool {
        self.cell & 0xFFFF >= 0x100
    }
}

/// Where `item` itself stands in the month at `at`; `None` for what isn't there then, and for what
/// stands nowhere by itself, as a class does.
#[must_use]
pub fn own(view: &View<'_>, item: ItemId, at: usize) -> Option<Point> {
    let [cell, point, _] = view.annals.schema.stands(view.kind_of(item))?;
    let state = view.state(item, at);
    if !state.present {
        return None;
    }
    let point: Vec<f64> = value(view, &state, point)?
        .list()?
        .iter()
        .filter_map(Val::number)
        .collect();
    Some(Point {
        cell: value(view, &state, cell)?.int()?.try_into().ok()?,
        at: point.try_into().ok()?,
    })
}

/// The point of the world that the value `v` at `spot` says, in a row whose other fields `row`
/// gives: a cell with the point in it that is said beside it, or a table which has one. `None` for
/// what says no place, and for one that is nowhere.
#[must_use]
pub fn said<'v, R: Read>(
    read: &R,
    spot: Spot<'_>,
    v: Val<'v>,
    row: &dyn Fn(&str) -> Option<Val<'v>>,
) -> Option<Point> {
    let point = |path: &[String], cell: Option<i64>, beside: &dyn Fn(&PointOf) -> Option<_>| {
        let meaning = &read.annals().schema.meaning;
        let mut places = meaning.places(spot.kind, spot.name);
        let place = places.find(|p| !p.key && p.leads(path))?;
        let of = place.says.iter().find_map(|s| s.naming()?.point.as_ref())?;
        let cell = u32::try_from(cell?).ok().filter(|c| *c != 0)?;
        Some(Point {
            cell,
            at: beside(of)?,
        })
    };
    if let Val::Table(t) = v {
        let mut path = spot.path.to_vec();
        path.push(String::new());
        return t.iter().find_map(|(name, v)| {
            if let Some(last) = path.last_mut() {
                *last = fold(name);
            }
            point(&path, v.int(), &|of| of.of(&|f| t.get(f)))
        });
    }
    match spot.beside {
        Some(t) => point(spot.path, v.int(), &|of| of.of(&|f| t.get(f))),
        None => point(spot.path, v.int(), &|of| of.of(row)),
    }
}

/// The classes `from`, and after them every class that brings one of them forth in the month at
/// `at`, or brings one that does. A class says in its field `by` what it brings forth: what that is
/// called in a world is the caller's to know.
#[must_use]
pub fn sources(
    view: &View<'_>,
    refs: &Refs,
    by: &str,
    from: Vec<ItemId>,
    at: usize,
) -> Vec<ItemId> {
    let Some(field) = view.name_id(by).filter(|_| !from.is_empty()) else {
        return from;
    };
    let mut known: HashSet<ItemId> = from.iter().copied().collect();
    let (mut out, mut done) = (from, 0);
    while done < out.len() {
        let of = |item: &ItemId| {
            let uses = refs.uses(view, *item, at).into_iter();
            uses.filter(|u| u.field == field).map(|u| u.item)
        };
        let new: Vec<ItemId> = out[done..].par_iter().flat_map_iter(of).collect();
        done = out.len();
        out.extend(new.into_iter().filter(|i| known.insert(*i)));
    }
    out
}

/// Where `item` can be met in the month at `at`: a point for each landblock it is in, with how
/// often it is there, those where it is the most often first. For a class these are the places of
/// all that stand as one of it, and of what brings it forth, which is said in the field `by`
/// ([`sources`]).
#[must_use]
pub fn met(view: &View<'_>, refs: &Refs, by: &str, item: ItemId, at: usize) -> Vec<(Point, usize)> {
    let schema = &view.annals.schema;
    if schema.stands(view.kind_of(item)).is_some() {
        return own(view, item, at).map(|p| (p, 1)).into_iter().collect();
    }
    let is = |u: &Use| {
        let class = schema.stands(view.kind_of(u.item)).map(|s| s[2]);
        class.and_then(|c| view.name_id(c)) == Some(u.field)
    };
    let mut blocks: BTreeMap<u16, (Point, usize)> = BTreeMap::new();
    for class in sources(view, refs, by, vec![item], at) {
        let uses = refs.uses(view, class, at).into_iter();
        let mut all: Vec<ItemId> = uses.filter(is).map(|u| u.item).collect();
        all.sort_by(|a, b| view.item_name(*a).cmp(view.item_name(*b)));
        for point in all.into_iter().filter_map(|i| own(view, i, at)) {
            blocks.entry(point.block()).or_insert((point, 0)).1 += 1;
        }
    }
    let mut out: Vec<(Point, usize)> = blocks.into_values().collect();
    out.sort_by_key(|b| std::cmp::Reverse(b.1));
    out
}

/// The value of `field` in `state`.
pub(crate) fn value<'v>(view: &'v View<'_>, state: &State, field: &str) -> Option<Val<'v>> {
    Some(view.value(state.get(view.name_id(field)?)?.value))
}
