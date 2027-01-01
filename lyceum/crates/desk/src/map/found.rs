//! What a question finds of what stands in the world: the places it asks of, whatever stands as one
//! of the classes it finds, and what spawns one of these.

use std::collections::{BTreeMap, HashSet};
use std::sync::Arc;

use glam::DVec3;
use lyceum_annals::ask::{Ask, Is};
use lyceum_annals::tell::number;
use lyceum_annals::timeline::Seen;
use lyceum_annals::{stands, Area, ItemId, Named, Read, View};
use lyceum_stage::{world, Place, When};
use rayon::prelude::*;

use super::places::{class_of, one_like, one_of, Places, Spot, UNSEEN};
use crate::doer::Picture;
use crate::page::Among;

/// The field of a class that says what one of it spawns, and that of a thing which names others
/// that stand somewhere: it spawns these instead.
pub(crate) const SPAWNS: &str = "generator";
pub(super) const LINKS: &str = "links";

/// What is asked, of what, and in which month.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Key {
    pub ask: Arc<Ask>,
    pub among: Option<Arc<Among>>,
    pub at: usize,
    /// The picture it is asked of, by its number.
    pub of: u64,
}

impl Key {
    /// Whether everything that stands is meant.
    pub fn is_open(&self) -> bool {
        self.ask.terms.is_empty() && self.among.is_none()
    }

    /// Whether `other` asks the same, whenever.
    pub fn asks(&self, other: &Self) -> bool {
        self.ask == other.ask && self.among == other.among
    }
}

/// How a thing stands to the month, as the map tells it: what the month left alone, brought,
/// changed and took out, and what comes later.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Layer {
    Old,
    New,
    Changed,
    Gone,
    Later,
}

impl Layer {
    pub const ALL: [Self; 5] = [Self::Old, Self::New, Self::Changed, Self::Gone, Self::Later];

    /// What something seen `when` from the month is; nothing for what is over.
    pub const fn of(when: When) -> Option<Self> {
        match when {
            When::Before => Some(Self::Old),
            When::New => Some(Self::New),
            When::Changed => Some(Self::Changed),
            When::Gone => Some(Self::Gone),
            When::Later => Some(Self::Later),
            When::Replaced | When::Past => None,
        }
    }
}

/// The things a question is about, and how many of them stand how to the month.
#[derive(Clone, Debug, Default)]
pub(super) struct Found {
    /// The picture it is true of, by its number.
    pub of: u64,
    /// A bit for each thing by its number; none when everything is meant.
    pub out: Option<Arc<Vec<u64>>>,
    /// The classes it finds.
    classes: HashSet<i64>,
    /// What it asks besides where, and where that is to stand: of what stands somewhere the place
    /// it stands at is meant, and not where else there is one of its class.
    asks: Ask,
    areas: Vec<(Area, bool)>,
    pub counts: [usize; Layer::ALL.len()],
    pub reach: Reach,
    /// Where the question is about, when it finds nothing there.
    pub land: Option<Area>,
    /// What of the question can't be so of anything.
    pub slips: Vec<String>,
}

/// How far some things reach: the box around those on the land, and in each room.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Reach {
    land: Option<(DVec3, DVec3)>,
    rooms: BTreeMap<u32, (DVec3, DVec3)>,
}

/// How the thing `n` stands to the month `at`.
pub(super) fn when(places: &Places, n: u32, at: u16) -> Option<When> {
    let s = places.seen(n, at)?;
    let of = |s: &Spot| When::of(at, (s.first, s.last), s.before, s.after);
    let when = of(s);
    // One that comes back later may have been taken out just now.
    if when == When::Later {
        let gone = places.spots(n).iter().map(of).any(|w| w == When::Gone);
        return Some(if gone { When::Gone } else { when });
    }
    Some(when)
}

fn bit(n: u32) -> (usize, u64) {
    (n as usize / 64, 1 << (n % 64))
}

