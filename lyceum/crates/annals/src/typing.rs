//! What a person types for a value, and what a value is typed as: `Heavy Weapons` for 44, `Drudge
//! Prowler` for 273, `12.5, 40, 0` for a place. And what they may mean by it while they type.
//!
//! Whatever a value is typed as ([`Words::plain`]) reads as that value again ([`Words::typed`]), so
//! cells go into a spreadsheet and come back as they were.

use std::cmp::Reverse;

use crate::ask::{number, whole, yes};
use crate::meaning::{fold, Enum, Naming, Saying, What};
use crate::run::Read;
use crate::schema::{Schema, Type};
use crate::store::ItemId;
use crate::tell::commas;
use crate::value::{encode, List, Table, Val};
use crate::words::{Spot, Word, Words};

/// A value a person may mean by what they have typed so far.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Offer {
    /// What they read: its word, or the title of the thing it names.
    pub text: String,
    /// What is typed for it.
    pub plain: String,
    /// The thing it names, when it names one.
    pub item: Option<ItemId>,
    /// How many things read so, where that is counted.
    pub many: Option<u32>,
}

/// How many of a world's things have a field in a month, and what they have in it: known to
/// whoever has counted them ([`Around::counts`]).
pub trait Counts: std::fmt::Debug {
    /// How many things of the kind at `kind` have the field `field`.
    fn have(&self, kind: u8, field: &str) -> Option<u32>;
    /// How many have `value` in it.
    fn read(&self, kind: u8, field: &str, value: i64) -> Option<u32>;
}

/// What is around a value that is typed.
#[derive(Clone, Copy)]
pub struct Around<'a, 'v> {
    /// The other fields of its row.
    pub row: Row<'a, 'v>,
    /// The month.
    pub at: usize,
    pub counts: Option<&'a dyn Counts>,
    /// At most so many values are offered for it.
    pub most: usize,
}

impl std::fmt::Debug for Around<'_, '_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Around")
            .field("at", &self.at)
            .field("most", &self.most)
            .finish_non_exhaustive()
    }
}

/// What a value there is a person's way of saying.
#[derive(Clone, Copy, Debug)]
pub enum Sort<'a> {
    /// One of these words, or, where they are flags, any of them together.
    Word(&'a Enum),
    /// A thing.
    Thing,
    /// Itself.
    Value,
}

/// The other fields of the row a value is in.
pub type Row<'r, 'v> = &'r dyn Fn(&str) -> Option<Val<'v>>;

/// How many entries of a list, and how many letters of any value, a person reads at once.
const ENTRIES: usize = 6;
const LETTERS: usize = 160;

