//! Finding the things a question ([`Ask`]) is about, among all a world has ever had, as they stand
//! at a layer.

use std::borrow::Cow;
use std::collections::{BTreeSet, HashSet};
use std::sync::OnceLock;

use dereth_pack::records::RowKinds;
use rayon::prelude::*;

use crate::ask::{number, whole, yes, Ask, Is, Land, Op, Operand, Term};
use crate::atlas::{Atlas, Site};
use crate::draft::View;
use crate::meaning::{fold, folds_to, Enum, Place, Saying, What};
use crate::run::{Read, State};
use crate::scores::Score;
use crate::store::{ItemId, NameId};
use crate::tell::a_or_an;
use crate::timeline::Seen;
use crate::value::{same_text, Table, Val};
use crate::words::Words;

impl Ask {
    /// The things of the world of `view` the question is about at layer `at`, in the order the
    /// world first has them.
    #[must_use]
    pub fn find(&self, view: &View<'_>, at: usize) -> Vec<ItemId> {
        let asks_when = self.terms.iter().any(|t| matches!(t.is, Is::When(_)));
        let ready = Ready::new(self, view, at);
        if asks_when {
            return ready.all(at, |item, seen| {
                let mine = view.draft.spots_of(item).next().is_some();
                self.when(seen, mine).then_some(item)
            });
        }
        let items = ready.items();
        ready.stand(&items);
        view.at(&items, at, |item, state| {
            ready.holds(item, state, at).then_some(item)
        })
    }

    /// Every thing the question is about whatever it says of when, with how each stands to layer
    /// `at`: what a list with a count for each when is made of.
    #[must_use]
    pub fn look(&self, view: &View<'_>, at: usize) -> Vec<(ItemId, Seen)> {
        Ready::new(self, view, at).all(at, |item, seen| Some((item, seen)))
    }

    /// The parts of the question that say what a thing must not be, and leave nothing out of what
    /// the others find: of all things, or `among` some. `found` is how many it finds whatever it
    /// says of when.
    #[must_use]
    pub fn idle(
        &self,
        view: &View<'_>,
        at: usize,
        among: Option<&[ItemId]>,
        found: usize,
    ) -> Vec<&Term> {
        let without = |n: usize| {
            let mut other = self.clone();
            other.terms.remove(n);
            match among {
                Some(items) => other.look_among(view, at, items).len(),
                None => other.look(view, at).len(),
            }
        };
        let all = self.terms.iter().enumerate();
        let not = all.filter(|(_, t)| t.not && !matches!(t.is, Is::When(_)));
        let idle = not.filter(|(n, _)| without(*n) == found);
        idle.map(|(_, t)| t).collect()
    }

    /// Those of `items` the question is about whatever it says of when, with how each stands to
    /// layer `at`, in the order given.
    #[must_use]
    pub fn look_among(&self, view: &View<'_>, at: usize, items: &[ItemId]) -> Vec<(ItemId, Seen)> {
        let kinds = self.kinds();
        let is = |i: &&ItemId| {
            let of = kinds.as_ref();
            view.knows(**i) && of.is_none_or(|k| k.contains(&view.kind_of(**i)))
        };
        let ready = Ready::new(self, view, at);
        let items = ready.known(items.iter().filter(is).copied().collect());
        ready.each(&items, at, |item, seen| Some((item, seen)))
    }

    /// What of the question can't be so of anything, whatever the month: fields no row has, and
    /// things and values nothing is called. Each as a sentence.
    #[must_use]
    pub fn slips(&self, view: &View<'_>, at: usize) -> Vec<String> {
        let ready = Ready::new(self, view, at);
        let all = self.terms.iter().zip(&ready.looked);
        let schema = &view.annals.schema;
        let kinds = self.kinds();
        let none = |all: &[Look<'_>]| {
            let has = |k: &u8| {
                let mut own = all.iter().filter(|f| !f.but.contains(k));
                own.any(|f| schema.can_have(*k, view.name(f.name)))
            };
            kinds.as_ref().is_some_and(|k| !k.iter().any(has))
        };
        all.filter_map(|(t, l)| match (&t.is, l) {
            (Is::Field(f, ..) | Is::Has(f), Looked::Fields(all)) if all.is_empty() => {
                Some(format!("there's no field called {f}"))
            }
            (Is::Field(f, ..) | Is::Has(f), Looked::Fields(all)) if none(all) => {
                let kinds = kinds.iter().flatten().take(3);
                let kinds: Vec<String> = kinds
                    .map(|k| a_or_an(&schema.kinds[usize::from(*k)].word))
                    .collect();
                Some(format!("{} has no field called {f}", kinds.join(" or ")))
            }
            (Is::Uses(what), Looked::Nothing) => Some(format!("there's nothing called {what}")),
            (Is::These(all), _) => {
                let mut none = all.iter().filter(|w| thing(view, w).is_none());
                none.next().map(|w| format!("there's nothing called {w}"))
            }
            (Is::In(_), Looked::Land(l)) => l.slip.clone(),
            _ => None,
        })
        .collect()
    }

