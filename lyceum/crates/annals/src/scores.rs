//! Tables a person says as one number: a creature's Strength, its health, what it has learnt of a
//! skill. A row holds each as a table, with the number in one part of it; and of some the rest of
//! the row gives a share as well, as half of a creature's Endurance is health. What a person reads
//! and types is what it comes to, and the table is made of that where it is done.
//!
//! Which they are the schema says; the annals know no game.

use serde_json::Value as Json;

use crate::draft::View;
use crate::run::{Read, State};
use crate::schema::Schema;
use crate::typing::Row;
use crate::value::{encode, Val};

/// How a table and one number are the same.
#[derive(Clone, Debug, PartialEq)]
pub struct Score {
    /// The part the number is in.
    part: String,
    /// The part that says again what it comes to.
    also: Option<String>,
    /// The field that gives a share of it: that field's own number, through this, halves up.
    from: Option<(String, i64)>,
    /// What else a new one has.
    new: toml::Table,
}

/// The whole number in the part `part` of `v`, a part left out being nought.
fn number(v: Val<'_>, part: &str) -> Option<i64> {
    match v {
        Val::Int(n) => Some(n),
        Val::Table(t) => Some(t.get(part).and_then(Val::int).unwrap_or(0)),
        _ => None,
    }
}

impl Score {
    /// The one `s` says, as the schema's `scores` do.
    pub(crate) fn read(s: &Json) -> Option<Self> {
        let text = |v: &Json| v.as_str().map(str::to_owned);
        let from = match s.get("from") {
            None => None,
            Some(f) => Some((text(&f["field"])?, f["over"].as_i64().filter(|n| *n > 0)?)),
        };
        let new = s["new"].as_object().into_iter().flatten();
        let new = new.filter_map(|(k, v)| Some((k.clone(), v.as_i64()?.into())));
        Some(Self {
            part: text(&s["in"])?,
            also: s.get("also").and_then(text),
            from,
            new: new.collect(),
        })
    }

    /// The share the rest of the row gives; `None` when it lacks what gives one.
    fn share(&self, row: Row<'_, '_>) -> Option<i64> {
        let Some((field, over)) = &self.from else {
            return Some(0);
        };
        let n = number(row(field)?, &self.part)?.max(0);
        Some((2 * n + over) / (2 * over))
    }

    /// The least it can come to in a row whose other fields `row` gives.
    #[must_use]
    pub fn least(&self, row: Row<'_, '_>) -> i64 {
        self.share(row).unwrap_or(0)
    }

    /// The field that gives a share of it.
    #[must_use]
    pub fn from(&self) -> Option<&str> {
        self.from.as_ref().map(|f| f.0.as_str())
    }

    /// The number a person reads for `v` in a row whose other fields `row` gives. `None` when it
    /// is no such table, nor the number itself.
    #[must_use]
    pub fn of(&self, v: Val<'_>, row: Row<'_, '_>) -> Option<i64> {
        let Val::Table(t) = v else { return v.int() };
        let own = number(v, &self.part)?;
        // Where nothing says what gives the rest, the row itself may say what it comes to.
        let again = || t.get(self.also.as_ref()?)?.int();
        let share = self.share(row);
        Some(share.map_or_else(|| again().unwrap_or(own), |s| own.saturating_add(s)))
    }

    /// The table that comes to `n` in a row whose other fields `row` gives, or to the least it can
    /// there: `was` with its number turned, or a new one.
    #[must_use]
    pub fn put(&self, was: Option<Val<'_>>, n: i64, row: Row<'_, '_>) -> toml::Value {
        let was = was.filter(|w| matches!(w, Val::Table(_)));
        if let Some(w) = was.filter(|w| self.of(*w, row) == Some(n)) {
            return w.to_toml();
        }
        let mut out = match was.map(Val::to_toml) {
            Some(toml::Value::Table(t)) => t,
            _ => self.new.clone(),
        };
        let share = self.least(row);
        let own = n.saturating_sub(share).max(0);
        // Rows leave out a part that is nought.
        if own != 0 || out.contains_key(&self.part) {
            out.insert(self.part.clone(), own.into());
        }
        if let Some(also) = &self.also {
            out.insert(also.clone(), own.saturating_add(share).into());
        }
        out.into()
    }
}

/// The scores a kind of row has: by the whole name of its field, or by its table.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Scores {
    exact: Vec<(String, Score)>,
    any: Vec<(String, Score)>,
}

impl Scores {
    pub fn read(all: &Json) -> Self {
        let mut out = Self::default();
        for s in all.as_array().into_iter().flatten() {
            let Some((path, score)) = s["path"].as_str().zip(Score::read(s)) else {
                continue;
            };
            match path.strip_suffix(".*") {
                Some(table) => out.any.push((table.to_owned(), score)),
                None => out.exact.push((path.to_owned(), score)),
            }
        }
        out
    }

    pub fn of(&self, field: &str) -> Option<&Score> {
        let (table, _) = field.split_once('.')?;
        let exact = self.exact.iter().find(|s| s.0 == field);
        let found = exact.or_else(|| self.any.iter().find(|s| s.0 == table));
        found.map(|s| &s.1)
    }
}

impl Schema {
    /// How the field `name` of the kind at `kind` is one number to a person, where it is a table
    /// that is.
    #[must_use]
    pub fn score(&self, kind: u8, name: &str) -> Option<&Score> {
        self.meaning.kind(kind)?.scores.of(name)
    }
}

/// The numbers in `said`, each a field of an item of the kind at `kind` and what it shall read, made
/// the tables they are to a row where they are said for scores. `state` has the item's fields before;
/// what gives a share of a score is as `said` leaves it.
pub(crate) fn settle(
    view: &View<'_>,
    kind: u8,
    state: &State,
    said: &mut [(&str, &mut Option<toml::Value>)],
) {
    let schema = &view.annals.schema;
    let number = |v: &Option<toml::Value>| v.as_ref().and_then(toml::Value::as_integer);
    let scores: Vec<(usize, &Score, i64)> = (said.iter().enumerate())
        .filter_map(|(i, (f, v))| Some((i, schema.score(kind, f)?, number(v)?)))
        .collect();
    if scores.is_empty() {
        return;
    }
    let stands = |f: &str| Some(view.value(state.get(view.name_id(f)?)?.value));
    let shares = |f: &str| scores.iter().any(|s| s.1.from() == Some(f));
    let kept: Vec<(&str, Option<Vec<u8>>)> = (said.iter())
        .filter(|(f, _)| shares(f))
        .map(|(f, v)| {
            let bytes = v.as_ref().map(|v| {
                let mut b = Vec::new();
                encode(v, &mut b);
                b
            });
            (*f, bytes)
        })
        .collect();
    let row = |f: &str| match kept.iter().rev().find(|k| k.0 == f) {
        Some((_, v)) => v.as_ref().map(|b| Val::read(b)),
        None => stands(f),
    };
    let put = |(i, s, n): &(usize, &Score, i64)| (*i, s.put(stands(said[*i].0), *n, &row));
    let done: Vec<(usize, toml::Value)> = scores.iter().map(put).collect();
    for (i, v) in done {
        *said[i].1 = Some(v);
    }
}
