//! Everything that ever happened to an item, field by field, and how a change moves it: which
//! months read otherwise once the change is in, and where that stops.

use std::collections::BTreeMap;

use dereth_pack::fold::Finding;

use crate::check::{find, Findings};
use crate::run::{Event, Read, State};
use crate::store::{ItemId, NameId, RowId, ValueId};

/// What a field becomes at a layer: its value (`None`: it is gone), and the row that says so.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Step {
    pub layer: u16,
    pub value: Option<ValueId>,
    /// The first of the values it had without a break that differ in nothing a person reads
    /// ([`Read::tells_same`]): where this is another, something happened to the field.
    pub reads: Option<ValueId>,
    /// `None` when a known world lacks the item.
    pub row: Option<RowId>,
}

/// An item through every layer.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Timeline {
    /// Where the world gets the item, or loses it.
    pub present: Vec<(u16, bool)>,
    /// What each field becomes, by its name's place.
    pub fields: BTreeMap<NameId, Vec<Step>>,
    /// The layers whose rows or known worlds say something of the item, in order, whether or not
    /// it changes anything.
    pub said: Vec<u16>,
}

/// What a layer did to an item.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Moment {
    pub layer: u16,
    /// Whether it is there before and after.
    pub there: (bool, bool),
    /// What each field was and is, where that is another value, and the row that says so.
    pub turns: Vec<(NameId, Option<ValueId>, Step)>,
}

impl Timeline {
    /// The layers that did something to the item, in order, and what: all of it, or only what they
    /// did to its field `only`.
    #[must_use]
    pub fn moments(&self, only: Option<NameId>) -> Vec<Moment> {
        let mut turns: BTreeMap<u16, Vec<(NameId, Option<ValueId>, Step)>> = BTreeMap::new();
        let fields = self.fields.iter();
        for (name, steps) in fields.filter(|(n, _)| only.is_none_or(|o| o == **n)) {
            let mut was: Option<&Step> = None;
            for s in steps {
                if s.reads != was.and_then(|w| w.reads) {
                    let was = was.and_then(|w| w.value);
                    turns.entry(s.layer).or_default().push((*name, was, *s));
                }
                was = Some(s);
            }
        }
        for (l, _) in &self.present {
            turns.entry(*l).or_default();
        }
        let there = |l: u16| {
            let before = usize::from(l).checked_sub(1);
            let before = before.is_some_and(|b| self.present_at(b));
            (before, self.present_at(usize::from(l)))
        };
        let all = turns.into_iter().map(|(layer, turns)| Moment {
            layer,
            there: there(layer),
            turns,
        });
        // One that came and went with the same layer was never there.
        all.filter(|m| m.there != (false, false)).collect()
    }

    /// `item` through layer `to`; of one the world has never named, nothing.
    pub fn of<R: Read>(read: &R, item: ItemId, to: usize) -> Self {
        let mut out = Self::default();
        if !read.knows(item) {
            return out;
        }
        let stamp = stamps(read, item);
        read.fold_item(item, to, &mut State::default(), &mut |e| {
            out.take(read, &e, &stamp);
        });
        out.said.dedup();
        out
    }

    /// Whether the item is there and reads the same in every layer as `other` has it, whatever
    /// says so. Both are of drafts one of which came from the other.
    pub(crate) fn reads_as(&self, other: &Self) -> bool {
        let reads = |t: &Self| {
            let step = |s: &Step| (s.layer, s.value);
            let steps = t.fields.iter();
            let steps = steps.map(|(n, all)| (*n, all.iter().map(step).collect::<Vec<_>>()));
            steps.filter(|(_, all)| !all.is_empty()).collect::<Vec<_>>()
        };
        self.present == other.present && reads(self) == reads(other)
    }

    /// `item` through layer `to`, and what folding it finds; of one the world has never named,
    /// nothing.
    pub(crate) fn found<R: Read>(read: &R, item: ItemId, to: usize) -> (Self, Findings) {
        let mut out = Self::default();
        let mut findings = Findings::new();
        if !read.knows(item) {
            return (out, findings);
        }
        let mut acks = std::collections::BTreeSet::new();
        let mut state = State::default();
        let stamp = stamps(read, item);
        read.fold_item(item, to, &mut state, &mut |e| {
            find(read, item, &e, &mut findings, &mut acks);
            out.take(read, &e, &stamp);
        });
        out.said.dedup();
        (out, findings)
    }