    /// Where a thing must stand at layer `at` to be one the question is about; `None` when it
    /// doesn't say.
    #[must_use]
    pub fn area(&self, view: &View<'_>, at: usize) -> Option<Area> {
        let all = self.areas(view, at).into_iter();
        let all = all.filter_map(|(area, there)| there.then_some(area));
        all.reduce(|a, b| a.and(&b))
    }

    /// The parts of the world it names at layer `at`, and of each whether a thing must stand there
    /// or must not.
    #[must_use]
    pub fn areas(&self, view: &View<'_>, at: usize) -> Vec<(Area, bool)> {
        let all = self.terms.iter().filter_map(|t| match &t.is {
            Is::In(all) => Some((land(view, at, all).area, !t.not)),
            _ => None,
        });
        all.collect()
    }

    /// The question without what it says of where; `None` when there is nothing it asks besides,
    /// but when.
    #[must_use]
    pub fn anywhere(&self) -> Option<Self> {
        let terms = self.terms.iter().filter(|t| !matches!(t.is, Is::In(_)));
        let terms: Vec<Term> = terms.cloned().collect();
        let asks = terms.iter().any(|t| !matches!(t.is, Is::When(_)));
        asks.then_some(Self { terms })
    }
}

/// `said` with the entry of a table as rows name it: `Skill: Run` is `Skill.Run`.
pub(crate) fn as_named(said: &str) -> Cow<'_, str> {
    match said.split_once(": ") {
        Some((table, entry)) => Cow::Owned(format!("{}.{}", table.trim_end(), entry.trim_start())),
        None => Cow::Borrowed(said),
    }
}

/// Fields as a person names them: each field name that can be meant, with the way on into its
/// value.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Fields {
    pub(crate) all: Vec<(NameId, Vec<String>)>,
    /// Those that aren't meant of a kind, which calls them otherwise.
    pub(crate) but: Vec<(NameId, u8)>,
}

impl Fields {
    /// The fields rows have that `said` can be: by its words, its whole name or its last part;
    /// those `said` goes on into the value of (`skill.Sword.init_level`) only when it names none
    /// itself.
    #[must_use]
    pub fn called(read: &impl Read, said: &str) -> Self {
        let said = &*as_named(said);
        let mut whole = Vec::new();
        let mut within = Vec::new();
        let own = fold(said);
        // `a.b.c` is the field `a.b.c`, or `c` of the field `a.b`, or `b.c` of `a`.
        let cuts: Vec<(String, Vec<String>)> = said
            .rmatch_indices('.')
            .map(|(i, _)| {
                let rest = said[i + 1..].split('.').map(fold).collect();
                (fold(&said[..i]), rest)
            })
            .collect();
        // `a b c` is `c` of `a b` or `b c` of `a`, where that has such a part.
        let parts: Vec<(String, [String; 1])> = said
            .rmatch_indices(' ')
            .map(|(i, _)| (fold(&said[..i]), [fold(&said[i + 1..])]))
            .collect();
        let schema = &read.annals().schema;
        let kinds = || (0..schema.kinds.len()).filter_map(|k| u8::try_from(k).ok());
        let way = |name: &str, rest: &[String]| {
            let mut all = kinds().filter(|k| schema.can_have(*k, name));
            all.find_map(|k| schema.way(k, name, rest))
        };
        let is = |name: &str, said: &str| {
            let parts = name.match_indices('.').map(|(i, _)| &name[i + 1..]);
            !said.is_empty()
                && std::iter::once(name)
                    .chain(parts)
                    .any(|p| folds_to(p, said))
        };
        let mut but = Vec::new();
        for id in names(read) {
            let name = read.name(id);
            let plain = schema.plain_of(name).is_some_and(|w| folds_to(w, &own));
            let other = |k: &u8| match schema.own_word(*k, name) {
                Some(w) => !folds_to(w, &own),
                None => !plain,
            };
            if is(name, &own) {
                whole.push((id, Vec::new()));
            } else if plain || kinds().any(|k| !other(&k)) {
                whole.push((id, Vec::new()));
                but.extend(kinds().filter(other).map(|k| (id, k)));
            } else if let Some((_, rest)) = cuts.iter().find(|(a, _)| is(name, a)) {
                within.push((id, way(name, rest).unwrap_or_else(|| rest.clone())));
            } else if let Some(rest) = (parts.iter())
                .filter(|(a, _)| is(name, a))
                .find_map(|(_, rest)| way(name, rest))
            {
                within.push((id, rest));
            }
        }
        let all = if whole.is_empty() { within } else { whole };
        Self { all, but }
    }

    /// The fields of the table `said` names.
    pub(crate) fn of_table(read: &impl Read, said: &str) -> Self {
        let said = fold(said);
        let of = |id: &NameId| {
            let table = read.name(*id).split_once('.').map(|n| n.0);
            table.is_some_and(|t| folds_to(t, &said))
        };
        Self::from_all(names(read).filter(of).map(|id| (id, Vec::new())).collect())
    }