impl Words {
    /// What a person reads for the value `v` of a row whose other fields `row` gives, in the month
    /// at `at`: its word, the title of the thing it names, or the value itself on one line; of a
    /// list what its entries are, of a table its parts, or the one number it is to a person.
    #[must_use]
    pub fn shown<'v, R: Read>(
        &self,
        read: &R,
        spot: Spot<'_>,
        v: Val<'v>,
        row: Row<'_, 'v>,
        at: usize,
    ) -> Word {
        if let Some(w) = self.value(read, spot, v, row, at) {
            return w;
        }
        let schema = &read.annals().schema;
        if let Some(n) = score_of(schema, spot, v, row) {
            let text = n.to_string();
            return Word { text, item: None };
        }
        let of = schema.type_of(spot.kind, spot.name, spot.path);
        // One of an enum's names that nothing else is said of.
        let word_of = |t: &str| {
            let Some(Type::Name(e)) = of else { return None };
            let e = schema.meaning.named(e)?;
            Some(e.word(e.value(t)?))
        };
        let text = match v {
            Val::Int(i) if matches!(of, Some(Type::Hex)) => hex(i),
            Val::Int(i) => i.to_string(),
            Val::Float(f) => real(f),
            Val::Bool(b) => said(b).to_owned(),
            Val::Text(t) => word_of(t).unwrap_or_else(|| t.to_owned()),
            Val::Time(t) => t.to_owned(),
            Val::List(l) => self.entries(read, spot, l, row, at),
            Val::Table(t) => self.parts(read, spot, t, row, at),
        };
        Word { text, item: None }
    }

    /// What a person reads for `value` in the field `name` of `item` as that stands at layer `at`:
    /// `none` for no value.
    #[must_use]
    pub fn reads<R: Read>(
        &self,
        read: &R,
        item: ItemId,
        at: usize,
        name: &str,
        value: Option<&toml::Value>,
    ) -> String {
        let Some(value) = value else {
            return "none".to_owned();
        };
        let mut kept = Vec::new();
        encode(value, &mut kept);
        let state = read.state(item, at);
        let row = |f: &str| Some(read.value(state.get(read.find_name(f)?)?.value));
        let spot = Spot::whole(read.kind_of(item), name);
        self.shown(read, spot, Val::read(&kept), &row, at).text
    }

    /// What the entries of the list `l` are.
    fn entries<'v, R: Read>(
        &self,
        read: &R,
        spot: Spot<'_>,
        l: List<'v>,
        row: Row<'_, 'v>,
        at: usize,
    ) -> String {
        let all = l.iter().take(ENTRIES).map(|e| match e {
            Val::Table(t) => self.entry(read, spot, t, row, at),
            _ => self.shown(read, spot, e, row, at).text,
        });
        let mut out = commas(&all.collect::<Vec<String>>());
        if let Some(more @ 1..) = l.len().checked_sub(ENTRIES) {
            out.push_str(&format!(" and {more} more"));
        }
        out
    }

    /// What a list's entry `t` is: the thing it names, else a word it says, else its parts.
    #[must_use]
    pub fn entry<'v, R: Read>(
        &self,
        read: &R,
        spot: Spot<'_>,
        t: Table<'v>,
        row: Row<'_, 'v>,
        at: usize,
    ) -> String {
        let mut word = None;
        for (name, v) in t.iter() {
            let mut path = spot.path.to_vec();
            path.push(fold(name));
            let spot = Spot {
                path: &path,
                beside: Some(t),
                ..spot
            };
            match self.value(read, spot, v, row, at) {
                Some(w) if w.item.is_some() => return w.text,
                Some(w) => word = word.or(Some(w.text)),
                None => {}
            }
        }
        word.unwrap_or_else(|| self.parts(read, spot, t, row, at))
    }

    /// The parts of the table `t` that say something, each with its name.
    fn parts<'v, R: Read>(
        &self,
        read: &R,
        spot: Spot<'_>,
        t: Table<'v>,
        row: Row<'_, 'v>,
        at: usize,
    ) -> String {
        let nothing = |v: &Val<'_>| match v {
            Val::Int(i) => *i == 0,
            Val::Float(f) => *f == 0.0,
            Val::Text(t) => t.is_empty(),
            Val::List(l) => l.is_empty(),
            _ => false,
        };
        let schema = &read.annals().schema;
        let mut out = String::new();
        let says = |(n, v): &(&str, Val<'_>)| !nothing(v) && !schema.is_noted(n);
        for (name, v) in t.iter().filter(says) {
            if out.chars().count() > LETTERS {
                out.push('…');
                break;
            }
            let mut path = spot.path.to_vec();
            path.push(fold(name));
            let inside = Spot {
                path: &path,
                beside: Some(t),
                ..spot
            };
            if !out.is_empty() {
                out.push_str(", ");
            }
            let word = self.shown(read, inside, v, row, at).text;
            let called = schema.word(name).to_lowercase();
            out.push_str(&format!("{called} {word}"));
        }
        if out.is_empty() {
            out.push_str("none");
        }
        out
    }

    /// Whether a value there names something in text, and may be any: what it names need not be
    /// there.
    pub(crate) fn takes_any<'v, R: Read>(
        &self,
        read: &R,
        spot: Spot<'_>,
        row: Row<'_, 'v>,
    ) -> bool {
        let of = read
            .annals()
            .schema
            .type_of(spot.kind, spot.name, spot.path);
        of == Some(Type::Text) && matches!(self.sort(read, spot, row), Sort::Thing)
    }

    /// Whether the world has something that `text` there names.
    pub(crate) fn is_there<'v, R: Read>(
        &self,
        read: &R,
        spot: Spot<'_>,
        text: &str,
        row: Row<'_, 'v>,
    ) -> bool {
        let typing = Typing::new(self, read, spot, row, 0);
        let mut name = String::new();
        let mut names = typing.sayings().into_iter().filter_map(Saying::naming);
        names.any(|n| {
            let mut kinds = n.kinds();
            kinds.any(|(form, kind)| {
                n.name(form, Val::Text(text), &mut name) && read.find_item(kind, &name).is_some()
            })
        })
    }

    /// What a value there says, as the rest of its row stands.
    #[must_use]
    pub fn sort<'a, 'v, R: Read>(
        &'a self,
        read: &'a R,
        spot: Spot<'a>,
        row: Row<'a, 'v>,
    ) -> Sort<'a> {
        let typing = Typing::new(self, read, spot, row, 0);
        if let Some(e) = typing.enums().first() {
            return Sort::Word(e);
        }
        let named = typing.sayings().iter().any(|s| s.naming().is_some());
        if named {
            Sort::Thing
        } else {
            Sort::Value
        }
    }

    /// What is typed for the value `v` of a row whose other fields `row` gives.
    #[must_use]
    pub fn plain<'v, R: Read>(
        &self,
        read: &R,
        spot: Spot<'_>,
        v: Val<'_>,
        row: Row<'_, 'v>,
    ) -> String {
        let schema = &read.annals().schema;
        if let Some(n) = score_of(schema, spot, v, row) {
            return n.to_string();
        }
        let of = schema.type_of(spot.kind, spot.name, spot.path);
        let typing = Typing::new(self, read, spot, row, 0);
        // The word it reads as, where that reads as it.
        for e in typing.enums() {
            let value = v.int().or_else(|| e.value(v.str()?));
            let word = value.map(|n| (n, e.word(n)));
            if let Some((_, word)) = word.filter(|(n, w)| e.value(w) == Some(*n)) {
                return word;
            }
        }
        match (v, of) {
            (Val::Int(i), Some(Type::Hex)) => hex(i),
            (Val::Int(i), _) => i.to_string(),
            (Val::Float(f), _) => f.to_string(),
            (Val::Bool(b), _) => said(b).to_owned(),
            (Val::Text(""), _) => "\"\"".to_owned(),
            (Val::Text(t) | Val::Time(t), _) => t.to_owned(),
            (Val::List(l), Some(Type::List(..))) if !l.is_empty() => {
                let bare = |v: Val<'_>| match v {
                    Val::Int(_) | Val::Float(_) => true,
                    Val::Text(t) => {
                        !t.trim().is_empty() && t.trim() == t && !t.contains([',', '[', '"'])
                    }
                    _ => false,
                };
                let all: Vec<String> = l
                    .iter()
                    .take_while(|v| bare(*v))
                    .map(|v| self.plain(read, spot, v, row))
                    .collect();
                if all.len() == l.len() && !all.iter().any(|t| t.contains(',')) {
                    return all.join(", ");
                }
                v.to_toml().to_string()
            }
            (v, _) => v.to_toml().to_string(),
        }
    }

    /// The value a person means by `text`, of a row whose other fields `row` gives, in the month at
    /// `at`: a word or a number, a thing's title or its number, numbers with commas between them,
    /// or (`{…}`, `[…]`) a value as a file writes it. `None` for no text: the field isn't there.
    /// Of a table that is one number to a person it is that number ([`crate::scores`]).
    ///
    /// # Errors
    /// Text that is no value there, as a sentence.
    pub fn typed<'v, R: Read>(
        &self,
        read: &R,
        spot: Spot<'_>,
        text: &str,
        row: Row<'_, 'v>,
        at: usize,
    ) -> Result<Option<toml::Value>, String> {
        let schema = &read.annals().schema;
        let of = schema.type_of(spot.kind, spot.name, spot.path);
        // Of text, blanks are some.
        let nothing = match of {
            Some(Type::Text) => text.is_empty(),
            _ => text.trim().is_empty(),
        };
        if nothing {
            return Ok(None);
        }
        let score = schema.score(spot.kind, spot.name);
        let score = score.filter(|_| spot.path.is_empty() && !text.trim_start().starts_with('{'));
        if let Some(score) = score {
            let n = whole(text.trim())
                .ok_or_else(|| format!("{} isn't a whole number", text.trim()))?;
            let least = score.least(row);
            return match score.from() {
                Some(from) if n < least => Err(format!(
                    "must be at least {least}, which its {} already gives",
                    schema.word(from)
                )),
                _ if n < least => Err(format!("must be at least {least}")),
                _ => Ok(Some(n.into())),
            };
        }
        Typing::new(self, read, spot, row, at)
            .read_as(of, text)
            .map(Some)
    }

    /// What a person may mean by `text`, typed so far, the likeliest first: the words of its
    /// values, those the most things read as before others, and the things it can name. Of nothing
    /// typed, the first there are.
    #[must_use]
    pub fn offers<R: Read>(
        &self,
        read: &R,
        spot: Spot<'_>,
        text: &str,
        around: Around<'_, '_>,
    ) -> Vec<Offer> {
        let Around {
            row,
            at,
            counts,
            most,
        } = around;
        let typing = Typing::new(self, read, spot, row, at);
        let many = |v: i64| {
            let whole = spot.path.is_empty();
            counts.filter(|_| whole)?.read(spot.kind, spot.name, v)
        };
        let mut out = Vec::new();
        for s in typing.sayings() {
            if let Some(e) = typing.enum_of(s) {
                out.extend(words(e, text, &many));
            } else if let Some(n) = s.naming() {
                out.extend(typing.things(n, text, most));
            }
        }
        let schema = &read.annals().schema;
        match schema.type_of(spot.kind, spot.name, spot.path) {
            Some(Type::Name(e)) if out.is_empty() => {
                let e = schema.meaning.named(e).into_iter();
                out.extend(e.flat_map(|e| words(e, text, &many)));
            }
            Some(Type::YesNo) => {
                let t = text.trim().to_lowercase();
                let words = [true, false].map(said).into_iter();
                out.extend(words.filter(|w| w.starts_with(&t)).map(|w| Offer {
                    text: w.to_owned(),
                    plain: w.to_owned(),
                    item: None,
                    many: None,
                }));
            }
            _ => {}
        }
        out.truncate(most);
        out
    }
}