    /// What `e` does to the item. A `stamp`, a field that only says when a row was written, isn't
    /// something that happened to it.
    fn take(&mut self, read: &impl Read, e: &Event, stamp: &impl Fn(NameId) -> bool) {
        let mut step = |layer: u16, name: NameId, value, row| {
            self.said.push(layer);
            if stamp(name) {
                return;
            }
            let steps = self.fields.entry(name).or_default();
            // Two changes of a field at one layer read as the last.
            if steps.last().is_some_and(|s: &Step| s.layer == layer) {
                steps.pop();
            }
            let reads = match (steps.last(), value) {
                (
                    Some(&Step {
                        value: Some(was),
                        reads,
                        ..
                    }),
                    Some(now),
                ) if read.tells_same(was, now) => reads,
                _ => value,
            };
            steps.push(Step {
                layer,
                value,
                reads,
                row,
            });
        };
        match e {
            Event::Set { now, .. } => step(now.layer, now.name, Some(now.value), Some(now.row)),
            Event::Unset {
                name,
                was,
                layer,
                row,
            } => {
                if was.is_some() {
                    step(*layer, *name, None, Some(*row));
                }
            }
            Event::Removed { layer, row, had } => {
                for f in had {
                    step(*layer, f.name, None, *row);
                }
                self.present.retain(|(l, _)| l != layer);
                self.present.push((*layer, false));
                self.said.push(*layer);
            }
            Event::Made { layer } => {
                self.present.retain(|(l, _)| l != layer);
                self.present.push((*layer, true));
                self.said.push(*layer);
            }
            _ => {}
        }
    }

    /// Whether the world has the item at layer `at`.
    #[must_use]
    pub fn present_at(&self, at: usize) -> bool {
        self.present
            .iter()
            .take_while(|(l, _)| usize::from(*l) <= at)
            .last()
            .is_some_and(|p| p.1)
    }

    /// The field `name` as it stands at layer `at`: the step that made it so.
    #[must_use]
    pub fn at(&self, name: NameId, at: usize) -> Option<&Step> {
        self.fields
            .get(&name)?
            .iter()
            .take_while(|s| usize::from(s.layer) <= at)
            .last()
            .filter(|s| s.value.is_some())
    }

    /// The field `name`'s next change after layer `at`, to another value than it has there.
    #[must_use]
    pub fn next(&self, name: NameId, at: usize) -> Option<&Step> {
        let now = self.at(name, at).and_then(|s| s.reads);
        self.fields
            .get(&name)?
            .iter()
            .find(|s| usize::from(s.layer) > at && s.reads != now)
    }

    /// The layer the world first has the item at.
    #[must_use]
    pub fn first(&self) -> Option<u16> {
        self.present.iter().find(|p| p.1).map(|p| p.0)
    }

    /// Where the item stands seen from layer `at`.
    #[must_use]
    pub fn standing(&self, at: usize) -> Seen {
        let here = self.present_at(at);
        let before = at.checked_sub(1).is_some_and(|b| self.present_at(b));
        let changed = self
            .fields
            .values()
            .any(|steps| self.changes(steps, at) && here);
        let next = || {
            self.present
                .iter()
                .find(|(l, p)| *p && usize::from(*l) > at)
                .map(|p| p.0)
        };
        let since = || {
            self.present
                .iter()
                .take_while(|(l, _)| usize::from(*l) <= at)
                .last()
                .map_or(0, |p| p.0)
        };
        match (before, here) {
            (false, true) => Seen::New,
            (true, false) => Seen::Removed,
            (true, true) if changed => Seen::Changed,
            (true, true) => Seen::Earlier(since()),
            (false, false) => match next() {
                Some(l) => Seen::Later(l),
                // One that was never there, or is made and taken away by one later layer.
                None if self.present.first().is_none_or(|p| usize::from(p.0) > at) => Seen::Never,
                None => Seen::Gone(since()),
            },
        }
    }

    /// Whether a field's `steps` change it at layer `at`.
    fn changes(&self, steps: &[Step], at: usize) -> bool {
        steps
            .iter()
            .position(|s| usize::from(s.layer) == at)
            .is_some_and(|i| {
                let was = i.checked_sub(1).and_then(|b| steps[b].reads);
                steps[i].reads != was
            })
    }