    /// These, whatever the kind.
    fn from_all(all: Vec<(NameId, Vec<String>)>) -> Self {
        let but = Vec::new();
        Self { all, but }
    }

    /// Those that are meant of the kind at `kind`.
    pub(crate) fn of(&self, kind: u8) -> impl Iterator<Item = &(NameId, Vec<String>)> {
        (self.all.iter()).filter(move |(n, _)| !self.but.contains(&(*n, kind)))
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.all.is_empty()
    }

    /// The names of the fields.
    pub fn names(&self) -> impl Iterator<Item = NameId> + '_ {
        self.all.iter().map(|f| f.0)
    }

    /// Every value `state` has there.
    #[must_use]
    pub fn values<'v>(&self, read: &'v impl Read, state: &State) -> Vec<Val<'v>> {
        let mut out = Vec::new();
        for (n, path) in &self.all {
            if let Some(s) = state.get(*n) {
                walk(read.value(s.value), path, &mut |v| out.push(v));
            }
        }
        out
    }
}

fn names(read: &impl Read) -> impl Iterator<Item = NameId> {
    (0..read.names()).filter_map(|n| u16::try_from(n).ok().map(NameId))
}

/// Every value `path` leads to in `v`: into a table by name, into every entry of a list.
pub(crate) fn walk<'v>(v: Val<'v>, path: &[String], each: &mut impl FnMut(Val<'v>)) {
    let Some((first, rest)) = path.split_first() else {
        return each(v);
    };
    match v {
        Val::List(l) => l.iter().for_each(|v| walk(v, path, each)),
        Val::Table(t) => {
            for (k, v) in t.iter() {
                if folds_to(k, first) {
                    walk(v, rest, each);
                }
            }
        }
        _ => {}
    }
}

/// A term with what it names looked up.
enum Looked<'a> {
    /// Nothing to look up, or nothing is called so.
    Nothing,
    /// The word asked for, lowercase.
    Word(String),
    /// The same, and which things are of a type called so.
    Called(String, Vec<Sort<'a>>),
    Fields(Vec<Look<'a>>),
    /// The things it is about.
    Items(HashSet<ItemId>),
    /// Where it is about.
    Land(Spots),
}

/// What says of the things of a kind that they are of one type.
struct Sort<'a> {
    kind: u8,
    field: NameId,
    /// The words of its values, and the value that is asked for.
    of: &'a Enum,
    value: i64,
}

/// The types called `word`.
fn sorts<'a>(view: &View<'a>, word: &'a str) -> Vec<Sort<'a>> {
    let all = view.annals.schema.sorts(word);
    all.filter_map(|(kind, field, of, value)| {
        let field = view.name_id(field)?;
        Some(Sort {
            kind,
            field,
            of,
            value,
        })
    })
    .collect()
}

/// Places a question asks of.
#[derive(Default)]
struct Spots {
    area: Area,
    /// What is wrong with a name of no place.
    slip: Option<String>,
    /// The classes of what stands there at the layer that is asked of, and of all that ever does:
    /// looked up when classes are asked.
    classes: OnceLock<[HashSet<ItemId>; 2]>,
}

/// A part of the world: landblocks with whatever stands in them, and some of which only the rooms
/// are meant.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Area {
    pub blocks: BTreeSet<u16>,
    pub rooms: BTreeSet<u16>,
}

impl Area {
    fn add(&mut self, site: &Site) {
        if site.is_inside() {
            self.rooms.insert(site.block());
        } else {
            self.blocks.extend(site.land());
        }
    }

    /// What is in both.
    fn and(&self, other: &Self) -> Self {
        let blocks = &self.blocks & &other.blocks;
        let rooms = |a: &Self, b: &Self| &a.rooms & &(&b.rooms | &b.blocks);
        let rooms = &rooms(self, other) | &rooms(other, self);
        Self { blocks, rooms }
    }

    /// Whether what stands in the landblock `block`, in one of its rooms or not, is meant.
    #[must_use]
    pub fn has(&self, (block, inside): (u16, bool)) -> bool {
        self.blocks.contains(&block) || (inside && self.rooms.contains(&block))
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.blocks.is_empty() && self.rooms.is_empty()
    }
}

/// Where `all` are at layer `at`.
fn land(view: &View<'_>, at: usize, all: &BTreeSet<Land>) -> Spots {
    let named = all.iter().any(|l| matches!(l, Land::Place(_)));
    let atlas = named.then(|| Atlas::sketch(view, at));
    let (mut area, mut slip) = (Area::default(), None);
    for one in all {
        let name = match one {
            Land::Block(b) => {
                area.blocks.insert(*b);
                continue;
            }
            Land::Place(name) => name,
        };
        if let Some(site) = atlas.as_ref().and_then(|a| a.called(name)) {
            area.add(site);
            continue;
        }
        let like = atlas.as_ref().and_then(|a| a.like(name, 1).pop());
        slip = slip.or_else(|| {
            let but = like.map_or_else(String::new, |s| format!(". Did you mean {}?", s.name));
            Some(format!(
                "there's no location called {name} in this month{but}"
            ))
        });
    }
    Spots {
        area,
        slip,
        ..Spots::default()
    }
}

