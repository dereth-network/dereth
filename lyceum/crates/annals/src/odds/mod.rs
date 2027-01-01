//! How likely the entries of a list are, in percent, where the list itself says it another way: as
//! running totals, in sets that are drawn one by one, or as weights.
//!
//! Which part of an entry says it, and how, is the schema's to say. What is stored stays so written:
//! these read it as percentages, and write back what a person makes of one, with the other entries
//! left as likely as they were.

pub mod draws;
pub mod nested;
pub mod sets;

use serde_json::Value as Json;
use toml::Value;

use crate::meaning::Test;
use crate::typing::Row as RowOf;
use crate::value::{encode, Val};

/// How the entries of a list say how likely they are.
#[derive(Clone, Debug, PartialEq)]
pub struct Odds {
    /// The part of an entry that says it.
    pub part: String,
    /// The parts read with it.
    pub with: Vec<String>,
    how: How,
    /// When a thing's list is drawn at all, and when an entry of it is.
    when: Vec<Test>,
    /// The part that says what an entry makes; one without makes nothing.
    makes: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
enum How {
    Totals,
    Sets,
    Nested {
        starts: String,
        holds: String,
        goes_on: String,
    },
    Weights,
}

/// How likely an entry is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Chance {
    Always,
    Percent(f64),
}

/// An entry, as it is drawn.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Drawn {
    /// Nothing for one the server never comes to.
    pub chance: Option<Chance>,
    /// The set it is in, by its place; of running totals only where they start again, and those are
    /// drawn as one all the same.
    pub set: Option<usize>,
    /// The entry it is drawn with.
    pub under: Option<usize>,
    /// It only says how likely it is that its set makes nothing.
    pub nothing: bool,
}

/// A list, as it is drawn.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Draws {
    pub entries: Vec<Drawn>,
    /// How likely it is, in percent, that a set makes nothing though no entry of it says so.
    pub rests: Vec<f64>,
}

/// A percentage as a person reads it.
#[must_use]
pub fn percent(v: f64) -> String {
    let digits = if v.abs() >= 1.0 { 2 } else { 4 };
    let text = format!("{v:.digits$}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    match text {
        "0" | "" | "-0" if v > 0.0 => "< 0.0001%".to_owned(),
        text => format!("{text}%"),
    }
}

/// A number as rows write it: to the sixth place.
#[must_use]
pub fn decimal(v: f64) -> String {
    let s = format!("{v:.6}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" {
        "0".to_owned()
    } else {
        s.to_owned()
    }
}

fn six(v: f64) -> f64 {
    decimal(v).parse().unwrap_or(v)
}

impl std::fmt::Display for Chance {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Always => f.write_str("Always"),
            Self::Percent(v) => f.write_str(&percent(*v)),
        }
    }
}

impl Chance {
    /// What a person typed.
    ///
    /// # Errors
    /// When it is no chance: why not.
    pub fn read(typed: &str) -> Result<Self, String> {
        let typed = typed.trim();
        if typed.eq_ignore_ascii_case("always") {
            return Ok(Self::Always);
        }
        let number = typed.strip_suffix('%').unwrap_or(typed).trim_end();
        let number = match number.contains('.') {
            true => number.to_owned(),
            false => number.replace(',', "."),
        };
        let v = number.parse::<f64>().ok().filter(|v| v.is_finite());
        match v {
            Some(v) if v > 0.0 && v <= 100.0 => Ok(Self::Percent(v)),
            Some(_) => Err("must be more than 0% and at most 100%".to_owned()),
            None => Err("enter a percentage, such as 25%".to_owned()),
        }
    }
}

/// `v` as a number, whichever way it is written.
fn number(v: Option<&Value>) -> Option<f64> {
    match v? {
        #[allow(clippy::cast_precision_loss)] // no weight is that large
        Value::Integer(n) => Some(*n as f64),
        Value::Float(n) => Some(*n),
        _ => None,
    }
}

fn set(entry: &mut Value, part: &str, v: impl Into<Value>) {
    if let Some(t) = entry.as_table_mut() {
        t.insert(part.to_owned(), v.into());
    }
}

