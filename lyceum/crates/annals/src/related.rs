//! What stands beside a change and isn't touched by it: what its rules find and leave alone, and
//! what names a thing it changed. Nothing of it is wrong; it is where a reader looks for what was
//! forgotten.

use std::collections::{BTreeMap, BTreeSet};

use rayon::prelude::*;

use crate::ask::Ask;
use crate::draft::View;
use crate::refs::Refs;
use crate::run::Read;
use crate::store::{ItemId, NameId};
use crate::sum::Sum;
use crate::work::{What, Work};

/// Things a change has to do with and doesn't touch.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Related {
    /// The rule of an act is about these, and leaves them as they are.
    Left {
        act: usize,
        /// The layer the act is done at.
        at: usize,
        items: Vec<ItemId>,
        /// How many of them it names as those it leaves out.
        but: usize,
    },
    /// These, all of one kind, name something that was changed, in the same field, or in the same
    /// table by many of its entries.
    Names {
        kind: u8,
        field: String,
        items: Vec<ItemId>,
    },
}

/// So many entries of a table are told one by one.
const FEW: usize = 3;

/// What the changes of `work` leave alone; `view` is the world with them in, `refs` who names what
/// there, and `sum` what they come to.
#[must_use]
pub fn related(view: &View<'_>, refs: &Refs, work: &Work, sum: &Sum) -> Vec<Related> {
    let mut out: Vec<Related> = Vec::new();
    for (n, act) in work.acts().enumerate() {
        let Some(at) = view.annals.layer(&act.month) else {
            continue;
        };
        // What the world has already as the rule makes it isn't left alone.
        let done = sum.acts[n].iter().map(|p| p.changed.item);
        let done: BTreeSet<ItemId> = done.chain(sum.there[n].iter().copied()).collect();
        let (mut items, mut but) = (BTreeSet::new(), 0);
        each_rule(&act.what, &mut |rule| {
            let Ok(ask) = Ask::read(&rule.of, &view.annals.schema) else {
                return;
            };
            // One that was asked of some things only is about no others.
            let asked = |i: &ItemId| rule.only.is_empty() || rule.only.contains(view.item_name(*i));
            for item in ask.find(view, at).into_iter().filter(asked) {
                if !done.contains(&item) && items.insert(item) {
                    but += usize::from(rule.but.contains(view.item_name(item)));
                }
            }
        });
        if !items.is_empty() {
            let items = items.into_iter().collect();
            out.push(Related::Left {
                act: n,
                at,
                items,
                but,
            });
        }
    }
    let touched = sum.things();
    let mut by: BTreeMap<(u8, NameId), BTreeSet<ItemId>> = BTreeMap::new();
    let stays = sum
        .did
        .par_iter()
        .filter(|d| d.changed.there == (true, true));
    let uses = stays.flat_map_iter(|d| {
        let all = refs.uses(view, d.changed.item, d.changed.at).into_iter();
        all.filter(|u| !touched.contains(&u.item))
            .map(|u| ((view.kind_of(u.item), u.field), u.item))
    });
    for (key, item) in uses.collect::<Vec<_>>() {
        by.entry(key).or_default().insert(item);
    }
    let table = |f: &str| f.split_once('.').map(|t| t.0.to_owned());
    let mut entries: BTreeMap<(u8, String), usize> = BTreeMap::new();
    for (kind, f) in by.keys() {
        if let Some(t) = table(view.name(*f)) {
            *entries.entry((*kind, t)).or_default() += 1;
        }
    }
    let mut called: BTreeMap<(u8, String), BTreeSet<ItemId>> = BTreeMap::new();
    for ((kind, f), items) in by {
        let name = view.name(f);
        let many = table(name).filter(|t| entries[&(kind, t.clone())] > FEW);
        let name = many.unwrap_or_else(|| name.to_owned());
        called.entry((kind, name)).or_default().extend(items);
    }
    let mut names: Vec<Related> = called
        .into_iter()
        .map(|((kind, field), items)| Related::Names {
            kind,
            field,
            items: items.into_iter().collect(),
        })
        .collect();
    names.sort_by_key(|r| std::cmp::Reverse(r.items().len()));
    out.append(&mut names);
    out
}

impl Related {
    #[must_use]
    pub fn items(&self) -> &[ItemId] {
        match self {
            Self::Left { items, .. } | Self::Names { items, .. } => items,
        }
    }
}

/// Tells `each` of every rule in `what`.
fn each_rule(what: &What, each: &mut dyn FnMut(&crate::rule::Rule)) {
    match what {
        What::Rule(r) => each(r),
        What::Several(all) => all.iter().for_each(|w| each_rule(w, each)),
        _ => {}
    }
}
