//! What a person's changes come to: what each act did, how long that holds, and what has to be
//! settled before they go in. Worked out once, for everything that is told of it.

use std::collections::{BTreeMap, BTreeSet};

use dereth_pack::fold::{Finding, Severity};
use rayon::prelude::*;

use crate::change::{act_behind, did, Did};
use crate::draft::View;
use crate::ops::{Outlook, Until};
use crate::patterns::Changed;
use crate::run::Read;
use crate::store::{ItemId, NameId, ValueId};
use crate::tell::{called, count};
use crate::timeline::Ripple;
use crate::words::{month, Words};
use crate::work::{Act, Turn, What, Work};

/// What changes come to.
#[derive(Clone, Debug, Default)]
pub struct Sum {
    /// Everything they do, by layer and then by thing.
    pub did: Vec<Did>,
    /// Of each act, what it is behind of that.
    pub acts: Vec<Vec<Part>>,
    /// Of each act, the things it was to do something to and that the world has by itself as it
    /// makes them ([`Work::there`]): there is nothing left to do to them.
    pub there: Vec<BTreeSet<ItemId>>,
    /// Of each act, whether it does something and others say otherwise of all of it.
    idle: Vec<bool>,
    /// The errors folding finds with them in that it didn't find without.
    pub wrong: Vec<(u16, Finding)>,
    /// The layers acts end at by themselves, each with a thing it does something to.
    ends: BTreeSet<(ItemId, usize)>,
}

/// What one act is behind of what changed of a thing at a layer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Part {
    /// The place in [`Sum::did`] of all that changed there.
    pub of: usize,
    /// The act's own share of it.
    pub changed: Changed,
}

/// Something that has to be settled before changes go in.
#[derive(Clone, Debug, PartialEq)]
pub enum Open {
    /// The act can't be done, and why.
    Refused { act: usize, why: String },
    /// Someone else has changed the field since the act first set it, and nobody has said yet which
    /// of the two stands.
    Since {
        act: usize,
        /// The layer the act is done at.
        at: usize,
        item: String,
        turn: Turn,
    },
    /// The world doesn't fold with the changes in, from this layer on.
    Wrong { at: usize, what: Finding },
}

/// How long something holds, and of which things.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Holds {
    /// The things by what ends it for each: the soonest that says something else, where its fields
    /// have several.
    pub until: BTreeMap<End, BTreeSet<ItemId>>,
    /// The later layers that say the old again and got the new instead, and of which things.
    pub carried: BTreeMap<usize, BTreeSet<ItemId>>,
}

/// What ends a change.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum End {
    /// This layer says something else.
    Later(usize),
    /// The world on file at this layer has something else.
    File(usize),
    /// The things themselves are gone at this layer.
    Gone(usize),
    /// This layer, or its world on file, says the same by itself.
    Same(usize),
    /// The change says itself that it holds only until this layer.
    Own(usize),
    /// Nothing does: it holds to the last layer.
    Never,
}

impl Sum {
    /// What the changes of `work` come to; `view` is the world with them in.
    #[must_use]
    pub fn of(view: &View<'_>, work: &Work) -> Self {
        let did = did(view);
        let last = view.annals.layers.len().saturating_sub(1);
        let items = view.draft.items();
        let wrong = items.par_iter().flat_map_iter(|i| {
            let found = Ripple::of(view.annals, view, *i, last).found;
            let errors = found.into_iter();
            errors.filter(|f| f.1.severity() == Severity::Error)
        });
        let wrong = wrong.collect();
        // Whose each part is, all side by side, and then dealt out in their order.
        let whose: Vec<Vec<(usize, Changed)>> = did
            .par_iter()
            .map(|d| shares(view, work, &d.changed))
            .collect();
        let until = |a: &Act| view.annals.layer(a.until.as_ref()?);
        let until: Vec<Option<usize>> = work.acts().map(until).collect();
        let mut ends = BTreeSet::new();
        let mut acts = vec![Vec::new(); work.acts().len()];
        for (of, all) in whose.into_iter().enumerate() {
            for (n, changed) in all {
                let end = until.get(n).copied().flatten();
                ends.extend(end.map(|l| (changed.item, l)));
                if let Some(act) = acts.get_mut(n) {
                    act.push(Part { of, changed });
                }
            }
        }
        let there = acts.par_iter().enumerate().map(|(n, parts)| {
            let mut there = work.there(view.annals, n);
            let does: BTreeSet<ItemId> = parts.iter().map(|p| p.changed.item).collect();
            there.retain(|i| !does.contains(i));
            there
        });
        let there: Vec<BTreeSet<ItemId>> = there.collect();
        let idle = acts.iter().zip(&there).enumerate();
        let idle = idle.map(|(n, (parts, there))| {
            parts.is_empty()
                && there.is_empty()
                && work.refused(n).is_none()
                && !work.items_of(n).is_empty()
        });
        Self {
            idle: idle.collect(),
            there,
            did,
            acts,
            wrong,
            ends,
        }
    }