/// A field a term can mean.
struct Look<'a> {
    name: NameId,
    /// The kinds of row whose field of that name isn't meant.
    but: Vec<u8>,
    path: Vec<String>,
    /// The places of its values, by kind of row, when they are compared by what they say.
    places: Vec<(u8, &'a Place)>,
    /// The kinds of row in which it is one number to a person, and how.
    scores: Vec<(u8, &'a Score)>,
}

/// The fields that hold the own numbers of the things `ask` is about, when that is what `said` is
/// and none of their kinds has a field called so: what the lists show as a thing's number.
fn numbers(ask: &Ask, view: &View<'_>, said: &str) -> Option<Fields> {
    let schema = &view.annals.schema;
    let kinds = ask.kinds().filter(|_| fold(said) == "number")?;
    let own = schema.fields_called(said);
    if own.iter().any(|(f, _)| kinds.contains(&f.kind)) {
        return None;
    }
    let keys = kinds.iter().filter_map(|k| schema.own_number(*k));
    let keys: Vec<_> = keys
        .filter_map(|n| Some((view.name_id(n)?, Vec::new())))
        .collect();
    (!keys.is_empty()).then(|| Fields::from_all(keys))
}

/// A question with what it names looked up, ready to be asked of many things.
struct Ready<'a> {
    ask: &'a Ask,
    view: &'a View<'a>,
    /// The layer it is asked at.
    at: usize,
    looked: Vec<Looked<'a>>,
    /// What things are called, when the question asks.
    words: Option<Words>,
}

impl<'a> Ready<'a> {
    fn new(ask: &'a Ask, view: &'a View<'a>, at: usize) -> Self {
        let names = ask.terms.iter().any(|t| match &t.is {
            Is::Called(_) | Is::Uses(_) => true,
            Is::Field(_, op, all) => in_words(*op, all),
            _ => false,
        });
        let words = names.then(|| view.annals.words().with(view));
        let looked = ask.terms.iter().map(|t| match &t.is {
            Is::Called(w) => match thing(view, w) {
                Some(item) => Looked::Items(HashSet::from([item])),
                None => Looked::Called(w.to_lowercase(), sorts(view, w)),
            },
            Is::These(all) => Looked::Items(all.iter().filter_map(|w| thing(view, w)).collect()),
            Is::Says(w) => Looked::Word(w.to_lowercase()),
            Is::Why(w) => Looked::Items(view.because(at, w)),
            Is::Field(f, op, all) => {
                let own = numbers(ask, view, f);
                let fields = own.unwrap_or_else(|| Fields::called(view, f));
                Looked::Fields(look(view, fields, in_words(*op, all)))
            }
            Is::Has(f) => {
                let mut all = Fields::called(view, f);
                all.all.extend(Fields::of_table(view, f).all);
                Looked::Fields(look(view, all, false))
            }
            Is::Uses(what) => words
                .as_ref()
                .and_then(|w| users(view, w, what, at))
                .map_or(Looked::Nothing, Looked::Items),
            Is::In(all) => Looked::Land(land(view, at, all)),
            Is::Kind(_) | Is::When(_) => Looked::Nothing,
        });
        Self {
            ask,
            view,
            at,
            looked: looked.collect(),
            words,
        }
    }

    /// The things that may be meant: of the kinds asked for; else, asked for words, of those that
    /// have names of their own (a placement is called what stands there is, and there are many) or
    /// whose kind the words name (`wielded treasure 109`), asked for a place and nothing else, of
    /// those that stand somewhere, and asked for anything else of every kind whose things can have
    /// the fields asked for.
    fn items(&self) -> Vec<ItemId> {
        let schema = &self.view.annals.schema;
        let terms = || {
            let all = self.ask.terms.iter().zip(&self.looked);
            all.filter(|(t, _)| !t.not)
        };
        // One thing, and what names it, are of any kind.
        let wide =
            terms().any(|(t, l)| matches!((&t.is, l), (Is::Uses(_), _) | (_, Looked::Items(_))));
        let words = !wide && terms().any(|(t, _)| matches!(t.is, Is::Called(_)));
        let places = terms().any(|(t, _)| matches!(t.is, Is::In(_)))
            && terms().all(|(t, _)| matches!(t.is, Is::In(_) | Is::When(_)));
        let can = |k: u8| {
            terms().all(|(_, l)| match l {
                Looked::Fields(all) => all
                    .iter()
                    .any(|f| !f.but.contains(&k) && schema.can_have(k, self.view.name(f.name))),
                _ => true,
            })
        };
        let said = |part: &str| {
            let all = terms().filter_map(|(t, _)| match &t.is {
                Is::Called(w) => Some(w),
                _ => None,
            });
            all.flat_map(|w| w.split(' '))
                .any(|w| w.eq_ignore_ascii_case(part))
        };
        let is_said = |k: u8| {
            let kind = schema.kinds.get(usize::from(k));
            kind.is_some_and(|k| k.word.split(' ').all(said))
        };
        let kinds = self.ask.kinds().unwrap_or_else(|| {
            (0..schema.kinds.len())
                .filter_map(|k| u8::try_from(k).ok())
                .filter(|k| !words || schema.names_by(*k).is_some() || is_said(*k))
                .filter(|k| !places || schema.land(*k).is_some())
                .collect()
        });
        let kinds: Vec<u8> = kinds.into_iter().filter(|k| can(*k)).collect();
        let mut out: Vec<ItemId> = kinds
            .iter()
            .flat_map(|k| self.view.annals.of_kind(*k))
            .copied()
            .collect();
        out.extend(
            self.view
                .draft
                .made(self.view.annals)
                .filter(|i| kinds.contains(&self.view.kind_of(*i))),
        );
        self.known(out)
    }

