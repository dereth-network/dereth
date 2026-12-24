//! What belongs to a thing that a change has come earlier than the world did. A blade that is had
//! in January already is of no use while the smith who sells it still comes in March: what gave it
//! where it came from ([`Refs::uses`]) belongs to it, and what gives that, up to where something
//! stands in the world; and so does whatever any of them needs and the month hasn't got.

use std::collections::{BTreeMap, BTreeSet, HashSet, VecDeque};

use crate::draft::View;
use crate::lists::{entries, Entry};
use crate::refs::Refs;
use crate::run::Read;
use crate::store::{ItemId, NameId};
use crate::value::{list_of, Val};
use crate::work::{Turn, What};

/// The most things looked at: what more belongs to is no matter of one press.
const MOST: usize = 2000;

/// What belongs to some things, and isn't in the month yet.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Along {
    /// Things that come later, in the order they were found.
    pub things: Vec<ItemId>,
    /// Lists of things the month has that name one of them later: each with the entries that do.
    pub lists: Vec<Longer>,
    /// Things that name one of them in another way: what they are then can't be had by halves.
    pub others: Vec<ItemId>,
    /// Whether there is more than was looked at.
    pub more: bool,
}

/// A list with entries it only has later.
#[derive(Clone, Debug, PartialEq)]
pub struct Longer {
    pub item: ItemId,
    pub field: NameId,
    /// How many entries it gets.
    pub gets: usize,
    pub was: Option<toml::Value>,
    pub now: toml::Value,
}

/// What is asked of one thing.
#[derive(Clone, Copy)]
enum Ask {
    /// What gives it, and what it needs.
    Both,
    /// Only what it needs.
    Needs,
}

impl Along {
    /// What belongs to those of `items` the view has in the month at `at`, and the world only in a
    /// later one.
    #[must_use]
    pub fn of(view: &View<'_>, refs: &Refs, items: &[ItemId], at: usize) -> Self {
        let mut out = Self::default();
        let mut found = Found {
            view,
            refs,
            at,
            had: items.iter().copied().collect(),
            queue: VecDeque::new(),
            lists: BTreeMap::new(),
            others: BTreeSet::new(),
        };
        for item in items {
            if let Some(from) = found.comes(*item).filter(|_| found.is_here(*item)) {
                found.queue.push_back((*item, from, Ask::Both));
            }
        }
        while let Some((item, from, ask)) = found.queue.pop_front() {
            if found.had.len() > items.len() + MOST {
                out.more = true;
                break;
            }
            if matches!(ask, Ask::Both) {
                found.givers(item, from, &mut out);
            }
            found.needs(item, from, &mut out);
        }
        let (lists, others) = (found.lists, found.others);
        for ((item, field), gets) in lists {
            out.lists.extend(longer(view, item, field, &gets, at));
        }
        out.others = others.into_iter().collect();
        out
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.things.is_empty() && self.lists.is_empty()
    }

    /// Everything it has or changes, the things that come first.
    #[must_use]
    pub fn items(&self) -> Vec<ItemId> {
        let mut out = self.things.clone();
        out.extend(self.lists.iter().map(|l| l.item));
        out.dedup();
        out
    }

    /// What has all of it in the month.
    #[must_use]
    pub fn acts(&self, view: &View<'_>) -> Vec<What> {
        let name = |i: ItemId| view.item_name(i).to_owned();
        let bring = self.things.iter().map(|i| What::Bring { item: name(*i) });
        let mut out: Vec<What> = bring.collect();
        for l in &self.lists {
            let turn = Turn {
                field: view.name(l.field).to_owned(),
                was: l.was.clone(),
                now: Some(l.now.clone()),
                since: None,
            };
            let item = name(l.item);
            match out.last_mut() {
                Some(What::Set { item: of, fields }) if *of == item => fields.push(turn),
                _ => out.push(What::Set {
                    item,
                    fields: vec![turn],
                }),
            }
        }
        out
    }
}

struct Found<'a, 'v> {
    view: &'a View<'v>,
    refs: &'a Refs,
    at: usize,
    had: HashSet<ItemId>,
    queue: VecDeque<(ItemId, usize, Ask)>,
    /// The entries a list gets, each by the month it is taken from and its place in it then.
    lists: BTreeMap<(ItemId, NameId), BTreeSet<(usize, usize)>>,
    others: BTreeSet<ItemId>,
}