    /// Whether the world has all of act `n` already.
    #[must_use]
    pub fn is_there(&self, n: usize) -> bool {
        self.acts.get(n).is_some_and(Vec::is_empty)
            && self.there.get(n).is_some_and(|t| !t.is_empty())
    }

    /// Whether there is nothing in act `n` to decide: the world has all of it, or others say
    /// otherwise of all of it.
    #[must_use]
    pub fn is_over(&self, n: usize) -> bool {
        self.is_there(n) || self.is_idle(n)
    }

    /// Whether act `n` does nothing only because others say otherwise of all it does.
    #[must_use]
    pub fn is_idle(&self, n: usize) -> bool {
        self.idle.get(n).copied().unwrap_or(false)
    }

    /// The things the changes touch, each once.
    #[must_use]
    pub fn things(&self) -> BTreeSet<ItemId> {
        self.did.iter().map(|d| d.changed.item).collect()
    }

    /// How long what act `n` did holds; without one, all of it.
    #[must_use]
    pub fn holds(&self, n: Option<usize>) -> Holds {
        let mut out = Holds::default();
        let ends = |item: ItemId| move |l: usize| self.ends.contains(&(item, l));
        let Some(n) = n else {
            for d in &self.did {
                out.add(d.changed.item, &d.outlook, ends(d.changed.item));
            }
            return out;
        };
        for p in self.acts.get(n).into_iter().flatten() {
            let d = &self.did[p.of];
            let whole = p.changed.there != (true, true);
            let own = |o: &&Outlook| {
                let mut fields = p.changed.fields.iter();
                whole || fields.any(|f| Some(f.0) == o.field)
            };
            let item = p.changed.item;
            out.add(item, d.outlook.iter().filter(own), ends(item));
        }
        out
    }

    /// What has to be settled before the changes of `work` go in; `view` is the world with them in.
    #[must_use]
    pub fn open(&self, view: &View<'_>, work: &Work) -> Vec<Open> {
        let mut out = Vec::new();
        for (n, act) in work.acts().enumerate() {
            if let Some(why) = work.refused(n) {
                out.push(Open::Refused {
                    act: n,
                    why: why.to_owned(),
                });
                continue;
            }
            let Some(at) = view.annals.layer(&act.month) else {
                continue;
            };
            let mut asks = |item: &str, turn: &Turn| {
                // One a later act says something else of is settled by that.
                let stands = || {
                    let name = view.name_id(&turn.field)?;
                    work.act_of(view.item(item)?, at, Some(name))
                };
                if turn.since.is_some() && stands() == Some(n) {
                    out.push(Open::Since {
                        act: n,
                        at,
                        item: item.to_owned(),
                        turn: turn.clone(),
                    });
                }
            };
            each_turn(&act.what, &mut |item, turn| {
                // Said of just that, it is settled.
                if act.verdicts.own(item, Some(&turn.field)).is_none() {
                    asks(item, turn);
                }
            });
        }
        out.extend(self.wrong.iter().map(|(at, what)| Open::Wrong {
            at: usize::from(*at),
            what: what.clone(),
        }));
        out
    }
}

impl Open {
    /// The act it is about, where it is one's.
    #[must_use]
    pub const fn act(&self) -> Option<usize> {
        match self {
            Self::Refused { act, .. } | Self::Since { act, .. } => Some(*act),
            Self::Wrong { .. } => None,
        }
    }

    /// It in words: what is open, and what there is to know to settle it.
    #[must_use]
    pub fn said(&self, view: &View<'_>, words: &Words) -> (String, String) {
        match self {
            Self::Refused { act, why } => {
                (format!("Change {} can't be applied", act + 1), why.clone())
            }
            Self::Since { at, item, turn, .. } => {
                let Some(i) = view.item(item) else {
                    return (format!("{item} {}", turn.field), String::new());
                };
                let field = words.field(view, view.kind_of(i), &turn.field, *at);
                let reads =
                    |v: &Option<toml::Value>| words.reads(view, i, *at, &turn.field, v.as_ref());
                let what = format!("{}: {field}", called(view, words, i, *at));
                let (now, theirs) = (reads(&turn.now), reads(&turn.was));
                let first = turn.since.as_ref().and_then(|s| s.was.as_ref());
                let said = match first {
                    // It came with the thing, or the thing had none before.
                    None => format!("this change makes it {now}, but the world now has {theirs}"),
                    Some(was) => {
                        let was = reads(&Some(was.clone()));
                        format!(
                            "it was {was}, this change makes it {now}, but someone else changed \
                             it to {theirs}"
                        )
                    }
                };
                (what, said)
            }
            Self::Wrong { at, what } => (
                "The world can't be built with this".to_owned(),
                format!("{}: {what}", month(&view.annals.layers[*at])),
            ),
        }
    }
}