    /// What of `out` may be meant by what is known without looking at a thing.
    fn known(&self, mut out: Vec<ItemId>) -> Vec<ItemId> {
        for (t, l) in self.ask.terms.iter().zip(&self.looked) {
            match l {
                Looked::Items(all) => out.retain(|i| all.contains(i) != t.not),
                Looked::Nothing if matches!(t.is, Is::Uses(_)) && !t.not => out.clear(),
                _ => {}
            }
        }
        out
    }

    /// Every thing the question is about but for when, `each` told of it.
    fn all<T: Send>(&self, at: usize, each: impl Fn(ItemId, Seen) -> Option<T> + Sync) -> Vec<T> {
        self.each(&self.items(), at, each)
    }

    /// [`Ready::all`] of these `items`.
    fn each<T: Send>(
        &self,
        items: &[ItemId],
        at: usize,
        each: impl Fn(ItemId, Seen) -> Option<T> + Sync,
    ) -> Vec<T> {
        self.stand(items);
        standing(self.view, items, at, |item, seen, stands, state| {
            self.holds(item, state, stands)
                .then(|| each(item, seen))
                .flatten()
        })
    }

    /// Looks up which classes stand where the question asks of, when there are any among `items`.
    fn stand(&self, items: &[ItemId]) {
        let (view, schema) = (self.view, &self.view.annals.schema);
        let spots = || {
            self.looked.iter().filter_map(|l| match l {
                Looked::Land(s) => Some(s),
                _ => None,
            })
        };
        let Some(of) = schema.classes() else { return };
        let any = || items.par_iter().any(|i| view.kind_of(*i) == of);
        if spots().all(|s| s.classes.get().is_some()) || !any() {
            return;
        }
        let kinds = (0..schema.kinds.len()).filter_map(|k| u8::try_from(k).ok());
        let kinds: HashSet<u8> = kinds.filter(|k| schema.stands(*k).is_some()).collect();
        let mut all: Vec<ItemId> = (kinds.iter())
            .flat_map(|k| view.annals.of_kind(*k))
            .copied()
            .collect();
        let made = view.draft.made(view.annals);
        all.extend(made.filter(|i| kinds.contains(&view.kind_of(*i))));
        let there = standing(view, &all, self.at, |item, seen, _, state| {
            let on = self.stands(item, state)?;
            if !spots().any(|s| s.area.has(on)) {
                return None;
            }
            let [_, _, what] = schema.stands(view.kind_of(item))?;
            let class = view.value(state.get(view.name_id(what)?)?.value).int()?;
            let class = view.item(&schema.numbered(of, class)?)?;
            let now = matches!(seen, Seen::New | Seen::Changed | Seen::Earlier(_));
            Some((on, class, now))
        });
        for s in spots() {
            let of = |now: bool| {
                let all = there.iter().filter(|t| s.area.has(t.0) && (t.2 || !now));
                all.map(|t| t.1).collect::<HashSet<ItemId>>()
            };
            s.classes.get_or_init(|| [of(true), of(false)]);
        }
    }

    /// Whether `item`, as `state` has it at layer `at`, is what is asked for, but for when.
    fn holds(&self, item: ItemId, state: &State, at: usize) -> bool {
        self.ask.terms.iter().zip(&self.looked).all(|(t, l)| {
            let is = match (&t.is, l) {
                (Is::When(_), _) => return true,
                (Is::Kind(k), _) => k.contains(&self.view.kind_of(item)),
                (_, Looked::Called(w, sorts)) => {
                    sorts.iter().any(|s| self.is_of(item, state, s)) || self.called(item, at, w)
                }
                (Is::Says(_), Looked::Word(w)) => {
                    let mut fields = state.fields.iter();
                    fields.any(|f| says(self.view.value(f.value), w))
                }
                (Is::Has(_), Looked::Fields(all)) => all.iter().any(|f| {
                    let mut some = false;
                    let own = !f.but.contains(&self.view.kind_of(item));
                    if let Some(s) = state.get(f.name).filter(|_| own) {
                        walk(self.view.value(s.value), &f.path, &mut |_| some = true);
                    }
                    some
                }),
                (Is::Field(_, op, with), Looked::Fields(all)) => all
                    .iter()
                    .filter(|f| !f.but.contains(&self.view.kind_of(item)))
                    .any(|f| self.compares(item, state, at, f, *op, with)),
                (_, Looked::Items(all)) => all.contains(&item),
                (_, Looked::Land(s)) => match self.stands(item, state) {
                    Some(on) => s.area.has(on),
                    // A class stands where what is one of it does: while it is there itself, what
                    // is there with it.
                    None => (s.classes.get())
                        .is_some_and(|c| c[usize::from(at != self.at)].contains(&item)),
                },
                _ => false,
            };
            is != t.not
        })
    }

