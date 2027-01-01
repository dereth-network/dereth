//! What came of a change for whoever sent it, held against a world: what of it that world has by
//! itself already.
//!
//! A change is sent again after some of it was taken in, and so is one that somebody else has made
//! as well. What the world has as the change makes it is done, and isn't done once more
//! ([`crate::Work::of_sent`]): ten times as much would be a hundred times as much. What it has as
//! one act left it is done by that act, whatever became of the acts after it. Whoever keeps the
//! world knows more than the file does: what they made of it themselves the last time
//! ([`Outcome::after`]).
//!
//! What a file says came of it is what its sender says. It takes nothing from what is told of the
//! change here: whatever its acts still do is told of them, and what is said to be there is.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use rayon::prelude::*;

use crate::change::{Came, Change};
use crate::rounds::{held, Then};
use crate::run::{Read, State};
use crate::store::{Annals, ItemId};
use crate::verdict::Verdicts;

/// What came of the acts of a change for whoever sent it, and what of it a world has already.
#[derive(Clone, Debug, Default)]
pub struct Outcome {
    came: Vec<Came>,
    /// What an act made of a thing until a later one made something else of that, by the acts.
    passed: Vec<Came>,
    /// The places of what is said of a thing at a layer.
    of: HashMap<Place, Said>,
    /// The places in `came` of what is said of things the world has never had.
    unknown: HashMap<(String, usize), usize>,
    /// The things acts made, each with the layers and the acts that did.
    made: HashMap<ItemId, Vec<(usize, usize)>>,
    /// Of each act, by its place, the things the world has as it left them.
    there: HashMap<usize, BTreeSet<ItemId>>,
    /// How many of them the world has so.
    landed: usize,
    rounds: Vec<Round>,
}

/// A thing at a layer.
type Place = (ItemId, usize);

/// Where it is said how a thing stood.
#[derive(Clone, Debug, Default)]
struct Said {
    /// At the end of the change, in [`Outcome::came`].
    last: Option<usize>,
    /// After acts that weren't the last, in [`Outcome::passed`].
    way: Vec<usize>,
}

/// The change as it was taken in an earlier time.
#[derive(Clone, Debug)]
struct Round {
    /// What came of it then for whoever keeps the world.
    of: Outcome,
    /// Of each act that is sent now, which it was then.
    was: Vec<Option<Then>>,
    /// What was said of each act then.
    said: Vec<Verdicts>,
    /// The things that are in all as they were left then, by name.
    stand: HashSet<String>,
}

impl Round {
    /// The act that act `n` was then, when what it does to `field` of the thing called `item` was
    /// taken.
    fn took(&self, n: usize, item: &str, field: Option<&str>) -> Option<Then> {
        let then = self.was.get(n).copied().flatten()?;
        // What a later act wrote isn't of one that was left.
        (!self.said[then.act].leaves(item, field)).then_some(then)
    }
}

impl Outcome {
    /// `came`, and what `passed` on the way there ([`Change::passed`]), over the world of `annals`.
    #[must_use]
    pub fn of(annals: &Annals, came: Vec<Came>, passed: Vec<Came>) -> Self {
        let mut out = Self {
            landed: came.par_iter().filter(|c| c.landed(annals)).count(),
            ..Self::default()
        };
        for (n, c) in came.iter().enumerate() {
            let Some(at) = annals.layer(&c.month) else {
                continue;
            };
            match annals.item(&c.item) {
                Some(item) => out.of.entry((item, at)).or_default().last = Some(n),
                None => _ = out.unknown.insert((c.item.clone(), at), n),
            }
        }
        for (n, c) in passed.iter().enumerate() {
            if let Some(place) = annals.item(&c.item).zip(annals.layer(&c.month)) {
                out.of.entry(place).or_default().way.push(n);
            }
        }
        for c in came.iter().chain(&passed) {
            let place = annals.item(&c.item).zip(annals.layer(&c.month));
            if let ((false, true), Some((item, at)), Some(act)) = (c.there, place, c.act) {
                out.made.entry(item).or_default().push((at, act));
            }
        }
        (out.came, out.passed) = (came, passed);
        let all: Vec<&Place> = out.of.keys().collect();
        let there: Vec<_> = all
            .par_iter()
            .map(|p| (p.0, out.done_to(annals, **p)))
            .collect();
        for (item, acts) in there {
            for act in acts {
                out.there.entry(act).or_default().insert(item);
            }
        }
        out
    }

