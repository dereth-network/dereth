//! A thing's list changed entry by entry, and what became of its entries since it was another.
//!
//! A row says a list whole. What a person does to it is about one entry: they put one in, take one
//! out, move it, change a part of it. [`Amended`] does that, and leaves the list as the world
//! writes such lists: entries that say their own place in it are counted anew. [`became`] says the
//! same the other way around: which entries are new, which are another now, which are gone.

use toml::Value;

use crate::habits::{is_told, Habit, Habits, ListOf};
use crate::lists::difference;
use crate::schema::Schema;
use crate::value::{encode, Table, Val};

/// Which entry of a field's list, or which of a list in that entry.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct At {
    pub entry: usize,
    /// The part of it that is a list, and the entry there.
    pub inside: Option<(String, usize)>,
}

impl At {
    /// The field's own entry `entry`.
    #[must_use]
    pub const fn whole(entry: usize) -> Self {
        Self {
            entry,
            inside: None,
        }
    }

    /// The entry `step` of the list `part` in the entry `entry`.
    #[must_use]
    pub fn within(entry: usize, part: &str, step: usize) -> Self {
        Self {
            entry,
            inside: Some((part.to_owned(), step)),
        }
    }

    /// Its place in its own list.
    #[must_use]
    pub fn place(&self) -> usize {
        self.inside.as_ref().map_or(self.entry, |i| i.1)
    }

    /// The place `place` of the same list.
    #[must_use]
    pub fn beside(&self, place: usize) -> Self {
        match &self.inside {
            None => Self::whole(place),
            Some((part, _)) => Self::within(self.entry, part, place),
        }
    }
}

/// A field's list while it is changed.
#[derive(Clone, Debug)]
pub struct Amended<'a> {
    habits: &'a Habits,
    of: &'a ListOf,
    list: Vec<Value>,
}

impl<'a> Amended<'a> {
    /// The list `list`, or an empty one where the thing has none.
    #[must_use]
    pub fn new(habits: &'a Habits, of: &'a ListOf, list: Option<Value>) -> Self {
        let list = match list {
            Some(Value::Array(all)) => all,
            _ => Vec::new(),
        };
        Self { habits, of, list }
    }

    /// The list as it is by now; `None` when nothing is left in it.
    #[must_use]
    pub fn done(self) -> Option<Value> {
        (!self.list.is_empty()).then_some(Value::Array(self.list))
    }

    /// How many entries the list has that `at` is in.
    #[must_use]
    pub fn len(&self, at: &At) -> usize {
        match &at.inside {
            None => self.list.len(),
            Some((part, _)) => {
                let list = self.list.get(at.entry).and_then(|e| e.get(part));
                list.and_then(Value::as_array).map_or(0, Vec::len)
            }
        }
    }

    /// The entry `at`.
    #[must_use]
    pub fn get(&self, at: &At) -> Option<&Value> {
        let entry = self.list.get(at.entry)?;
        match &at.inside {
            None => Some(entry),
            Some((part, step)) => entry.get(part)?.as_array()?.get(*step),
        }
    }

    /// Have `does` change the list `at` is in, whose entries are counted anew when they were
    /// counted before. `None` when there is no such list.
    fn change<T>(&mut self, at: &At, does: impl FnOnce(&mut Vec<Value>) -> T) -> Option<T> {
        let Some((part, _)) = &at.inside else {
            let habit = self.habits.like(self.of);
            return Some(counted(habit, &mut self.list, does));
        };
        let of = self.of.within(part);
        let habit = self.habits.like(&of);
        let entry = self.list.get_mut(at.entry)?.as_table_mut()?;
        let list = entry
            .entry(part.clone())
            .or_insert_with(|| Value::Array(Vec::new()));
        let Value::Array(list) = list else {
            return None;
        };
        let out = counted(habit, list, does);
        if list.is_empty() {
            entry.remove(part);
        }
        Some(out)
    }

    /// Have `does` change the whole list, what an entry of it is up to the others.
    pub fn rework<T>(&mut self, does: impl FnOnce(&mut Vec<Value>) -> T) -> T {
        counted(self.habits.like(self.of), &mut self.list, does)
    }

    /// Put `entry` in at `at`, before the one that is there.
    pub fn put(&mut self, at: &At, entry: Value) {
        let place = at.place();
        self.change(at, |list| list.insert(place.min(list.len()), entry));
    }

