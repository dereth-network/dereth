//! Where everything of a world stands, in all of its months at once.
//!
//! It is read once, beside the window. From then on another month is only another number, what
//! stands as one of a class is looked up, and a change moves what it touches.

use std::collections::HashMap;
use std::sync::Arc;

use dereth_primitives::{DataId, Frame, Quat, Vec3};
use glam::DVec3;
use lyceum_annals::{Event, ItemId, NameId, Read, State, Val, ValueId, View};
use lyceum_stage::{world, Edge, Thing};
use rayon::prelude::*;

use crate::doer::Picture;

/// What the world's own words leave out of where a thing stands and how it looks: how it is
/// turned; and of the class it is one of its model, its size, and whether the game never shows it.
pub(super) const TURN: &str = "rotation";
const LOOKS: [&str; 3] = ["did.Setup", "float.DefaultScale", "bool.Visibility"];

/// The kinds of thing the view tells apart: what the game shows, and what it never does.
pub(super) const SHOWN: u8 = 0;
pub(super) const UNSEEN: u8 = 1;

/// Where something stands from one month to another, and as what.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Spot {
    /// The first month and the last, and what it is before and after them.
    pub first: u16,
    pub last: u16,
    pub before: Edge,
    pub after: Edge,
    pub cell: u32,
    pub frame: Frame,
    /// The class it is one of, by its number.
    pub class: i64,
}

impl Spot {
    /// The landblock it is in.
    // LINT-OK: a cell's landblock is its high half.
    #[allow(clippy::cast_possible_truncation)]
    pub const fn block(&self) -> u16 {
        (self.cell >> 16) as u16
    }

    /// Whether it is in a room, of a house or a dungeon.
    pub const fn is_inside(&self) -> bool {
        self.cell & 0xFFFF >= 0x100
    }

    /// Whether the thing is there in the same place and as the same.
    fn is_like(&self, other: &Self) -> bool {
        (self.cell, self.frame, self.class) == (other.cell, other.frame, other.class)
    }
}

/// How what is one of a class looks, from a month on.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Look {
    first: u16,
    model: Option<DataId>,
    size: f32,
    unseen: bool,
}

/// What was read of the world without anyone's changes.
#[derive(Debug, Default)]
struct All {
    items: Vec<ItemId>,
    /// Where the spots of each begin, and after the last where they end.
    starts: Vec<u32>,
    spots: Vec<Spot>,
    by_item: HashMap<ItemId, u32>,
    by_class: HashMap<i64, Vec<u32>>,
    by_block: HashMap<u16, Vec<u32>>,
    looks: HashMap<i64, Vec<Look>>,
}

/// Where everything stands, each thing by a number of its own. What a job is given of it is a
/// copy, which costs nothing but the changes.
#[derive(Clone, Debug, Default)]
pub(super) struct Places {
    all: Arc<All>,
    /// What stands otherwise since, and what was made since, numbered after the others.
    over: HashMap<u32, Arc<[Spot]>>,
    made: Vec<ItemId>,
    looks: HashMap<i64, Arc<[Look]>>,
}

/// The names of the fields that say where a kind's things stand: the cell, the place in it, the
/// turn and the class.
type Names = [Option<NameId>; 4];

/// The fields of each kind that stands somewhere.
fn names(view: &View<'_>) -> Vec<(u8, Names)> {
    let schema = &view.annals.schema;
    (0..schema.kinds.len())
        .filter_map(|k| {
            let kind = u8::try_from(k).ok()?;
            let [cell, at, class] = schema.stands(kind)?;
            Some((kind, [cell, at, TURN, class].map(|n| view.name_id(n))))
        })
        .collect()
}

impl Places {
    /// How many things of `picture` are of a kind that stands somewhere.
    pub fn count(picture: &Picture) -> usize {
        let view = picture.view();
        let all = names(&view).into_iter();
        let made = view.draft.made(view.annals).map(|i| view.kind_of(i));
        let made: Vec<u8> = made.collect();
        let of = |kind: u8| {
            let made = made.iter().filter(|k| **k == kind).count();
            view.annals.of_kind(kind).len() + made
        };
        all.map(|(kind, _)| of(kind)).sum()
    }