impl Found {
    /// The answer to `key` in `picture`, whose things stand as `places` has them.
    pub fn of(picture: &Picture, places: &Places, key: &Key) -> Self {
        let view = picture.view();
        let mut out = Self {
            of: picture.revision,
            slips: key.ask.slips(&view, key.at),
            ..Self::default()
        };
        let all: Vec<u32> = if key.is_open() {
            places.numbers().collect()
        } else {
            out.areas = key.ask.areas(&view, key.at);
            let anywhere = key.ask.anywhere();
            out.asks = anywhere.unwrap_or_else(|| Ask::clone(&key.ask));
            let looked = match &key.among {
                None => out.asks.look(&view, key.at),
                Some(a) => out.asks.look_among(&view, key.at, &a.items),
            };
            out.out = Some(Arc::new(vec![0; places.len().div_ceil(64)]));
            let mut all = out.take(picture, places, key, &looked);
            all.extend(says_when(&view, places, key, places.numbers()));
            all.retain(|n| out.is_meant(places, *n, month(key.at)) && out.set(*n));
            out.reach = Reach::of(places, &all, month(key.at));
            all
        };
        out.count(places, key.at, &all);
        if all.is_empty() {
            out.land = key.ask.area(&view, key.at).filter(|a| !a.is_empty());
        }
        out
    }

    /// Whether the thing `n` is one of those that are meant.
    pub fn has(&self, n: u32) -> bool {
        self.out.as_ref().is_none_or(|words| {
            let (word, bit) = bit(n);
            words.get(word).is_some_and(|w| w & bit != 0)
        })
    }

    /// How many there are, whenever they stand.
    pub fn all(&self) -> usize {
        self.counts.iter().sum()
    }

    /// How many of them stand how to the month `at` in those places of the landblock `block` that
    /// are meant.
    pub fn within(
        &self,
        places: &Places,
        (block, at): (u16, u16),
        is_meant: impl Fn(&Spot) -> bool,
    ) -> [usize; Layer::ALL.len()] {
        let mut out = [0; Layer::ALL.len()];
        for n in places.in_block(block).filter(|n| self.has(*n)) {
            let seen = places.seen(n, at);
            if seen.is_some_and(|s| s.block() == block && is_meant(s)) {
                if let Some(layer) = when(places, n, at).and_then(Layer::of) {
                    out[layer as usize] += 1;
                }
            }
        }
        out
    }

    /// The things the question was found to be about, and what stands as one of the classes
    /// among them that weren't yet, or spawns one of these.
    fn take(
        &mut self,
        picture: &Picture,
        places: &Places,
        key: &Key,
        looked: &[(ItemId, Seen)],
    ) -> Vec<u32> {
        let view = picture.view();
        let mine: HashSet<ItemId> = view.draft.items().into_iter().collect();
        let says_when = key.ask.terms.iter().any(|t| matches!(t.is, Is::When(_)));
        let kind = view.annals.schema.classes();
        let (mut out, mut classes) = (Vec::new(), Vec::new());
        for (item, seen) in looked {
            if says_when && !key.ask.when(*seen, mine.contains(item)) {
                continue;
            }
            if let Some(n) = places.of(*item) {
                out.push(n);
            } else if Some(view.kind_of(*item)) == kind {
                classes.push(*item);
            }
        }
        if !classes.is_empty() {
            classes = stands::sources(&view, picture.refs(), SPAWNS, classes, key.at);
        }
        let classes = classes.iter().filter_map(|i| class_of(&view, *i));
        let classes: Vec<i64> = classes
            .filter(|class| self.classes.insert(*class))
            .collect();
        let at = month(key.at);
        out.par_extend(classes.par_iter().flat_map_iter(|class| {
            let is = |n: &u32| places.seen(*n, at).is_some_and(|s| s.class == *class);
            places.one_of(*class).filter(is).collect::<Vec<_>>()
        }));
        out
    }

    /// Whether the thing `n` stands where it is asked for.
    fn is_meant(&self, places: &Places, n: u32, at: u16) -> bool {
        let is = |s: &Spot| {
            let at = (s.block(), s.is_inside());
            self.areas
                .iter()
                .all(|(area, there)| area.has(at) == *there)
        };
        self.areas.is_empty() || places.seen(n, at).is_some_and(is)
    }