/// That another set would be drawn as part of the one before it.
fn joins(e: draws::JoinsSets) -> String {
    format!(
        "that would merge set {0} into set {1}: the first row of set {0} must be less likely than \
         all of set {1} together",
        e.set, e.before
    )
}

fn too_likely(most: f64) -> String {
    match most > 1e-4 {
        true => format!("the others in its set leave {} at most", percent(most)),
        false => "the others in its set already take 100%".to_owned(),
    }
}

fn refused(why: nested::Refused) -> String {
    match why {
        nested::Refused::Most(most) => too_likely(most),
        nested::Refused::Full => {
            "its set must stay at 100%: another set follows it under the same row".to_owned()
        }
    }
}

/// An entry of a list drawn in sets.
#[derive(Clone)]
struct Entry<'a> {
    is: Value,
    of: &'a Odds,
}

impl sets::Row for Entry<'_> {
    fn is_drawn(&self) -> bool {
        self.of.takes(&self.is) && self.chance() != 0.0
    }

    fn chance(&self) -> f64 {
        number(self.is.get(&self.of.part)).unwrap_or(0.0)
    }

    fn set_chance(&mut self, chance: f64) {
        let t = self.of.when.iter().filter_map(Test::bit);
        for (field, bit) in t {
            let now = self.is.get(field).and_then(Value::as_integer).unwrap_or(0);
            if now & bit == 0 {
                set(&mut self.is, field, now | bit);
            }
        }
        set(&mut self.is, &self.of.part, six(chance));
    }

    fn set_always(&mut self) {
        if let Some(t) = self.is.as_table_mut() {
            t.remove(&self.of.part);
        }
    }

    fn is_nothing(&self) -> bool {
        self.of.is_nothing(&self.is)
    }

    fn nothing(&self, chance: f64) -> Self {
        let asks: Vec<&str> = self.of.when.iter().filter_map(Test::here).collect();
        let own = self.is.as_table().into_iter().flatten();
        let own = own.filter(|(name, _)| asks.contains(&name.as_str()));
        let own = own.map(|(name, v)| (name.clone(), v.clone()));
        let mut out = Self {
            is: Value::Table(own.collect()),
            of: self.of,
        };
        out.set_chance(chance);
        out
    }
}

impl Odds {
    /// What `doc` says of a list; `tests` reads when it is so.
    pub(crate) fn read(doc: &Json, tests: impl FnOnce(&Json) -> Option<Vec<Test>>) -> Option<Self> {
        let text = |f: &str| doc[f].as_str().map(str::to_owned);
        let with = doc["with"].as_array().into_iter().flatten();
        Some(Self {
            part: text("in")?,
            with: with.filter_map(Json::as_str).map(str::to_owned).collect(),
            how: match doc["as"].as_str()? {
                "totals" => How::Totals,
                "sets" => How::Sets,
                "weights" => How::Weights,
                "nested" => How::Nested {
                    starts: text("starts")?,
                    holds: text("holds")?,
                    goes_on: text("goes_on")?,
                },
                _ => return None,
            },
            when: tests(&doc["when"])?,
            makes: text("makes"),
        })
    }

    /// Whether the list of a thing with these fields is drawn.
    #[must_use]
    pub fn applies(&self, row: RowOf<'_, '_>) -> bool {
        let of = self.when.iter().filter(|t| t.here().is_none());
        of.into_iter().all(|t| t.holds(None, row, &|_| true))
    }

    /// Whether the entries are in sets.
    #[must_use]
    pub fn has_sets(&self) -> bool {
        matches!(self.how, How::Sets | How::Nested { .. })
    }

    /// Whether an entry can be made always, whatever else is.
    #[must_use]
    pub fn has_always(&self) -> bool {
        matches!(self.how, How::Sets | How::Totals)
    }

    /// Whether the part says how likely `entry` is, where it can say something else.
    fn takes(&self, entry: &Value) -> bool {
        let mut kept = Vec::new();
        encode(entry, &mut kept);
        let table = Val::read(&kept).table();
        let mut own = self.when.iter().filter(|t| t.here().is_some());
        own.all(|t| t.holds(table, &|_| None, &|_| true))
    }

