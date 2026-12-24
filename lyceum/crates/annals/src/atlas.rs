//! What the places of a world are called in a month, and where they are.
//!
//! No row says that a town is there. What leads to a place says what it is called: a portal to
//! Holtburg is called so, and the more of them lead to one spot, the surer that is its name. A name
//! that leads to many spots, none of them more than the others, is no place's. Which rows lead
//! somewhere, and which of their words are no part of a name, the schema says.
//!
//! How much a place matters is told by how many ways lead to it, how many of them there are in the
//! world and how many people trade there: a map has room for a few names.

use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use crate::asking::quoted;
use crate::draft::View;
use crate::meaning::{fold, Leads, Test};
use crate::run::{Read, State};
use crate::schema::Schema;
use crate::store::{ItemId, NameId};
use crate::value::Val;

/// How many landblocks around the one most ways lead to are the same place, when it is told whether
/// a name is a place's.
const AROUND: u8 = 2;
/// How many ways someone who trades at a place counts as much as: a town is where people trade, and
/// a few ways lead to the foot of any hill.
const TRADES: u32 = 10;

/// A place with a name.
#[derive(Clone, Debug, PartialEq)]
pub struct Site {
    pub name: String,
    /// Where one arrives there: the cell, and the point in meters of its landblock.
    pub cell: u32,
    pub at: [f64; 3],
    /// How much it matters beside others.
    pub weight: u32,
}

/// The landblock of a cell.
// LINT-OK: a cell's landblock is its high half.
#[allow(clippy::cast_possible_truncation)]
const fn block_of(cell: u32) -> u16 {
    (cell >> 16) as u16
}

/// Whether `a` is at most `far` landblocks from `b`, across and up.
const fn is_near(a: u16, b: u16, far: u8) -> bool {
    let [ax, ay] = a.to_be_bytes();
    let [bx, by] = b.to_be_bytes();
    ax.abs_diff(bx) <= far && ay.abs_diff(by) <= far
}

impl Site {
    /// The landblock one arrives in.
    #[must_use]
    pub const fn block(&self) -> u16 {
        block_of(self.cell)
    }

    /// Whether it is made of rooms: a dungeon, or the inside of a house.
    #[must_use]
    pub const fn is_inside(&self) -> bool {
        self.cell & 0xFFFF >= 0x100
    }

    /// What a question asks for with to find what stands there: `in:"Glenden Wood"`.
    #[must_use]
    pub fn asks(&self) -> String {
        format!("in:{}", quoted(&self.name, &|_| false))
    }

    /// The landblocks it reaches over: of one on the land those around it too.
    #[must_use]
    pub fn land(&self) -> BTreeSet<u16> {
        let [x, y] = self.block().to_be_bytes();
        let far = u8::from(!self.is_inside());
        let run = |v: u8| v.saturating_sub(far)..=v.saturating_add(far);
        run(x)
            .flat_map(|x| run(y).map(move |y| u16::from_be_bytes([x, y])))
            .collect()
    }
}

/// The places of a world that have a name in a month.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Atlas {
    /// Those that matter most come first.
    sites: Vec<Site>,
    /// By their names, as [`fold`] has them.
    by_name: HashMap<String, usize>,
}

/// Something that leads to a place and says its name.
struct Way {
    /// The number of the class, which others may lead as and which may stand somewhere.
    class: Option<i64>,
    name: String,
    cell: u32,
    at: [f64; 3],
}

impl Way {
    const fn is_inside(&self) -> bool {
        self.cell & 0xFFFF >= 0x100
    }
}

impl Atlas {
    /// The places of the world of `view` at layer `at`. It takes as long as counting what stands
    /// in the world does.
    #[must_use]
    pub fn of(view: &View<'_>, at: usize) -> Self {
        let ways = ways(view, at);
        let mut sites = settle(&ways);
        let (standing, trades) = stands(view, at, &ways);
        for (site, by) in &mut sites {
            let stand = by.iter().filter_map(|w| ways[*w].class);
            let stand = stand.filter(|c| standing.contains(c)).count();
            site.weight += u32::try_from(stand).unwrap_or(u32::MAX);
        }
        // Who trades does so at one place: of those around, the one most ways lead to.
        let mut near: HashMap<u16, Vec<usize>> = HashMap::new();
        for (i, (site, _)) in sites.iter().enumerate().filter(|s| !s.1 .0.is_inside()) {
            for block in site.land() {
                near.entry(block).or_default().push(i);
            }
        }
        let mut more = vec![0; sites.len()];
        for (block, n) in trades {
            let best = near.get(&block).into_iter().flatten();
            let best = best.max_by_key(|i| (sites[**i].0.weight, Reverse(**i)));
            if let Some(i) = best {
                more[*i] += n * TRADES;
            }
        }
        for ((site, _), more) in sites.iter_mut().zip(more) {
            site.weight += more;
        }
        Self::made(sites)
    }

