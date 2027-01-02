//! What the places of a world are called in a month, and where they are.
//!
//! No row says that a town is there. What leads to a place says what it is called: a portal to
//! Holtburg is called so, and the more of them lead to one spot, the surer that is its name. A name
//! that leads to many spots, none of them more than the others, is no place's. Which rows lead
//! somewhere, and which of their words are no part of a name, the schema says.
//!
//! A dungeon has nothing else to be known by, so it keeps the name also when others have it: a
//! question then says which is meant by its landblock. One that nothing else names is called what
//! the spells say that send someone there.
//!
//! How much a place matters is told by how many ways lead to it, how many of them there are in the
//! world and how many people trade there: a map has room for a few names.

use std::cmp::Reverse;
use std::collections::hash_map::Entry;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use crate::asking::quoted;
use crate::draft::View;
use crate::meaning::{fold, Leads, Test};
use crate::run::{Read, State};
use crate::schema::Schema;
use crate::stands::Point;
use crate::store::{ItemId, NameId};
use crate::value::Val;

/// How many landblocks around the one most ways lead to are the same place, when it is told whether
/// a name is a place's.
const AROUND: u8 = 2;
/// How many ways someone who trades at a place counts as much as: a town is where people trade, and
/// a few ways lead to the foot of any hill.
const TRADES: u32 = 10;
/// How long the side of a landblock is, in meters.
const SIDE: f64 = 192.0;

/// A place with a name.
#[derive(Clone, Debug, PartialEq)]
pub struct Site {
    pub name: String,
    /// Where one arrives there: the cell, and the point in meters of its landblock.
    pub cell: u32,
    pub at: [f64; 3],
    /// How much it matters beside others.
    pub weight: u32,
    /// Its name alone doesn't find it: others have it as well, or it is that of a house, or what
    /// only a spell says.
    pub shared: bool,
}

/// What leads elsewhere from wherever one of it stands, or is used.
#[derive(Clone, Debug, PartialEq)]
pub struct Passage {
    /// The class, or what is used.
    pub by: ItemId,
    /// What it is called itself, which needn't be a place's name.
    pub title: String,
    /// What stands as one of it, and where. Nothing does as long as something else has to bring it
    /// forth.
    pub from: Vec<(ItemId, Point)>,
    /// It is used, as a spell is, and stands nowhere.
    pub used: bool,
    pub to: Point,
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

/// The landblock `block` and those at most `far` from it, across and up.
fn around(block: u16, far: u8) -> impl Iterator<Item = u16> {
    let [x, y] = block.to_be_bytes();
    let run = move |v: u8| v.saturating_sub(far)..=v.saturating_add(far);
    run(x).flat_map(move |x| run(y).map(move |y| u16::from_be_bytes([x, y])))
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
        format!("in:{}", self.said())
    }

    /// How a question says which place it is: by its name, or by its landblock.
    #[must_use]
    pub fn said(&self) -> String {
        if self.shared {
            format!("{:04X}", self.block())
        } else {
            quoted(&self.name, &|_| false)
        }
    }

    /// What tells it from every other place: its name, and its landblock where that isn't enough.
    #[must_use]
    pub fn title(&self) -> String {
        if self.shared {
            format!("{} ({:04X})", self.name, self.block())
        } else {
            self.name.clone()
        }
    }

    /// The landblocks it reaches over: of one on the land those around it too.
    #[must_use]
    pub fn land(&self) -> BTreeSet<u16> {
        around(self.block(), u8::from(!self.is_inside())).collect()
    }
}

/// The places of a world that have a name in a month.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Atlas {
    /// Those that matter most come first.
    sites: Vec<Site>,
    /// By their names, as [`fold`] has them.
    by_name: HashMap<String, usize>,
    /// By the landblock one arrives in, and whether that is in its rooms.
    by_block: HashMap<(u16, bool), Vec<usize>>,
    passages: Vec<Passage>,
    /// The landblocks that have something on their land, and those that have something in rooms.
    open: HashSet<u16>,
    deep: HashSet<u16>,
}