    /// Where everything stands in `picture`. It takes as long as the world is large: `more` is
    /// told of so many more things that were read.
    pub fn read(picture: &Picture, more: impl Fn(usize) + Sync) -> Self {
        /// So many are read by one thread at a time.
        const PART: usize = 1024;
        let view = picture.view();
        let last = picture.world.last();
        let mut out = All::default();
        out.starts.push(0);
        for (kind, names) in names(&view) {
            let mut items = view.annals.of_kind(kind).to_vec();
            items.extend(
                view.draft
                    .made(view.annals)
                    .filter(|i| view.kind_of(*i) == kind),
            );
            let part = |state: &mut State, part: &[ItemId]| {
                let read = part.iter().filter_map(|item| {
                    let spots = spots(&view, *item, &names, last, state);
                    (!spots.is_empty()).then_some((*item, spots))
                });
                let read: Vec<(ItemId, Vec<Spot>)> = read.collect();
                more(part.len());
                read
            };
            let read: Vec<(ItemId, Vec<Spot>)> = items
                .par_chunks(PART)
                .map_init(State::default, part)
                .flatten_iter()
                .collect();
            for (item, spots) in read {
                out.put(item, &spots);
            }
        }
        if let Some(kind) = view.annals.schema.classes() {
            let names = LOOKS.map(|n| view.name_id(n));
            let mut classes = view.annals.of_kind(kind).to_vec();
            classes.extend(
                view.draft
                    .made(view.annals)
                    .filter(|i| view.kind_of(*i) == kind),
            );
            out.looks = classes
                .par_iter()
                .filter_map(|i| Some((class_of(&view, *i)?, *i)))
                .filter(|(class, _)| out.by_class.contains_key(class))
                .map_init(State::default, |state, (class, item)| {
                    (class, looks(&view, item, &names, last, state))
                })
                .collect();
        }
        Self {
            all: Arc::new(out),
            ..Self::default()
        }
    }

    /// How many things there are, those made since among them.
    pub fn len(&self) -> usize {
        self.all.items.len() + self.made.len()
    }

    /// Every thing's number.
    pub fn numbers(&self) -> std::ops::Range<u32> {
        0..u32::try_from(self.len()).unwrap_or(u32::MAX)
    }

    /// The number of `item`, when it stands somewhere in some month.
    pub fn of(&self, item: ItemId) -> Option<u32> {
        self.all.by_item.get(&item).copied().or_else(|| {
            let i = self.made.iter().position(|m| *m == item)?;
            u32::try_from(self.all.items.len() + i).ok()
        })
    }

    pub fn item(&self, n: u32) -> Option<ItemId> {
        let n = n as usize;
        let read = self.all.items.get(n);
        read.or_else(|| self.made.get(n.checked_sub(self.all.items.len())?))
            .copied()
    }

    /// Where the thing `n` stands, by its months.
    pub fn spots(&self, n: u32) -> &[Spot] {
        if let Some(spots) = self.over.get(&n) {
            return spots;
        }
        let i = n as usize;
        match (self.all.starts.get(i), self.all.starts.get(i + 1)) {
            (Some(from), Some(to)) => &self.all.spots[*from as usize..*to as usize],
            _ => &[],
        }
    }

    /// Where the thing `n` stands seen from the month `at`: there, else where it comes, or where
    /// it was last.
    pub fn seen(&self, n: u32, at: u16) -> Option<&Spot> {
        let spots = self.spots(n);
        let next = spots.iter().find(|s| s.last >= at);
        next.or_else(|| spots.last())
    }

    /// Whether the thing `n` stands in the month `at`.
    pub fn is_there(&self, n: u32, at: u16) -> bool {
        self.seen(n, at)
            .is_some_and(|s| s.first <= at && at <= s.last)
    }

