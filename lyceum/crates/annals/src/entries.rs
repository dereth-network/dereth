//! The entries of a thing's lists, for a person: what one is called, what is out of the ordinary
//! about it, and what they type for a new one. `Give` · `Broken Key` · `stack size 5`.
//!
//! No list of a game is known here. The schema says what the parts of an entry are and what their
//! values mean, and the world itself how its entries are made ([`crate::habits`]): which part says
//! what sort of entry one is, which says what it is about, and which of the others nearly always
//! say the same and so needn't be said.

use std::ops::Range;

use crate::habits::{is_nothing, is_told, Habit, ListOf, Usual, FEW, NEARLY};
use crate::meaning::{fold, folds_to, Enum};
use crate::run::Read;
use crate::schema::Type;
use crate::store::ItemId;
use crate::typing::{Around, Row, Sort};
use crate::value::{encode, Table, Val};
use crate::words::{Spot, Word, Words};

/// What reads and writes the entries of one list, in a world as it is at a layer. Made once for a
/// list, whose every entry it then tells.
#[derive(Clone, Debug)]
pub struct Entries<'a, R> {
    read: &'a R,
    words: &'a Words,
    at: usize,
    of: &'a ListOf,
    habit: &'a Habit,
    /// By their names.
    parts: Vec<Known<'a>>,
    /// The way to an entry itself.
    path: Vec<String>,
}

/// A part entries can have.
#[derive(Clone, Debug)]
struct Known<'a> {
    name: &'a str,
    of: Type<'a>,
    /// The way to it, as [`ListOf::path`] has it.
    path: Vec<String>,
    /// What a person calls it.
    word: String,
    /// Whether it is told in words: not its entry's sort or place, nor a list of its own.
    told: bool,
}

/// An entry as a person reads it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Said {
    /// What sort of entry it is; empty where all are of one.
    pub sort: String,
    /// What it is about: a thing, a text, a property and its value.
    pub main: String,
    /// The thing it is about, when it is one.
    pub item: Option<ItemId>,
    /// What else there is to say, each by itself: the parts that aren't as they nearly always are.
    pub rest: Vec<String>,
}

/// A part of an entry, for a person who changes it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Part {
    /// Its name as rows write it.
    pub name: String,
    /// What a person calls it.
    pub word: String,
    /// Whether the entry has it.
    pub there: bool,
    /// Whether it is worth a look: what the entry is about, what is said of it, and what many
    /// others of its sort have.
    pub shown: bool,
    /// How many of its sort have it, and how many there are.
    pub have: usize,
    pub like: usize,
}

/// Something a person may mean by what they have typed of an entry so far.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Likely {
    /// What they read.
    pub text: String,
    /// What is typed for it.
    pub plain: String,
    /// A few words on it.
    pub note: String,
    /// Whether an entry is whole with it: nothing need be typed after.
    pub whole: bool,
}

/// How many letters of a text beside the point are said.
const LETTERS: usize = 48;
/// A part so many in a hundred of a sort have is asked for.
const OFTEN: usize = 20;
/// A value so many in a hundred have goes without saying, and what they have is a new one's.
const MOSTLY: usize = 75;
/// So many entries of a list are a habit of its own.
const SEVERAL: usize = 3;
/// A sort's name has at most so many words.
const WORDS: usize = 8;

impl<'a, R: Read> Entries<'a, R> {
    /// For the list `of` in the world of `read` as it is at the layer `at`, its things called as
    /// `words` has it.
    #[must_use]
    pub fn new(read: &'a R, words: &'a Words, at: usize, of: &'a ListOf) -> Self {
        let schema = &read.annals().schema;
        let habit = read.annals().habits().like(of);
        let is = |part: &Option<String>, name: &str| part.as_deref() == Some(name);
        let lists = of.lists(schema);
        let all = of.parts(schema).unwrap_or_default().into_iter();
        let all = all.map(|(name, t)| Known {
            name,
            of: t,
            path: of.path(Some(name)),
            word: schema.word(name),
            told: !is(&habit.sort, name)
                && !is(&habit.counts, name)
                && !lists.contains(&name)
                && is_told(schema, name, Some(t)),
        });
        let mut parts: Vec<Known<'a>> = all.collect();
        parts.sort_by_key(|p| p.name);
        Self {
            read,
            words,
            at,
            of,
            habit,
            parts,
            path: of.path(None),
        }
    }

