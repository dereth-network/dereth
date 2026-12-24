//! The rules of the game a world is played by, month after month: which of its systems are on, what
//! its formulas do, how its characters start.
//!
//! Who says what a rule is, the first of these that says anything of it: the world's own row of
//! rules; for a system, the last patch that turned it on or off; the era the world is in; the
//! server. So a rule the world's own row sets stays as it is set, whatever patches and eras come
//! after. A person who changes one in a month means it until the world has news of its own about
//! that rule, as with everything else they change: [`parts`] says where that is.
//!
//! A world on file has no word on the rules of the game. That the world's own row goes where one
//! comes leaves each rule to the patches, the era and the server, and is no news of any of them.

use std::collections::BTreeSet;

use crate::draft::View;
use crate::run::Read;
use crate::store::{layer_place, Annals, ItemId};
pub use crate::systems::Known;
use crate::systems::{Rules, RULES};
use crate::track::Track;
use crate::value::Val;
use crate::work::{Act, Turn, What};

/// Who says what a rule is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Says {
    /// The server, where nothing else does.
    Server,
    /// The era the world is in.
    Era,
    /// The patch that turned the system on or off.
    Patch,
    /// The world's own row of rules.
    World,
}

/// What a rule is from one of a world's layers on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Step<'v> {
    pub from: u16,
    /// Nothing, where not even the server has a word for it.
    pub value: Option<Val<'v>>,
    pub says: Says,
}

/// What sort of rule of the game one is, by the table of the world's own row it is in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Sort {
    /// What the world itself is like: how characters start, what loot is made with.
    Own,
    /// A system of the game, on or off.
    System,
    /// How something is worked out.
    Formula,
    /// A property of the server's.
    Server,
}

impl Sort {
    pub const ALL: [Self; 4] = [Self::Own, Self::System, Self::Formula, Self::Server];

    /// The sort of the rule whose field is `name`.
    #[must_use]
    pub fn of(name: &str) -> Self {
        match name.split_once('.').map(|n| n.0) {
            Some("features") => Self::System,
            Some("formulas") => Self::Formula,
            Some("properties") => Self::Server,
            _ => Self::Own,
        }
    }
}

/// A rule of the game, through all of a world's months.
#[derive(Clone, Debug, PartialEq)]
pub struct Law<'v> {
    /// The field of the world's own row it is: `formulas.vitae`.
    pub name: String,
    /// What it is, from the first layer on: a step for each value and each who says it.
    pub steps: Vec<Step<'v>>,
}

/// How the world of `annals` knows of the step `step` of the rule `name`, where a patch took it and
/// the world says how it knows.
#[must_use]
pub fn known<'a>(annals: &'a Annals, name: &str, step: &Step<'_>) -> Option<&'a Known> {
    let patch = step.says == Says::Patch;
    patch
        .then(|| annals.systems.known(name, step.from))
        .flatten()
}

/// Whether two values are one.
fn same(a: Option<Val<'_>>, b: Option<Val<'_>>) -> bool {
    match (a, b) {
        (Some(a), Some(b)) => a.same(b),
        (a, b) => a.is_none() && b.is_none(),
    }
}

impl<'v> Law<'v> {
    /// The step it stands on at layer `at`.
    fn place(&self, at: usize) -> usize {
        let past = self.steps.partition_point(|s| usize::from(s.from) <= at);
        past.saturating_sub(1)
    }

    /// What it is at layer `at`.
    #[must_use]
    pub fn at(&self, at: usize) -> Step<'v> {
        self.steps[self.place(at)]
    }

    /// The layer from which on it has been what it is at `at`, whoever said so.
    #[must_use]
    pub fn since(&self, at: usize) -> usize {
        let on = self.place(at);
        let value = self.steps[on].value;
        let run = self.steps[..=on].iter().rev();
        let first = run.take_while(|s| same(s.value, value)).last();
        first.map_or(0, |s| usize::from(s.from))
    }

    /// What it was before layer `at`, when `at` made it something else.
    #[must_use]
    pub fn was(&self, at: usize) -> Option<Step<'v>> {
        let before = self.at(at.checked_sub(1)?);
        (!same(before.value, self.at(at).value)).then_some(before)
    }

    /// The next step after layer `at` that makes it something else.
    #[must_use]
    pub fn next(&self, at: usize) -> Option<Step<'v>> {
        let on = self.place(at);
        let value = self.steps[on].value;
        let mut later = self.steps[on + 1..].iter();
        later.find(|s| !same(s.value, value)).copied()
    }

    /// The layer after `at` at which a value set at `at` in the world's own row must end: where the
    /// rule becomes something else, whoever says so. Not even the world's own row ends it by itself
    /// when it says what the person did, and past that month the rule is the world's again.
    fn ends(&self, at: usize) -> Option<usize> {
        self.next(at).map(|s| usize::from(s.from))
    }
}

/// The item whose rows are the world's own rules.
#[must_use]
pub fn item<R: Read>(read: &R) -> Option<ItemId> {
    Rules::item(read)
}

/// The kind of row a world's own rules are, where the world's tools know of any.
#[must_use]
pub fn kind(annals: &Annals) -> Option<u8> {
    annals.schema.kind(RULES)
}