    /// Takes the thing `n` in; whether it is news.
    fn set(&mut self, n: u32) -> bool {
        let new = !self.has(n);
        if let Some(words) = self.out.as_mut().filter(|_| new) {
            let words = Arc::make_mut(words);
            let (word, bit) = bit(n);
            if word >= words.len() {
                words.resize(word + 1, 0);
            }
            words[word] |= bit;
        }
        new
    }

    fn count(&mut self, places: &Places, at: usize, all: &[u32]) {
        let layer = |n: &u32| when(places, *n, month(at)).and_then(Layer::of);
        for layer in all.iter().filter_map(layer) {
            self.counts[layer as usize] += 1;
        }
    }

    /// Asks again of the things `touched` in `picture`, none of them a class: those `moved` stand
    /// otherwise in `places` than they did in `was`. What was found stays so, whatever became of
    /// it.
    pub fn follow(
        &mut self,
        picture: &Picture,
        (was, places): (&Places, &Places),
        key: &Key,
        touched: &[ItemId],
        moved: &[u32],
    ) {
        let (at, view) = (month(key.at), picture.view());
        let mut all: Vec<u32> = moved.iter().copied().filter(|n| self.has(*n)).collect();
        for layer in all.iter().filter_map(|n| Layer::of(when(was, *n, at)?)) {
            let n = &mut self.counts[layer as usize];
            *n = n.saturating_sub(1);
        }
        if !key.is_open() {
            let looked = self.asks.look_among(&view, key.at, touched);
            let mut new = self.take(picture, places, key, &looked);
            new.extend(says_when(&view, places, key, moved.iter().copied()));
            new.extend(moved.iter().copied().filter(|n| {
                let seen = places.seen(*n, at);
                seen.is_some_and(|s| self.classes.contains(&s.class))
            }));
            new.retain(|n| self.is_meant(places, *n, at) && self.set(*n));
            all.append(&mut new);
        }
        self.count(places, key.at, &all);
    }
}

/// What the thing `item` spawns in the month `at`, as a person reads it: what is tied to it, or else
/// what its class says; where that is something the game never shows, what this spawns in turn.
/// Nothing for most things.
pub(super) fn spawns(picture: &Picture, item: ItemId, at: usize) -> Option<String> {
    /// So many are named.
    const FEW: usize = 3;
    let (view, refs) = (picture.view(), picture.refs());
    let named = |of: ItemId, field: &str| -> Vec<Named> {
        let field = view.name_id(field);
        let mut all = refs.names(&view, &picture.words, of, at);
        all.retain(|n| Some(n.field) == field);
        all
    };
    let title = |class| picture.words.title(&view, class, at);
    let tied = named(item, LINKS).into_iter();
    let tied = tied.filter_map(|n| one_of(&view, n.item?, at)).map(title);
    let mut names: Vec<String> = Vec::new();
    let put = |names: &mut Vec<String>, name: String| {
        if !names.contains(&name) {
            names.push(name);
        }
    };
    tied.for_each(|name| put(&mut names, name));
    let mut all: Vec<ItemId> = Vec::new();
    if names.is_empty() {
        all.extend(one_of(&view, item, at));
    }
    let mut done = 0;
    while let Some(of) = all.get(done).copied() {
        done += 1;
        for n in named(of, SPAWNS).into_iter().filter(|n| n.gives) {
            let hidden = |i: &ItemId| one_like(picture, *i, month(at)).kind == UNSEEN;
            let more = n
                .item
                .filter(|i| hidden(i) && !named(*i, SPAWNS).is_empty());
            match more {
                Some(item) if !all.contains(&item) => all.push(item),
                Some(_) => {}
                None => put(&mut names, n.title),
            }
        }
    }
    let more = names.len().saturating_sub(FEW);
    names.truncate(FEW);
    let more = match more {
        0 => String::new(),
        n => format!(" and {} more", number(n)),
    };
    (!names.is_empty()).then(|| format!("Spawns {}{more}", names.join(", ")))
}

