//! A few fields of every item, as they read in each month, side by side: what all of a world's
//! items are looked at by at once, too often to fold each of them again.

use std::collections::HashMap;
use std::sync::Arc;

use rayon::prelude::*;

use crate::compile::NONE;
use crate::intern::small;
use crate::run::Read;
use crate::store::{layer_place, Annals, ItemId, NameId};
use crate::track::Track;

/// The kept fields of a world's items, at every layer.
#[derive(Clone, Debug, Default)]
pub(crate) struct Columns {
    base: Arc<Base>,
    /// Those of the items a change has a hand in.
    over: HashMap<ItemId, Vec<Run>>,
}

/// The kept fields as the world's files say them.
#[derive(Debug, Default)]
struct Base {
    /// The fields kept, of each kind of row.
    fields: Vec<Vec<String>>,
    layers: u16,
    /// Where each item's turns start; one more than there are items.
    starts: Vec<u32>,
    turns: Vec<Turn>,
    values: Vec<u32>,
}

/// What an item's fields are from a layer on.
#[derive(Clone, Copy, Debug)]
struct Turn {
    from: u16,
    /// Whether the world has the item.
    there: bool,
    /// The first of its values.
    first: u32,
}

/// What an item's kept fields are, from one layer to before another.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Run {
    from: u16,
    until: u16,
    values: Vec<u32>,
}

impl Columns {
    /// The fields `fields`, by kind, of the world's items.
    pub fn of(annals: &Annals, fields: Vec<Vec<String>>) -> Self {
        let ids: Vec<Vec<Option<NameId>>> = fields
            .iter()
            .map(|k| k.iter().map(|f| annals.name_id(f)).collect())
            .collect();
        let items: Vec<u32> = (0..small(annals.len())).collect();
        let layers = layer_place(annals.layers.len());
        type Part = (Vec<u32>, Vec<Turn>, Vec<u32>);
        let parts: Vec<Part> = items
            .par_chunks(1 << 12)
            .map(|items| {
                let (mut counts, mut turns, mut values): Part = <_>::default();
                let mut track = Track::default();
                let mut cuts = Vec::new();
                for item in items.iter().map(|i| ItemId(*i)) {
                    let ids = &ids[usize::from(annals.kind_of(item))];
                    track.of(annals, item, |n| ids.contains(&Some(n)));
                    cuts_of(&track, &mut cuts);
                    let before = turns.len();
                    // One taken out for good is gone from its last turn on.
                    for at in cuts.iter().filter(|at| **at < layers) {
                        let there = track.there.iter().any(|r| r.0 <= *at && *at < r.1);
                        turns.push(Turn {
                            from: *at,
                            there,
                            first: small(values.len()),
                        });
                        if there {
                            values.extend(values_at(&track, ids, *at));
                        }
                    }
                    counts.push(small(turns.len() - before));
                }
                (counts, turns, values)
            })
            .collect();
        let mut base = Base {
            fields,
            layers,
            starts: vec![0],
            ..Base::default()
        };
        for (counts, turns, values) in parts {
            let mut at = small(base.turns.len());
            base.starts.extend(counts.iter().map(|n| {
                at += n;
                at
            }));
            let first = small(base.values.len());
            base.turns.extend(turns.into_iter().map(|t| Turn {
                first: first + t.first,
                ..t
            }));
            base.values.extend(values);
        }
        Self {
            base: Arc::new(base),
            over: HashMap::new(),
        }
    }

    /// The same fields of the world `read`, which is the annals but for `items`.
    pub fn with<R: Read>(&self, read: &R, items: &[ItemId]) -> Self {
        let runs = |item: &ItemId| {
            let kept = self.fields(read.kind_of(*item));
            let ids: Vec<Option<NameId>> = kept.iter().map(|f| read.find_name(f)).collect();
            let mut track = Track::default();
            track.of(read, *item, |n| ids.contains(&Some(n)));
            let mut cuts = Vec::new();
            cuts_of(&track, &mut cuts);
            let runs = cuts.windows(2).filter(|w| {
                let mut there = track.there.iter();
                there.any(|r| r.0 <= w[0] && w[0] < r.1)
            });
            let runs = runs.map(|w| Run {
                from: w[0],
                until: w[1],
                values: values_at(&track, &ids, w[0]).collect(),
            });
            (*item, runs.collect())
        };
        Self {
            base: Arc::clone(&self.base),
            over: items.par_iter().with_min_len(64).map(runs).collect(),
        }
    }

    /// The same fields without the change.
    pub fn before(&self) -> Self {
        Self {
            base: Arc::clone(&self.base),
            over: HashMap::new(),
        }
    }