    /// Whether `entry` makes nothing.
    fn is_nothing(&self, entry: &Value) -> bool {
        let makes = self.makes.as_ref();
        makes.is_some_and(|p| number(entry.get(p)).is_none_or(|n| n == 0.0))
    }

    /// Whether the part says of `entry` how likely it is, and so isn't to be read as anything else.
    #[must_use]
    pub fn says(&self, entry: &Value) -> bool {
        match self.how {
            How::Sets => sets::Row::is_drawn(&Entry {
                is: entry.clone(),
                of: self,
            }),
            _ => true,
        }
    }

    /// Whether `a` and `b` are the same but for how likely they are.
    #[must_use]
    pub fn same(&self, a: &Value, b: &Value) -> bool {
        let without = |e: &Value| {
            let mut e = e.clone();
            if let Some(t) = e.as_table_mut() {
                t.remove(&self.part);
                if let How::Nested {
                    starts, goes_on, ..
                } = &self.how
                {
                    t.remove(starts);
                    t.remove(goes_on);
                }
            }
            e
        };
        a == b || without(a) == without(b)
    }

    fn entries(&self, list: &[Value]) -> Vec<Entry<'_>> {
        let one = |is: &Value| Entry {
            is: is.clone(),
            of: self,
        };
        list.iter().map(one).collect()
    }

    fn totals(&self, list: &[Value]) -> Vec<f64> {
        let of = |e: &Value| number(e.get(&self.part)).unwrap_or(0.0);
        list.iter().map(of).collect()
    }

    /// The rows of `list`, where a row says itself how sets go.
    fn rows(&self, list: &[Value], [starts, holds, goes_on]: [&String; 3]) -> Vec<nested::Row> {
        let is = |e: &Value, f: &str| e.get(f).and_then(Value::as_bool).unwrap_or(false);
        let one = |e: &Value| nested::Row {
            chance: number(e.get(&self.part)).unwrap_or(0.0),
            starts: is(e, starts),
            holds: is(e, holds),
            goes_on: is(e, goes_on),
        };
        list.iter().map(one).collect()
    }

    /// How likely each entry of `list` is.
    #[must_use]
    pub fn draws(&self, list: &[Value]) -> Draws {
        let nothing = |e: &Value| self.is_nothing(e);
        let rest = |n: usize, of: &mut dyn Iterator<Item = (usize, f64)>| {
            let mut rests = vec![100.0; n];
            of.for_each(|(s, v)| rests[s] -= v);
            // What single precision loses is nobody's.
            let real = |v: f64| if v > 1e-3 { v } else { 0.0 };
            rests.into_iter().map(real).collect::<Vec<f64>>()
        };
        match &self.how {
            How::Totals => {
                let draw = draws::draws(&self.totals(list));
                let (sets, all) = draws::set_shares(&draw);
                let one = |(v, set): (Option<f64>, Option<usize>)| Drawn {
                    chance: Some(v.map_or(Chance::Always, Chance::Percent)),
                    set: set.filter(|_| all.len() > 1),
                    ..Drawn::default()
                };
                let shares = draws::percents(&draw).into_iter();
                Draws {
                    entries: shares.zip(sets).map(one).collect(),
                    rests: Vec::new(),
                }
            }
            How::Weights => {
                let all = self.totals(list);
                let sum: f64 = all.iter().sum();
                let one = |v: &f64| Drawn {
                    chance: (sum > 0.0).then(|| Chance::Percent(v / sum * 100.0)),
                    ..Drawn::default()
                };
                Draws {
                    entries: all.iter().map(one).collect(),
                    rests: Vec::new(),
                }
            }
            How::Sets => {
                let all = self.entries(list);
                let sets = sets::sets(&all);
                let mut made = vec![0.0; sets.iter().flatten().max().map_or(0, |n| n + 1)];
                let of = all.iter().zip(sets).map(|(e, set)| {
                    let Some(s) = set else {
                        return Drawn {
                            chance: Some(Chance::Always),
                            ..Drawn::default()
                        };
                    };
                    let own = (sets::Row::chance(e) * 100.0).min(100.0 - made[s]);
                    made[s] += own;
                    Drawn {
                        chance: Some(Chance::Percent(own.max(0.0))),
                        set,
                        under: None,
                        nothing: sets::Row::is_nothing(e),
                    }
                });
                let entries = of.collect();
                let rests = rest(made.len(), &mut made.iter().copied().enumerate());
                Draws { entries, rests }
            }
            How::Nested {
                starts,
                holds,
                goes_on,
            } => {
                let stand = nested::stand(&self.rows(list, [starts, holds, goes_on]));
                let n = stand.iter().map(|s| s.set + 1).max().unwrap_or(0);
                let rests = rest(n, &mut stand.iter().map(|s| (s.set, s.chance * 100.0)));
                let one = |(i, e): (usize, &Value)| {
                    stand.get(i).map_or_else(Drawn::default, |s| Drawn {
                        chance: Some(Chance::Percent(s.chance * 100.0)),
                        set: Some(s.set),
                        under: s.under,
                        nothing: nothing(e),
                    })
                };
                Draws {
                    entries: list.iter().enumerate().map(one).collect(),
                    rests,
                }
            }
        }
    }

    /// Has the entry `i` of `list` be as likely as `chance`, and the others stay as likely as they
    /// were to each other.
    ///
    /// # Errors
    /// When it can't be: why not. Nothing is changed then.
    pub fn set(&self, list: &mut Vec<Value>, i: usize, chance: Chance) -> Result<(), String> {
        let Some(now) = self.draws(list).entries.get(i).copied() else {
            return Ok(());
        };
        if now
            .chance
            .is_some_and(|c| c.to_string() == chance.to_string())
        {
            return Ok(());
        }
        if now.nothing {
            return Err("this is what the others in its set leave: change theirs".to_owned());
        }
        let v = match chance {
            Chance::Always if !self.has_always() => {
                return Err("enter a percentage, such as 25%".to_owned())
            }
            Chance::Always => None,
            Chance::Percent(v) => Some(v),
        };
        match &self.how {
            How::Totals => {
                let mut all = draws::draws(&self.totals(list));
                match v {
                    Some(v) => draws::set_share(&mut all, i, v),
                    None => draws::set_always(&mut all, i),
                }
                .map_err(joins)?;
                self.write(list, &all);
            }
            How::Sets => {
                let mut all = self.entries(list);
                match v {
                    Some(v) if now.set.is_some() => sets::set_chance(&mut all, i, v),
                    Some(v) => sets::draw_in(&mut all, i, v),
                    None => {
                        sets::make_always(&mut all, i);
                        Ok(())
                    }
                }
                .map_err(|e| too_likely(e.most))?;
                *list = all.into_iter().map(|e| e.is).collect();
            }
            How::Nested {
                starts,
                holds,
                goes_on,
            } => {
                let mut rows = self.rows(list, [starts, holds, goes_on]);
                nested::set_chance(&mut rows, i, v.unwrap_or(100.0)).map_err(refused)?;
                self.write_rows(list, &rows, [starts, goes_on]);
                set(&mut list[i], &self.part, six(rows[i].chance));
            }
            How::Weights => {
                let v = v.unwrap_or(100.0);
                let all = self.totals(list);
                let others = all.iter().sum::<f64>() - all[i];
                let weight = (v / (100.0 - v) * others).round();
                let comes = weight / (weight + others) * 100.0;
                if !comes.is_finite() || (comes - v).abs() > (v * 0.02).max(0.01) {
                    return Err(match others > 0.0 && v < 100.0 {
                        true => {
                            format!("with weights this small the nearest is {}", percent(comes))
                        }
                        false => "the other entries need a share too".to_owned(),
                    });
                }
                #[allow(clippy::cast_possible_truncation)] // whole, and no larger than they are
                set(&mut list[i], &self.part, weight as i64);
            }
        }
        Ok(())
    }

    fn write(&self, list: &mut [Value], all: &[draws::Draw]) {
        for (e, total) in list.iter_mut().zip(draws::totals(all)) {
            let now = number(e.get(&self.part));
            if now.is_none_or(|n| (n - total).abs() > 1e-6) {
                set(e, &self.part, six(total));
            }
        }
    }

    fn write_rows(&self, list: &mut [Value], rows: &[nested::Row], [starts, goes_on]: [&str; 2]) {
        for (e, row) in list.iter_mut().zip(rows) {
            for (part, is) in [(starts, row.starts), (goes_on, row.goes_on)] {
                if is && e.get(part).and_then(Value::as_bool) != Some(true) {
                    set(e, part, true);
                } else if let Some(t) = e.as_table_mut().filter(|_| !is) {
                    t.remove(part);
                }
            }
        }
    }

    /// Puts `all` into `list` before the entry `at`, the others as likely to each other as they
    /// were: into running totals each with an even share, into a set as likely as it is where there
    /// is room for that.
    pub fn put(&self, list: &mut Vec<Value>, at: usize, all: Vec<Value>) {
        let at = at.min(list.len());
        for (n, e) in all.into_iter().enumerate() {
            let at = at + n;
            match self.how {
                How::Sets => {
                    let mut own = self.entries(list);
                    let before = own.len();
                    sets::put_in(&mut own, at, Entry { is: e, of: self });
                    debug_assert!(own.len() > before || self.makes.is_some());
                    *list = own.into_iter().map(|e| e.is).collect();
                }
                How::Totals => {
                    let mut draws = draws::draws(&self.totals(list));
                    let always = number(e.get(&self.part)).is_some_and(|v| v < 0.0);
                    list.insert(at, e);
                    if draws::put_draw(&mut draws, at, always).is_ok() {
                        self.write(list, &draws);
                    }
                }
                How::Nested { .. } | How::Weights => list.insert(at, e),
            }
        }
    }

    /// Takes the entry `i` out of `list`: what it was made at the others of running totals share,
    /// and in a set it makes nothing.
    pub fn take(&self, list: &mut Vec<Value>, i: usize) {
        if i >= list.len() {
            return;
        }
        match &self.how {
            How::Sets => {
                let mut own = self.entries(list);
                sets::remove_from(&mut own, i);
                *list = own.into_iter().map(|e| e.is).collect();
            }
            How::Totals => {
                let mut draws = draws::draws(&self.totals(list));
                list.remove(i);
                if draws::remove_draw(&mut draws, i).is_ok() {
                    self.write(list, &draws);
                }
            }
            How::Nested {
                starts,
                holds,
                goes_on,
            } => {
                let mut rows = self.rows(list, [starts, holds, goes_on]);
                if !rows[i].holds {
                    nested::give_start(&mut rows, i);
                    self.write_rows(list, &rows, [starts, goes_on]);
                }
                list.remove(i);
            }
            How::Weights => drop(list.remove(i)),
        }
    }

    /// Has the entries `a` and `b` of `list`, which stand side by side, change places, each as
    /// likely as it was.
    ///
    /// # Errors
    /// When one of them would be in another set.
    pub fn swap(&self, list: &mut [Value], a: usize, b: usize) -> Result<(), String> {
        match &self.how {
            How::Totals => {
                let mut draws = draws::draws(&self.totals(list));
                draws::swap_draws(&mut draws, a, b).map_err(joins)?;
                list.swap(a, b);
                self.write(list, &draws);
            }
            How::Sets => {
                let mut own = self.entries(list);
                let sets = sets::sets(&own);
                match (sets[a], sets[b]) {
                    (Some(s), Some(t)) if s != t => {
                        return Err("it can only move within its set".to_owned());
                    }
                    (Some(_), Some(_)) => sets::reorder(&mut own, a, b),
                    _ => own.swap(a, b),
                }
                for (e, own) in list.iter_mut().zip(own) {
                    *e = own.is;
                }
            }
            How::Nested { .. } | How::Weights => list.swap(a, b),
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