/// The number the whole field at `spot` is to a person, where its value `v` is a table that is one.
fn score_of(schema: &Schema, spot: Spot<'_>, v: Val<'_>, row: Row<'_, '_>) -> Option<i64> {
    let is = spot.path.is_empty() && matches!(v, Val::Table(_));
    is.then(|| schema.score(spot.kind, spot.name))??.of(v, row)
}

/// A value being typed: where it goes, in which month.
struct Typing<'a, 'v, R> {
    words: &'a Words,
    read: &'a R,
    spot: Spot<'a>,
    row: Row<'a, 'v>,
    at: usize,
}

impl<'a, 'v, R: Read> Typing<'a, 'v, R> {
    const fn new(
        words: &'a Words,
        read: &'a R,
        spot: Spot<'a>,
        row: Row<'a, 'v>,
        at: usize,
    ) -> Self {
        Self {
            words,
            read,
            spot,
            row,
            at,
        }
    }

    /// What a value there may say, as the rest of the row stands: of a property's value, what that
    /// property's own values do.
    fn sayings(&self) -> Vec<&'a Saying> {
        let meaning = &self.read.annals().schema.meaning;
        let Spot {
            kind,
            name,
            path,
            beside,
        } = self.spot;
        let never = |_: usize| false;
        let mut places = meaning.places(kind, name);
        let Some(place) = places.find(|p| !p.key && p.leads(path)) else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for s in &place.says {
            if !s.when.iter().all(|t| t.holds(beside, self.row, &never)) {
                continue;
            }
            let What::ValueOf { of, at } = &s.what else {
                out.push(s);
                continue;
            };
            let property = at
                .int(beside, self.row)
                .and_then(|n| meaning.property(of, n));
            let Some((kind, field)) = property else {
                continue;
            };
            let mut own = meaning.places(kind, &field);
            let own = own.find(|p| !p.key && p.is_whole());
            // The other fields of a row that has the property aren't known here.
            out.extend(own.into_iter().flat_map(|p| &p.says).filter(|s| {
                !matches!(s.what, What::ValueOf { .. })
                    && s.when.iter().all(|t| t.holds(None, &|_| None, &never))
            }));
        }
        out
    }

    fn enum_of(&self, s: &Saying) -> Option<&'a Enum> {
        let meaning = &self.read.annals().schema.meaning;
        match &s.what {
            What::Enum(e) => meaning.named(e),
            What::Property(of) => meaning.properties(of),
            _ => None,
        }
    }

    /// The enums its value may be of.
    fn enums(&self) -> Vec<&'a Enum> {
        let schema = &self.read.annals().schema;
        let all = self.sayings();
        let word = |s| self.enum_of(s).or_else(|| self.own_of(s));
        let mut out: Vec<&Enum> = all.into_iter().filter_map(word).collect();
        let of = schema.type_of(self.spot.kind, self.spot.name, self.spot.path);
        let of = of.map(|t| t.each().unwrap_or(t));
        if let Some(Type::Name(e)) = of {
            out.extend(schema.meaning.named(e));
        }
        out
    }

    /// The words for what the server has of its own, where `said` names an item and the world has
    /// none of its kind.
    fn own_of(&self, said: &Saying) -> Option<&'a Enum> {
        let naming = said.naming()?;
        let own = naming.own.as_ref()?;
        let annals = self.read.annals();
        let made = self.words.columns.made();
        let any = |(_, kind): (usize, u8)| {
            !annals.of_kind(kind).is_empty() || made.iter().any(|i| self.read.kind_of(*i) == kind)
        };
        if naming.kinds().any(any) {
            return None;
        }
        annals.schema.meaning.named(own)
    }

    /// What a person calls what the value is of: the field, or that part of it.
    fn called(&self) -> String {
        let schema = &self.read.annals().schema;
        let Spot {
            kind, name, path, ..
        } = self.spot;
        let part = path.split_last().and_then(|(last, before)| {
            let whole = schema.type_of(kind, name, before)?;
            Some(whole.part(last)?.0)
        });
        part.map_or_else(|| schema.word_in(kind, name), |part| schema.word(part))
    }

    /// `text` as a value of the type `of`; of one the schema doesn't say, as it looks.
    fn read_as(&self, of: Option<Type<'_>>, text: &str) -> Result<toml::Value, String> {
        let t = text.trim();
        let called = || {
            let field = self.called();
            let all = self.enums();
            let of = all.iter().find(|e| !e.near(t).is_empty()).or(all.first());
            let said = of.map(|e| e.never(&field, t));
            said.unwrap_or_else(|| format!("{t} isn't a valid {field}"))
        };
        match of {
            Some(Type::Text) => Ok(match t {
                "\"\"" => String::new().into(),
                _ => text.replace("\r\n", "\n").into(),
            }),
            Some(Type::YesNo) => yes(t)
                .map(Into::into)
                .ok_or_else(|| format!("{t} isn't yes or no")),
            Some(time @ Type::Time) => time
                .takes(t.into())
                .map_err(|_| format!("{t} isn't a valid time")),
            Some(Type::Name(e)) => {
                let named = self.read.annals().schema.meaning.named(e);
                let name = named.and_then(|e| e.name(e.value(t)?));
                name.map(Into::into).ok_or_else(called)
            }
            Some(Type::Whole | Type::Hex) => {
                let mut wrong = None;
                for s in self.sayings() {
                    if let Some(e) = self.enum_of(s) {
                        match e.value(t) {
                            Some(v) => return Ok(v.into()),
                            None => wrong = wrong.or_else(|| Some(called())),
                        }
                    } else if let Some(n) = s.naming().filter(|_| whole(t).is_none()) {
                        match self.thing(n, t) {
                            Ok(v) => return Ok(v.into()),
                            Err(e) => wrong = wrong.or(Some(e)),
                        }
                    }
                }
                whole(t)
                    .map(Into::into)
                    .ok_or_else(|| wrong.unwrap_or_else(|| format!("{t} isn't a whole number")))
            }
            Some(Type::Real) => {
                let (t, by) = t.strip_suffix('%').map_or((t, 1.0), |t| (t.trim(), 100.0));
                let n = number(t).ok_or_else(|| format!("{t} isn't a number"))?;
                Ok((n / by).into())
            }
            Some(list @ Type::List(..)) if !t.starts_with('[') => {
                let each = t.split(',').map(|t| match t.trim() {
                    "" => Err("a value is missing between two commas".to_owned()),
                    t => self.read_as(list.each(), t),
                });
                list.takes(each.collect::<Result<Vec<_>, _>>()?.into())
            }
            Some(of @ (Type::List(..) | Type::Table(_))) => of.takes(written(t)?),
            Some(Type::Either(all)) => {
                // Text is whatever nothing else is.
                let mut all: Vec<Type<'_>> = all.iter().filter_map(Type::read).collect();
                all.sort_by_key(|t| matches!(t, Type::Text));
                let mut wrong = String::new();
                for of in all {
                    match self.read_as(Some(of), text) {
                        Ok(v) => return Ok(v),
                        Err(e) => wrong = e,
                    }
                }
                Err(wrong)
            }
            None => Ok(written(t).unwrap_or_else(|_| text.into())),
        }
    }

    /// The number of the thing `text` calls by its title, its own name, or either with the number
    /// after it (`Drudge Prowler (273)`).
    fn thing(&self, naming: &Naming, text: &str) -> Result<i64, String> {
        if let Some((_, n)) = text.strip_suffix(')').and_then(|t| t.rsplit_once('(')) {
            if let Some(n) = whole(n.trim()) {
                return Ok(n);
            }
        }
        let mut found: Vec<i64> = Vec::new();
        for (form, kind) in naming.kinds() {
            let own = self.read.find_item(kind, text).into_iter();
            let called = self.words.titled_of(self.read, kind, text, self.at);
            for item in own.chain(called) {
                let n = naming.number(form, self.read.item_name(item));
                if let Some(n) = n.filter(|n| !found.contains(n)) {
                    found.push(n);
                }
            }
        }
        match found[..] {
            [] => Err(format!("there's nothing called {text}")),
            [n] => Ok(n),
            [a, b, ..] => Err(format!(
                "{} entries are called {text}. Enter an ID, such as {a} or {b}.",
                found.len()
            )),
        }
    }

    /// The things `text` may mean of those `naming` names, those of the month first.
    fn things(&self, naming: &Naming, text: &str, most: usize) -> Vec<Offer> {
        let kinds: Vec<(usize, u8)> = naming.kinds().collect();
        let all: Vec<u8> = kinds.iter().map(|k| k.1).collect();
        let found = self.words.find(self.read, &all, text, self.at, most);
        let one = |item: ItemId| {
            let kind = self.read.kind_of(item);
            let form = kinds.iter().find(|k| k.1 == kind)?.0;
            let title = self.words.title(self.read, item, self.at);
            let name = self.read.item_name(item);
            let mut again = String::new();
            let plain = match naming.number(form, name) {
                Some(n) => (self.words).plain(self.read, self.spot, Val::Int(n), self.row),
                // One named by text: its title, where that is its name.
                None if naming.name(form, Val::Text(&title), &mut again) && again == name => {
                    title.clone()
                }
                None => return None,
            };
            Some(Offer {
                text: title,
                plain,
                item: Some(item),
                many: None,
            })
        };
        found.into_iter().filter_map(one).collect()
    }
}