impl Reach {
    /// How far the things `all` reach seen from the month `at`: those that stand in it or were
    /// taken out just now, or when there are none, wherever they come or were.
    pub fn of(places: &Places, all: &[u32], at: u16) -> Self {
        let (mut here, mut ever) = (Self::default(), Self::default());
        for n in all {
            let (Some(spot), Some(when)) = (places.seen(*n, at), when(places, *n, at)) else {
                continue;
            };
            let away = matches!(when, When::Later | When::Past);
            if away { &mut ever } else { &mut here }.take(spot);
        }
        if here == Self::default() {
            ever
        } else {
            here
        }
    }

    fn take(&mut self, spot: &Spot) {
        let at = world(spot.cell, spot.frame.origin);
        let around = |was: Option<(DVec3, DVec3)>| {
            was.map_or((at, at), |(low, high)| (low.min(at), high.max(at)))
        };
        if spot.cell & 0xFFFF < 0x100 {
            self.land = Some(around(self.land));
        } else {
            let was = self.rooms.get(&spot.cell).copied();
            self.rooms.insert(spot.cell, around(was));
        }
    }

    /// Whether any of it is in a room: of a house on the land, or of a dungeon.
    pub fn has_rooms(&self) -> bool {
        !self.rooms.is_empty()
    }

    /// Where to look to see all of it, and the corners around it there: at a dungeon when all is
    /// in one, else at the land, on which a dungeon is where its mark is. `housed` says of a room
    /// whether it is a house's.
    pub fn look(&self, housed: impl Fn(u32) -> bool) -> Option<(Place, DVec3, DVec3)> {
        let join = |a: Option<(DVec3, DVec3)>, b: (DVec3, DVec3)| {
            a.map_or(b, |a| (a.0.min(b.0), a.1.max(b.1)))
        };
        let (mut land, mut deep) = (self.land, BTreeMap::new());
        for (cell, around) in &self.rooms {
            if housed(*cell) {
                land = Some(join(land, *around));
            } else {
                // LINT-OK: a cell's landblock is its high half.
                #[allow(clippy::cast_possible_truncation)]
                let block = (cell >> 16) as u16;
                deep.insert(block, join(deep.get(&block).copied(), *around));
            }
        }
        if let (None, 1, Some((block, around))) = (land, deep.len(), deep.first_key_value()) {
            return Some((Place::Dungeon(*block), around.0, around.1));
        }
        for block in deep.keys() {
            let middle = dereth_primitives::Vec3::new(96.0, 96.0, 0.0);
            let mark = world(u32::from(*block) << 16, middle);
            land = Some(join(land, (mark, mark)));
        }
        land.map(|(low, high)| (Place::Outdoors, low, high))
    }
}

/// Of a question that only says when, those of `all` it is so of: what stands somewhere is meant
/// as much as what it is one of.
fn says_when<'a>(
    view: &View<'_>,
    places: &'a Places,
    key: &'a Key,
    all: impl Iterator<Item = u32> + 'a,
) -> impl Iterator<Item = u32> + 'a {
    let only = key.among.is_none() && key.ask.terms.iter().all(|t| matches!(t.is, Is::When(_)));
    let mine: HashSet<ItemId> = view.draft.items().into_iter().collect();
    all.filter(move |n| {
        only && when(places, *n, month(key.at)).is_some_and(|w| {
            let mine = places.item(*n).is_some_and(|i| mine.contains(&i));
            key.ask.when(seen(w), mine)
        })
    })
}

/// How the annals say `when` of something that stands: the months themselves don't matter.
const fn seen(when: When) -> Seen {
    match when {
        When::New => Seen::New,
        When::Changed => Seen::Changed,
        When::Gone => Seen::Removed,
        When::Before => Seen::Earlier(0),
        When::Later => Seen::Later(0),
        When::Replaced | When::Past => Seen::Gone(0),
    }
}

/// A month's place as the view counts it.
pub(super) fn month(at: usize) -> u16 {
    u16::try_from(at).unwrap_or(u16::MAX)
}