    /// How the world makes entries of the list.
    #[must_use]
    pub const fn habit(&self) -> &'a Habit {
        self.habit
    }

    /// The words of the most frequent sorts, at most `most`.
    #[must_use]
    pub fn sorts_said(&self, most: usize) -> Vec<String> {
        let Some(name) = self.habit.sort.as_deref() else {
            return Vec::new();
        };
        let none = kept(&toml::Table::new().into());
        let Some(t) = Val::read(&none).table() else {
            return Vec::new();
        };
        let word = |v: &[u8]| self.shown(t, name, Val::read(v), &|_| None).text;
        let sorts = self.habit.sorts().into_iter().take(most);
        sorts.map(word).collect()
    }

    /// Whether what an entry is about is a thing as a rule.
    #[must_use]
    pub fn are_things(&self) -> bool {
        let none = kept(&toml::Table::new().into());
        let main = self.habit.of(None).main.first();
        main.zip(Val::read(&none).table()).is_some_and(|(m, t)| {
            let sort = self.words.sort(self.read, self.spot(t, m), &|_| None);
            matches!(sort, Sort::Thing)
        })
    }

    fn part(&self, name: &str) -> Option<&Known<'a>> {
        let at = self.parts.binary_search_by_key(&name, |p| p.name).ok()?;
        self.parts.get(at)
    }

    fn is_told(&self, name: &str) -> bool {
        self.part(name).is_none_or(|p| p.told)
    }

    /// Where the part `name` of the entry `t` is, for [`Words`].
    #[must_use]
    pub fn spot<'s>(&'s self, t: Table<'s>, name: &str) -> Spot<'s> {
        Spot {
            path: self.part(name).map_or(&self.path, |p| &p.path),
            beside: Some(t),
            ..self.whole()
        }
    }

    /// Where an entry itself is.
    fn whole(&self) -> Spot<'_> {
        Spot {
            kind: self.of.kind,
            name: &self.of.field,
            path: &self.path,
            beside: None,
        }
    }

    // ---- telling ---------------------------------------------------------------------------------

    /// What a person reads for the part `name` of the entry `t`, whose value is `v`.
    #[must_use]
    pub fn shown<'v>(&self, t: Table<'v>, name: &str, v: Val<'v>, row: Row<'_, 'v>) -> Word {
        (self.words).shown(self.read, self.spot(t, name), v, row, self.at)
    }

    /// The entry `e` in words.
    #[must_use]
    pub fn said<'v>(&self, e: Val<'v>, row: Row<'_, 'v>) -> Said {
        let Some(t) = e.table() else {
            // One written as its one part alone.
            let word = (self.words).shown(self.read, self.whole(), e, row, self.at);
            return Said {
                main: word.text,
                item: word.item,
                ..Said::default()
            };
        };
        let usual = self.habit.like(t);
        let mut out = Said::default();
        if let Some(name) = self.habit.sort.as_deref() {
            let unsaid = self.habit.unsaid.as_deref().map(Val::read);
            if let Some(v) = t.get(name).or(unsaid) {
                out.sort = (self.words)
                    .shown(self.read, self.spot(t, name), v, &|_| None, self.at)
                    .text;
            }
        }
        self.about(t, usual, row, &mut out);
        let told = |name: &str| !usual.main.iter().any(|m| m == name) && self.is_told(name);
        // Those the most have come first, whatever this one has.
        let known = usual.parts.iter().map(|p| p.name.as_str());
        let known = known.filter_map(|name| Some((t.get(name)?, name)));
        let mut parts: Vec<(Val<'v>, &str)> = known.collect();
        for (name, v) in t.iter().filter(|(name, _)| usual.part(name).is_none()) {
            parts.push((v, name));
        }
        for (v, name) in parts {
            if told(name) && !goes_without_saying(usual, name, v) {
                out.rest.push(self.tell(t, name, v, row));
            }
        }
        out
    }

    /// Tells what `t` is about, and how much of that: one value right behind it, of several each
    /// by its name in the rest.
    fn about<'v>(&self, t: Table<'v>, usual: &Usual, row: Row<'_, 'v>, out: &mut Said) {
        let Some((name, more)) = usual.main.split_first() else {
            return;
        };
        let Some(v) = t.get(name).filter(|v| !is_nothing(*v)) else {
            // A thing that isn't there is something to say where others name one.
            let sort = self.words.sort(self.read, self.spot(t, name), row);
            if matches!(sort, Sort::Thing) {
                "none".clone_into(&mut out.main);
            }
            return;
        };
        let word = self.shown(t, name, v, row);
        (out.main, out.item) = (word.text, word.item);
        let [value] = more else {
            let said = more.iter().filter_map(|m| Some((m, t.get(m)?)));
            out.rest
                .extend(said.map(|(name, v)| self.tell(t, name, v, row)));
            return;
        };
        // One left out is 0, and that is a value too, but where none of its sort has any.
        let known = self.part(value).filter(|_| usual.part(value).is_some());
        let nought = match known.map(|p| p.of) {
            Some(Type::Whole | Type::Hex) => Some(Val::Int(0)),
            Some(Type::Real) => Some(Val::Float(0.0)),
            Some(Type::YesNo) => Some(Val::Bool(false)),
            _ => None,
        };
        if let Some(v) = t.get(value).or(nought) {
            let spot = self.spot(t, value);
            let word = self.words.shown(self.read, spot, v, &|_| None, self.at);
            if !word.text.is_empty() {
                out.main.push_str(": ");
                out.main.push_str(&word.text);
            }
        }
    }

    /// The part `name` of `t` in a few words, its name first: `stack size 5`, `bonded`.
    fn tell<'v>(&self, t: Table<'v>, name: &str, v: Val<'v>, row: Row<'_, 'v>) -> String {
        let called = self.part(name).map_or(name, |p| &p.word).to_lowercase();
        match v {
            Val::Bool(true) => called,
            Val::Bool(false) => format!("not {called}"),
            _ => {
                let text = self.shown(t, name, v, row).text;
                format!("{called} {}", crate::tell::cut(&text, LETTERS))
            }
        }
    }

    // ---- its parts -------------------------------------------------------------------------------

    /// The parts of the entry `t` a person may change, those worth a look first: its sort, what it
    /// is about, and then those the most of its like have; and after them every other it can have.
    #[must_use]
    pub fn parts(&self, t: Table<'_>) -> Vec<Part> {
        self.parts_of(self.habit.like(t), Some(t))
    }

    /// The same of no entry: every part one can have, for those of all sorts together.
    #[must_use]
    pub fn every(&self) -> Vec<Part> {
        self.parts_of(self.habit.of(None), None)
    }

    /// Whether the entry `t` has the part `name`, and has it in a way worth a word.
    #[must_use]
    pub fn is_said(&self, t: Table<'_>, name: &str) -> bool {
        let v = t.get(name);
        v.is_some_and(|v| !goes_without_saying(self.habit.like(t), name, v))
    }

    fn parts_of(&self, usual: &Usual, t: Option<Table<'_>>) -> Vec<Part> {
        let is_sort = |name: &str| self.habit.sort.as_deref() == Some(name);
        let main = |name: &str| usual.main.iter().position(|m| m == name);
        let all = self.parts.iter().filter(|p| p.told || is_sort(p.name));
        let mut out: Vec<(usize, Part)> = all
            .map(|p| {
                let had = usual.part(p.name);
                let varies = had.is_none_or(|p| !p.is_same_in(NEARLY));
                let v = t.and_then(|t| t.get(p.name));
                let first = match main(p.name) {
                    _ if is_sort(p.name) => 0,
                    Some(n) => n + 1,
                    None => usize::MAX,
                };
                let shown = first < usize::MAX
                    || (varies && usual.hundredths(p.name) >= OFTEN)
                    || v.is_some_and(|v| !goes_without_saying(usual, p.name, v));
                let part = Part {
                    name: p.name.to_owned(),
                    word: p.word.clone(),
                    there: v.is_some(),
                    shown,
                    have: had.map_or(0, |p| p.entries),
                    like: usual.entries,
                };
                (first, part)
            })
            .collect();
        out.sort_by_key(|(first, p)| (!p.shown, *first, usize::MAX - p.have));
        out.into_iter().map(|p| p.1).collect()
    }

    // ---- typing ----------------------------------------------------------------------------------

    /// The words of the sorts an entry can be of; none where all are of one.
    fn sorts(&self) -> Option<(&'a str, &'a Enum)> {
        let sort = self.part(self.habit.sort.as_deref()?)?;
        let schema = &self.read.annals().schema;
        if let Type::Name(e) = sort.of {
            return Some((sort.name, schema.meaning.named(e)?));
        }
        let mut all = schema.meaning.enums_of(self.of.kind, &self.of.field);
        let (_, e) = all.find(|(p, _)| !p.key && p.leads(&sort.path))?;
        Some((sort.name, e))
    }

    /// The value `v` of the sorts `e`, as an entry has it in its part `name`.
    fn sort_value(&self, name: &str, e: &Enum, v: i64) -> toml::Value {
        match self.part(name).map(|p| p.of) {
            Some(Type::Name(_)) => e.name(v).unwrap_or_default().into(),
            _ => v.into(),
        }
    }

    /// The sort `text` begins with, the one of the most words, and where what comes after it does.
    fn begins(&self, text: &str) -> Option<(toml::Value, usize)> {
        let (name, e) = self.sorts()?;
        let start = text.len() - text.trim_start().len();
        let blank = |c: char| c.is_whitespace() || c == ',';
        let ends = text[start..].char_indices().filter(|(_, c)| blank(*c));
        let ends = ends.map(|(i, _)| start + i).take(WORDS);
        let mut ends: Vec<usize> = ends.chain([text.trim_end().len()]).collect();
        ends.sort_unstable();
        ends.into_iter().rev().find_map(|end| {
            let words = text.get(start..end)?.trim_end_matches(blank);
            let said = fold(words);
            let is = |t: &str| !said.is_empty() && folds_to(t, &said);
            let (v, _, _) = e.iter().find(|(_, name, word)| is(name) || is(word))?;
            Some((self.sort_value(name, e, v), start + words.len()))
        })
    }

    /// A new entry of the sort `sort` for a list that has the entries `list`: with what those of
    /// its sort there have alike, else with what the world's do; and nothing yet it is about.
    #[must_use]
    pub fn start(&self, sort: Option<&toml::Value>, list: &[Val<'_>]) -> toml::Table {
        let habit = self.habit;
        let mut out = toml::Table::new();
        if let (Some(name), Some(v)) = (&habit.sort, sort) {
            out.insert(name.clone(), v.clone());
        }
        let kept = sort.map(kept);
        let usual = habit.of(kept.as_deref());
        let same = |t: &Table<'_>| habit.sort_of(*t) == kept.as_deref();
        let own: Vec<Table<'_>> = list.iter().filter_map(|e| e.table()).filter(same).collect();
        let mut names: Vec<&str> = usual.parts.iter().map(|p| p.name.as_str()).collect();
        for (name, _) in own.iter().flat_map(|t| t.iter()) {
            if !names.contains(&name) {
                names.push(name);
            }
        }
        for name in names {
            if usual.main.iter().any(|m| m == name) || !self.is_told(name) {
                continue;
            }
            // The value most of its like here have, and how many do.
            let mut most: Option<(Val<'_>, usize)> = None;
            for v in own.iter().filter_map(|t| t.get(name)) {
                let n = own.iter().filter(|t| t.get(name) == Some(v)).count();
                if most.is_none_or(|m| m.1 < n) {
                    most = Some((v, n));
                }
            }
            let had = usual.hundredths(name);
            let v = match most {
                Some((v, n)) if had >= MOSTLY && n * 2 > own.len() => Some(v),
                Some((v, n)) if own.len() >= SEVERAL && n * 100 >= own.len() * MOSTLY => Some(v),
                None if had >= 50 && own.is_empty() && usual.entries >= FEW => {
                    let part = usual.part(name).filter(|p| p.is_same_in(50));
                    part.map(|p| Val::read(&p.most))
                }
                _ => None,
            };
            if let Some(v) = v {
                out.insert(name.to_owned(), v.to_toml());
            }
        }
        out
    }

    /// The parts that say what an entry of the sort `sort` is about.
    fn main(&self, sort: Option<&toml::Value>) -> &'a [String] {
        &self.habit.of(sort.map(kept).as_deref()).main
    }

    /// The sort an entry put after the first `after` of `list` is of when nobody says: that of the
    /// one before it, else of the one after, else the most frequent. None where it must be said.
    fn implied(&self, list: &[Val<'_>], after: usize) -> Option<toml::Value> {
        let habit = self.habit;
        if habit.first || habit.sort.is_none() {
            return None;
        }
        let near = [after.checked_sub(1), Some(after)].into_iter().flatten();
        let mut near = near.filter_map(|i| list.get(i)?.table());
        let sort = near.find_map(|t| habit.sort_of(t).map(Val::read).map(Val::to_toml));
        sort.or_else(|| Some(Val::read(habit.sorts().first()?).to_toml()))
    }

    /// The entry a person means by `text`, put after the first `after` of the entries `list`: its
    /// sort, unless that goes without saying; what it is about; and after commas its other parts,
    /// each by its name. `Give Broken Key, stack size 5`.
    ///
    /// # Errors
    /// Text that is no entry of the list, as a sentence.
    pub fn typed<'v>(
        &self,
        text: &str,
        list: &[Val<'v>],
        after: usize,
        row: Row<'_, 'v>,
    ) -> Result<toml::Value, String> {
        let first = text.split_whitespace().next().ok_or("nothing entered")?;
        let (sort, rest) = match self.begins(text) {
            Some((sort, end)) => (Some(sort), &text[end..]),
            None if self.habit.first => {
                let near = self.sorts().map(|(_, e)| e.near(first)).unwrap_or_default();
                return Err(match near[..] {
                    [] => format!("no entry starts with {first}"),
                    [near, ..] => format!("no entry starts with {first}. Did you mean {near}?"),
                });
            }
            None => (self.implied(list, after), text),
        };
        let start = self.start(sort.as_ref(), list);
        let main = self.main(sort.as_ref());
        let rest = rest.trim();
        // A comma right after the sort: it is about nothing, and has these parts.
        let nothing = rest.starts_with(',').then_some(0);
        let rest = rest.trim_start_matches(',').trim_start();
        if main.first().is_some_and(|m| self.is_text(&start, m, row)) {
            // Text is all there is after it.
            let t = self.with(start, &main[0], rest, row)?;
            return Ok(self.written(t, list));
        }
        // What it is about may have commas in it.
        let cuts = rest.match_indices(',').map(|(i, _)| i);
        let first = cuts.clone().next();
        let mut cuts: Vec<usize> = cuts.rev().collect();
        cuts.insert(0, rest.len());
        if let (Some(first), [name]) = (first, main) {
            // Any text can be the name of a quest: without one of that name it ends at the comma.
            let of = kept(&toml::Value::Table(start.clone()));
            let spot = Val::read(&of).table().map(|t| self.spot(t, name));
            if spot.is_some_and(|s| self.words.takes_any(self.read, s, row)) {
                let is = |cut: &usize| {
                    let about = rest[..*cut].trim();
                    spot.is_some_and(|s| self.words.is_there(self.read, s, about, row))
                };
                cuts.retain(is);
                cuts.push(first);
            }
        }
        let mut wrong = None;
        for cut in cuts.into_iter().chain(nothing) {
            let (about, more) = rest.split_at(cut);
            match self.made(start.clone(), main, about.trim(), more, row) {
                Ok(t) => return Ok(self.written(t, list)),
                Err(e) => wrong = wrong.or(Some(e)),
            }
        }
        Err(wrong.unwrap_or_default())
    }

    /// The entry whose parts a person gives as `said`, each by its name and as it is typed, put
    /// after the first `after` of the entries `list`; what they don't say is as in one that was
    /// [typed](Self::typed).
    ///
    /// # Errors
    /// Text that is no value for its part, or no sort where one must be said, as a sentence.
    pub fn made_of<'v>(
        &self,
        said: &[(&str, &str)],
        list: &[Val<'v>],
        after: usize,
        row: Row<'_, 'v>,
    ) -> Result<toml::Value, String> {
        let is_sort = |name: &str| self.habit.sort.as_deref() == Some(name);
        let sort = match said.iter().find(|s| is_sort(s.0)) {
            Some((name, text)) => self.value(&toml::Table::new(), name, text, row)?,
            None => None,
        };
        let sort = sort.or_else(|| self.implied(list, after));
        if sort.is_none() && self.habit.first {
            let words = self.sorts_said(3).join(", ");
            return Err(format!("start with a type: {words}, or another"));
        }
        let mut t = self.start(sort.as_ref(), list);
        // What it is about first: what the others may be can be up to that.
        let main = self.main(sort.as_ref());
        let place = |name: &str| main.iter().position(|m| m == name).unwrap_or(main.len());
        let mut parts: Vec<&(&str, &str)> = said.iter().filter(|s| !is_sort(s.0)).collect();
        parts.sort_by_key(|s| place(s.0));
        for (name, text) in parts {
            t = self.with(t, name, text, row)?;
        }
        Ok(self.written(t, list))
    }

    /// Whether the part `name` of `t` is text that means nothing but itself.
    fn is_text<'v>(&self, t: &toml::Table, name: &str, row: Row<'_, 'v>) -> bool {
        let kept = kept(&toml::Value::Table(t.clone()));
        let Some(t) = Val::read(&kept).table() else {
            return false;
        };
        let sort = self.words.sort(self.read, self.spot(t, name), row);
        self.part(name).is_some_and(|p| p.of == Type::Text) && matches!(sort, Sort::Value)
    }

    /// The value a person means by `text` in the part `name` of the entry `t`; none, for no text.
    ///
    /// # Errors
    /// Text that is no value there, as a sentence.
    pub fn value<'v>(
        &self,
        t: &toml::Table,
        name: &str,
        text: &str,
        row: Row<'_, 'v>,
    ) -> Result<Option<toml::Value>, String> {
        let kept = kept(&toml::Value::Table(t.clone()));
        let Some(t) = Val::read(&kept).table() else {
            return Ok(None);
        };
        (self.words).typed(self.read, self.spot(t, name), text, row, self.at)
    }

    /// `t` with its part `name` read from `text`; as it was, for none.
    fn with<'v>(
        &self,
        mut t: toml::Table,
        name: &str,
        text: &str,
        row: Row<'_, 'v>,
    ) -> Result<toml::Table, String> {
        if let Some(v) = self.value(&t, name, text, row)? {
            t.insert(name.to_owned(), v);
        }
        Ok(t)
    }

    /// `t`, about what `about` says in its parts `main`, and with the parts `more` names.
    fn made<'v>(
        &self,
        t: toml::Table,
        main: &[String],
        about: &str,
        more: &str,
        row: Row<'_, 'v>,
    ) -> Result<toml::Table, String> {
        let mut t = match main {
            _ if about.is_empty() => t,
            [] => self.with_part(t, about, row)?,
            [one] => self.with(t, one, about, row)?,
            [name, values @ ..] => {
                // A property, by the most words there are of one, and its value after it.
                let (t, rest) = self.with_first(&t, name, about, row)?;
                let rest = rest.trim_start_matches(':').trim_start();
                match values {
                    [value] => self.with(t, value, rest, row)?,
                    _ if rest.is_empty() => t,
                    _ => self.with_part(t, rest, row)?,
                }
            }
        };
        for one in more.split(',').map(str::trim).filter(|o| !o.is_empty()) {
            t = self.with_part(t, one, row)?;
        }
        Ok(t)
    }

    /// `t` with its part `name` read from the most words `text` begins with that say one, and what
    /// is after them.
    fn with_first<'t, 'v>(
        &self,
        t: &toml::Table,
        name: &str,
        text: &'t str,
        row: Row<'_, 'v>,
    ) -> Result<(toml::Table, &'t str), String> {
        let mut wrong = None;
        for end in ends(text) {
            let said = text[..end].trim_end_matches(':');
            match self.with(t.clone(), name, said, row) {
                Ok(t) => return Ok((t, text[end..].trim())),
                Err(e) => wrong = wrong.or(Some(e)),
            }
        }
        Err(wrong.unwrap_or_default())
    }

    /// `t` with the part `text` names, as its value after its name says: `stack size 5`, `bonded`.
    fn with_part<'v>(
        &self,
        t: toml::Table,
        text: &str,
        row: Row<'_, 'v>,
    ) -> Result<toml::Table, String> {
        for end in ends(text) {
            let said = fold(&text[..end]);
            let is = |p: &&Known<'_>| folds_to(p.name, &said) || folds_to(&p.word, &said);
            let Some(part) = self.parts.iter().find(is) else {
                continue;
            };
            let value = match text[end..].trim() {
                "" if part.of == Type::YesNo => "yes",
                "" => return Err(format!("{text} needs a value")),
                value => value,
            };
            return self.with(t, part.name, value, row);
        }
        Err(format!("an entry has no field called {text}"))
    }

    /// `t` as the list writes its entries: one that is its one part alone, where they are.
    fn written(&self, mut t: toml::Table, list: &[Val<'_>]) -> toml::Value {
        let bare = match list.last() {
            Some(last) => last.table().is_none(),
            None => self.habit.bare,
        };
        match self.one() {
            Some(one) if bare && t.len() == 1 => t.remove(one).unwrap_or(toml::Value::Table(t)),
            _ => toml::Value::Table(t),
        }
    }

    /// The part an entry is written as when it is written as that alone.
    #[must_use]
    pub fn one(&self) -> Option<&'a str> {
        self.habit.of(None).main.first().map(String::as_str)
    }

    /// What may be meant by the part of `text` that ends at the byte `to`, typed for an entry put
    /// after the first `after` of `list`: its bytes, and at most `most` offers, the likeliest
    /// first.
    #[must_use]
    pub fn offers<'v>(
        &self,
        text: &str,
        to: usize,
        (list, after): (&[Val<'v>], usize),
        row: Row<'_, 'v>,
        most: usize,
    ) -> (Range<usize>, Vec<Likely>) {
        let to = (0..=to.min(text.len()))
            .rev()
            .find(|n| text.is_char_boundary(*n));
        let head = &text[..to.unwrap_or(0)];
        // The word of a sort may be the beginning of another's until a blank stands after it.
        let begun = self.begins(head).filter(|(_, end)| *end < head.len());
        if let Some((sort, end)) = begun {
            let from = head.len() - head[end..].trim_start().len();
            return self.of_main(head, from, Some(&sort), list, row, most);
        }
        let start = head.len() - head.trim_start().len();
        let mut out = Vec::new();
        if !self.habit.first {
            let sort = self.implied(list, after);
            out = self.of_main(head, start, sort.as_ref(), list, row, most).1;
        }
        let room = most.saturating_sub(out.len());
        out.extend(self.of_sorts(&head[start..]).into_iter().take(room));
        (start..head.len(), out)
    }

    /// The sorts whose words begin with `text`, or have a word that does: the most frequent first.
    fn of_sorts(&self, text: &str) -> Vec<Likely> {
        let Some((name, e)) = self.sorts() else {
            return Vec::new();
        };
        let (typed, own) = (fold(text), text.trim().to_lowercase());
        let mut out: Vec<(usize, usize, Likely)> = Vec::new();
        for (v, _, word) in e.iter() {
            let rank = match fold(word).strip_prefix(&typed[..]) {
                Some("") if !typed.is_empty() => 0,
                Some(_) => 1,
                None if word.to_lowercase().contains(&format!(" {own}")) => 2,
                None => continue,
            };
            let usual = self.habit.of(Some(&kept(&self.sort_value(name, e, v))));
            // Of nothing typed, what the world has.
            if typed.is_empty() && usual.entries == 0 {
                continue;
            }
            let whole = usual.main.is_empty();
            let one = Likely {
                text: word.to_owned(),
                plain: format!("{word}{}", if whole { "" } else { " " }),
                note: String::new(),
                whole,
            };
            out.push((rank, usize::MAX - usual.entries, one));
        }
        out.sort_by(|a, b| (a.0, a.1, &a.2.text).cmp(&(b.0, b.1, &b.2.text)));
        out.into_iter().map(|o| o.2).collect()
    }

    /// What an entry of the sort `sort` may be about, typed in `head` from the byte `from` on.
    fn of_main<'v>(
        &self,
        head: &str,
        from: usize,
        sort: Option<&toml::Value>,
        list: &[Val<'v>],
        row: Row<'_, 'v>,
        most: usize,
    ) -> (Range<usize>, Vec<Likely>) {
        let nothing = (head.len()..head.len(), Vec::new());
        let main = self.main(sort);
        let Some(mut name) = main.first() else {
            return nothing;
        };
        let mut t = self.start(sort, list);
        let mut from = from;
        // A property may be there already, and its value typed.
        let last = |name: &String| main.last() == Some(name);
        if !last(name) && head[from..].contains(' ') {
            if let Ok((with, rest)) = self.with_first(&t, name, &head[from..], row) {
                if !rest.is_empty() || head.ends_with(' ') {
                    (t, name) = (with, &main[1]);
                    from = head.len() - rest.len();
                }
            }
        }
        let kept = kept(&toml::Value::Table(t));
        let Some(t) = Val::read(&kept).table() else {
            return nothing;
        };
        let typed = &head[from..];
        let spot = self.spot(t, name);
        let things = matches!(self.words.sort(self.read, spot, row), Sort::Thing);
        if things && typed.trim().is_empty() {
            return nothing;
        }
        let around = Around {
            row,
            at: self.at,
            counts: None,
            most,
        };
        let all = self.words.offers(self.read, spot, typed, around);
        let whole = last(name);
        let all = all.into_iter().map(|o| {
            let note = o.item.map_or("", |i| {
                let own = self.read.item_name(i);
                own.split_once(' ').map_or(own, |o| o.1)
            });
            // A thing is read again among other words: by its name too, not by its number alone.
            let plain = match note {
                "" => o.plain,
                number => format!("{} ({number})", o.text),
            };
            Likely {
                text: o.text,
                plain: format!("{plain}{}", if whole { "" } else { " " }),
                note: note.to_owned(),
                whole,
            }
        });
        (from..head.len(), all.collect())
    }
}

/// Where words of `text` end, the last first.
fn ends(text: &str) -> Vec<usize> {
    let ends = text.match_indices(' ').map(|(i, _)| i);
    let mut ends: Vec<usize> = ends.chain([text.len()]).collect();
    ends.reverse();
    ends
}

/// `v` as the annals keep it.
fn kept(v: &toml::Value) -> Vec<u8> {
    let mut out = Vec::new();
    encode(v, &mut out);
    out
}

/// Whether that the part `name` is `v` goes without saying of an entry whose like are `usual`: it
/// is as nearly always, or nothing where that isn't out of the ordinary.
fn goes_without_saying(usual: &Usual, name: &str, v: Val<'_>) -> bool {
    let had = usual.part(name);
    let mostly = had.is_some_and(|p| p.is_same_in(MOSTLY));
    let most = had.map(|p| Val::read(&p.most));
    match (is_nothing(v), most) {
        (true, Some(most)) => !mostly || is_nothing(most),
        (true, None) => true,
        (false, Some(most)) => mostly && most.same(v),
        (false, None) => false,
    }
}