    /// The fields layer `at` gives another value, each what it was and what it is.
    #[must_use]
    pub fn changed(&self, at: usize) -> Vec<(NameId, Option<ValueId>, Option<ValueId>)> {
        self.fields
            .iter()
            .filter_map(|(n, steps)| {
                let i = steps.iter().position(|s| usize::from(s.layer) == at)?;
                let was = i.checked_sub(1).map(|b| steps[b]);
                (steps[i].reads != was.and_then(|w| w.reads))
                    .then(|| (*n, was.and_then(|w| w.value), steps[i].value))
            })
            .collect()
    }
}

/// Whether a field of `item` only says when a row of it was written, which is nothing that
/// happened to it.
fn stamps<R: Read>(read: &R, item: ItemId) -> impl Fn(NameId) -> bool + '_ {
    let (schema, kind) = (&read.annals().schema, read.kind_of(item));
    move |n| schema.is_stamp(kind, read.name(n))
}

/// Where an item stands seen from one layer.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Seen {
    /// The layer brings it.
    New,
    /// The layer changes it.
    Changed,
    /// The layer takes it away.
    Removed,
    /// It is from an earlier layer, and the layer leaves it alone.
    Earlier(u16),
    /// It isn't there yet: a later layer brings it.
    Later(u16),
    /// It was there once, and never comes back.
    Gone(u16),
    /// The world never has it.
    Never,
}

impl Seen {
    /// The layer to look at an item seen so from layer `at`: that one while it is there, else where
    /// it comes, or where it was last.
    #[must_use]
    pub fn stands(self, at: usize) -> Option<usize> {
        match self {
            Self::New | Self::Changed | Self::Earlier(_) => Some(at),
            Self::Later(l) => Some(usize::from(l)),
            Self::Gone(l) => usize::from(l).checked_sub(1),
            Self::Removed => at.checked_sub(1),
            Self::Never => None,
        }
    }

    /// Where `item` stands seen from layer `at`: [`Timeline::standing`] without the timeline.
    pub fn of<R: Read>(read: &R, item: ItemId, at: usize) -> Self {
        let here = crate::store::layer_place(at);
        let last = read.annals().layers.len().saturating_sub(1);
        let stamp = stamps(read, item);
        // Where it came or went last, before `at` and through it; and where it next comes.
        let (mut before, mut through) = (None, None);
        let mut next = None;
        // Each field `at` touches: what it was, and what it is.
        let mut moved: Vec<(NameId, Option<ValueId>, Option<ValueId>)> = Vec::new();
        read.fold_item(item, last, &mut State::default(), &mut |e| {
            let mut turns = |layer: u16, there: bool| {
                if layer < here {
                    before = Some((layer, there));
                }
                if layer <= here {
                    through = Some((layer, there));
                } else if there && next.is_none() {
                    next = Some(layer);
                } else if !there && next == Some(layer) {
                    // Made and taken away by one layer, it doesn't come then.
                    next = None;
                }
            };
            let mut touch = |n: NameId, was: Option<ValueId>, now: Option<ValueId>| match moved
                .iter_mut()
                .find(|m| m.0 == n)
            {
                Some(m) => m.2 = now,
                None if !stamp(n) => moved.push((n, was, now)),
                None => {}
            };
            match e {
                Event::Made { layer } => turns(layer, true),
                Event::Removed { layer, had, .. } => {
                    turns(layer, false);
                    if layer == here {
                        for f in had {
                            touch(f.name, Some(f.value), None);
                        }
                    }
                }
                Event::Set { was, now } if now.layer == here => {
                    touch(now.name, was.map(|w| w.value), Some(now.value));
                }
                Event::Unset {
                    name, was, layer, ..
                } if layer == here => touch(name, was.map(|w| w.value), None),
                _ => {}
            }
        });
        let since = through.map_or(0, |t| t.0);
        let turned = |was: Option<ValueId>, now: Option<ValueId>| match (was, now) {
            (Some(was), Some(now)) => was != now && !read.tells_same(was, now),
            _ => was != now,
        };
        match (before.is_some_and(|b| b.1), through.is_some_and(|t| t.1)) {
            (false, true) => Self::New,
            (true, false) => Self::Removed,
            (true, true) if moved.iter().any(|m| turned(m.1, m.2)) => Self::Changed,
            (true, true) => Self::Earlier(since),
            (false, false) => match (next, through) {
                (Some(l), _) => Self::Later(l),
                (None, None) => Self::Never,
                (None, Some(_)) => Self::Gone(since),
            },
        }
    }
}