    /// The fields kept of the kind at `kind`.
    pub fn fields(&self, kind: u8) -> &[String] {
        self.base
            .fields
            .get(usize::from(kind))
            .map_or(&[], Vec::as_slice)
    }

    /// The runs of layers `item`, of the kind at `kind`, is there in with the same kept fields: each
    /// from its first layer to before its last, with the fields in the order of their kind's,
    /// [`NONE`] for one it doesn't set.
    pub fn runs(&self, item: ItemId, kind: u8) -> impl Iterator<Item = (u16, u16, &[u32])> {
        let base = &*self.base;
        let over = self.over.get(&item);
        let i = item.0 as usize;
        let turns = match (over, base.starts.get(i), base.starts.get(i + 1)) {
            (None, Some(a), Some(b)) => &base.turns[*a as usize..*b as usize],
            _ => &[],
        };
        let width = self.fields(kind).len();
        let runs = turns.iter().enumerate().filter(|(_, t)| t.there);
        let runs = runs.map(move |(i, t)| {
            let first = t.first as usize;
            let until = turns.get(i + 1).map_or(base.layers, |n| n.from);
            (t.from, until, &base.values[first..first + width])
        });
        let over = over.into_iter().flatten();
        over.map(|r| (r.from, r.until, r.values.as_slice()))
            .chain(runs)
    }

    /// [`Columns::runs`] through every layer: where the world hasn't the item, as [`Columns::at`]
    /// has it.
    pub fn always(&self, item: ItemId, kind: u8) -> Vec<(u16, u16, &[u32])> {
        let mut out: Vec<(u16, u16, &[u32])> = self.runs(item, kind).collect();
        let mut from = 0;
        for run in &mut out {
            run.0 = from;
            from = run.1;
        }
        if let Some(last) = out.last_mut() {
            last.1 = self.base.layers;
        }
        out
    }

    /// The kept fields of `item`, of the kind at `kind`, at layer `at`; where the world hasn't the
    /// item then, as it next has it, or last had it. Empty for an item it never has.
    pub fn at(&self, item: ItemId, kind: u8, at: usize) -> &[u32] {
        let mut last: &[u32] = &[];
        for (_, until, values) in self.runs(item, kind) {
            last = values;
            if at < usize::from(until) {
                break;
            }
        }
        last
    }

    /// Whether the world has `item`, of the kind at `kind`, at layer `at`; `None` when it never
    /// has.
    pub fn there(&self, item: ItemId, kind: u8, at: usize) -> Option<bool> {
        let has = |r: (u16, u16, &[u32])| usize::from(r.0) <= at && at < usize::from(r.1);
        self.runs(item, kind).map(has).reduce(|a, b| a || b)
    }

    /// Whether `item`, of the kind at `kind`, is there and reads the same here as in `other`, in
    /// every month.
    pub fn same(&self, other: &Self, item: ItemId, kind: u8) -> bool {
        self.runs(item, kind).eq(other.runs(item, kind))
    }

    /// Whether `item`, of the kind at `kind`, reads the same here as in `other` in every month,
    /// those the world hasn't it in as well ([`Columns::at`]).
    pub fn reads_as(&self, other: &Self, item: ItemId, kind: u8) -> bool {
        let runs = self.runs(item, kind).chain(other.runs(item, kind));
        let cuts = runs.flat_map(|r| [r.0, r.1]).chain([0]).map(usize::from);
        let same = |at| self.at(item, kind, at) == other.at(item, kind, at);
        cuts.into_iter().all(same)
    }

    /// The items a change makes that the annals don't have.
    pub fn made(&self) -> Vec<ItemId> {
        let first = small(self.base.starts.len().saturating_sub(1));
        let mut out: Vec<ItemId> = self.over.keys().filter(|i| i.0 >= first).copied().collect();
        out.sort_unstable();
        out
    }

    /// The bytes held.
    pub fn size(&self) -> usize {
        let b = &self.base;
        (b.starts.len() + b.values.len()) * 4 + b.turns.len() * size_of::<Turn>()
    }
}

/// The layers at which an item comes, goes or reads otherwise, and the one after its last, in
/// order, put in `out`.
fn cuts_of(track: &Track, out: &mut Vec<u16>) {
    out.clear();
    out.extend(track.there.iter().flat_map(|r| [r.0, r.1]));
    out.extend(track.held.iter().flat_map(|h| [h.from, h.until]));
    out.sort_unstable();
    out.dedup();
}

/// What the fields `ids` hold at layer `at`.
fn values_at<'a>(
    track: &'a Track,
    ids: &'a [Option<NameId>],
    at: u16,
) -> impl Iterator<Item = u32> + 'a {
    ids.iter()
        .map(move |n| n.and_then(|n| track.at(n, at)).map_or(NONE, |v| v.0))
}