/// Tells `each` of every field `what` says something of.
fn each_turn(what: &What, each: &mut dyn FnMut(&str, &Turn)) {
    match what {
        What::Set { item, fields } | What::Make { item, fields, .. } => {
            fields.iter().for_each(|t| each(item, t));
        }
        What::Several(all) => all.iter().for_each(|w| each_turn(w, each)),
        _ => {}
    }
}

/// What each act is behind of `c`: of a thing one of them makes, the others what they made of it
/// from there.
fn shares(view: &View<'_>, work: &Work, c: &Changed) -> Vec<(usize, Changed)> {
    let by = |f: Option<NameId>| act_behind(view, work, c, f);
    let whole = c.there != (true, true);
    let maker = whole.then(|| by(None)).flatten();
    let mut out: BTreeMap<usize, Vec<Turned>> = BTreeMap::new();
    match c.there {
        (false, true) => {
            for (n, f) in since_made(view, work, c, maker) {
                out.entry(n).or_default().push(f);
            }
        }
        (true, true) => {
            for f in &c.fields {
                if let Some(n) = by(Some(f.0)) {
                    out.entry(n).or_default().push(*f);
                }
            }
        }
        _ => {}
    }
    let share = |fields| Changed {
        item: c.item,
        at: c.at,
        there: (true, true),
        fields,
    };
    let made = maker.map(|n| (n, c.clone()));
    let shares = out.into_iter().map(|(n, f)| (n, share(f)));
    made.into_iter().chain(shares).collect()
}

/// A field, with what it was and what it is.
type Turned = (NameId, Option<ValueId>, Option<ValueId>);

/// What acts after `maker` turned of the thing it makes, which is all that `c` is, in the same layer.
fn since_made(
    view: &View<'_>,
    work: &Work,
    c: &Changed,
    maker: Option<usize>,
) -> Vec<(usize, Turned)> {
    let after = maker.map_or(0, |n| n + 1);
    let name = view.item_name(c.item);
    let here = |a: &&Act| view.annals.layer(&a.month) == Some(c.at);
    let state = view.state(c.item, c.at);
    // What it has, and what one of them took from it.
    let mut fields: BTreeSet<NameId> = state.fields.iter().map(|f| f.name).collect();
    for a in work.acts().skip(after).filter(here) {
        each_turn(&a.what, &mut |item, t| {
            fields.extend(view.name_id(&t.field).filter(|_| item == name));
        });
    }
    let turned = |f: NameId| {
        let n = work.act_of(c.item, c.at, Some(f)).filter(|n| *n >= after)?;
        let now = state.get(f).map(|s| s.value);
        let was = made_with(view, work, c, (n, f));
        (was != now).then_some((n, (f, was, now)))
    };
    fields.into_iter().filter_map(turned).collect()
}

/// What the field `f` of the new thing `c` was before act `n` turned it: as that says itself, else
/// as the act before it left it that says so, else as the thing it was made like has it.
fn made_with(
    view: &View<'_>,
    work: &Work,
    c: &Changed,
    (n, f): (usize, NameId),
) -> Option<ValueId> {
    let (name, field) = (view.item_name(c.item), view.name(f));
    let turn = |a: &Act| {
        let mut found = None;
        each_turn(&a.what, &mut |item, t| {
            if item == name && t.field == field {
                found = Some(t.clone());
            }
        });
        found
    };
    if let Some(own) = work.act(n).and_then(turn) {
        return view.value_id(&own.was?);
    }
    for m in (0..n).rev() {
        let a = work
            .act(m)
            .filter(|a| view.annals.layer(&a.month) == Some(c.at));
        let Some(a) = a else { continue };
        if let Some(t) = turn(a) {
            return view.value_id(&t.now?);
        }
        if let Some(like) = made_like(&a.what, name) {
            let like = view.state(view.item(like?)?, c.at);
            return Some(like.get(f)?.value);
        }
    }
    None
}

/// The thing that `what` makes the one called `name` like, when it makes that; `Some(None)`, like
/// none.
fn made_like<'a>(what: &'a What, name: &str) -> Option<Option<&'a str>> {
    match what {
        What::Make { item, like, .. } if item == name => Some(like.as_deref()),
        What::Several(all) => all.iter().find_map(|w| made_like(w, name)),
        _ => None,
    }
}