/// A run of layers at which a field reads otherwise with a change in than without.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Span {
    pub field: NameId,
    /// The first and the last layer of the run.
    pub from: u16,
    pub to: u16,
    pub was: Option<ValueId>,
    pub now: Option<ValueId>,
}

/// What a change does to one item, at every layer.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Ripple {
    /// The runs of layers at which the world has the item only with the change (`true`), or only
    /// without it.
    pub present: Vec<(u16, u16, bool)>,
    /// The runs at which both have it and a field differs.
    pub spans: Vec<Span>,
    /// What folding finds with the change in that it didn't without, and what it no longer finds.
    pub found: Findings,
    pub settled: Findings,
}

impl Ripple {
    /// What makes the world of `now` differ from the one of `was`, for `item`, through layer `to`.
    pub fn of(was: &impl Read, now: &impl Read, item: ItemId, to: usize) -> Self {
        let (a, a_found) = Timeline::found(was, item, to);
        let (b, b_found) = Timeline::found(now, item, to);
        let mut out = Self::between(now, &a, &b, to);
        let only = |x: &Findings, y: &Findings| -> Findings {
            x.iter().filter(|f| !y.contains(f)).cloned().collect()
        };
        out.found = only(&b_found, &a_found);
        out.settled = only(&a_found, &b_found);
        out
    }

    /// Where an item whose timeline is `a` without the change is otherwise with it in, when it is
    /// `b`; `now` reads the values of both. Nothing is said of what folding finds.
    pub(crate) fn between(now: &impl Read, a: &Timeline, b: &Timeline, to: usize) -> Self {
        let mut out = Self::default();
        // Every layer at which either changes; between two of them neither does.
        let mut at: Vec<u16> = a.said.iter().chain(&b.said).copied().collect();
        at.sort_unstable();
        at.dedup();
        let last = crate::store::layer_place(to);
        let run = |i: usize| {
            let end = at.get(i + 1).map_or(last, |n| n - 1);
            (at[i], end)
        };
        for i in 0..at.len() {
            let (from, end) = run(i);
            let n = usize::from(from);
            let (had, has) = (a.present_at(n), b.present_at(n));
            if had != has {
                match out.present.last_mut() {
                    Some(p) if p.1 + 1 == from && p.2 == has => p.1 = end,
                    _ => out.present.push((from, end, has)),
                }
            }
            if !had || !has {
                continue;
            }
            for name in a
                .fields
                .keys()
                .chain(b.fields.keys().filter(|k| !a.fields.contains_key(k)))
            {
                let value = |t: &Timeline| t.at(*name, n).and_then(|s| s.value);
                let (was, now_) = (value(a), value(b));
                let alike = match (was, now_) {
                    (Some(x), Some(y)) => now.same(x, y),
                    (x, y) => x == y,
                };
                if alike {
                    continue;
                }
                match out
                    .spans
                    .iter_mut()
                    .rev()
                    .find(|s| s.field == *name)
                    .filter(|s| s.to + 1 == from && s.was == was && s.now == now_)
                {
                    Some(s) => s.to = end,
                    None => out.spans.push(Span {
                        field: *name,
                        from,
                        to: end,
                        was,
                        now: now_,
                    }),
                }
            }
        }
        out.spans.sort_by_key(|s| (s.field, s.from));
        out
    }

    /// Whether the change does nothing to the item at any layer.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.present.is_empty() && self.spans.is_empty()
    }

    /// The last layer at which the item reads otherwise.
    #[must_use]
    pub fn reaches(&self) -> Option<u16> {
        let spans = self.spans.iter().map(|s| s.to);
        self.present.iter().map(|p| p.1).chain(spans).max()
    }

    /// Findings that keep the world from checking, new with the change.
    pub fn errors(&self) -> impl Iterator<Item = &(u16, Finding)> {
        self.found
            .iter()
            .filter(|(_, f)| f.severity() == dereth_pack::fold::Severity::Error)
    }
}
