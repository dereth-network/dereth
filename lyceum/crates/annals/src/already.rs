//! What a world has by itself already of what a change is to do: the change was taken in before, or
//! somebody else has made the same one.
//!
//! An act done again finds that out for each of its parts. A field that is to read as it does, and
//! an entry that is to be in the list it is in, are no work at all; the rest is told here: a thing
//! to be made that is there, one to be taken out that is gone, and what a rule reckons, which only
//! what came of it for whoever sent it can say ([`crate::outcome`]).

use std::collections::BTreeSet;

use crate::change::Came;
use crate::draft::View;
use crate::outcome::Outcome;
use crate::run::{Read, State};
use crate::store::{Annals, ItemId};
use crate::value::Val;
use crate::work::{alike, Act, Turn, What};

/// What the world has otherwise by itself of the thing `item` that act `n` is to make at layer `at`
/// with `fields`, beyond those: fields it had for whoever sent the change, of which `came` this,
/// before any later act. `None` when the world hasn't got the thing there; and when it is another
/// that goes by the same name, of which less than half is as the change makes it.
pub(crate) fn made(
    view: &View<'_>,
    (n, at): (usize, usize),
    item: &str,
    fields: &[Turn],
    came: Option<&Outcome>,
) -> Option<Vec<Turn>> {
    let annals = view.annals;
    let i = annals.item(item)?;
    let state = annals.state(i, at);
    if !state.present || !view.state(i, at).present {
        return None;
    }
    let kind = annals.kind_of(i);
    let keys = &annals.schema.kinds[usize::from(kind)].keys;
    // What its name says already is no likeness.
    let tells = |f: &str| !keys.iter().any(|k| k == f);
    let own = fields.iter().filter(|t| tells(&t.field));
    let since = |t: &Turn| came.is_some_and(|c| c.has(annals, (i, at), n, &t.field, &state));
    let own = own.map(|t| has(annals, kind, &state, t) || since(t));
    let said = |f: &str| fields.iter().any(|t| t.field == f);
    let more = came.into_iter().flat_map(|c| {
        let fields = c.left_by(annals, (i, at), n).into_iter();
        let fields = fields.filter(|(f, _)| tells(f) && !said(f));
        fields.map(|(f, now)| {
            let is = c.has(annals, (i, at), n, f, &state);
            let turn = Turn {
                field: f.to_owned(),
                now: now.cloned(),
                ..Turn::default()
            };
            (is, (!is).then_some(turn))
        })
    });
    let (is, more): (Vec<bool>, Vec<Option<Turn>>) = more.unzip();
    let is: Vec<bool> = own.chain(is).collect();
    let so = is.iter().filter(|is| **is).count();
    (so * 2 >= is.len()).then(|| more.into_iter().flatten().collect())
}

/// Whether a thing of `kind` that the world has as `state` says has the field `turn` is of as that
/// makes it. A list has what it is to have when it has more besides.
pub(crate) fn has(annals: &Annals, kind: u8, state: &State, turn: &Turn) -> bool {
    let value = || Some(annals.value(state.get(annals.find_name(&turn.field)?)?.value));
    let reads = value().map(Val::to_toml);
    if annals.schema.is_one(kind, &turn.field) {
        return alike(reads.as_ref(), turn.now.as_ref());
    }
    holds(reads.as_ref(), turn.now.as_ref())
}

/// Whether what reads as `value` has all that `wants` has: the same, or a list with each of its
/// entries in.
pub(crate) fn holds(value: Option<&toml::Value>, wants: Option<&toml::Value>) -> bool {
    let list = |v: Option<&toml::Value>| v.and_then(toml::Value::as_array).cloned();
    match (list(value), list(wants)) {
        (Some(mut there), Some(wants)) => wants.iter().all(|w| {
            let at = there.iter().position(|t| alike(Some(t), Some(w)));
            at.is_some_and(|at| {
                there.swap_remove(at);
                true
            })
        }),
        _ => alike(value, wants),
    }
}

/// Whether the thing `item`, which is to be taken out at layer `at`, is gone from there already: the
/// world had it before, or it was there for whoever sent the change, whose `came` it is.
pub(crate) fn out(view: &View<'_>, at: usize, item: &str, came: Option<&Came>) -> bool {
    let annals = view.annals;
    let gone = came.is_some_and(|c| c.there == (true, false));
    let Some(i) = view.item(item) else {
        return gone;
    };
    let had = || annals.knows(i) && (0..at).any(|k| annals.state(i, k).present);
    !view.state(i, at).present && (gone || had())
}

/// The things that `act`, the one in place `n`, was to do something to and that the world of `view`
/// has by itself as it makes them.
pub(crate) fn there(view: &View<'_>, n: usize, act: &Act, came: &Outcome) -> BTreeSet<ItemId> {
    let annals = view.annals;
    let mut out: BTreeSet<ItemId> = came.there(n).collect();
    let Some(at) = annals.layer(&act.month) else {
        return out;
    };
    // A thing of which one part is there and another isn't is not there as the act makes it.
    let mut not = BTreeSet::new();
    each(&act.what, &mut |what| {
        let Some(item) = what.item().and_then(|i| annals.item(i)) else {
            return;
        };
        let state = annals.state(item, at);
        let is = match what {
            What::Set { fields, .. } | What::Make { fields, .. } => {
                let kind = annals.kind_of(item);
                let done = |t: &Turn| {
                    has(annals, kind, &state, t)
                        || came.has(annals, (item, at), n, &t.field, &state)
                };
                state.present && fields.iter().all(done)
            }
            What::TakeOut { .. } => !state.present,
            What::Bring { .. } => {
                state.present
                    && at
                        .checked_sub(1)
                        .is_none_or(|b| !annals.state(item, b).present)
            }
            _ => return,
        };
        if is {
            out.insert(item);
        } else {
            not.insert(item);
        }
    });
    out.retain(|i| !not.contains(i));
    out
}

/// Tells `each` of every single thing `what` does.
fn each<'a>(what: &'a What, each: &mut dyn FnMut(&'a What)) {
    match what {
        What::Several(all) => {
            for w in all {
                self::each(w, each);
            }
        }
        one => each(one),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_list_with_more_in_it_has_what_it_is_to_have() {
        let v = |s: &str| format!("v = {s}").parse::<toml::Table>().unwrap()["v"].clone();
        let is = |a: &str, b: &str| holds(Some(&v(a)), Some(&v(b)));
        assert!(is("[1, 2, 3]", "[3, 1]") && is("[1]", "[]"));
        assert!(!is("[1, 2]", "[1, 1]") && !is("[1]", "[1, 2]"));
        assert!(is("'a'", "'a'") && !is("'a'", "'b'"));
        assert!(!holds(None, Some(&v("[1]"))) && holds(None, None));
        // The smallest there is of a list is no list.
        assert!(!holds(None, Some(&v("[]"))));
    }
}