    /// What stands as one of `class`, or once did.
    pub fn one_of(&self, class: i64) -> impl Iterator<Item = u32> + '_ {
        self.once(self.all.by_class.get(&class), move |s| s.class == class)
    }

    /// What stands in the landblock `block` or beneath it, or once did.
    pub fn in_block(&self, block: u16) -> impl Iterator<Item = u32> + '_ {
        self.once(self.all.by_block.get(&block), move |s| s.block() == block)
    }

    /// What has a spot that `is` so: of what was `read`, and of what stands otherwise since.
    fn once<'a>(
        &'a self,
        read: Option<&'a Vec<u32>>,
        is: impl Fn(&Spot) -> bool + 'a,
    ) -> impl Iterator<Item = u32> + 'a {
        let read = read.into_iter().flatten().copied();
        let read = read.filter(|n| !self.over.contains_key(n));
        let since = self.over.keys().copied();
        read.chain(since.filter(move |n| self.spots(*n).iter().any(&is)))
    }

    /// The thing `n` as the view stands it, once for each run of months it stands and looks the
    /// same in; each with its number there.
    pub fn things(&self, n: u32) -> impl Iterator<Item = (u64, Thing)> + '_ {
        let spots = self.spots(n).iter();
        let runs = spots.flat_map(|spot| self.runs(spot));
        (u64::from(n) << 8..).zip(runs)
    }

    /// How `spot` looks through its months.
    fn runs<'a>(&'a self, spot: &'a Spot) -> impl Iterator<Item = Thing> + 'a {
        const NONE: &[Look] = &[Look {
            first: 0,
            model: None,
            size: 1.0,
            unseen: false,
        }];
        let looks = match self.looks.get(&spot.class) {
            Some(l) => l,
            None => self.all.looks.get(&spot.class).map_or(NONE, |l| l),
        };
        let looks = if looks.is_empty() { NONE } else { looks };
        (0..looks.len()).filter_map(move |i| {
            let look = &looks[i];
            // The first look is also how it looked before it was there.
            let from = if i == 0 { 0 } else { look.first };
            let to = looks.get(i + 1).map_or(u16::MAX, |next| next.first - 1);
            let (first, last) = (from.max(spot.first), to.min(spot.last));
            let edge = |own: bool, edge| if own { edge } else { Edge::Same };
            (first <= last).then(|| Thing {
                cell: spot.cell,
                frame: spot.frame,
                size: look.size,
                model: look.model.filter(|_| !look.unseen),
                kind: if look.unseen { UNSEEN } else { SHOWN },
                first,
                last,
                before: edge(first == spot.first, spot.before),
                after: edge(last == spot.last, spot.after),
                ..Thing::default()
            })
        })
    }

    /// The number the view knows the thing `n` by in the month `at`: where it stands seen from it.
    pub fn thing(&self, n: u32, at: u16) -> Option<(u64, Thing)> {
        let mut last = None;
        for (number, thing) in self.things(n) {
            let there = thing.last >= at;
            last = Some((number, thing));
            if there {
                break;
            }
        }
        last
    }

    /// Everything as the view stands it.
    pub fn everything(&self) -> impl Iterator<Item = (u64, Thing)> + '_ {
        self.numbers().flat_map(|n| self.things(n))
    }

    /// Reads what of the things `touched` stands otherwise in `picture`, and says which do, each
    /// with how many the view had of it.
    pub fn follow(&mut self, picture: &Picture, touched: &[ItemId]) -> Vec<(u32, usize)> {
        let view = picture.view();
        let last = picture.world.last();
        let (names, looks_by) = (names(&view), LOOKS.map(|n| view.name_id(n)));
        let mut state = State::default();
        let mut out: Vec<(u32, usize)> = Vec::new();
        for item in touched {
            let kind = view.kind_of(*item);
            if let Some((_, names)) = names.iter().find(|n| n.0 == kind) {
                let now = if view.knows(*item) {
                    spots(&view, *item, names, last, &mut state)
                } else {
                    Vec::new()
                };
                let n = match self.of(*item) {
                    Some(n) => n,
                    None if now.is_empty() => continue,
                    None => {
                        self.made.push(*item);
                        self.numbers().end - 1
                    }
                };
                if self.spots(n) != now {
                    out.push((n, self.things(n).count()));
                    self.over.insert(n, now.into());
                }
            } else if view.annals.schema.classes() == Some(kind) {
                let Some(class) = class_of(&view, *item) else {
                    continue;
                };
                let now = looks(&view, *item, &looks_by, last, &mut state);
                let was = self.looks.get(&class).map(|l| &**l);
                let was = was.or_else(|| self.all.looks.get(&class).map(Vec::as_slice));
                if was != Some(&now) {
                    out.extend(self.one_of(class).map(|n| (n, self.things(n).count())));
                    self.looks.insert(class, now.into());
                }
            }
        }
        out
    }
}

impl All {
    /// Takes `item` in after the others.
    fn put(&mut self, item: ItemId, spots: &[Spot]) {
        // LINT-OK: a world has some hundred thousand things, and a few times as many spots.
        #[allow(clippy::cast_possible_truncation)]
        let (n, end) = (
            self.items.len() as u32,
            (self.spots.len() + spots.len()) as u32,
        );
        self.items.push(item);
        self.spots.extend_from_slice(spots);
        self.starts.push(end);
        self.by_item.insert(item, n);
        for (i, spot) in spots.iter().enumerate() {
            let before = &spots[..i];
            if before.iter().all(|s| s.class != spot.class) {
                self.by_class.entry(spot.class).or_default().push(n);
            }
            if before.iter().all(|s| s.block() != spot.block()) {
                self.by_block.entry(spot.block()).or_default().push(n);
            }
        }
    }
}

