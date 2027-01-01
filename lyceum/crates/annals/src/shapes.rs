//! How things that changed alike ([`Alike`]) changed, in words: *Skill: Axe becomes Heavy Weapons,
//! as it was* ([`Sayer::say`]), or shorter, for one who looks over many of them ([`Sayer::brief`]).

use crate::amend::{alike, became, Was};
use crate::draft::View;
use crate::habits::ListOf;
use crate::meaning::fold;
use crate::patterns::{Alike, Changed, Shape};
use crate::run::{Read, State};
use crate::schema::Type;
use crate::store::{ItemId, NameId, ValueId};
use crate::tell::{called, cut, line, number, some, FEW};
use crate::typing::Row;
use crate::value::{List, Table, Val};
use crate::words::{Spot, Words};

/// How many fields are named in a few words, and how many letters a value has there at most.
const NAMED: usize = 4;
const LETTERS: usize = 60;

/// Says how things changed.
#[derive(Clone, Copy, Debug)]
pub struct Sayer<'a> {
    pub view: &'a View<'a>,
    pub words: &'a Words,
    /// Whether a field's name stands out as Markdown has it.
    pub marked: bool,
}

impl Sayer<'_> {
    /// A field as a person says it.
    #[must_use]
    pub fn field(&self, kind: u8, f: NameId, at: usize) -> String {
        let said = self.words.field(self.view, kind, self.view.name(f), at);
        if self.marked {
            format!("`{said}`")
        } else {
            said
        }
    }

    /// Entries of the list `field` of things like `item`: by what each names, or, where names stand
    /// out, whole and each on the line, their numbers by what they say.
    #[must_use]
    pub fn entries(&self, item: ItemId, at: usize, field: NameId, all: &[Vec<u8>]) -> String {
        let (kind, name) = (self.view.kind_of(item), self.view.name(field));
        let state = self.view.state(item, at);
        let row = |f: &str| {
            let s = state.get(self.view.name_id(f)?)?;
            Some(self.view.value(s.value))
        };
        let entry = |e: &Vec<u8>| {
            let v = Val::read(e);
            // Of the entry's life, not the row's.
            let inside = |f: &str| row(f);
            let spot = Spot::whole(kind, name);
            let Some(t) = v.table() else {
                let word = self.words.value(self.view, spot, v, &inside, at);
                return match word.map(|w| (w.item, w.text)) {
                    Some((Some(item), _)) => called(self.view, self.words, item, at),
                    Some((None, word)) => word,
                    None => cut(&line(v), 90),
                };
            };
            // What such a one is in full, nobody reads.
            if let Some(gives) = self.gives(spot, t, &inside, at) {
                return cut(&gives, 2 * LETTERS);
            }
            if !self.marked {
                let own = self.words.entry(self.view, spot, t, &inside, at);
                return cut(&own, LETTERS);
            }
            let parts = t.iter().map(|(k, v)| {
                let spot = Spot {
                    kind,
                    name,
                    path: &[fold(k)],
                    beside: Some(t),
                };
                let word = self.words.value(self.view, spot, v, &row, at);
                match word {
                    Some(w) if w.text != line(v) => format!("{k} = {} ({})", w.text, line(v)),
                    _ => format!("{k} = {}", line(v)),
                }
            });
            cut(
                &format!("{{ {} }}", parts.collect::<Vec<_>>().join(", ")),
                120,
            )
        };
        some(&all.iter().map(entry).collect::<Vec<_>>(), FEW)
    }

    /// What the entry `t`, which has entries of its own, says is given for what: *Give: Charm, then
    /// Give: Dagger*. `None` when it has none that name a thing.
    fn gives<'v>(
        &self,
        spot: Spot<'_>,
        t: Table<'v>,
        row: Row<'_, 'v>,
        at: usize,
    ) -> Option<String> {
        let schema = &self.view.annals.schema;
        // The word for what sort of entry of the list `of` one is, and the thing it names.
        let told = |t: Table<'v>, of: &ListOf| {
            let (mut word, mut thing) = (None, None);
            let sort = self.view.annals.habits().like(of).sort.as_deref();
            // Where no thing has such a list yet, the first word there is.
            let is_sort = |name: &str, path: &[String]| {
                let of = || schema.type_of(spot.kind, spot.name, path);
                sort.map_or_else(|| matches!(of(), Some(Type::Name(_))), |s| s == name)
            };
            for (name, v) in t.iter() {
                let path = of.path(Some(name));
                let spot = Spot {
                    path: &path,
                    beside: Some(t),
                    ..spot
                };
                match self.words.value(self.view, spot, v, row, at) {
                    Some(w) if w.item.is_some() => thing = thing.or(Some(w.text)),
                    _ if !is_sort(name, &path) => {}
                    Some(w) => word = word.or(Some(w.text)),
                    None => {
                        let said = self.words.shown(self.view, spot, v, row, at);
                        word = word.or(Some(said.text));
                    }
                }
            }
            match (word, thing) {
                (Some(word), Some(thing)) => (format!("{word}: {thing}"), true),
                (word, thing) => {
                    let names = thing.is_some();
                    (thing.or(word).unwrap_or_default(), names)
                }
            }
        };
        let mut then = Vec::new();
        let whole = ListOf::new(spot.kind, spot.name);
        for (name, v) in t.iter() {
            let of = whole.within(name);
            let all = v.list().into_iter().flat_map(|l| l.iter());
            let all = all.filter_map(|e| Some(told(e.table()?, &of)));
            then.extend(all.filter(|(_, names)| *names).map(|(words, _)| words));
        }
        if then.is_empty() {
            return None;
        }
        let first = told(t, &whole).0;
        Some(format!("{first}, then {}", some(&then, FEW)))
    }

    /// Of the entries `put` in the list `field` of things like `item`, how those differ that one of
    /// those `took` out became; and the rest of both.
    fn others(
        &self,
        item: ItemId,
        at: usize,
        field: NameId,
        put: &[Vec<u8>],
        took: &[Vec<u8>],
    ) -> (Vec<String>, Vec<Vec<u8>>, Vec<Vec<u8>>) {
        let (kind, name) = (self.view.kind_of(item), self.view.name(field));
        let (of, spot) = (ListOf::new(kind, name), Spot::whole(kind, name));
        let habit = self.view.annals.habits().like(&of);
        let state = self.view.state(item, at);
        let (mut said, mut new, mut gone) = (Vec::new(), Vec::new(), took.to_vec());
        for now in put {
            let same = |was: &[u8]| {
                let (was, now) = (Val::read(was).table()?, Val::read(now).table()?);
                Some(now.iter().filter(|(n, v)| was.get(n) == Some(*v)).count())
            };
            let like = (0..gone.len()).filter(|i| alike(habit, &gone[*i], now));
            // Of several the one that is most like it, and the first of those.
            let Some(was) = like.max_by_key(|i| (same(&gone[*i]), std::cmp::Reverse(*i))) else {
                new.push(now.clone());
                continue;
            };
            let was = gone.remove(was);
            let row = |f: &str| {
                let s = state.get(self.view.name_id(f)?)?;
                Some(self.view.value(s.value))
            };
            match (Val::read(&was).table(), Val::read(now).table()) {
                (Some(w), Some(n)) => said.push(self.other(&of, spot, (w, n), &row, at)),
                _ => new.push(now.clone()),
            }
        }
        (said, new, gone)
    }

    /// How the entry `was` of the list `of` differs from `now`, which it became: *QuestSuccess:
    /// a-favor, then Tell: “Thanks.” → “Thank you.”*.
    fn other<'v>(
        &self,
        of: &ListOf,
        spot: Spot<'_>,
        (was, now): (Table<'v>, Table<'v>),
        row: Row<'_, 'v>,
        at: usize,
    ) -> String {
        let schema = &self.view.annals.schema;
        let habits = self.view.annals.habits();
        let habit = habits.like(of);
        let lists = of.lists(schema);
        let noted = |n: &str| habit.counts.as_deref() == Some(n) || schema.is_noted(n);
        let gone = was.iter().filter(|(n, _)| now.get(n).is_none());
        let names = now.iter().chain(gone).map(|(n, _)| n);
        let names = names.filter(|n| !noted(n) && was.get(n) != now.get(n));
        // What it is about needs no name.
        let main = |n: &str| of.inside.is_some() && habit.like(now).main.iter().any(|m| m == n);
        let (mut first, mut parts, mut then) = (Vec::new(), Vec::new(), Vec::new());
        let (mut came, mut went) = (Vec::new(), Vec::new());
        for name in names {
            let (old, new) = (was.get(name), now.get(name));
            if !lists.contains(&name) {
                let path = of.path(Some(name));
                let one = |v: Option<Val<'v>>, beside: Table<'v>| {
                    let beside = Some(beside);
                    let spot = Spot {
                        path: &path,
                        beside,
                        ..spot
                    };
                    v.map(|v| self.text(spot, v, row, at))
                };
                let to = turned(one(old, was), one(new, now));
                match main(name) {
                    true => first.push(to),
                    false => parts.push(format!("{} {to}", schema.word(name))),
                }
                continue;
            }
            let inner = of.within(name);
            let list = |v: Option<Val<'v>>| v.unwrap_or(Val::List(List::NONE));
            let did = became(schema, habits, &inner, list(old), list(new));
            let each = |v: Option<Val<'v>>| -> Vec<Option<Table<'v>>> {
                let all = list(v).list().into_iter().flat_map(|l| l.iter());
                all.map(|e| e.table()).collect()
            };
            let (a, b) = (each(old), each(new));
            for (n, w) in b.iter().zip(&did.now) {
                let Some(n) = *n else { continue };
                match w {
                    Was::Same => {}
                    Was::Other(w) if a[*w].is_some() => {
                        let both = a[*w].map(|w| (w, n));
                        then.extend(both.map(|both| self.other(&inner, spot, both, row, at)));
                    }
                    _ => came.push(self.told(&inner, spot, n, row, at)),
                }
            }
            let gone = did.gone.iter().filter_map(|(w, _)| a[*w]);
            went.extend(gone.map(|w| self.told(&inner, spot, w, row, at)));
        }
        let mut out = match first.is_empty() {
            true => self.told(of, spot, now, row, at),
            false => {
                let sort = self.sort(of, spot, now, row, at);
                let first = first.join(", ");
                sort.map_or(first.clone(), |s| format!("{s}: {first}"))
            }
        };
        for p in parts {
            out.push_str(&format!(", {p}"));
        }
        if !then.is_empty() {
            out.push_str(&format!(", then {}", some(&then, FEW)));
        }
        let all = |all: &[String]| (!all.is_empty()).then(|| some(all, FEW));
        let rest = came_and_went(all(&came), all(&went));
        if !rest.is_empty() {
            out.push_str(if then.is_empty() { " " } else { "; " });
            out.push_str(&rest);
        }
        out
    }

    /// The word for the sort of entry of the list `of` that `t` is.
    fn sort<'v>(
        &self,
        of: &ListOf,
        spot: Spot<'_>,
        t: Table<'v>,
        row: Row<'_, 'v>,
        at: usize,
    ) -> Option<String> {
        let schema = &self.view.annals.schema;
        let sort = self.view.annals.habits().like(of).sort.as_deref();
        let is = |n: &str| match sort {
            Some(s) => s == n,
            // Where no thing has such a list yet, the first word there is.
            None => matches!(
                schema.type_of(spot.kind, spot.name, &of.path(Some(n))),
                Some(Type::Name(_))
            ),
        };
        let (name, v) = t.iter().find(|(n, _)| is(n))?;
        let path = of.path(Some(name));
        let beside = Some(t);
        let spot = Spot {
            path: &path,
            beside,
            ..spot
        };
        Some(self.words.shown(self.view, spot, v, row, at).text)
    }

    /// An entry of the list `of` in few words: its sort, and what it names or says.
    fn told<'v>(
        &self,
        of: &ListOf,
        spot: Spot<'_>,
        t: Table<'v>,
        row: Row<'_, 'v>,
        at: usize,
    ) -> String {
        let sort = self.sort(of, spot, t, row, at);
        let main = &self.view.annals.habits().like(of).like(t).main;
        let (mut thing, mut about) = (None, None);
        for (name, v) in t.iter() {
            let path = of.path(Some(name));
            let beside = Some(t);
            let spot = Spot {
                path: &path,
                beside,
                ..spot
            };
            let named = self.words.value(self.view, spot, v, row, at);
            if let Some(w) = named.filter(|w| w.item.is_some()) {
                thing = thing.or(Some(w.text));
            } else if main.first().is_some_and(|m| m == name) || matches!(v, Val::Text(_)) {
                let text = self.text(spot, v, row, at);
                if Some(&text.0) != sort.as_ref() {
                    about = about.or(Some(quoted(&cut(&text.0, LETTERS), text.1)));
                }
            }
        }
        match (sort, thing.or(about)) {
            (Some(sort), Some(about)) => format!("{sort}: {about}"),
            (sort, about) => sort.or(about).unwrap_or_else(|| {
                let own = self.words.entry(self.view, spot, t, row, at);
                cut(&own, LETTERS)
            }),
        }
    }

    /// What a person reads for `v` there, on one line, and whether it is text as it was written.
    fn text<'v>(&self, spot: Spot<'_>, v: Val<'v>, row: Row<'_, 'v>, at: usize) -> (String, bool) {
        let word = self.words.shown(self.view, spot, v, row, at);
        let written = word.item.is_none() && matches!(v, Val::Text(t) if t == word.text);
        (word.text.replace(['\n', '\r'], " "), written)
    }

    /// How the things of `a`, some of `all`, changed; `states` are the first of them before and
    /// after.
    #[must_use]
    pub fn say(&self, a: &Alike, all: &[Changed], states: &[State; 2]) -> Vec<String> {
        let each = a.shape.iter();
        each.map(|s| self.shape(s, a, all, states)).collect()
    }

    /// What the fields of the things of `a`, some of `all`, say now, whatever they said before.
    pub(crate) fn values(&self, a: &Alike, all: &[Changed], states: &[State; 2]) -> String {
        let each = a.shape.iter().map(|s| match s {
            Shape::Given(f) => self.pairs(a, all, states, (*f, *f), s),
            s => self.shape(s, a, all, states),
        });
        each.collect::<Vec<_>>().join("; ")
    }

    /// How the things of `a`, some of `all`, changed, in a few words, and what that did to their
    /// values, what most of them share first: *Weapon Skill changes; Weapon Type is added*, and
    /// *Weapon Skill: Bow becomes Missile Weapons (149), Axe becomes Heavy Weapons (120) and 22
    /// more*. The second is empty when each has values of its own.
    #[must_use]
    pub fn brief(&self, a: &Alike, all: &[Changed], states: &[State; 2]) -> (String, String) {
        let mut said = Vec::new();
        let (mut other, mut given, mut taken) = (Vec::new(), Vec::new(), Vec::new());
        let mut telling: Vec<(usize, usize, String)> = Vec::new();
        for (place, s) in a.shape.iter().enumerate() {
            let (was, now) = match s {
                Shape::New => return ("new".to_owned(), String::new()),
                Shape::Gone => return ("removed".to_owned(), String::new()),
                Shape::Becomes(f, g) => {
                    let (was, whole) = (self.names(a, &[*f]), self.field(a.kind, *g, a.at));
                    if was == whole {
                        // Two that are called the same are told apart by their own names.
                        let own = |f: NameId| {
                            let name = self.view.name(f);
                            name.rsplit('.').next().unwrap_or(name).to_owned()
                        };
                        said.push(format!("{was} ({}) → {}", own(*f), own(*g)));
                    } else {
                        let own = whole.split_once(": ").map(|w| w.1.to_owned());
                        said.push(format!("{was} → {}", own.unwrap_or(whole)));
                    }
                    (*f, *g)
                }
                Shape::Other(f) => {
                    other.push(*f);
                    (*f, *f)
                }
                Shape::Given(f) => {
                    given.push(*f);
                    (*f, *f)
                }
                Shape::Taken(f) => {
                    taken.push(*f);
                    continue;
                }
                Shape::Entries { field, .. } => {
                    other.push(*field);
                    let what = self.shape(s, a, all, states);
                    telling.push((0, place, what));
                    continue;
                }
            };
            let each = a.values(all, was, now);
            let as_it_was = |(p, _): &(crate::patterns::Pair, usize)| {
                p.0.zip(p.1).is_some_and(|(a, b)| self.view.same(a, b))
            };
            let own = a.which.len() > 1 && each[0].1 == 1;
            // What reads as it did is nothing to tell of.
            let reads_so = |(p, _): &(crate::patterns::Pair, usize)| {
                self.value(a, &states[0], was, p.0) == self.value(a, &states[1], now, p.1)
            };
            let same = each.iter().all(as_it_was) || each.iter().take(FEW).all(reads_so);
            if own || same {
                continue;
            }
            let rank = match s {
                Shape::Other(_) => each.len(),
                // What is added or moved tells less than what is made something else.
                _ => 1_000_000 + each.len(),
            };
            telling.push((rank, place, self.pairs(a, all, states, (was, now), s)));
        }
        let mut add = |fields: &[NameId], one: &str, many: &str| {
            if !fields.is_empty() {
                let does = if fields.len() == 1 { one } else { many };
                said.push(format!("{} {does}", self.names(a, fields)));
            }
        };
        add(&other, "changed", "changed");
        add(&given, "added", "added");
        add(&taken, "removed", "removed");
        telling.sort();
        let telling: Vec<String> = telling.into_iter().map(|t| t.2).collect();
        (said.join("; "), telling.join("; "))
    }

    /// Fields by their names, a table that several are of said once: *Skill: Axe, Bow and Mace*.
    fn names(&self, a: &Alike, fields: &[NameId]) -> String {
        let mut table: Option<String> = None;
        let mut all: Vec<String> = Vec::new();
        for f in fields {
            let whole = self.field(a.kind, *f, a.at);
            match whole.split_once(": ") {
                Some((of, own)) if table.as_deref() == Some(of) => all.push(own.to_owned()),
                Some((of, _)) => {
                    table = Some(of.to_owned());
                    all.push(whole);
                }
                None => {
                    table = None;
                    all.push(whole);
                }
            }
        }
        if all.len() > NAMED {
            let more = number(all.len() - NAMED + 1);
            all.truncate(NAMED - 1);
            return format!("{} and {more} more", all.join(", "));
        }
        match all.pop() {
            Some(last) if !all.is_empty() => format!("{} and {last}", all.join(", ")),
            last => last.unwrap_or_default(),
        }
    }

    /// What the value `v` of the field `f` says in a row that reads as `state`.
    fn value(&self, a: &Alike, state: &State, f: NameId, v: Option<ValueId>) -> String {
        let said = v.map(|v| self.whole(a, state, f, v));
        said.map_or_else(
            || "none".to_owned(),
            |(t, written)| quoted(&cut(&t, LETTERS), written),
        )
    }

    /// The same, however long it is, and whether it is text as it was written.
    fn whole(&self, a: &Alike, state: &State, f: NameId, v: ValueId) -> (String, bool) {
        let row = |f: &str| {
            let s = state.get(self.view.name_id(f)?)?;
            Some(self.view.value(s.value))
        };
        let spot = Spot::whole(a.kind, self.view.name(f));
        let word = (self.words).shown(self.view, spot, self.view.value(v), &row, a.at);
        let written = word.item.is_none() && matches!(self.view.value(v), Val::Text(_));
        (word.text.replace(['\n', '\r'], " "), written)
    }

    /// The values the fields `was` and `now` have in the things of `a`, as the shape `s` has them,
    /// what most of them have first.
    fn pairs(
        &self,
        a: &Alike,
        all: &[Changed],
        states: &[State; 2],
        (was, now): (NameId, NameId),
        s: &Shape,
    ) -> String {
        let said = self.each(a, all, states, (was, now), s);
        format!("{}: {said}", self.field(a.kind, now, a.at))
    }

    /// What the field `f` said that is gone from the things of `a`, some of `all`.
    #[must_use]
    pub fn were(&self, a: &Alike, all: &[Changed], states: &[State; 2], f: NameId) -> String {
        self.each(a, all, states, (f, f), &Shape::Taken(f))
    }

    fn each(
        &self,
        a: &Alike,
        all: &[Changed],
        states: &[State; 2],
        (was, now): (NameId, NameId),
        s: &Shape,
    ) -> String {
        // What a value says is read off the first of the things, as it was and as it is.
        let before = |v| self.value(a, &states[0], was, v);
        let after = |v| self.value(a, &states[1], now, v);
        let whole = |v: Option<ValueId>, state, f| Some(self.whole(a, state, f, v?));
        let say = |(x, y): crate::patterns::Pair| match s {
            Shape::Given(_) => after(y),
            Shape::Taken(_) => before(x),
            _ => {
                let both = (whole(x, &states[0], was), whole(y, &states[1], now));
                if both.0 == both.1 {
                    format!("{}, different format", before(x))
                } else {
                    turned(both.0, both.1)
                }
            }
        };
        let each = a.values(all, was, now);
        // Each its own: one shows what they are like.
        if each.len() > FEW && each[0].1 * 10 < a.which.len() {
            let (of, such) = (number(each.len()), say(each[0].0));
            return match s {
                Shape::Given(_) | Shape::Taken(_) => format!(
                    "{of} different values, such as \
                                                              {such}"
                ),
                _ => format!("{of} different changes, such as {such}"),
            };
        }
        // Several may read the same, and differ in what is no matter here.
        let mut said: Vec<(String, usize)> = Vec::new();
        for (pair, n) in &each {
            let words = say(*pair);
            match said.iter_mut().find(|s| s.0 == words) {
                Some(same) => same.1 += n,
                None => said.push((words, *n)),
            }
        }
        // All alike: how many is said of the things already.
        if let [(words, _)] = &said[..] {
            return words.clone();
        }
        let one = |(words, n): (String, usize)| match n {
            1 => words,
            n => format!("{words} ({})", number(n)),
        };
        some(&said.into_iter().map(one).collect::<Vec<_>>(), FEW)
    }

    fn shape(&self, s: &Shape, a: &Alike, all: &[Changed], states: &[State; 2]) -> String {
        let field = |f: &NameId| self.field(a.kind, *f, a.at);
        let one = &all[a.which[0]];
        let was = |f: NameId, v| self.value(a, &states[0], f, v);
        let is = |f: NameId, v| self.value(a, &states[1], f, v);
        match s {
            Shape::New => "new".to_owned(),
            Shape::Gone => "removed".to_owned(),
            Shape::Given(f) => format!("{} added", self.pairs(a, all, states, (*f, *f), s)),
            Shape::Taken(f) => format!("{} removed", self.pairs(a, all, states, (*f, *f), s)),
            Shape::Other(f) => self.pairs(a, all, states, (*f, *f), s),
            Shape::Becomes(f, g) => {
                let each = a.values(all, *f, *g);
                let same = |(a, b): &(Option<ValueId>, Option<ValueId>)| {
                    a.zip(*b).is_some_and(|(a, b)| self.view.same(a, b))
                };
                let kept: usize = each.iter().filter(|(p, _)| same(p)).map(|(_, n)| n).sum();
                let odd: Vec<String> = each
                    .iter()
                    .filter(|(p, _)| !same(p))
                    .map(|((a, b), n)| format!("{} → {} ({})", was(*f, *a), is(*g, *b), number(*n)))
                    .collect();
                let as_it_was = match (kept, odd.is_empty()) {
                    (_, true) => ", same value".to_owned(),
                    (0, _) => format!(": {}", some(&odd, FEW)),
                    (k, _) => format!(", {} with the same value; {}", number(k), some(&odd, FEW)),
                };
                format!("{} → {}{as_it_was}", field(f), field(g))
            }
            Shape::Entries {
                field: f,
                put,
                took,
            } => {
                let name = field(f);
                let (other, put, took) = self.others(one.item, a.at, *f, put, took);
                let all = |all: &[Vec<u8>]| self.entries(one.item, a.at, *f, all);
                let rest = came_and_went(
                    (!put.is_empty()).then(|| all(&put)),
                    (!took.is_empty()).then(|| all(&took)),
                );
                match (other.is_empty(), rest.is_empty()) {
                    (true, _) => format!("{name} {rest}"),
                    (false, true) => format!("{name}: {}", some(&other, FEW)),
                    (false, false) => format!("{name}: {}; {rest}", some(&other, FEW)),
                }
            }
        }
    }
}