impl Found<'_, '_> {
    fn is_here(&self, item: ItemId) -> bool {
        self.refs.there(item).has(self.at)
    }

    /// The month the world has `item` from by itself, when that is a later one.
    fn comes(&self, item: ItemId) -> Option<usize> {
        let first = self.refs.there_by_itself(item).first().map(usize::from);
        first.filter(|f| *f > self.at)
    }

    /// Has `item` belong, which the month hasn't got: when it comes later and is there still.
    fn takes(&mut self, item: ItemId, ask: Ask, out: &mut Along) -> bool {
        if self.had.contains(&item) {
            return true;
        }
        let Some(from) = self.comes(item) else {
            return false;
        };
        self.had.insert(item);
        out.things.push(item);
        self.queue.push_back((item, from, ask));
        true
    }

    /// What gives `item` in the month at `from`: sells, makes, drops or places it. What is there
    /// only for others, as a place in the world is, belongs to all it names.
    fn givers(&mut self, item: ItemId, from: usize, out: &mut Along) {
        let (view, schema) = (self.view, &self.view.annals.schema);
        let name = view.item_name(item);
        let already: HashSet<_> = (self.refs.uses(view, item, self.at).iter())
            .map(|u| (u.item, u.field))
            .collect();
        for u in self.refs.uses(view, item, from) {
            let nameless = schema.names_by(view.kind_of(u.item)).is_none();
            if u.item == item || already.contains(&(u.item, u.field)) || !(u.gives || nameless) {
                continue;
            }
            if self.is_here(u.item) {
                // One that is there gets what its list has of it then.
                let ways = self.refs.ways(view, &u, name, from);
                let places: Option<Vec<usize>> = ways.iter().map(|w| place(w)).collect();
                match places.filter(|p| !p.is_empty()) {
                    Some(places) => {
                        let gets = self.lists.entry((u.item, u.field)).or_default();
                        gets.extend(places.into_iter().map(|p| (from, p)));
                    }
                    None => drop(self.others.insert(u.item)),
                }
                continue;
            }
            // It comes as it first is, which must be with this.
            let first = self.comes(u.item);
            let gave = |f| {
                let first = self.refs.uses(view, item, f);
                f == from || first.iter().any(|g| (g.item, g.field) == (u.item, u.field))
            };
            let belongs = self.had.contains(&u.item) || first.is_some_and(gave);
            if !belongs || !self.takes(u.item, Ask::Both, out) {
                self.others.insert(u.item);
            }
        }
    }

    /// What `item`, as it is in the month at `from`, needs and the month hasn't got.
    fn needs(&mut self, item: ItemId, from: usize, out: &mut Along) {
        for named in self.refs.needs(self.view, item, from) {
            if !self.is_here(named) {
                self.takes(named, Ask::Needs, out);
            }
        }
    }
}

/// The place in its list of the entry the way `path` goes into, when that itself says it.
fn place(path: &str) -> Option<usize> {
    let (_, rest) = path.split_once('[')?;
    let (place, rest) = rest.split_once(']')?;
    (!rest.contains('[')).then(|| place.parse().ok())?
}

/// The list `field` of `item` in the month at `at` with the entries `gets` more, each from a later
/// month and its place in it then.
fn longer(
    view: &View<'_>,
    item: ItemId,
    field: NameId,
    gets: &BTreeSet<(usize, usize)>,
    at: usize,
) -> Option<Longer> {
    let list = |at: usize| Some(view.value(view.state(item, at).get(field)?.value));
    let was = list(at);
    let mut all: Vec<Entry<'_>> = was.map_or_else(Vec::new, entries);
    let had = all.len();
    for (from, place) in gets {
        let new = list(*from)
            .map_or_else(Vec::new, entries)
            .get(*place)
            .copied();
        // As often as it stands there, but not again what stands here.
        all.extend(new.filter(|e| !all[..had].contains(e)));
    }
    let now = list_of(&all);
    (all.len() > had).then(|| Longer {
        item,
        field,
        gets: all.len() - had,
        was: was.map(Val::to_toml),
        now: Val::read(&now).to_toml(),
    })
}