/// Where `spot` is in the world.
pub(super) fn stands(spot: &Spot) -> DVec3 {
    world(spot.cell, spot.frame.origin)
}

/// What one of the class `item` looks like in the month `at`, wherever it is stood.
pub(super) fn one_like(picture: &Picture, item: ItemId, at: u16) -> Thing {
    let view = picture.view();
    let names = LOOKS.map(|n| view.name_id(n));
    let last = picture.world.last();
    let looks = looks(&view, item, &names, last, &mut State::default());
    let look = looks.iter().rfind(|l| l.first <= at).or(looks.first());
    look.map_or_else(Thing::default, |look| Thing {
        size: look.size,
        model: look.model.filter(|_| !look.unseen),
        kind: if look.unseen { UNSEEN } else { SHOWN },
        ..Thing::default()
    })
}

/// The class the thing `item`, which stands somewhere, is one of in the month `at`.
pub(super) fn one_of(view: &View<'_>, item: ItemId, at: usize) -> Option<ItemId> {
    let schema = &view.annals.schema;
    let [_, _, what] = schema.stands(view.kind_of(item))?;
    let class = crate::thing::value(view, &view.state(item, at), what)?.int()?;
    view.item(&schema.numbered(schema.classes()?, class)?)
}

/// The number of the class `item`.
pub(super) fn class_of<R: Read>(read: &R, item: ItemId) -> Option<i64> {
    crate::thing::number_of(read.item_name(item)).parse().ok()
}

/// What an item says at some point of its story, and what it said when the layer began.
struct Story<'a> {
    names: &'a Names,
    here: bool,
    values: [Option<ValueId>; 4],
    layer: Option<u16>,
    /// What the layer gave another value: the field, what it was, and what it is.
    moved: Vec<(NameId, Option<ValueId>, Option<ValueId>)>,
    /// Since when it stands so, what it was before, and where.
    open: Option<(u16, Edge, [Option<ValueId>; 4])>,
}

/// Where `item` stands through the month `last`, as [`lyceum_annals::Timeline::standing`] has what
/// happens to it.
fn spots(
    view: &View<'_>,
    item: ItemId,
    names: &Names,
    last: usize,
    state: &mut State,
) -> Vec<Spot> {
    let schema = &view.annals.schema;
    let kind = view.kind_of(item);
    let mut out: Vec<Spot> = Vec::new();
    let mut story = Story {
        names,
        here: false,
        values: [None; 4],
        layer: None,
        moved: Vec::new(),
        open: None,
    };
    let mut close = |(first, before, values), last: u16, after| {
        let spot = spot(view, values).map(|s| Spot {
            first,
            last,
            before,
            after,
            ..s
        });
        if let Some(spot) = spot {
            // Where nothing of it is to be seen of a change, there is nothing to show of before.
            if let Some(was) = out.last_mut().filter(|w| w.is_like(&spot)) {
                if was.after == Edge::Otherwise {
                    was.after = Edge::Same;
                }
            }
            out.push(spot);
        }
    };
    view.fold_item(item, last, state, &mut |e| {
        let layer = match &e {
            Event::Made { layer } | Event::Unset { layer, .. } | Event::Removed { layer, .. } => {
                *layer
            }
            Event::Set { now, .. } => now.layer,
            _ => return,
        };
        if story.layer != Some(layer) {
            story.settle(&mut close);
            story.layer = Some(layer);
        }
        match e {
            Event::Made { .. } => story.here = true,
            Event::Set { was, now } => {
                let was = was.map(|w| w.value);
                story.turn(now.name, was, Some(now.value), &|n| {
                    schema.is_stamp(kind, view.name(n))
                });
            }
            Event::Unset { name, was, .. } => {
                story.turn(name, was.map(|w| w.value), None, &|n| {
                    schema.is_stamp(kind, view.name(n))
                });
            }
            Event::Removed { had, .. } => {
                story.here = false;
                for f in had {
                    story.turn(f.name, Some(f.value), None, &|n| {
                        schema.is_stamp(kind, view.name(n))
                    });
                }
            }
            _ => {}
        }
    });
    story.settle(&mut close);
    if let Some(open) = story.open {
        close(open, u16::MAX, Edge::Nothing);
    }
    out
}