/// The values of `e` whose word is like `text`, those first that more things have, as `many`
/// counts them; of a set of flags, those that go with the ones before the last comma.
pub(crate) fn words(e: &Enum, text: &str, many: &dyn Fn(i64) -> Option<u32>) -> Vec<Offer> {
    let (before, text) = match text.rsplit_once(',') {
        Some((before, last)) if e.flags => (before.trim(), last),
        _ => ("", text),
    };
    let said: Vec<String> = before.split(',').map(fold).collect();
    let (typed, own) = (fold(text), text.trim().to_lowercase());
    let mut out: Vec<(usize, Offer)> = Vec::new();
    for (v, _, word) in e.iter() {
        let folded = fold(word);
        let rank = match folded.find(&typed) {
            _ if typed.is_empty() => 1,
            Some(0) if folded.len() == typed.len() => 0,
            Some(0) => 1,
            Some(_) if word.to_lowercase().contains(&format!(" {own}")) => 2,
            Some(_) => 3,
            None if e.also(v).is_some_and(|a| fold(a).contains(&typed)) => 4,
            None => continue,
        };
        if said.contains(&folded) {
            continue;
        }
        let plain = if e.value(word) == Some(v) {
            word.to_owned()
        } else {
            v.to_string()
        };
        let plain = if before.is_empty() {
            plain
        } else {
            format!("{before}, {plain}")
        };
        out.push((
            rank,
            Offer {
                text: word.to_owned(),
                plain,
                item: None,
                // One of several flags is no value by itself.
                many: many(v).filter(|_| !e.flags),
            },
        ));
    }
    // The very word first; and what nothing reads as after what something does.
    out.sort_by_key(|(rank, o)| (*rank > 0, o.many == Some(0), *rank, Reverse(o.many)));
    out.into_iter().map(|o| o.1).collect()
}