/// Something that leads to a place.
struct Way {
    /// The class and its number, when one of it may stand somewhere.
    class: Option<(ItemId, i64)>,
    title: String,
    /// What it says the place is called.
    name: Option<String>,
    to: Point,
    of: Of,
}

/// Whose a way is.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Of {
    /// The place's that it leads to.
    Place,
    /// A house's.
    House,
    /// This thing's, which takes whoever it is used on there.
    Used(ItemId),
}

/// What stands in the world, as far as it says something of its places.
#[derive(Default)]
struct Standing {
    /// What stands as one of the classes that lead somewhere, by their numbers.
    by_class: HashMap<i64, Vec<(ItemId, Point)>>,
    /// How many who trade stand in each landblock.
    trades: BTreeMap<u16, u32>,
    /// The landblocks that have something on their land, and those that have something in rooms.
    open: HashSet<u16>,
    deep: HashSet<u16>,
}

impl Atlas {
    /// The places of the world of `view` at layer `at`. It takes as long as counting what stands
    /// in the world does.
    ///
    /// `sorts` is of which sort each spell is by the client's files of the month, by its number: the
    /// world doesn't say which of them send someone somewhere, and one that isn't there does not.
    #[must_use]
    pub fn of(view: &View<'_>, at: usize, sorts: &BTreeMap<i64, i64>) -> Self {
        let mut ways = ways(view, at);
        ways.extend(housed(view, at));
        ways.extend(sent(view, at, sorts));
        let mut sites = settle(&ways);
        let standing = standing(view, at, &ways);
        sites.extend(shared(&ways, &sites, &standing.open));
        for (site, by) in &mut sites {
            let stand = by.iter().filter_map(|w| ways[*w].class);
            let stand = stand.filter(|c| standing.by_class.contains_key(&c.1));
            site.weight += u32::try_from(stand.count()).unwrap_or(u32::MAX);
        }
        // Who trades does so at one place: of those around, the one most ways lead to.
        let mut near: HashMap<u16, Vec<usize>> = HashMap::new();
        for (i, (site, _)) in sites.iter().enumerate().filter(|s| !s.1 .0.is_inside()) {
            for block in site.land() {
                near.entry(block).or_default().push(i);
            }
        }
        let mut more = vec![0; sites.len()];
        for (block, n) in &standing.trades {
            let block = *block;
            let best = near.get(&block).into_iter().flatten();
            let best = best.max_by_key(|i| (sites[**i].0.weight, Reverse(**i)));
            if let Some(i) = best {
                more[*i] += n * TRADES;
            }
        }
        for ((site, _), more) in sites.iter_mut().zip(more) {
            site.weight += more;
        }
        let built = built(view, at);
        let deep = built.iter().map(Site::block);
        let deep = standing.deep.iter().copied().chain(deep).collect();
        for site in built {
            add(&mut sites, site);
        }
        Self {
            passages: passages(ways, &standing),
            open: standing.open,
            deep,
            ..Self::made(sites)
        }
    }

    /// The same, each mattering only by how many ways lead to it: as quick as looking at those.
    #[must_use]
    pub(crate) fn sketch(view: &View<'_>, at: usize) -> Self {
        Self::made(settle(&ways(view, at)))
    }

