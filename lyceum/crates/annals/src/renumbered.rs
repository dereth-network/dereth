//! The numbers of the records a piece of work adds, in a world where somebody has added others
//! meanwhile.
//!
//! A new record gets the next number that is free where it is made. Two people who make one each
//! over the same release both get the same, so when the work of the one is done over a world that has
//! the other's, its records get other numbers, and what names them by these goes with them.

use std::collections::{BTreeMap, BTreeSet};

use dereth_artwork::symbol::Kind;

use crate::store::Annals;
use crate::work::{Act, What};

/// Which number each that is another here becomes. The kinds of records have numbers of their own,
/// so it says nothing of which it is.
pub(crate) struct Moves(BTreeMap<i64, i64>);

/// The first and the last number that a record of the kind `kind` of a world's own can have.
fn span(kind: &str) -> Option<(u32, u32)> {
    Kind::parse(kind)?.own_span()
}

/// That each record `acts` give a number has one of a world's own. With one of the game's it would
/// stand in place of that.
///
/// # Errors
/// One that hasn't, or is of no kind there is, as a sentence.
pub(crate) fn all_own(acts: &[Act]) -> Result<(), String> {
    fn of(what: &What) -> Result<(), String> {
        match what {
            What::File { numbers, .. } => {
                for (kind, all) in numbers {
                    let span = span(kind);
                    let is = |n: u32| span.is_some_and(|(first, last)| (first..=last).contains(&n));
                    if let Some((name, n)) = all.iter().find(|(_, n)| !is(**n)) {
                        return Err(format!(
                            "{name} in it has the number 0x{n:08X}, which no new {kind} can have"
                        ));
                    }
                }
                Ok(())
            }
            What::Several(all) => all.iter().try_for_each(of),
            _ => Ok(()),
        }
    }
    acts.iter().try_for_each(|a| of(&a.what))
}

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
            let left = |(kind, n): &(&str, i64)| {
                let (_, last) = span(kind)?;
                Some(i64::from(last) - n)
            };
            let most = new.iter().map(|r| left(r).unwrap_or(0)).min().unwrap_or(0);
            let fits = |by: &i64| new.iter().all(|(kind, n)| is_free(kind, n + by));
            // With none left they stay as they are, and saving says whose numbers they have.
            let by = (1..=most).find(fits).unwrap_or(0);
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
        if self.is_empty() {
            return;
        }
        t.iter_mut().for_each(|(_, v)| self.put_in(v));
        // The rows of a pack name another of its own by the number too: a copy of a look.
        if let Some(file) = t.get_mut("file").and_then(toml::Value::as_table_mut) {
            self.put_in_rows(file);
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

    /// The same for what the act `file` has a file of rows say, and for what that said before.
    fn put_in_rows(&self, file: &mut toml::Table) {
        for says in ["was", "now"] {
            let Some(toml::Value::String(text)) = file.get_mut(says) else {
                continue;
            };
            let Ok(mut rows) = text.parse::<toml_edit::DocumentMut>() else {
                continue;
            };
            let mut any = false;
            for (_, item) in rows.iter_mut() {
                self.put_in_item(item, &mut any);
            }
            if any {
                *text = rows.to_string();
            }
        }
    }

    fn put_in_item(&self, item: &mut toml_edit::Item, any: &mut bool) {
        match item {
            toml_edit::Item::None => {}
            toml_edit::Item::Value(v) => self.put_in_value(v, any),
            toml_edit::Item::Table(t) => {
                t.iter_mut().for_each(|(_, i)| self.put_in_item(i, any));
            }
            toml_edit::Item::ArrayOfTables(all) => {
                let rows = all.iter_mut().flat_map(toml_edit::Table::iter_mut);
                rows.for_each(|(_, i)| self.put_in_item(i, any));
            }
        }
    }

    fn put_in_value(&self, v: &mut toml_edit::Value, any: &mut bool) {
        match v {
            toml_edit::Value::Integer(n) => {
                let Some(new) = self.0.get(n.value()) else {
                    return;
                };
                let around = n.decor().clone();
                let mut now: toml_edit::Value = format!("0x{new:08X}").parse().expect("a number");
                *now.decor_mut() = around;
                (*v, *any) = (now, true);
            }
            toml_edit::Value::Array(all) => {
                all.iter_mut().for_each(|v| self.put_in_value(v, any));
            }
            toml_edit::Value::InlineTable(t) => {
                t.iter_mut().for_each(|(_, v)| self.put_in_value(v, any));
            }
            _ => {}
        }
    }
}