/// `text` as a file would write a value.
fn written(text: &str) -> Result<toml::Value, String> {
    let t: toml::Table = format!("v = {text}").parse().map_err(|_| {
        "that isn't a valid list or table. Check its brackets, quotes and commas.".to_owned()
    })?;
    let mut all = t.into_iter();
    match (all.next(), all.next()) {
        (Some((_, v)), None) => Ok(v),
        _ => Err(
            "that isn't a valid list or table. Check its brackets, quotes and commas.".to_owned(),
        ),
    }
}

/// Yes or no, as [`yes`] reads it.
const fn said(b: bool) -> &'static str {
    if b {
        "yes"
    } else {
        "no"
    }
}

/// `i` in sixteens, as the game's own numbers are read.
fn hex(i: i64) -> String {
    if i < 0 {
        i.to_string()
    } else {
        format!("0x{i:08X}")
    }
}

/// `f` with as many places as a person looks at.
fn real(f: f64) -> String {
    let short = format!("{f:.4}");
    let short = short.trim_end_matches('0').trim_end_matches('.');
    if f != 0.0 && matches!(short, "0" | "-0") {
        return format!("{f:e}");
    }
    short.to_owned()
}

/// Whether two values are the same to a person: as [`Val::same`] has it, but a number is what it
/// is, written whole or not.
#[must_use]
pub fn reads_alike(a: Val<'_>, b: Val<'_>) -> bool {
    match (a, b) {
        (Val::List(a), Val::List(b)) => {
            a.len() == b.len() && a.iter().zip(b.iter()).all(|(a, b)| reads_alike(a, b))
        }
        (Val::Table(a), Val::Table(b)) => {
            let (a, b): (Vec<_>, Vec<_>) = (a.iter().collect(), b.iter().collect());
            let mut both = a.iter().zip(&b);
            a.len() == b.len() && both.all(|((k, a), (l, b))| k == l && reads_alike(*a, *b))
        }
        (Val::Int(_), Val::Float(_)) | (Val::Float(_), Val::Int(_)) => a.number() == b.number(),
        _ => a.same(b),
    }
}