    /// The same, each mattering only by how many ways lead to it: as quick as looking at those.
    #[must_use]
    pub(crate) fn sketch(view: &View<'_>, at: usize) -> Self {
        Self::made(settle(&ways(view, at)))
    }

    fn made(sites: Vec<(Site, Vec<usize>)>) -> Self {
        let mut sites: Vec<Site> = sites.into_iter().map(|s| s.0).collect();
        sites.sort_by(|a, b| (b.weight, &a.name).cmp(&(a.weight, &b.name)));
        let by_name = sites.iter().enumerate();
        Self {
            by_name: by_name.map(|(i, s)| (fold(&s.name), i)).collect(),
            sites,
        }
    }

    /// Whether a change of a thing of the kind at `kind` may give a place another name, or make it
    /// matter more.
    #[must_use]
    pub fn hears(schema: &Schema, kind: u8) -> bool {
        let says = schema.meaning.kind(kind);
        says.is_some_and(|k| k.leads.is_some() || k.trades.is_some())
    }

    /// Every place, those that matter most first.
    #[must_use]
    pub fn sites(&self) -> &[Site] {
        &self.sites
    }

    /// The place called `name`, whatever its case, spaces and marks.
    #[must_use]
    pub fn called(&self, name: &str) -> Option<&Site> {
        self.by_name.get(&fold(name)).map(|i| &self.sites[*i])
    }

    /// What the rooms of the landblock `block` are called.
    #[must_use]
    pub fn beneath(&self, block: u16) -> Option<&Site> {
        let is = |s: &&Site| s.is_inside() && s.block() == block;
        self.sites.iter().find(is)
    }

    /// The places whose name begins as `typed` does, and then those with a word that does: at most
    /// `most`.
    #[must_use]
    pub fn like(&self, typed: &str, most: usize) -> Vec<&Site> {
        let typed = fold(typed);
        let first = |s: &&Site| fold(&s.name).starts_with(&typed);
        let later = |s: &&Site| {
            let mut words = s.name.split_whitespace();
            !first(s) && words.any(|w| fold(w).starts_with(&typed))
        };
        let all = self.sites.iter();
        let all = all.clone().filter(first).chain(all.filter(later));
        all.take(most).collect()
    }
}

/// The items of the kinds for which `is`, those only the draft has among them.
fn items(view: &View<'_>, is: impl Fn(u8) -> bool) -> Vec<ItemId> {
    let kinds = 0..u8::try_from(view.annals.schema.kinds.len()).unwrap_or(u8::MAX);
    let kinds: Vec<u8> = kinds.filter(|k| is(*k)).collect();
    let made = view.draft.made(view.annals);
    let made = made.filter(|i| kinds.contains(&view.kind_of(*i)));
    let own = kinds.iter().flat_map(|k| view.annals.of_kind(*k));
    own.copied().chain(made).collect()
}

/// The value of `field` in `state`.
fn value<'v>(view: &'v View<'_>, state: &State, field: &str) -> Option<Val<'v>> {
    Some(view.value(state.get(view.name_id(field)?)?.value))
}

/// The number of the class `state` is of, for one of the kind `kind`.
fn own(view: &View<'_>, kind: u8, state: &State) -> Option<i64> {
    value(view, state, view.annals.schema.own_number(kind)?)?.int()
}

/// Everything that leads to a place in the month at `at` and says what it is called.
fn ways(view: &View<'_>, at: usize) -> Vec<Way> {
    let schema = &view.annals.schema;
    let leads = |k: u8| schema.meaning.kind(k)?.leads.as_ref();
    let mut out = Vec::new();
    let mut by_class: HashMap<i64, (u32, [f64; 3])> = HashMap::new();
    // What says itself where it leads, and then what leads as another does.
    for own_word in [true, false] {
        let is = |k: u8| leads(k).is_some_and(|l| matches!(l, Leads::To { .. }) == own_word);
        let mut items = items(view, is);
        if own_word {
            items = saying(view, items);
        }
        let found = view.at(&items, at, |item, state| {
            let kind = view.kind_of(item);
            let class = own(view, kind, state);
            let title = value(view, state, schema.names_by(kind)?)?.str()?;
            let (name, (cell, at)) = match leads(kind)? {
                Leads::To {
                    field,
                    cell,
                    at,
                    names,
                } => {
                    let Val::Table(to) = value(view, state, field)? else {
                        return None;
                    };
                    let point: Vec<f64> =
                        to.get(at)?.list()?.iter().map_while(Val::number).collect();
                    let cell = u32::try_from(to.get(cell)?.int()?).ok()?;
                    (names.of(title), (cell, <[f64; 3]>::try_from(point).ok()?))
                }
                Leads::As(field) => {
                    let class = value(view, state, field)?.int()?;
                    (Some(title.to_owned()), *by_class.get(&class)?)
                }
            };
            Some((class, name, cell, at))
        });
        for (class, name, cell, at) in found {
            if let Some(class) = class.filter(|_| own_word) {
                by_class.insert(class, (cell, at));
            }
            if let Some(name) = name {
                let class = class.filter(|_| own_word);
                out.push(Way {
                    class,
                    name,
                    cell,
                    at,
                });
            }
        }
    }
    out
}

