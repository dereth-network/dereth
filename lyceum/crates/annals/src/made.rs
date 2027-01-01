//! A thing someone made, as whoever reads of it wants to know it: what it was made like, what is
//! otherwise than that, and what it is had from ([`made`]). That it is new says nothing of it.

use rayon::prelude::*;

use crate::draft::View;
use crate::patterns::{shape, Alike, Changed};
use crate::refs::{Refs, Use};
use crate::run::{Read, State};
use crate::shapes::Sayer;
use crate::store::{ItemId, NameId, ValueId};
use crate::tell::{called, some, FEW};
use crate::timeline::Seen;
use crate::work::What;

/// A thing that was made.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Made {
    /// What it was made like, and the layer that is looked at in; `None`, like nothing.
    pub like: Option<(ItemId, usize)>,
    /// What is otherwise than that, as if the one had been changed into the other.
    pub differs: Changed,
    /// Where it is had from: what sells, drops, makes, wears or places it.
    pub from: Vec<Use>,
}

/// Every thing that `what`, done at layer `at`, makes, as it stands there; `view` is the world
/// with it and all else that was done to them in, and `refs` who names what there.
#[must_use]
pub fn made(view: &View<'_>, refs: &Refs, what: &What, at: usize) -> Vec<Made> {
    let mut all = Vec::new();
    each(what, &mut |item, like| {
        all.push((item.to_owned(), like.map(str::to_owned)));
    });
    let one = |(item, like): (String, Option<String>)| {
        let item = view.item(&item)?;
        let is = view.state(item, at);
        if !is.present {
            return None;
        }
        let like = like.and_then(|l| view.item(&l));
        let like = like.and_then(|l| Some((l, Seen::of(view, l, at).stands(at)?)));
        let was = like.map(|(l, at)| view.state(l, at)).unwrap_or_default();
        Some(Made {
            like,
            differs: Changed {
                item,
                at,
                there: (true, true),
                fields: between(view, item, &was, &is),
            },
            from: (refs.uses(view, item, at).into_iter())
                .filter(|u| u.gives)
                .collect(),
        })
    };
    all.into_par_iter().filter_map(one).collect()
}

/// Tells `each` of every thing `what` makes, and what that is made like.
fn each(what: &What, to: &mut dyn FnMut(&str, Option<&str>)) {
    match what {
        What::Make { item, like, .. } => to(item, like.as_deref()),
        What::Several(all) => all.iter().for_each(|w| each(w, to)),
        _ => {}
    }
}

/// The fields that read otherwise in `is` than in `was`, but for those that say which thing `item`
/// is or when it was written.
fn between(
    view: &View<'_>,
    item: ItemId,
    was: &State,
    is: &State,
) -> Vec<(NameId, Option<ValueId>, Option<ValueId>)> {
    let kind = view.kind_of(item);
    let schema = &view.annals.schema;
    let keys = &schema.kinds[usize::from(kind)].keys;
    // Its own number is what tells it from the other.
    let own = |n: &NameId| {
        let name = view.name(*n);
        schema.is_stamp(kind, name) || keys.iter().any(|k| k == name)
    };
    let mut names: Vec<NameId> = (was.fields.iter().chain(&is.fields))
        .map(|s| s.name)
        .collect();
    names.sort_unstable();
    names.dedup();
    let value = |of: &State, n: NameId| of.get(n).map(|s| s.value);
    names
        .into_iter()
        .filter(|n| !own(n))
        .map(|n| (n, value(was, n), value(is, n)))
        .filter(|(_, a, b)| match (a, b) {
            (Some(a), Some(b)) => !view.same(*a, *b),
            (a, b) => a.is_some() || b.is_some(),
        })
        .collect()
}

impl Made {
    /// The thing itself.
    #[must_use]
    pub fn item(&self) -> ItemId {
        self.differs.item
    }

    /// What of it is otherwise than what it was made like, a line for each field, with the field's
    /// whole name; of one made like nothing, all it says.
    #[must_use]
    pub fn said(&self, say: &Sayer<'_>) -> Vec<(String, String)> {
        let view = say.view;
        let all = std::slice::from_ref(&self.differs);
        let state = |(item, at): (ItemId, usize)| view.state(item, at);
        let states = [
            self.like.map(state).unwrap_or_default(),
            state((self.item(), self.differs.at)),
        ];
        let shapes = shape(view, &self.differs).into_iter();
        shapes
            .map(|s| {
                let field = s.field().map_or("", |f| view.name(f)).to_owned();
                let a = Alike {
                    kind: view.kind_of(self.item()),
                    at: self.differs.at,
                    shape: vec![s],
                    which: vec![0],
                };
                let words = if self.like.is_some() {
                    say.say(&a, all, &states).join("; ")
                } else {
                    say.values(&a, all, &states)
                };
                (field, words)
            })
            .collect()
    }

    /// Whether it is something that stands in the world by itself, which nothing gives.
    #[must_use]
    pub fn stands(&self, view: &View<'_>) -> bool {
        let kind = view.kind_of(self.item());
        view.annals.schema.stands(kind).is_some()
    }

    /// Where it is had from, by name: *Old Chest (thing 7)*; empty, from nowhere yet.
    #[must_use]
    pub fn had_from(&self, say: &Sayer<'_>) -> String {
        let mut items: Vec<ItemId> = self.from.iter().map(|u| u.item).collect();
        items.dedup();
        let name = |i: &ItemId| called(say.view, say.words, *i, self.differs.at);
        some(&items.iter().map(name).collect::<Vec<_>>(), FEW)
    }
}