/// Whether two tables, or lists of them, are the same but for what the game notes there for itself.
pub(crate) fn but_noted(schema: &Schema, a: Val<'_>, b: Val<'_>) -> bool {
    match (a, b) {
        (Val::List(a), Val::List(b)) => {
            a.len() == b.len() && a.iter().zip(b.iter()).all(|(a, b)| but_noted(schema, a, b))
        }
        (Val::Table(a), Val::Table(b)) => {
            let own = |t: Table<'_>| t.iter().filter(|(k, _)| !schema.is_noted(k)).count();
            let mut all = a.iter().filter(|(k, _)| !schema.is_noted(k));
            own(a) == own(b) && all.all(|(k, a)| b.get(k).is_some_and(|b| but_noted(schema, a, b)))
        }
        _ => a.same(b),
    }
}

/// Whether nobody who reads `a` and `b` finds anything in one that isn't in the other: they differ
/// at most in what the game notes there for itself, and in places of a number nobody looks at.
#[must_use]
pub fn tells_alike(schema: &Schema, a: Val<'_>, b: Val<'_>) -> bool {
    match (a, b) {
        (Val::List(a), Val::List(b)) => {
            let mut both = a.iter().zip(b.iter());
            a.len() == b.len() && both.all(|(a, b)| tells_alike(schema, a, b))
        }
        (Val::Table(a), Val::Table(b)) => {
            let of = |t: Table<'_>| t.iter().filter(|(k, _)| !schema.is_noted(k)).count();
            let mut own = a.iter().filter(|(k, _)| !schema.is_noted(k));
            of(a) == of(b) && own.all(|(k, a)| b.get(k).is_some_and(|b| tells_alike(schema, a, b)))
        }
        (Val::Int(_) | Val::Float(_), Val::Int(_) | Val::Float(_)) => {
            let read = |v: Val<'_>| v.number().map(real);
            a.same(b) || read(a) == read(b)
        }
        _ => a.same(b),
    }
}