/// Those of `items` a row of which says where they lead: of all there are, a few.
fn saying(view: &View<'_>, items: Vec<ItemId>) -> Vec<ItemId> {
    use rayon::prelude::*;
    let schema = &view.annals.schema;
    let kinds = 0..u8::try_from(schema.kinds.len()).unwrap_or(u8::MAX);
    let fields: Vec<Option<NameId>> = kinds
        .map(|k| match schema.meaning.kind(k)?.leads.as_ref()? {
            Leads::To { field, .. } => view.name_id(field),
            Leads::As(_) => None,
        })
        .collect();
    let says = |rows: &mut Vec<_>, item: &ItemId| {
        let Some(name) = fields[usize::from(view.kind_of(*item))] else {
            return false;
        };
        rows.clear();
        view.rows_into(*item, rows);
        rows.iter()
            .any(|(row, id)| view.fields(row, *id).0.binary_search(&name.0).is_ok())
    };
    items
        .into_par_iter()
        .with_min_len(1024)
        .map_init(Vec::new, |rows, item| says(rows, &item).then_some(item))
        .flatten_iter()
        .collect()
}

/// What is counted most often; of two alike, the first.
fn most<T: Ord>(counts: BTreeMap<T, u32>) -> Option<T> {
    let best = counts.into_iter().rev().max_by_key(|c| c.1);
    best.map(|b| b.0)
}

/// The places `ways` lead to, each with those that say its name: how many they are is what it
/// weighs so far.
fn settle(ways: &[Way]) -> Vec<(Site, Vec<usize>)> {
    let mut named: BTreeMap<String, Vec<usize>> = BTreeMap::new();
    for (i, w) in ways.iter().enumerate() {
        named.entry(fold(&w.name)).or_default().push(i);
    }
    let all = named.into_iter().filter(|(name, _)| !name.is_empty());
    all.filter_map(|(_, all)| {
        let to = |i: &usize| (ways[*i].is_inside(), block_of(ways[*i].cell));
        let mut spots = BTreeMap::new();
        let mut names = BTreeMap::new();
        for i in &all {
            *spots.entry(to(i)).or_default() += 1;
            *names.entry(ways[*i].name.as_str()).or_default() += 1;
        }
        let (inside, block) = most(spots)?;
        let is = |i: &usize| {
            let (own, b) = to(i);
            own == inside && is_near(b, block, AROUND)
        };
        let of = all.len();
        let first = all.iter().find(|i| to(i) == (inside, block)).copied()?;
        let mine: Vec<usize> = all.into_iter().filter(is).collect();
        let site = Site {
            name: most(names)?.to_owned(),
            cell: ways[first].cell,
            at: ways[first].at,
            weight: u32::try_from(mine.len()).unwrap_or(u32::MAX),
        };
        (mine.len() * 2 >= of).then_some((site, mine))
    })
    .collect()
}

/// The classes of those that lead somewhere which stand in the world, and how many who trade stand
/// in each landblock.
fn stands(view: &View<'_>, at: usize, ways: &[Way]) -> (HashSet<i64>, BTreeMap<u16, u32>) {
    let schema = &view.annals.schema;
    let trades = |k: u8| schema.meaning.kind(k)?.trades.as_deref();
    let who = items(view, |k| trades(k).is_some());
    let who = view.at(&who, at, |item, state| {
        let kind = view.kind_of(item);
        let row = |f: &str| value(view, state, f);
        let is = |t: &Test| t.holds(None, &row, &|_| false);
        let class = own(view, kind, state)?;
        trades(kind)?.iter().all(is).then_some(class)
    });
    let mut looked: HashMap<i64, bool> = ways
        .iter()
        .filter_map(|w| Some((w.class?, false)))
        .collect();
    looked.extend(who.into_iter().map(|c| (c, true)));
    let there = items(view, |k| schema.stands(k).is_some());
    let there = view.at(&there, at, |item, state| {
        let [cell, _, what] = schema.stands(view.kind_of(item))?;
        let class = value(view, state, what)?.int()?;
        let trades = *looked.get(&class)?;
        let cell = u32::try_from(value(view, state, cell)?.int()?).ok()?;
        Some((class, trades, block_of(cell)))
    });
    let (mut standing, mut who) = (HashSet::new(), BTreeMap::new());
    for (class, trades, block) in there {
        standing.insert(class);
        if trades {
            *who.entry(block).or_default() += 1;
        }
    }
    (standing, who)
}