    /// It for whoever keeps the world and took the change in before: `then` is what they made of
    /// it, and `now` the acts ([`crate::Work::table`]) that are sent this time.
    #[must_use]
    pub fn after(mut self, annals: &Annals, then: &Change, now: &toml::Table) -> Self {
        if then.came.is_empty() && then.passed.is_empty() {
            // Nothing of it went into the world.
            return self;
        }
        let said: Vec<Verdicts> = then.each().into_iter().map(|a| a.verdicts).collect();
        let of = then.outcome(annals);
        let was = held(&then.work, now);
        for (n, then) in was.iter().enumerate() {
            let Some(then) = then else { continue };
            let left = |i: &ItemId| said[then.act].leaves(annals.item_name(*i), None);
            let there = of.there.get(&then.act).into_iter().flatten();
            let there = there.copied().filter(|i| !left(i));
            self.there.entry(n).or_default().extend(there);
        }
        let stand = of.stand(annals);
        self.rounds.push(Round {
            of,
            was,
            said,
            stand,
        });
        self
    }

    /// The things that are in all as the change left them, by name.
    fn stand(&self, annals: &Annals) -> HashSet<String> {
        let ends: HashSet<(&str, &str)> = self.came.iter().map(|c| (&*c.item, &*c.month)).collect();
        let is = |c: &Came| match c.there {
            // Made and taken out again: it isn't there.
            (false, true) => Came {
                there: (true, false),
                ..c.clone()
            }
            .landed(annals),
            // What it was before is said nowhere: only that it isn't as on the way.
            _ => !c.landed(annals),
        };
        let way = self.passed.par_iter();
        let way = way.filter(|c| !ends.contains(&(&*c.item, &*c.month)));
        let all = self.came.par_iter().map(|c| (c, c.landed(annals)));
        let all: Vec<(&Came, bool)> = all.chain(way.map(|c| (c, is(c)))).collect();
        let not: HashSet<&str> = all.iter().filter(|a| !a.1).map(|a| &*a.0.item).collect();
        let all = all.iter().map(|a| &*a.0.item);
        all.filter(|i| !not.contains(i))
            .map(str::to_owned)
            .collect()
    }

    /// Whether act `n` has nothing left to do to `field` of the thing called `item`, or to the thing
    /// at all: it was taken in an earlier time, and the thing is as it was left then.
    pub(crate) fn is_settled(&self, n: usize, item: &str, field: Option<&str>) -> bool {
        self.rounds.iter().any(|r| {
            let took = r.took(n, item, field);
            took.is_some_and(|then| then.same) && r.stand.contains(item)
        })
    }

    /// How many of the things that came of the change the world has as it left them, and how many
    /// there are.
    #[must_use]
    pub fn landed(&self) -> (usize, usize) {
        (self.landed, self.came.len())
    }

    /// What came of the thing called `name` at layer `at`, when anything did.
    pub(crate) fn came(&self, annals: &Annals, name: &str, at: usize) -> Option<&Came> {
        let n = match annals.item(name) {
            Some(i) => self.of.get(&(i, at))?.last?,
            None if self.unknown.is_empty() => return None,
            None => *self.unknown.get(&(name.to_owned(), at))?,
        };
        self.came.get(n)
    }