    /// Whether `item` is of the type `sort`.
    fn is_of(&self, item: ItemId, state: &State, sort: &Sort<'_>) -> bool {
        let is = |v: Val<'_>| v.int().or_else(|| sort.of.value(v.str()?)) == Some(sort.value);
        self.view.kind_of(item) == sort.kind
            && (state.get(sort.field)).is_some_and(|s| is(self.view.value(s.value)))
    }

    /// The landblock `item` stands in, and whether it does so in a room.
    fn stands(&self, item: ItemId, state: &State) -> Option<(u16, bool)> {
        let (field, shift) = self.view.annals.schema.land(self.view.kind_of(item))?;
        let n = state.get(self.view.name_id(field)?)?.value;
        let n = self.view.value(n).int()?;
        let inside = shift > 0 && n & 0xFFFF >= 0x100;
        Some((u16::try_from(n >> shift & 0xFFFF).ok()?, inside))
    }

    /// Whether `word` is in the item's title, or is its number.
    fn called(&self, item: ItemId, at: usize, word: &str) -> bool {
        let bare = |t: &str| t.trim_start_matches("0x").trim_start_matches("0X").len();
        let own = self.view.item_name(item).split([' ', ',']).skip(1);
        for w in own.filter(|w| w.starts_with(|c: char| c.is_ascii_digit())) {
            // One written in sixteens is found without its `0x` as well.
            if same_text(&w[w.len() - bare(w)..], &word[word.len() - bare(word)..]) {
                return true;
            }
        }
        let words = self.words.as_ref();
        words.is_some_and(|w| holds_word(&w.title(self.view, item, at), word))
    }

    /// Whether the field `f` of `item` compares as `op` to any of `with`.
    fn compares(
        &self,
        item: ItemId,
        state: &State,
        at: usize,
        f: &Look<'_>,
        op: Op,
        with: &[Operand],
    ) -> bool {
        let Some(s) = state.get(f.name) else {
            return false;
        };
        let v = self.view.value(s.value);
        let mut some = false;
        let kind = self.view.kind_of(item);
        let row = |f: &str| Some(self.view.value(state.get(self.view.name_id(f)?)?.value));
        if let Some((_, score)) = f.scores.iter().find(|s| s.0 == kind) {
            return score
                .of(v, &row)
                .is_some_and(|n| compare(Val::Int(n), op, with));
        }
        let Some((_, place)) = f.places.iter().find(|p| p.0 == kind) else {
            walk(v, &f.path, &mut |v| some = some || compare(v, op, with));
            return some;
        };
        place.each(v, &mut |v, beside, _| {
            some = some || {
                let said = place.said(v, beside, &row, &|_| false);
                match op {
                    Op::Is => self.is_any(said, v, beside, &row, at, with),
                    Op::IsNot => !self.is_any(said, v, beside, &row, at, with),
                    Op::Like => self.like_any(said, v, beside, &row, at, with),
                    Op::Unlike => !self.like_any(said, v, beside, &row, at, with),
                    _ => compare(v, op, with),
                }
            };
        });
        some
    }

    /// Whether `v`, of which `said` is what it says, is any of `with`, by its number or its word.
    fn is_any<'r>(
        &self,
        said: Option<&Saying>,
        v: Val<'_>,
        beside: Option<Table<'r>>,
        row: &dyn Fn(&str) -> Option<Val<'r>>,
        at: usize,
        with: &[Operand],
    ) -> bool {
        if compare(v, Op::Is, with) {
            return true;
        }
        let texts = with.iter().filter_map(|o| match o {
            Operand::One(t) if whole(t).is_none() => Some(t.as_str()),
            _ => None,
        });
        let meaning = &self.view.annals.schema.meaning;
        let said = said.and_then(|s| meaning.comes_to(s, v, beside, row, &|_| false));
        let Some(said) = said else { return false };
        match &said.what {
            What::Names(_) => {
                let named = self.title_of(said, v, at);
                named.is_some_and(|n| texts.into_iter().any(|t| same_text(&n, t)))
            }
            _ => {
                let Some((e, value)) = meaning.of_enum(said, v) else {
                    return false;
                };
                // A row holds the highest of 32 bits as the sign of a number.
                let is = |n: i64| n == value || n == value & 0xFFFF_FFFF;
                texts.into_iter().any(|t| e.value(t).is_some_and(is))
            }
        }
    }

    /// Whether the word for `v`, of which `said` is what it says, is like any of `with`.
    fn like_any<'r>(
        &self,
        said: Option<&Saying>,
        v: Val<'_>,
        beside: Option<Table<'r>>,
        row: &dyn Fn(&str) -> Option<Val<'r>>,
        at: usize,
        with: &[Operand],
    ) -> bool {
        if compare(v, Op::Like, with) {
            return true;
        }
        let meaning = &self.view.annals.schema.meaning;
        let said = said.and_then(|s| meaning.comes_to(s, v, beside, row, &|_| false));
        let word = said.and_then(|s| match &s.what {
            What::Names(_) => self.title_of(s, v, at),
            _ => meaning.of_enum(s, v).map(|(e, value)| e.word(value)),
        });
        word.is_some_and(|w| {
            with.iter().any(|o| match o {
                Operand::One(t) => alike(&w, t),
                Operand::Between(..) => false,
            })
        })
    }

    /// What the thing `v` names is called.
    fn title_of(&self, said: &Saying, v: Val<'_>, at: usize) -> Option<String> {
        let named = self.words.as_ref()?.named(self.view, said, v, at)?;
        Some(named.text)
    }
}

