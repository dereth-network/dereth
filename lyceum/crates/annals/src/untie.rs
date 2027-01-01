//! What lets go of a thing that is taken out of the world: another that stands there and has it in
//! a list, as what brings it forth has. Left alone, it would name something that isn't there.

use std::collections::{BTreeMap, BTreeSet};

use crate::draft::View;
use crate::refs::Refs;
use crate::run::Read;
use crate::store::{ItemId, NameId};
use crate::work::{Turn, What};

/// What it takes to have the others that stand in the month at `at` of `view` let go of `items`,
/// which are taken out then: each a change of one of them. `refs`: who names what there. A shop
/// that sells what is no more is a person's to see to, for what it sells instead is theirs to say.
#[must_use]
pub fn untied(view: &View<'_>, refs: &Refs, items: &[ItemId], at: usize) -> Vec<What> {
    let gone: BTreeSet<ItemId> = items.iter().copied().collect();
    let mut lost: BTreeMap<ItemId, BTreeMap<NameId, BTreeSet<usize>>> = BTreeMap::new();
    for item in &gone {
        let kind = view.kind_of(*item);
        if view.annals.schema.stands(kind).is_none() {
            continue;
        }
        let uses = refs.uses(view, *item, at).into_iter();
        for u in uses.filter(|u| view.kind_of(u.item) == kind && !gone.contains(&u.item)) {
            for way in refs.ways(view, &u, view.item_name(*item), at) {
                if let Some(n) = entry(&way, view.name(u.field)) {
                    let of = lost.entry(u.item).or_default();
                    of.entry(u.field).or_default().insert(n);
                }
            }
        }
    }
    let less = |(item, fields): (ItemId, BTreeMap<NameId, BTreeSet<usize>>)| {
        let state = view.state(item, at);
        let turns = fields.into_iter().filter_map(|(field, gone)| {
            let was = view.value(state.get(field)?.value).to_toml();
            let all = was.as_array()?.iter().enumerate();
            let stay = all.filter(|(n, _)| !gone.contains(n)).map(|e| e.1.clone());
            let stay: Vec<toml::Value> = stay.collect();
            Some(Turn {
                field: view.name(field).to_owned(),
                now: (!stay.is_empty()).then_some(toml::Value::Array(stay)),
                was: Some(was),
                since: None,
            })
        });
        What::Set {
            item: view.item_name(item).to_owned(),
            fields: turns.collect(),
        }
    };
    lost.into_iter().map(less).collect()
}

/// Which entry of the list `field` the way `way` leads into.
fn entry(way: &str, field: &str) -> Option<usize> {
    let rest = way.strip_prefix(field)?.strip_prefix('[')?;
    rest.split_once(']')?.0.parse().ok()
}
