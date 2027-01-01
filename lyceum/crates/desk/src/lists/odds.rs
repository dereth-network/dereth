//! How likely the entries of a list are, in percent, where they are drawn: what a list shows beside
//! the parts of an entry, and what is made of a percentage a person types.

use lyceum_annals::amend::{Amended, At};
use lyceum_annals::odds::{percent, Draws, Odds};
use lyceum_annals::tell::number;
use lyceum_annals::ListOf;
use toml::Value;

use super::edit::place_of;
use crate::panel::Now;
use crate::thing::{value, Thing};

/// What the columns are called that are no part of an entry.
pub(super) const CHANCE: &str = "chance %";
pub(super) const SET: &str = "set %";

/// How likely the entries of the list `of` of `thing` are, when they are drawn.
pub(super) fn of<'a>(now: &Now<'a>, thing: &Thing, of: &ListOf) -> Option<&'a Odds> {
    let odds = now.schema().meaning.odds(of.kind, &of.field);
    let view = now.view();
    let row = |f: &str| value(&view, &thing.state, f);
    odds.filter(|o| of.inside.is_none() && o.applies(&row))
}

/// Which set the entry `i` is in, as a person reads it, with what the set leaves for nothing where
/// it is said of the set's first.
pub(super) fn set_said(draws: &Draws, i: usize) -> String {
    let Some((own, set)) = draws.entries.get(i).and_then(|d| Some((d, d.set?))) else {
        return String::new();
    };
    let mut out = number(set + 1);
    if let Some(with) = own.under {
        out = format!("{out}, with row {}", number(with + 1));
    }
    let first = draws.entries.iter().position(|d| d.set == Some(set));
    match rest(draws, set).filter(|_| first == Some(i)) {
        Some(rest) => format!("{out} · {rest} nothing"),
        None => out,
    }
}

/// How often the set `set` makes nothing though no entry says so.
pub(super) fn rest(draws: &Draws, set: usize) -> Option<String> {
    let rest = draws.rests.get(set).filter(|r| **r > 0.0)?;
    Some(percent(*rest))
}

/// The set that ends with the entry `i`, where that leaves something for nothing.
pub(super) fn ends(draws: &Draws, i: usize) -> Option<String> {
    let set = draws.entries.get(i)?.set?;
    let last = draws.entries.iter().rposition(|d| d.set == Some(set));
    rest(draws, set).filter(|_| last == Some(i))
}

/// Puts `all` into `list` at `at`, and says where they are.
pub(super) fn put(list: &mut Amended<'_>, at: &At, odds: &Odds, all: Vec<Value>) -> Vec<At> {
    let from = at.entry.min(list.len(at));
    let places = (from..from + all.len()).map(At::whole).collect();
    list.rework(|now| odds.put(now, from, all));
    places
}

/// Takes the entries `all` out of `list`. What a set makes nothing at can come and go with them.
pub(super) fn take(list: &mut Amended<'_>, odds: &Odds, all: &[At]) {
    let entries: Vec<(At, Value)> = all
        .iter()
        .filter_map(|at| Some((at.clone(), list.get(at)?.clone())))
        .collect();
    for (at, entry) in entries.into_iter().rev() {
        if let Some(at) = place_of(list, at, &entry, Some(odds)) {
            list.rework(|all| odds.take(all, at.entry));
        }
    }
}

/// Moves the entries `all` of `list` one place down, or up; where they are then.
pub(super) fn shift(
    list: &mut Amended<'_>,
    odds: &Odds,
    all: &[At],
    down: bool,
) -> Result<Vec<At>, String> {
    let mut places: Vec<usize> = all.iter().map(|at| at.entry).collect();
    places.sort_unstable();
    let end = match down {
        true => places
            .last()
            .is_none_or(|n| n + 1 >= list.len(&At::whole(0))),
        false => places.first().is_none_or(|n| *n == 0),
    };
    if end {
        return Ok(all.to_vec());
    }
    let to = |n: usize| if down { n + 1 } else { n - 1 };
    let moved = list.rework(|now| {
        let mut next = now.clone();
        let mut swap = |n: &usize| odds.swap(&mut next, *n, to(*n));
        match down {
            true => places.iter().rev().try_for_each(&mut swap),
            false => places.iter().try_for_each(&mut swap),
        }?;
        *now = next;
        Ok(())
    });
    moved.map(|()| places.into_iter().map(|n| At::whole(to(n))).collect())
}