/// Those of `items` that were ever there and `each` answers something for, told of how each stands
/// to layer `at`, at which layer it is looked at for that, and how it is there.
fn standing<T: Send>(
    view: &View<'_>,
    items: &[ItemId],
    at: usize,
    each: impl Fn(ItemId, Seen, usize, &State) -> Option<T> + Sync,
) -> Vec<T> {
    items
        .par_chunks(512)
        .map(|run| {
            let mut state = State::default();
            run.iter()
                .filter_map(|item| {
                    let seen = Seen::of(view, *item, at);
                    let stands = seen.stands(at)?;
                    view.fold_item(*item, stands, &mut state, &mut |_| {});
                    each(*item, seen, stands, &state)
                })
                .collect::<Vec<T>>()
        })
        .collect::<Vec<Vec<T>>>()
        .into_iter()
        .flatten()
        .collect()
}

/// The thing whose own name is `text`, in any of its forms: `weenie 273`, `Spawn 0x7a9b4001`.
fn thing(view: &View<'_>, text: &str) -> Option<ItemId> {
    let (word, rest) = text.split_once(' ')?;
    if !rest.starts_with(|c: char| c.is_ascii_digit()) {
        return view.item(text);
    }
    let name = format!("{} {rest}", word.to_lowercase());
    view.item(&view.annals.schema.removal(&name).ok()?)
}

/// Whether values are compared by what they say: with a word, or for a likeness.
fn in_words(op: Op, with: &[Operand]) -> bool {
    let word = |o: &Operand| matches!(o, Operand::One(t) if number(t).is_none());
    match op {
        Op::Like | Op::Unlike => true,
        Op::Is | Op::IsNot => with.iter().any(word),
        _ => false,
    }
}

/// `fields` with the places of their values, when they are compared by what they say (`said`).
fn look<'a>(view: &View<'a>, fields: Fields, said: bool) -> Vec<Look<'a>> {
    let schema = &view.annals.schema;
    let kinds = (0..schema.kinds.len()).filter_map(|k| u8::try_from(k).ok());
    let places = |name: NameId, path: &[String]| -> Vec<(u8, &'a Place)> {
        if !said {
            return Vec::new();
        }
        let name = view.name(name);
        let own = kinds.clone().filter_map(|kind| {
            let mut all = schema.meaning.places(kind, name);
            Some((kind, all.find(|p| !p.key && p.leads(path))?))
        });
        own.collect()
    };
    let scores = |name: NameId, path: &[String]| -> Vec<(u8, &'a Score)> {
        let own = kinds.clone().filter(|_| path.is_empty());
        let own = own.filter_map(|k| Some((k, schema.score(k, view.name(name))?)));
        own.collect()
    };
    let but = |name: NameId| {
        let all = fields.but.iter().filter(|b| b.0 == name);
        all.map(|b| b.1).collect()
    };
    let all = fields.all.into_iter().map(|(name, path)| Look {
        but: but(name),
        places: places(name, &path),
        scores: scores(name, &path),
        name,
        path,
    });
    all.collect()
}

/// What names a thing called `what`, by its name in the rows or its title, or says the value of an
/// enum called so (`Axe`, or `Skill Axe` for that enum's alone), at layer `at`; `None` when nothing
/// is called so.
fn users(view: &View<'_>, words: &Words, what: &str, at: usize) -> Option<HashSet<ItemId>> {
    let refs = view.annals.refs().with(view);
    let mut out = HashSet::new();
    let mut some = false;
    let own = thing(view, what).or_else(|| view.item(what));
    let titled = own.is_none().then(|| words.titled(view, what, at));
    for item in own.into_iter().chain(titled.into_iter().flatten()) {
        some = true;
        out.extend(refs.uses(view, item, at).iter().map(|u| u.item));
    }
    if own.is_none() && whole(what).is_none() {
        for (name, e) in view.annals.schema.meaning.enums() {
            let folded = (fold(name), fold(what));
            let within = folded.1.strip_prefix(&folded.0).filter(|w| !w.is_empty());
            let value = e.value(what).or_else(|| e.value(within?));
            if let Some(v) = value {
                some = true;
                out.extend(refs.saying(view, name, v, at).iter().map(|u| u.item));
            }
        }
    }
    some.then_some(out)
}