/// Every rule of the game there can be a word on, in the order of the names of their fields.
#[must_use]
pub fn all<R: Read>(read: &R) -> Vec<Law<'_>> {
    let schema = &read.annals().schema;
    let Some(kind) = schema.kind(RULES) else {
        return Vec::new();
    };
    let mut names: BTreeSet<String> = schema.fields_of(kind).into_iter().collect();
    names.extend(schema.meaning.ruled().map(str::to_owned));
    let mut track = Track::default();
    if let Some(item) = item(read) {
        track.of(read, item, |_| true);
        names.extend(track.held.iter().map(|h| read.name(h.name).to_owned()));
    }
    names.retain(|n| schema.can_have(kind, n));
    names
        .into_iter()
        .map(|name| law(read, &track, name))
        .collect()
}

/// The rule whose field of the world's own row is `name`, through all months.
#[must_use]
pub fn called<'v, R: Read>(read: &'v R, name: &str) -> Law<'v> {
    let mut track = Track::default();
    if let Some(item) = item(read) {
        track.of(read, item, |_| true);
    }
    law(read, &track, name.to_owned())
}

/// The one rule `what` sets, where it does nothing else.
#[must_use]
pub fn only<'w>(annals: &Annals, what: &'w What) -> Option<&'w str> {
    let own = &annals.schema.kinds[usize::from(kind(annals)?)].item;
    match what {
        What::Set { item, fields } if item == own => match &fields[..] {
            [one] => Some(&one.field),
            _ => None,
        },
        _ => None,
    }
}

/// The rule `name`, of a world whose own row of rules is `track`.
fn law<'v, R: Read>(read: &'v R, track: &Track, name: String) -> Law<'v> {
    let annals = read.annals();
    let own = read.find_name(&name);
    let mut steps: Vec<Step<'v>> = Vec::new();
    for from in 0..layer_place(annals.layers.len()) {
        let row = own.and_then(|n| track.at(n, from));
        let (value, says) = match row {
            Some(v) => (Some(read.value(v)), Says::World),
            None => (annals.systems).beneath(&annals.schema.meaning, &name, from),
        };
        if !(steps.last()).is_some_and(|s| s.says == says && same(s.value, value)) {
            steps.push(Step { from, value, says });
        }
    }
    Law { name, steps }
}

/// What turns the rule `name` to `now` at layer `at` of `view`, or leaves it to whoever else says
/// what it is; `None` when it is so already. One that is turned back to what it is without the
/// person's changes is no change of theirs any more.
#[must_use]
pub fn turn(view: &View<'_>, at: usize, name: &str, now: Option<toml::Value>) -> Option<Turn> {
    fn own<R: Read>(read: &R, at: usize, name: &str) -> Option<toml::Value> {
        let state = read.state(item(read)?, at);
        let f = state.get(read.find_name(name)?)?;
        state.present.then(|| read.value(f.value).to_toml())
    }
    let theirs = called(view.annals, name).at(at).value;
    let now = match (&now, theirs.map(Val::to_toml)) {
        (Some(a), Some(b)) if *a == b => own(view.annals, at, name),
        _ => now,
    };
    let was = own(view, at, name);
    (was != now).then(|| Turn {
        field: name.to_owned(),
        was,
        now,
        since: None,
    })
}

/// What `fields`, turns of rules, are at layer `at` of `view`: a change of the world's own row, once
/// it has one. Nothing, when there are none.
#[must_use]
pub fn set(view: &View<'_>, at: usize, fields: Vec<Turn>) -> Option<What> {
    let kind = kind(view.annals).filter(|_| !fields.is_empty())?;
    let own = view.annals.schema.kinds[usize::from(kind)].item.clone();
    let there = item(view).is_some_and(|i| view.state(i, at).present);
    let make = (!there).then(|| What::Make {
        item: own.clone(),
        like: None,
        fields: Vec::new(),
    });
    let set = What::Set { item: own, fields };
    Some(match make {
        Some(make) => What::Several(vec![make, set]),
        None => set,
    })
}

/// `act`, done at layer `at`, in the parts that end each at a layer of its own: a rule of the game a
/// person sets holds until the world has news of it, past the worlds on file between. Whatever else
/// `act` does is one part, as it is.
#[must_use]
pub fn parts(annals: &Annals, at: usize, act: Act) -> Vec<Act> {
    let own = kind(annals).map(|k| annals.schema.kinds[usize::from(k)].item.as_str());
    let is = |w: &What| matches!(w, What::Set { item, .. } if own == Some(item));
    let with = |what| Act {
        what,
        ..act.clone()
    };
    if let What::Several(all) = &act.what {
        let (rules, mut rest): (Vec<What>, Vec<What>) = all.iter().cloned().partition(is);
        let rules = rules.into_iter().flat_map(|w| parts(annals, at, with(w)));
        let rest = match rest.len() {
            0 => None,
            1 => rest.pop(),
            _ => Some(What::Several(rest)),
        };
        return rest.map(with).into_iter().chain(rules).collect();
    }
    let (What::Set { item, fields }, true) = (&act.what, is(&act.what)) else {
        return vec![act];
    };
    let mut track = Track::default();
    if let Some(item) = self::item(annals) {
        track.of(annals, item, |_| true);
    }
    let mut out: Vec<(Vec<Turn>, Option<String>)> = Vec::new();
    for t in fields {
        let ends = law(annals, &track, t.field.clone()).ends(at);
        let ends = ends.map(|l| annals.layers[l].id.clone());
        match out.iter_mut().find(|(_, e)| *e == ends) {
            Some((fields, _)) => fields.push(t.clone()),
            None => out.push((vec![t.clone()], ends)),
        }
    }
    let of = |(fields, ends)| Act {
        until: act.until.clone().or(ends),
        stays: true,
        ..with(What::Set {
            item: item.clone(),
            fields,
        })
    };
    out.into_iter().map(of).collect()
}
