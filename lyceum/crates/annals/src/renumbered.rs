//! The numbers of the records a piece of work adds, in a world where somebody has added others
//! meanwhile.
//!
//! A new record gets the next number that is free where it is made. Two people who make one each
//! over the same release both get the same, so when the work of the one is done over a world that has
//! the other's, its records get other numbers, and what names them by these goes with them.

use std::collections::{BTreeMap, BTreeSet};

use crate::store::Annals;

/// Which number each that is another here becomes. The kinds of records have numbers of their own,
/// so it says nothing of which it is.
pub(crate) struct Moves(BTreeMap<i64, i64>);

/// The records the files in `work` number, by their kinds and names.
fn given(work: &toml::Table) -> BTreeMap<(&str, &str), i64> {
    fn of<'a>(t: &'a toml::Table, out: &mut BTreeMap<(&'a str, &'a str), i64>) {
        let file = t.get("file").and_then(toml::Value::as_table);
        let numbers = file.filter(|f| f.contains_key("now"));
        let numbers = numbers.and_then(|f| f.get("numbers")?.as_table());
        for (kind, all) in numbers.into_iter().flatten() {
            for (name, n) in all.as_table().into_iter().flatten() {
                if let Some(n) = n.as_integer() {
                    out.insert((kind, name), n);
                }
            }
        }
        each(t, "several", &mut |t| of(t, out));
    }
    let mut out = BTreeMap::new();
    each(work, "act", &mut |t| of(t, &mut out));
    out
}

fn each<'a>(t: &'a toml::Table, list: &str, does: &mut dyn FnMut(&'a toml::Table)) {
    let all = t.get(list).and_then(toml::Value::as_array);
    let all = all.into_iter().flatten();
    all.filter_map(toml::Value::as_table).for_each(does);
}

impl Moves {
    /// What becomes of the numbers in `work` in the world of `annals`.
    pub fn of(annals: &Annals, work: &toml::Table) -> Self {
        /// A record's number is never smaller; what is, is one of another sort.
        const FIRST: i64 = 1 << 24;
        let given = given(work);
        let mut out = BTreeMap::new();
        let mut new: Vec<(&str, i64)> = Vec::new();
        let here = |kind: &str| annals.numbers.get(kind);
        for ((kind, name), n) in given.into_iter().filter(|g| g.1 >= FIRST) {
            match here(kind).and_then(|all| all.get(name)) {
                // It came here before, and may have got another then.
                Some(has) if i64::from(*has) != n => drop(out.insert(n, i64::from(*has))),
                Some(_) => {}
                None => new.push((kind, n)),
            }
        }
        let taken: BTreeMap<&str, BTreeSet<i64>> = new
            .iter()
            .filter_map(|(kind, _)| {
                let all = here(kind)?.values().map(|n| i64::from(*n));
                Some((*kind, all.collect()))
            })
            .collect();
        let is_free = |kind: &str, n: i64| !taken.get(kind).is_some_and(|all| all.contains(&n));
        if new.iter().any(|(kind, n)| !is_free(kind, *n)) {
            // All of them by as much: some follow from others.
            let fits = |by: &i64| {
                let stays = |n: i64| n >> 24 == (n + by) >> 24;
                new.iter()
                    .all(|(kind, n)| stays(*n) && is_free(kind, n + by))
            };
            let by = (1..FIRST).find(fits).unwrap_or(0);
            out.extend(new.iter().map(|(_, n)| (*n, n + by)));
        }
        Self(out)
    }

    /// Whether there is nothing to do.
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Has all that `t` says go by the new numbers.
    pub fn put(&self, t: &mut toml::Table) {
        if !self.is_empty() {
            t.iter_mut().for_each(|(_, v)| self.put_in(v));
        }
    }

    fn put_in(&self, v: &mut toml::Value) {
        match v {
            toml::Value::Integer(n) => *n = self.0.get(n).copied().unwrap_or(*n),
            toml::Value::Array(all) => all.iter_mut().for_each(|v| self.put_in(v)),
            toml::Value::Table(t) => self.put(t),
            _ => {}
        }
    }
}