    fn made(sites: Vec<(Site, Vec<usize>)>) -> Self {
        let mut sites: Vec<Site> = sites.into_iter().map(|s| s.0).collect();
        sites.sort_by(|a, b| (b.weight, &a.name).cmp(&(a.weight, &b.name)));
        let own = sites.iter().enumerate().filter(|s| !s.1.shared);
        let mut by_name: HashMap<String, usize> = own.map(|(i, s)| (fold(&s.name), i)).collect();
        // One that several have finds none of them.
        let mut others: HashMap<String, Option<usize>> = HashMap::new();
        for (i, s) in sites.iter().enumerate().filter(|s| s.1.shared) {
            match others.entry(fold(&s.name)) {
                Entry::Occupied(mut e) => {
                    e.insert(None);
                }
                Entry::Vacant(e) => {
                    e.insert(Some(i));
                }
            }
        }
        for (name, i) in others {
            if let Some(i) = i {
                by_name.entry(name).or_insert(i);
            }
        }
        let mut by_block: HashMap<(u16, bool), Vec<usize>> = HashMap::new();
        for (i, s) in sites.iter().enumerate() {
            let at = (s.block(), s.is_inside());
            by_block.entry(at).or_default().push(i);
        }
        Self {
            sites,
            by_name,
            by_block,
            ..Self::default()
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

    /// The places of the landblock `block`, in its rooms or on its land: those that matter most
    /// first.
    fn at(&self, block: u16, inside: bool) -> impl Iterator<Item = &Site> {
        let all = self.by_block.get(&(block, inside)).into_iter().flatten();
        all.map(|i| &self.sites[*i])
    }

    /// The place called `name`, whatever its case, spaces and marks.
    #[must_use]
    pub fn called(&self, name: &str) -> Option<&Site> {
        self.by_name.get(&fold(name)).map(|i| &self.sites[*i])
    }

    /// The place on the land that is the nearest to `point`, when one is at most a landblock away.
    #[must_use]
    pub fn near(&self, point: Point) -> Option<&Site> {
        let [x, y] = point.block().to_be_bytes();
        // The square of how far it is.
        let far = |s: &Site| {
            let [to_x, to_y] = s.block().to_be_bytes();
            let part = |to: u8, own: u8, i: usize| {
                let far = (f64::from(to) - f64::from(own)) * SIDE + s.at[i] - point.at[i];
                far * far
            };
            part(to_x, x, 0) + part(to_y, y, 1)
        };
        let all = around(point.block(), 1).flat_map(|b| self.at(b, false));
        all.min_by(|a, b| far(a).total_cmp(&far(b)))
    }

    /// What the rooms of the landblock `block` are called: by a name that only they have, when
    /// they have one, and else by what most say, or the shortest that is said as often.
    #[must_use]
    pub fn beneath(&self, block: u16) -> Option<&Site> {
        let own = self.at(block, true).find(|s| !s.shared);
        own.or_else(|| {
            self.at(block, true)
                .min_by_key(|s| (Reverse(s.weight), s.name.len()))
        })
    }

    /// Whether anything stands on the land of the landblock `block`, so that its rooms may be a
    /// house's.
    #[must_use]
    pub fn is_open(&self, block: u16) -> bool {
        self.open.contains(&block)
    }

    /// Whether what stands in the landblock `block` stands in rooms, all of it: it is a dungeon.
    #[must_use]
    pub fn is_dungeon(&self, block: u16) -> bool {
        self.deep.contains(&block) && !self.is_open(block)
    }

    /// What leads into the rooms of the landblock `block` from elsewhere, or is used to get there.
    pub fn ways_in(&self, block: u16) -> impl Iterator<Item = &Passage> {
        self.passages.iter().filter(move |p| {
            let within = |f: &(ItemId, Point)| f.1.is_inside() && f.1.block() == block;
            let alone = !p.from.is_empty() && p.from.iter().all(within);
            p.to.is_inside() && p.to.block() == block && !alone
        })
    }

    /// What leads elsewhere from the rooms of the landblock `block`, with that of it which stands
    /// there.
    pub fn ways_out(&self, block: u16) -> impl Iterator<Item = (&Passage, ItemId)> {
        self.passages.iter().filter_map(move |p| {
            let stays = p.to.is_inside() && p.to.block() == block;
            let mut from = p.from.iter().filter(|_| !stays);
            let there = from.find(|(_, f)| f.is_inside() && f.block() == block)?;
            Some((p, there.0))
        })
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

/// The dungeons that the world's own updates have built by layer `at`, by the names they were given
/// there, whether anything leads to them yet or not.
fn built(view: &View<'_>, at: usize) -> Vec<Site> {
    let mut all: BTreeMap<u16, String> = BTreeMap::new();
    for l in (0..=at).flat_map(|layer| view.annals.landblocks(layer)) {
        all.extend(l.dungeon.map(|name| (l.block, name)));
    }
    let site = |(block, name)| Site {
        name,
        cell: u32::from(block) << 16 | 0x100,
        at: [0.0; 3],
        weight: 1,
        shared: false,
    };
    all.into_iter().map(site).collect()
}

/// Puts `built` among `sites`: what its rooms are called before all that leads there, unless that
/// says the same.
fn add(sites: &mut Vec<(Site, Vec<usize>)>, mut built: Site) {
    let name = fold(&built.name);
    let here = |s: &Site| s.is_inside() && s.block() == built.block();
    if sites.iter().any(|(s, _)| here(s) && fold(&s.name) == name) {
        return;
    }
    let most = sites.iter().filter(|(s, _)| here(s)).map(|s| s.0.weight);
    built.weight += most.max().unwrap_or(0);
    built.shared = sites.iter().any(|(s, _)| fold(&s.name) == name);
    sites.push((built, Vec::new()));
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

/// Everything that leads to a place in the month at `at`.
fn ways(view: &View<'_>, at: usize) -> Vec<Way> {
    let schema = &view.annals.schema;
    let leads = |k: u8| schema.meaning.kind(k)?.leads.as_ref();
    let title = |item, state: &State| {
        let field = schema.names_by(view.kind_of(item))?;
        value(view, state, field)?.str().map(str::to_owned)
    };
    // What says itself where it leads.
    let items_of = items(view, |k| matches!(leads(k), Some(Leads::To { .. })));
    let says = |k| match leads(k)? {
        Leads::To { field, .. } => view.name_id(field),
        _ => None,
    };
    let mut out = view.at(&having(view, items_of, says), at, |item, state| {
        let kind = view.kind_of(item);
        let Some(Leads::To {
            field,
            cell,
            at,
            names,
        }) = leads(kind)
        else {
            return None;
        };
        let Val::Table(to) = value(view, state, field)? else {
            return None;
        };
        let point: Vec<f64> = to.get(at)?.list()?.iter().map_while(Val::number).collect();
        let title = title(item, state)?;
        Some(Way {
            class: own(view, kind, state).map(|n| (item, n)),
            name: names.of(&title),
            title,
            to: Point {
                cell: u32::try_from(to.get(cell)?.int()?).ok()?,
                at: point.try_into().ok()?,
            },
            of: Of::Place,
        })
    });
    // What leads as another does.
    let by_class: HashMap<i64, Point> = (out.iter())
        .filter_map(|w| Some((w.class?.1, w.to)))
        .collect();
    let items_as = items(view, |k| matches!(leads(k), Some(Leads::As(_))));
    out.extend(view.at(&items_as, at, |item, state| {
        let Some(Leads::As(field)) = leads(view.kind_of(item)) else {
            return None;
        };
        let title = title(item, state)?;
        Some(Way {
            class: None,
            name: Some(title.clone()),
            title,
            to: *by_class.get(&value(view, state, field)?.int()?)?,
            of: Of::Place,
        })
    }));
    out
}

/// What leads from one part of a house to the other in the month at `at`.
fn housed(view: &View<'_>, at: usize) -> Vec<Way> {
    let schema = &view.annals.schema;
    let mut out = Vec::new();
    for kind in 0..u8::try_from(schema.kinds.len()).unwrap_or(u8::MAX) {
        let leads = schema.meaning.kind(kind).and_then(|k| k.leads.as_ref());
        let (
            Some(Leads::From {
                of,
                by,
                cell,
                point,
            }),
            Some(class),
        ) = (leads, schema.classes())
        else {
            continue;
        };
        let classes = items(view, |k| k == class);
        let classes = having(view, classes, |_| view.name_id(by));
        let classes: HashMap<i64, (ItemId, i64, String)> = view
            .at(&classes, at, |item, state| {
                let title = value(view, state, schema.names_by(class)?)?.str()?;
                let number = value(view, state, by)?.int()?;
                let title = format!("{title} {number}");
                Some((number, (item, own(view, class, state)?, title)))
            })
            .into_iter()
            .collect();
        out.extend(view.at(&items(view, |k| k == kind), at, |_, state| {
            let field = |f: &str| value(view, state, f);
            let (item, number, title) = classes.get(&field(of)?.int()?)?;
            Some(Way {
                class: Some((*item, *number)),
                title: title.clone(),
                name: Some(title.clone()),
                to: Point {
                    cell: u32::try_from(field(cell)?.int()?).ok()?,
                    at: point.of(&field)?,
                },
                of: Of::House,
            })
        }));
    }
    out
}

/// What takes whoever it is used on to a place in the month at `at`, when it is of one of the sorts
/// that do: `sorts` says of which each is. Not what goes to a place that only stands in for one
/// nobody knows.
fn sent(view: &View<'_>, at: usize, sorts: &BTreeMap<i64, i64>) -> Vec<Way> {
    let schema = &view.annals.schema;
    let sends = |k: u8| match schema.meaning.kind(k)?.leads.as_ref()? {
        Leads::Sends {
            cell,
            point,
            sorts,
            names,
        } => Some((cell, point, sorts, names)),
        _ => None,
    };
    let all = items(view, |k| !sorts.is_empty() && sends(k).is_some());
    let all = having(view, all, |k| view.name_id(sends(k)?.0));
    view.at(&all, at, |item, state| {
        let kind = view.kind_of(item);
        let (cell, point, does, names) = sends(kind)?;
        let sort = sorts.get(&own(view, kind, state)?)?;
        let field = |f: &str| value(view, state, f);
        let said = state.get(view.name_id(cell)?)?;
        let cell = u32::try_from(field(cell)?.int()?).ok()?;
        let title = field(schema.names_by(kind)?)?.str()?.to_owned();
        let sends = does.contains(sort) && cell != 0 && !view.is_stand_in(said.row, said.name);
        sends.then_some(Way {
            class: None,
            name: names.of(&title),
            title,
            to: Point {
                cell,
                at: point.of(&field)?,
            },
            of: Of::Used(item),
        })
    })
}

/// Those of `items` a row of which has the field that `field` gives for their kind: of all there
/// are, a few.
fn having(
    view: &View<'_>,
    items: Vec<ItemId>,
    field: impl Fn(u8) -> Option<NameId>,
) -> Vec<ItemId> {
    use rayon::prelude::*;
    let kinds = 0..u8::try_from(view.annals.schema.kinds.len()).unwrap_or(u8::MAX);
    let fields: Vec<Option<NameId>> = kinds.map(field).collect();
    let has = |rows: &mut Vec<_>, item: &ItemId| {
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
        .map_init(Vec::new, |rows, item| has(rows, &item).then_some(item))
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
    for (i, w) in ways.iter().enumerate().filter(|w| w.1.of == Of::Place) {
        if let Some(name) = &w.name {
            named.entry(fold(name)).or_default().push(i);
        }
    }
    let all = named.into_iter().filter(|(name, _)| !name.is_empty());
    all.filter_map(|(_, all)| {
        let to = |i: &usize| (ways[*i].to.is_inside(), ways[*i].to.block());
        let mut spots = BTreeMap::new();
        let mut names = BTreeMap::new();
        for i in &all {
            *spots.entry(to(i)).or_default() += 1;
            *names.entry(ways[*i].name.as_deref()?).or_default() += 1;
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
            cell: ways[first].to.cell,
            at: ways[first].to.at,
            weight: u32::try_from(mine.len()).unwrap_or(u32::MAX),
            shared: false,
        };
        (mine.len() * 2 >= of).then_some((site, mine))
    })
    .collect()
}

/// The dungeons that `ways` lead to by a name which isn't theirs among `sites`, because others have
/// it too, and those beneath the houses: the other part of a house is on a landblock that is `open`.
/// And those that nothing names but what is used: a spell says what the room is that it leads to,
/// and what something else says is rather the name of them all.
fn shared(
    ways: &[Way],
    sites: &[(Site, Vec<usize>)],
    open: &HashSet<u16>,
) -> Vec<(Site, Vec<usize>)> {
    let own: HashSet<(String, u16)> = (sites.iter())
        .map(|(s, _)| (fold(&s.name), s.block()))
        .collect();
    let mut all: BTreeMap<(String, u16), Vec<usize>> = BTreeMap::new();
    let mut named: HashSet<u16> = HashSet::new();
    for (i, w) in ways.iter().enumerate().filter(|w| w.1.to.is_inside()) {
        let (block, Some(name)) = (w.to.block(), &w.name) else {
            continue;
        };
        // What is used comes last in `ways`: by then it is known what has a name.
        let is = match w.of {
            Of::Place => true,
            Of::House => !open.contains(&block),
            Of::Used(_) => !named.contains(&block),
        };
        if is {
            all.entry((fold(name), block)).or_default().push(i);
            if !matches!(w.of, Of::Used(_)) {
                named.insert(block);
            }
        }
    }
    all.retain(|of, _| !of.0.is_empty() && !own.contains(of));
    let site = |by: Vec<usize>| {
        let first = &ways[by[0]];
        let site = Site {
            name: first.name.clone()?,
            cell: first.to.cell,
            at: first.to.at,
            // Whoever looks for a place means a house's last.
            weight: match first.of {
                Of::House => 0,
                _ => u32::try_from(by.len()).unwrap_or(u32::MAX),
            },
            shared: true,
        };
        Some((site, by))
    };
    all.into_values().filter_map(site).collect()
}

/// What stands in the month at `at` that leads somewhere by one of `ways`, or trades.
fn standing(view: &View<'_>, at: usize, ways: &[Way]) -> Standing {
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
    let who: HashSet<i64> = who.into_iter().collect();
    let leads: HashSet<i64> = ways.iter().filter_map(|w| Some(w.class?.1)).collect();
    let there = items(view, |k| schema.stands(k).is_some());
    let there = view.at(&there, at, |item, state| {
        let [cell, point, what] = schema.stands(view.kind_of(item))?;
        let cell = u32::try_from(value(view, state, cell)?.int()?).ok()?;
        let class = value(view, state, what).and_then(Val::int);
        let leads = class.filter(|c| leads.contains(c)).and_then(|class| {
            let at = value(view, state, point)?.list()?;
            let at: Vec<f64> = at.iter().map_while(Val::number).collect();
            let at = at.try_into().ok()?;
            Some((class, item, Point { cell, at }))
        });
        Some((cell, class.is_some_and(|c| who.contains(&c)), leads))
    });
    let mut out = Standing::default();
    for (cell, trades, leads) in there {
        let set = match cell & 0xFFFF {
            ..0x100 => &mut out.open,
            _ => &mut out.deep,
        };
        set.insert(block_of(cell));
        if trades {
            *out.trades.entry(block_of(cell)).or_default() += 1;
        }
        if let Some((class, item, point)) = leads {
            out.by_class.entry(class).or_default().push((item, point));
        }
    }
    out
}

/// The ways of `ways` that something leads which is used or may stand somewhere, with where one of
/// it does: first by what they are called.
fn passages(ways: Vec<Way>, standing: &Standing) -> Vec<Passage> {
    let of = |w: Way| {
        let used = match w.of {
            Of::Used(item) => Some(item),
            _ => None,
        };
        let from = w.class.and_then(|(_, n)| standing.by_class.get(&n));
        // Each part of a house leads to the other.
        let from = from.into_iter().flatten();
        let from = from.filter(|f| w.of != Of::House || f.1.block() != w.to.block());
        Some(Passage {
            by: used.or(w.class.map(|c| c.0))?,
            title: w.title,
            from: from.copied().collect(),
            used: used.is_some(),
            to: w.to,
        })
    };
    let mut out: Vec<Passage> = ways.into_iter().filter_map(of).collect();
    out.sort_by(|a, b| (&a.title, a.by).cmp(&(&b.title, b.by)));
    out
}