/// What came and what went, told together.
fn came_and_went(came: Option<String>, went: Option<String>) -> String {
    let came = came.map(|c| format!("gained {c}"));
    let went = went.map(|w| format!("lost {w}"));
    let all: Vec<String> = came.into_iter().chain(went).collect();
    all.join(" and ")
}

fn quoted(text: &str, written: bool) -> String {
    match written {
        true => format!("“{text}”"),
        false => text.to_owned(),
    }
}

/// One value and the other it became, each with whether it is text as it was written.
fn turned(was: Option<(String, bool)>, now: Option<(String, bool)>) -> String {
    let (a, b) = match (&was, &now) {
        (Some((a, _)), Some((b, _))) => apart(a, b),
        (a, b) => {
            let whole = |v: &Option<(String, bool)>| {
                v.as_ref()
                    .map_or_else(|| "none".to_owned(), |v| cut(&v.0, LETTERS))
            };
            (whole(a), whole(b))
        }
    };
    let is_written = |v: &Option<(String, bool)>| v.as_ref().is_some_and(|v| v.1);
    format!(
        "{} → {}",
        quoted(&a, is_written(&was)),
        quoted(&b, is_written(&now))
    )
}

/// Two texts, each short enough and so that it is seen where they differ: long ones that begin
/// alike are shown from the words before that.
fn apart(a: &str, b: &str) -> (String, String) {
    let long = |t: &str| t.chars().count() > LETTERS;
    if !long(a) && !long(b) {
        return (a.to_owned(), b.to_owned());
    }
    let alike = a.char_indices().zip(b.chars());
    let alike = alike.take_while(|((_, a), b)| a == b);
    let differ = alike.last().map_or(0, |((i, c), _)| i + c.len_utf8());
    // A few words before it.
    let words = a[..differ].char_indices().rev();
    let begins = words
        .filter(|(_, c)| c.is_whitespace())
        .map(|(i, c)| i + c.len_utf8());
    let from = match begins.take_while(|i| differ - i < LETTERS / 2).last() {
        Some(i) if differ > LETTERS / 2 => i,
        _ => 0,
    };
    let show = |t: &str| match from {
        0 => cut(t, LETTERS),
        i => cut(&format!("…{}", &t[i..]), LETTERS),
    };
    (show(a), show(b))
}

#[cfg(test)]
mod tests {
    //! Behaviour: none (tooling: how the world editor tells a change)
    use super::*;

    /// A space of more than one byte is a space like any other to cut a long text at.
    #[test]
    fn long_texts_are_cut_at_any_kind_of_space() {
        let long = |space: char, end: &str| {
            let words = vec!["marsh"; 30].join(&space.to_string());
            format!("{words}{space}{end}")
        };
        for space in [' ', '\u{a0}', '\u{3000}'] {
            let (was, now) = apart(&long(space, "stone"), &long(space, "water"));
            assert!(was.starts_with('…') && was.ends_with("stone"), "{was}");
            assert!(now.starts_with('…') && now.ends_with("water"), "{now}");
        }
    }
}