impl Story<'_> {
    /// The field `name` turns from one value to another.
    fn turn(
        &mut self,
        name: NameId,
        was: Option<ValueId>,
        now: Option<ValueId>,
        stamp: &dyn Fn(NameId) -> bool,
    ) {
        if let Some(i) = self.names.iter().position(|n| *n == Some(name)) {
            self.values[i] = now;
        }
        match self.moved.iter_mut().find(|m| m.0 == name) {
            Some(m) => m.2 = now,
            None if was != now && !stamp(name) => self.moved.push((name, was, now)),
            None => {}
        }
    }

    /// The layer said all it does.
    fn settle(&mut self, close: &mut impl FnMut((u16, Edge, [Option<ValueId>; 4]), u16, Edge)) {
        let Some(layer) = self.layer else { return };
        let otherwise = self.moved.iter().any(|m| m.1 != m.2);
        self.moved.clear();
        let (before, after) = match (self.open.is_some(), self.here) {
            (false, true) => (Edge::Nothing, None),
            (true, true) if otherwise => (Edge::Otherwise, Some(Edge::Otherwise)),
            (true, false) => (Edge::Nothing, Some(Edge::Nothing)),
            _ => return,
        };
        if let (Some(open), Some(after)) = (self.open.take(), after) {
            close(open, layer - 1, after);
        }
        self.open = self.here.then_some((layer, before, self.values));
    }
}

/// The place that `values` say; none when they say none.
fn spot(view: &View<'_>, [cell, at, turn, class]: [Option<ValueId>; 4]) -> Option<Spot> {
    let numbers = |v: Option<ValueId>| -> Option<Vec<f32>> {
        // LINT-OK: places are floats of this size in the game.
        #[allow(clippy::cast_possible_truncation)]
        let number = |v: Val<'_>| v.number().map(|n| n as f32);
        view.value(v?).list()?.iter().map(number).collect()
    };
    let [x, y, z] = numbers(at)?[..] else {
        return None;
    };
    let turn = numbers(turn).unwrap_or_default();
    let turn = match turn[..] {
        [w, x, y, z] => Quat::new(w, x, y, z),
        _ => Quat::new(1.0, 0.0, 0.0, 0.0),
    };
    Some(Spot {
        first: 0,
        last: 0,
        before: Edge::Nothing,
        after: Edge::Nothing,
        cell: u32::try_from(view.value(cell?).int()?).ok()?,
        frame: Frame::new(Vec3::new(x, y, z), turn),
        class: view.value(class?).int()?,
    })
}

/// How what is one of the class `item` looks, through the month `last`.
fn looks(
    view: &View<'_>,
    item: ItemId,
    names: &[Option<NameId>; 3],
    last: usize,
    state: &mut State,
) -> Vec<Look> {
    let mut values = [None; 3];
    let mut out: Vec<Look> = Vec::new();
    let mut put = |first: u16, [model, size, unseen]: [Option<ValueId>; 3]| {
        let value = |v: Option<ValueId>| v.map(|v| view.value(v));
        // LINT-OK: sizes are floats of this size in the game.
        #[allow(clippy::cast_possible_truncation)]
        let look = Look {
            first,
            model: value(model)
                .and_then(Val::int)
                .and_then(|i| u32::try_from(i).ok())
                .map(DataId),
            size: value(size).and_then(Val::number).map_or(1.0, |s| s as f32),
            unseen: value(unseen) == Some(Val::Bool(true)),
        };
        // A layer says one field after another: the last word of it counts.
        if out.last().is_some_and(|l| l.first == first) {
            out.pop();
        }
        let same = |l: &Look| Look { first, ..*l } == look;
        if !out.last().is_some_and(same) {
            out.push(look);
        }
    };
    view.fold_item(item, last, state, &mut |e| match e {
        Event::Made { layer } => put(layer, values),
        Event::Set { now, .. } => {
            if let Some(i) = names.iter().position(|n| *n == Some(now.name)) {
                values[i] = Some(now.value);
                put(now.layer, values);
            }
        }
        Event::Unset { name, layer, .. } => {
            if let Some(i) = names.iter().position(|n| *n == Some(name)) {
                values[i] = None;
                put(layer, values);
            }
        }
        // What was one of it goes on looking so.
        Event::Removed { .. } => values = [None; 3],
        _ => {}
    });
    out
}