impl End {
    /// What ends the change that `o` is the outlook of; `own` tells the layers it says itself that
    /// it ends at.
    #[must_use]
    pub fn of(o: &Outlook, own: impl Fn(usize) -> bool) -> Self {
        let end = Self::out(o);
        match end.at() {
            Some(l) if own(l) => Self::Own(l),
            _ => end,
        }
    }

    fn out(o: &Outlook) -> Self {
        match o.until {
            Until::End => Self::Never,
            Until::Layer(l, _) => Self::Later(usize::from(l)),
            Until::File(l, _) => Self::File(usize::from(l)),
            Until::Same(l) => Self::Same(usize::from(l)),
            Until::Gone(l) => Self::Gone(usize::from(l)),
        }
    }

    /// The layer it is at.
    #[must_use]
    pub const fn at(self) -> Option<usize> {
        match self {
            Self::Later(l) | Self::File(l) | Self::Same(l) | Self::Gone(l) | Self::Own(l) => {
                Some(l)
            }
            Self::Never => None,
        }
    }
}

impl Holds {
    /// Adds what becomes of the fields of `item`; `own` tells the layers the changes of it say
    /// themselves that they end at.
    pub fn add<'o>(
        &mut self,
        item: ItemId,
        all: impl IntoIterator<Item = &'o Outlook>,
        own: impl Fn(usize) -> bool,
    ) {
        let mut end: Option<End> = None;
        for o in all {
            let one = End::of(o, &own);
            // What says something else first, and only then what says the same.
            let order = |e: End| (matches!(e, End::Same(_)), e.at().unwrap_or(usize::MAX));
            let sooner = |e: End| match (one, e) {
                (End::Never, _) => false,
                (_, End::Never) => true,
                _ => order(one) < order(e),
            };
            if end.is_none_or(sooner) {
                end = Some(one);
            }
            for l in &o.kept {
                let of = self.carried.entry(usize::from(*l)).or_default();
                of.insert(item);
            }
        }
        if let Some(end) = end {
            self.until.entry(end).or_default().insert(item);
        }
    }

    /// Both together.
    pub fn join(&mut self, other: Self) {
        for (end, items) in other.until {
            self.until.entry(end).or_default().extend(items);
        }
        for (l, items) in other.carried {
            self.carried.entry(l).or_default().extend(items);
        }
    }

    /// It in words, a line for each end and each layer it was carried into, with the things that is
    /// so of; `month` says what a layer is called.
    pub fn said(&self, month: impl Fn(usize) -> String) -> Vec<(String, BTreeSet<ItemId>)> {
        // What nothing ends first, then what ends, and last what the world comes to by itself.
        let mut ends: Vec<_> = self.until.iter().collect();
        let sort = |e: &End| match e {
            End::Never => 0,
            End::Own(_) => 1,
            End::Later(_) => 2,
            End::File(_) => 3,
            End::Gone(_) => 4,
            End::Same(_) => 5,
        };
        ends.sort_by_key(|(e, _)| (sort(e), e.at()));
        let same = ends.partition_point(|(e, _)| sort(e) < 5);
        // Several months that say the same are one line.
        let same = match ends.len() - same {
            0 | 1 => Vec::new(),
            _ => ends.split_off(same),
        };
        let ends = ends.into_iter().map(|(end, items)| {
            let n = count(items.len(), "entry");
            let words = match end {
                End::Never => format!("{n} in all later months"),
                End::Later(l) => format!("{n} until the next change in {}", month(*l)),
                End::File(l) => {
                    let month = month(*l);
                    format!("{n} until {month}, where the reference world has a different value")
                }
                End::Gone(l) => {
                    let are = if items.len() == 1 { "it's" } else { "they're" };
                    format!("{n} until {}, when {are} removed", month(*l))
                }
                End::Same(l) => {
                    format!("{n} until {}, which already has the same value", month(*l))
                }
                End::Own(l) => format!("{n} until {}, when the change ends", month(*l)),
            };
            (words, items.clone())
        });
        let same = same
            .first()
            .zip(same.last())
            .map(|((first, _), (last, _))| {
                let all = same.iter().flat_map(|(_, items)| items.iter());
                let all: BTreeSet<ItemId> = all.copied().collect();
                let n = count(all.len(), "entry");
                let [first, last] = [first, last].map(|e| month(e.at().unwrap_or(0)));
                let words = format!(
                    "{n} until a later month that already has the same value \
                                     ({first} to {last})"
                );
                (words, all)
            });
        let carried = self.carried.iter().map(|(l, items)| {
            let (n, month) = (count(items.len(), "entry"), month(*l));
            let words = format!("{n} also changed in {month}, which repeated the old value");
            (words, items.clone())
        });
        ends.chain(same).chain(carried).collect()
    }
}
