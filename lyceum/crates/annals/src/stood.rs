//! How things stood on the way through a change: after an act of which a later one made something
//! else.
//!
//! What came of a change ([`crate::change::came`]) says how each thing reads at the end of it. When
//! whoever keeps the world takes some acts and leaves a later one of the same thing, the world
//! reads as no end of anybody's: only what stood between tells that it has those they took.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use rayon::prelude::*;

use crate::change::{tell_fields, Came};
use crate::draft::View;
use crate::run::{Read, State};
use crate::store::{Annals, ItemId, NameId, ValueId};
use crate::work::Work;

/// How things stood on the way through a change.
#[derive(Debug, Default)]
pub(crate) struct Stood {
    /// What an act made of a thing where a later one has made something else of it since: only that,
    /// by the acts.
    pub passed: Vec<Came>,
    /// Of each thing several acts touched, at a layer: the act that did something to a field last.
    pub last: HashMap<(ItemId, usize), BTreeMap<NameId, usize>>,
}

/// What an act did to a field: what it read before, and after.
type Turned = (NameId, Option<ValueId>, Option<ValueId>);

impl Stood {
    /// How the things `work` changes in the world of `annals` stood after each of its acts. Of what
    /// one act alone touches there is nothing to say.
    pub fn of(annals: &Annals, work: &Work) -> Self {
        let steps = work.steps(annals);
        // How many acts touch each thing, and at which layers: one may change what another says at a
        // later one.
        let mut touched: HashMap<ItemId, (usize, BTreeSet<usize>)> = HashMap::new();
        let items: Vec<Vec<ItemId>> = steps.iter().map(|s| work.items_of(s.0)).collect();
        for ((_, at), items) in steps.iter().zip(&items) {
            for item in items {
                let (acts, layers) = touched.entry(*item).or_default();
                *acts += 1;
                layers.insert(*at);
            }
        }
        let several = |i: &ItemId| touched.get(i).is_some_and(|t| t.0 > 1);
        let Some(first) = items.iter().position(|all| all.iter().any(several)) else {
            return Self::default();
        };
        let end = work.over(annals);
        // The acts taken back one after the other, the last first: before and after each is there to
        // be read.
        let mut draft = end.draft.clone();
        let mut out = Self::default();
        for ((act, _), items) in steps.iter().zip(&items).skip(first).rev() {
            let act = *act;
            let places: Vec<(ItemId, usize)> = items
                .iter()
                .filter(|i| several(i))
                .flat_map(|i| touched[i].1.iter().map(|at| (*i, *at)))
                .collect();
            let stand = |draft: &_| -> Vec<State> {
                let view = View { annals, draft };
                places.par_iter().map(|p| view.state(p.0, p.1)).collect()
            };
            let after = stand(&draft);
            draft.undo();
            let before = stand(&draft);
            for (((item, at), before), after) in places.iter().zip(before).zip(after) {
                let at = *at;
                let turned = turned(&before, &after);
                let last = out.last.entry((*item, at)).or_default();
                for (field, ..) in &turned {
                    last.entry(*field).or_insert(act);
                }
                let (was, is) = (annals.state(*item, at), end.state(*item, at));
                let went = before.present != after.present && is.present != after.present;
                // Of what an act took out there is no more to say than that.
                let stays = |t: &Turned| !after.present || is.present && value(&is, t.0) == t.2;
                let turned: Vec<Turned> = turned.into_iter().filter(|t| !stays(t)).collect();
                let mut came = Came {
                    item: end.item_name(*item).to_owned(),
                    month: annals.layers[at].id.clone(),
                    act: Some(act),
                    there: (before.present, after.present),
                    ..Came::default()
                };
                tell_fields(&end, *item, &turned, &mut came);
                if was.present {
                    // What was so before the change tells of none of its acts.
                    came.keep(|c, field| !c.reads(annals, &was, field));
                }
                if went || came.says_any() {
                    out.passed.push(came);
                }
            }
        }
        out.passed.reverse();
        out
    }
}

impl Stood {
    /// Says of each new thing in `came`, which came of the change, what a later act than the one
    /// that made it has done to it. `view` is the world with the change in.
    pub fn tell(&self, view: &View<'_>, came: &mut [Came]) {
        for c in came.iter_mut().filter(|c| c.there == (false, true)) {
            let spot = view.item(&c.item).zip(view.annals.layer(&c.month));
            let last = spot.and_then(|spot| self.last.get(&spot));
            for (field, act) in last.into_iter().flatten() {
                let name = view.name(*field);
                if Some(*act) > c.act && c.now.contains_key(name) {
                    c.by.insert(name.to_owned(), *act);
                }
            }
        }
    }
}

/// The value of `field` in `state`.
fn value(state: &State, field: NameId) -> Option<ValueId> {
    state.get(field).map(|s| s.value)
}

/// What is otherwise in `after` than in `before`; all of a thing that came or went.
fn turned(before: &State, after: &State) -> Vec<Turned> {
    let names = |s: &State| -> Vec<NameId> {
        let there = s.fields.iter().filter(|_| s.present);
        there.map(|f| f.name).collect()
    };
    let all: BTreeSet<NameId> = names(before).into_iter().chain(names(after)).collect();
    let of = |s: &State, n| value(s, n).filter(|_| s.present);
    let each = all.into_iter().map(|n| (n, of(before, n), of(after, n)));
    each.filter(|(_, was, now)| was != now).collect()
}