    /// The things the world has already as act `n` left them.
    pub(crate) fn there(&self, n: usize) -> impl Iterator<Item = ItemId> + '_ {
        self.there.get(&n).into_iter().flatten().copied()
    }

    /// Whether it says anything of the thing at `place`, which is called `item`.
    pub(crate) fn knows(&self, place: Place, item: &str) -> bool {
        let mut rounds = self.rounds.iter();
        self.of.contains_key(&place)
            || rounds.any(|r| r.stand.contains(item) || r.of.knows(place, item))
    }

    /// Whether the thing at `place` was made only after act `n` was done, which did nothing to it.
    pub(crate) fn made_after(&self, (item, at): Place, n: usize) -> bool {
        let made = self.made.get(&item).into_iter().flatten();
        let after = made.filter(|m| m.0 <= at).any(|m| m.1 > n);
        let did = |c: &Came| c.act == Some(n) || c.by.values().any(|act| *act == n);
        let before = |r: &Round| {
            let then = r.was.get(n).copied().flatten();
            then.is_some_and(|then| r.of.made_after((item, at), then.act))
        };
        after && !self.since((item, at), 0).any(did) || self.rounds.iter().any(before)
    }

    /// How the thing at `place` stood after act `n`, and after each that did something to it later.
    fn since(&self, place: Place, n: usize) -> impl Iterator<Item = &Came> {
        let said = self.of.get(&place);
        let way = said.into_iter().flat_map(|s| &s.way);
        let way = way
            .map(|k| &self.passed[*k])
            .filter(move |c| c.act >= Some(n));
        way.chain(said.and_then(|s| s.last).map(|k| &self.came[k]))
    }

    /// Whether the world has `field` of the thing at `place`, which it has as `state` says, as act
    /// `n` left it, or as one after that did: the act is done to it.
    pub(crate) fn has(
        &self,
        annals: &Annals,
        place: Place,
        n: usize,
        field: &str,
        state: &State,
    ) -> bool {
        let is = |c: &Came| c.there.1 && c.tells_of(field) && c.reads(annals, state, field);
        // Of a new thing all is said that it has.
        let none = |c: &Came| {
            let has = || annals.name_id(field).and_then(|f| state.get(f)).is_some();
            c.there == (false, true) && !c.says(field) && !has()
        };
        let last = self.of.get(&place).and_then(|s| s.last);
        let lacks = last.is_some_and(|k| none(&self.came[k]));
        let before = |r: &Round| {
            let then = r.took(n, annals.item_name(place.0), Some(field));
            then.is_some_and(|then| r.of.has(annals, place, then.act, field, state))
        };
        state.present && (lacks || self.since(place, n).any(is) || self.rounds.iter().any(before))
    }

    /// What act `n`, which made the thing at `place`, left in each of its fields.
    pub(crate) fn left_by<'a>(
        &'a self,
        annals: &'a Annals,
        place: Place,
        n: usize,
    ) -> BTreeMap<&'a str, Option<&'a toml::Value>> {
        let Some(said) = self.of.get(&place) else {
            return BTreeMap::new();
        };
        let kind = annals.kind_of(place.0);
        let mut out = BTreeMap::new();
        if let Some(c) = said.last.map(|k| &self.came[k]).filter(|c| c.there.1) {
            let own = c.fields(annals, kind).filter(|f| c.behind(f) == Some(n));
            out.extend(own.map(|f| (f, c.now.get(f))));
        }
        let way = said.way.iter().map(|k| &self.passed[*k]);
        for c in way.filter(|c| c.act == Some(n) && c.there.1) {
            let own = c.fields(annals, kind);
            out.extend(own.map(|f| (f, c.now.get(f).or_else(|| c.put.get(f)))));
        }
        out
    }

    /// The acts all of whose doing to the thing at `place` the world of `annals` has by itself.
    fn done_to(&self, annals: &Annals, place: Place) -> Vec<usize> {
        let said = &self.of[&place];
        let (item, at) = place;
        let state = annals.state(item, at);
        let last = said.last.map(|k| &self.came[k]);
        if let Some(c) = last.filter(|c| !c.there.1) {
            // It is gone in the end, and what was done to it before with it.
            return c.act.filter(|_| !state.present).into_iter().collect();
        }
        let kind = annals.kind_of(item);
        let mut acts: BTreeMap<usize, bool> = BTreeMap::new();
        let mut say = |act: Option<usize>, field: &str| {
            if let Some(act) = act {
                let is = state.present
                    && self
                        .since(place, act)
                        .any(|c| c.there.1 && c.says(field) && c.reads(annals, &state, field));
                *acts.entry(act).or_insert(true) &= is;
            }
        };
        if let Some(c) = last {
            c.fields(annals, kind).for_each(|f| say(c.behind(f), f));
        }
        for c in said.way.iter().map(|k| &self.passed[*k]) {
            c.fields(annals, kind).for_each(|f| say(c.act, f));
        }
        let done = acts.into_iter().filter(|(_, is)| *is);
        done.map(|(act, _)| act).collect()
    }
}