    /// Take the entry `at` out.
    pub fn take(&mut self, at: &At) -> Option<Value> {
        let place = at.place();
        self.change(at, |list| (place < list.len()).then(|| list.remove(place)))?
    }

    /// Put `entry` in the place of the one at `at`.
    pub fn replace(&mut self, at: &At, entry: Value) {
        let place = at.place();
        self.change(at, |list| {
            if let Some(e) = list.get_mut(place) {
                *e = entry;
            }
        });
    }

    /// Make the part `part` of the entry `at` read `value`; `None`: it has none. `one` is the part
    /// an entry is written as when it has no other.
    pub fn set(&mut self, at: &At, part: &str, value: Option<Value>, one: Option<&str>) {
        let place = at.place();
        self.change(at, |list| {
            let Some(e) = list.get_mut(place) else { return };
            let bare = !e.is_table();
            let mut t = match std::mem::replace(e, Value::Boolean(false)) {
                Value::Table(t) => t,
                alone => one.map(|n| (n.to_owned(), alone)).into_iter().collect(),
            };
            match value {
                Some(v) => drop(t.insert(part.to_owned(), v)),
                None => drop(t.remove(part)),
            }
            let alone = one.filter(|_| bare && t.len() == 1);
            *e = match alone.and_then(|n| t.remove(n)) {
                Some(v) => v,
                None => Value::Table(t),
            };
        });
    }

    /// Move the entries `all`, which are in one list, one place down, or up; where they are then.
    /// One at the end of a list in an entry goes over to the same list of the next one. `None` when
    /// there is no way on.
    pub fn shift(&mut self, all: &[At], down: bool) -> Option<Vec<At>> {
        let mut all = all.to_vec();
        all.sort();
        let (first, last) = (all.first()?.clone(), all.last()?.clone());
        let end = if down { &last } else { &first };
        let is_end = if down {
            end.place() + 1 >= self.len(end)
        } else {
            end.place() == 0
        };
        let one_list = |a: &At| a.entry == first.entry || a.inside.is_none();
        if !all.iter().all(one_list) {
            return None;
        }
        if !is_end {
            let mut out = Vec::with_capacity(all.len());
            let mut order: Vec<&At> = all.iter().collect();
            if down {
                order.reverse();
            }
            for at in order {
                let (from, to) = match down {
                    true => (at.place(), at.place() + 1),
                    false => (at.place(), at.place() - 1),
                };
                self.change(at, |list| list.swap(from, to));
                out.push(at.beside(to));
            }
            out.sort();
            return Some(out);
        }
        // Over into the entry after, or before.
        let (part, _) = first.inside.as_ref()?;
        let next = match down {
            true => first.entry + 1,
            false => first.entry.checked_sub(1)?,
        };
        self.list.get(next)?.as_table()?;
        let mut moved: Vec<Value> = all.iter().rev().filter_map(|at| self.take(at)).collect();
        moved.reverse();
        let from = match down {
            true => 0,
            false => self.len(&At::within(next, part, 0)),
        };
        let out = (from..from + moved.len()).map(|n| At::within(next, part, n));
        let out: Vec<At> = out.collect();
        for (at, e) in out.iter().zip(moved) {
            self.put(at, e);
        }
        Some(out)
    }
}

/// Have `does` change `list`; its entries are counted anew when they were before.
fn counted<T>(habit: &Habit, list: &mut Vec<Value>, does: impl FnOnce(&mut Vec<Value>) -> T) -> T {
    let number = |e: &Value, name: &str| match e.get(name) {
        None => Some(0),
        Some(v) => v.as_integer(),
    };
    let counts = habit.counts.as_deref().filter(|name| {
        let mut all = list.iter().enumerate();
        all.all(|(i, e)| e.is_table() && number(e, name) == i64::try_from(i).ok())
    });
    let out = does(list);
    if let Some(name) = counts {
        for (i, e) in list.iter_mut().enumerate() {
            let place = i64::try_from(i).unwrap_or(0);
            let Some(t) = e.as_table_mut() else { continue };
            if t.get(name).map_or(Some(0), Value::as_integer) == Some(place) {
                continue;
            }
            // The first is where one is that doesn't say.
            match place {
                0 => drop(t.remove(name)),
                n => drop(t.insert(name.to_owned(), n.into())),
            }
        }
    }
    out
}

/// What an entry of a list was before.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Was {
    /// The same.
    Same,
    /// None there was.
    New,
    /// Another: the one that was at this place.
    Other(usize),
}