/// Whether text anywhere in `v` has `word`, which is lowercase, in it.
fn says(v: Val<'_>, word: &str) -> bool {
    match v {
        Val::Text(t) => holds_word(t, word),
        Val::List(l) => l.iter().any(|v| says(v, word)),
        Val::Table(t) => t.iter().any(|(_, v)| says(v, word)),
        _ => false,
    }
}

/// Whether `text` has `word`, which is lowercase, in it without regard to case.
pub(crate) fn holds_word(text: &str, word: &str) -> bool {
    if word.is_empty() {
        return true;
    }
    if text.is_ascii() {
        let (t, w) = (text.as_bytes(), word.as_bytes());
        return t
            .windows(w.len())
            .any(|t| t.iter().zip(w).all(|(a, b)| a.to_ascii_lowercase() == *b));
    }
    text.to_lowercase().contains(word)
}

/// Whether `v` compares as `op` to any of `all`.
fn compare(v: Val<'_>, op: Op, all: &[Operand]) -> bool {
    let is = |o: &Operand| match o {
        Operand::Between(a, b) => v.number().is_some_and(|n| *a <= n && n <= *b),
        Operand::One(t) => match v {
            Val::Text(s) | Val::Time(s) => same_text(s, t),
            Val::Bool(b) => yes(t) == Some(b),
            Val::Int(i) => match whole(t) {
                Some(w) => w == i,
                None => number(t).is_some_and(|n| v.number() == Some(n)),
            },
            Val::Float(f) => number(t).is_some_and(|n| n == f),
            Val::List(l) => whole(t).and_then(|n| usize::try_from(n).ok()) == Some(l.len()),
            Val::Table(_) => false,
        },
    };
    let order = |o: &Operand, want: &dyn Fn(f64, f64) -> bool| match (o, v.number()) {
        (Operand::One(t), Some(n)) => number(t).is_some_and(|t| want(n, t)),
        _ => false,
    };
    let like = |o: &Operand| match (o, v) {
        (Operand::One(t), Val::Text(s) | Val::Time(s)) => alike(s, t),
        _ => false,
    };
    match op {
        Op::Is => all.iter().any(is),
        Op::IsNot => !all.iter().any(is),
        Op::Below => all.iter().any(|o| order(o, &|a, b| a < b)),
        Op::AtMost => all.iter().any(|o| order(o, &|a, b| a <= b)),
        Op::Above => all.iter().any(|o| order(o, &|a, b| a > b)),
        Op::AtLeast => all.iter().any(|o| order(o, &|a, b| a >= b)),
        Op::Like => all.iter().any(like),
        Op::Unlike => !all.iter().any(like),
    }
}

/// Whether `text` is like `pattern`, in which `*` is any run of characters: without regard to
/// case, and with no `*` anywhere in the text.
fn alike(text: &str, pattern: &str) -> bool {
    let (text, pattern) = (text.to_lowercase(), pattern.to_lowercase());
    if !pattern.contains('*') {
        return text.contains(&pattern);
    }
    let parts: Vec<&str> = pattern.split('*').collect();
    let (first, last) = (parts[0], parts[parts.len() - 1]);
    if text.len() < first.len() + last.len() || !text.starts_with(first) || !text.ends_with(last) {
        return false;
    }
    let mut rest = &text[first.len()..text.len() - last.len()];
    parts[1..parts.len() - 1].iter().all(|p| {
        rest.find(p).is_some_and(|i| {
            rest = &rest[i + p.len()..];
            true
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pattern_is_like_the_whole_text_with_a_star_and_part_of_it_without() {
        for (text, pattern, is) in [
            ("Atlan Fire Sword", "fire", true),
            ("Atlan Fire Sword", "atlan * sword", true),
            ("Atlan Fire Sword", "*sword", true),
            ("Atlan Fire Sword", "sword*", false),
            ("Atlan Fire Sword", "*a*f*d", true),
            ("aba", "ab*ba", false),
            ("", "*", true),
        ] {
            assert_eq!(alike(text, pattern), is, "{text:?} ~ {pattern:?}");
        }
    }

    #[test]
    fn values_compare_as_numbers_and_words() {
        let one = |t: &str| [Operand::One(t.to_owned())];
        assert!(compare(Val::Int(16), Op::Is, &one("0x10")));
        assert!(compare(Val::Int(16), Op::Above, &one("15.5")));
        assert!(!compare(Val::Text("a"), Op::Above, &one("1")));
        assert!(compare(Val::Text("Bow"), Op::Is, &one("bow")));
        assert!(compare(Val::Bool(true), Op::Is, &one("true")));
        assert!(compare(Val::Bool(false), Op::Is, &one("No")));
        assert!(compare(Val::Int(3), Op::IsNot, &one("4")));
        assert!(!compare(Val::Int(3), Op::IsNot, &one("3")));
    }
}