/// What became of the entries of a list.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Became {
    /// Of each entry there is, what it was.
    pub now: Vec<Was>,
    /// Those that are no more, by their places then, each with the place of the entry it would
    /// stand before now.
    pub gone: Vec<(usize, usize)>,
}

/// What became of the entries of `was`, the list `of` of some thing, which are `now`. One is
/// another now when it is of the same sort and, where that is a thing or a word, about the same.
#[must_use]
pub fn became(schema: &Schema, habits: &Habits, of: &ListOf, was: Val<'_>, now: Val<'_>) -> Became {
    let (was, now) = (entries(was), entries(now));
    let len = now.len();
    // Most of a long list is as it was, which is seen without a closer look.
    let same = |(a, b): &(&Val<'_>, &Val<'_>)| {
        a.same(**b) || own(schema, habits, of, **a) == own(schema, habits, of, **b)
    };
    let ahead = was.iter().zip(&now).take_while(same).count();
    let (was, now) = (&was[ahead..], &now[ahead..]);
    let ends = was.iter().rev().zip(now.iter().rev());
    let behind = ends.take_while(same).count();
    let kept = |all: &[Val<'_>]| -> Vec<Vec<u8>> {
        let all = all[..all.len() - behind].iter();
        all.map(|e| own(schema, habits, of, *e)).collect()
    };
    let (was, now) = (kept(was), kept(now));
    let (a, b): (Vec<&[u8]>, Vec<&[u8]>) = (
        was.iter().map(Vec::as_slice).collect(),
        now.iter().map(Vec::as_slice).collect(),
    );
    let habit = habits.like(of);
    let mut out = Became {
        now: vec![Was::Same; len],
        gone: Vec::new(),
    };
    for h in difference(&a, &b) {
        let mut took = h.from..h.from + h.took;
        let gave = b.iter().enumerate().skip(h.to).take(h.gave);
        for (n, now) in gave {
            let like = took.clone().find(|w| alike(habit, a[*w], now));
            out.now[ahead + n] = like.map_or(Was::New, |w| Was::Other(ahead + w));
            if let Some(w) = like {
                let gone = (took.start..w).map(|g| (ahead + g, ahead + n));
                out.gone.extend(gone);
                took.start = w + 1;
            }
        }
        let next = ahead + h.to + h.gave;
        out.gone.extend(took.map(|g| (ahead + g, next)));
    }
    out
}

fn entries(v: Val<'_>) -> Vec<Val<'_>> {
    v.list().into_iter().flat_map(|l| l.iter()).collect()
}

/// Whether the entry kept as `now` is what became of `was`.
pub(crate) fn alike(habit: &Habit, was: &[u8], now: &[u8]) -> bool {
    let (Some(was), Some(now)) = (Val::read(was).table(), Val::read(now).table()) else {
        return false;
    };
    let same = |name: &str| was.get(name) == now.get(name);
    let about = habit.like(now).main.first();
    let is_text = |name: &str| now.get(name).is_some_and(|v| v.str().is_some());
    habit.sort.as_deref().is_none_or(same) && about.is_none_or(|m| is_text(m) || same(m))
}

/// The entry `e` as it is kept but for what it says of its own place and what nobody reads.
pub(crate) fn own(schema: &Schema, habits: &Habits, of: &ListOf, e: Val<'_>) -> Vec<u8> {
    let mut out = Vec::new();
    match e {
        Val::Table(t) => encode(&Value::Table(told(schema, habits, of, t)), &mut out),
        e => encode(&e.to_toml(), &mut out),
    }
    out
}

fn told(schema: &Schema, habits: &Habits, of: &ListOf, t: Table<'_>) -> toml::Table {
    let habit = habits.like(of);
    let parts = of.parts(schema).unwrap_or_default();
    let lists = of.lists(schema);
    let is = |name: &str| {
        let of = parts.iter().find(|p| p.0 == name).map(|p| p.1);
        habit.counts.as_deref() != Some(name) && is_told(schema, name, of)
    };
    let all = t.iter().filter(|(name, _)| is(name)).map(|(name, v)| {
        let v = match v.list().filter(|_| lists.contains(&name)) {
            Some(l) => {
                let inner = of.within(name);
                let each = |e: Val<'_>| match e {
                    Val::Table(t) => Value::Table(told(schema, habits, &inner, t)),
                    e => e.to_toml(),
                };
                Value::Array(l.iter().map(each).collect())
            }
            None => v.to_toml(),
        };
        (name.to_owned(), v)
    });
    all.collect()
}
