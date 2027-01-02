//! What a person calls things: an item by its name rather than its number, a number by its word,
//! and both back again.
//!
//! What an item of each kind is called comes from the schema ([`crate::meaning`]): a class by its
//! own name, a spot by the class that stands there and its landblock, a recipe by what it makes.
//! The fields titles are made of are kept side by side for every item and month, so that a whole
//! world's list is named, sorted and searched as fast as it is drawn.

use std::sync::Arc;

use dereth_pack::records::{item_in_form, Slot};
use rayon::prelude::*;

use crate::ask::field_word;
use crate::columns::Columns;
use crate::compile::NONE;
use crate::draft::View;
use crate::meaning::{given, spaced, Meaning, Piece, Place, Saying, Title, What};
use crate::parcel::{is_hidden, line};
use crate::run::Read;
use crate::store::{Annals, ItemId, Layer, ValueId};
use crate::value::{same_text, Table, Val};

/// The names of a world's items, in every month.
#[derive(Clone, Debug, Default)]
pub struct Words {
    pub(crate) columns: Columns,
    /// By kind, its titles, the first the one whose fields an item sets.
    titles: Arc<Vec<Vec<Vec<Bit>>>>,
}

/// A piece of a title, its field by its place among the kept ones.
#[derive(Clone, Debug)]
enum Bit {
    Text(String),
    /// The title of the item the field names, at the place in its rows that says so.
    Title(usize, Place),
    Word(usize, Option<Place>),
    Field {
        at: usize,
        index: Option<usize>,
        shift: u32,
        spec: String,
    },
}

/// What a person reads for a value.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Word {
    pub text: String,
    /// The item it names, when it names one.
    pub item: Option<ItemId>,
}

/// Where a value is: in the field `name` of a row of the kind at `kind`, and inside that.
#[derive(Clone, Copy, Debug)]
pub struct Spot<'s> {
    pub kind: u8,
    pub name: &'s str,
    /// The names that lead to it from the field's value, as [`crate::meaning::fold`] has them, and
    /// the table it is in there: none of a field's own value.
    pub path: &'s [String],
    pub beside: Option<Table<'s>>,
}

impl<'s> Spot<'s> {
    /// The value of the field `name` itself.
    #[must_use]
    pub const fn whole(kind: u8, name: &'s str) -> Self {
        Self {
            kind,
            name,
            path: &[],
            beside: None,
        }
    }
}

/// How many titles deep one title says another's: a recipe's says what its vessel makes.
const DEEP: usize = 4;

impl Words {
    /// The names of `annals`' items.
    #[must_use]
    pub fn of(annals: &Annals) -> Self {
        let meaning = &annals.schema.meaning;
        let mut fields = Vec::new();
        let mut titles = Vec::new();
        for kind in (0..annals.schema.kinds.len()).filter_map(|k| u8::try_from(k).ok()) {
            let mut own: Vec<String> = Vec::new();
            let mut keep = |f: &str| {
                own.iter().position(|o| o == f).unwrap_or_else(|| {
                    own.push(f.to_owned());
                    own.len() - 1
                })
            };
            // The place whose value is the field's own.
            let place = |f: &str| {
                let mut all = meaning.places(kind, f);
                all.find(|p| !p.key && p.is_whole()).cloned()
            };
            let says = meaning.kind(kind);
            let mut asked: Vec<String> = Vec::new();
            // A schema that says no titles still has the field a thing's own name is in.
            let own_name = annals.schema.names_by(kind).map(|f| {
                Title(vec![Piece::Field {
                    field: f.to_owned(),
                    index: None,
                    shift: 0,
                    spec: String::new(),
                }])
            });
            let own_name = own_name.filter(|_| says.is_none_or(|s| s.titles.is_empty()));
            let said = says.into_iter().flat_map(|s| &s.titles);
            let all = said.chain(&own_name).map(|t| {
                let bits = t.0.iter().map(|p| match p {
                    Piece::Text(t) => Bit::Text(t.clone()),
                    Piece::TitleOf(f) | Piece::WordOf(f) => {
                        let (at, place) = (keep(f), place(f));
                        asked.extend(place.iter().flat_map(Place::asks_row).map(str::to_owned));
                        match (p, place) {
                            (Piece::TitleOf(_), Some(p)) => Bit::Title(at, p),
                            (_, place) => Bit::Word(at, place),
                        }
                    }
                    Piece::Field {
                        field,
                        index,
                        shift,
                        spec,
                    } => Bit::Field {
                        at: keep(field),
                        index: *index,
                        shift: *shift,
                        spec: spec.clone(),
                    },
                });
                bits.collect()
            });
            titles.push(all.collect());
            // What a title's own fields hang on, and what the checks look at of a thing beside
            // another.
            let beside = meaning.beside(kind);
            for f in asked.iter().map(String::as_str).chain(beside) {
                keep(f);
            }
            fields.push(own);
        }
        Self {
            columns: Columns::of(annals, fields),
            titles: Arc::new(titles),
        }
    }

    /// The names in the world of `view`: these, which are its annals', but for what its draft
    /// changes. Work done again after every change, of the draft's things alone.
    #[must_use]
    pub fn with(&self, view: &View<'_>) -> Self {
        Self {
            columns: self.columns.with(view, &view.draft.items()),
            titles: Arc::clone(&self.titles),
        }
    }

    /// How many bytes what the names are made of takes.
    #[must_use]
    pub fn size(&self) -> usize {
        self.columns.size()
    }

    /// The names without the change.
    pub(crate) fn before(&self) -> Self {
        Self {
            columns: self.columns.before(),
            titles: Arc::clone(&self.titles),
        }
    }

    /// What a person calls `item` in the month at `at`; when the world hasn't it then, what it is
    /// called when it has. An item whose fields say nothing a person reads is called as the rows
    /// name it.
    #[must_use]
    pub fn title<R: Read>(&self, read: &R, item: ItemId, at: usize) -> String {
        let mut out = String::new();
        self.write(read, item, at, 0, &mut out);
        // A name is told on a line, whatever a stranger wrote into it.
        if out.contains(is_hidden) {
            return line(&out);
        }
        out
    }

    /// [`Words::title`] of each of `items`, in their order, named side by side.
    #[must_use]
    pub fn titles<R: Read>(&self, read: &R, items: &[ItemId], at: usize) -> Vec<String> {
        items
            .par_iter()
            .with_min_len(1024)
            .map(|i| self.title(read, *i, at))
            .collect()
    }

    fn write<R: Read>(&self, read: &R, item: ItemId, at: usize, deep: usize, out: &mut String) {
        let start = out.len();
        let kind = read.kind_of(item);
        if deep < DEEP {
            let values = self.columns.at(item, kind, at);
            let titles = self.titles.get(usize::from(kind)).into_iter().flatten();
            for title in titles {
                if self
                    .fill(read, kind, values, title, at, deep, out)
                    .is_some()
                {
                    return;
                }
                out.truncate(start);
            }
        }
        out.push_str(read.item_name(item));
    }

    /// `title` written with the kept `values` of an item of `kind`; `None` when it says a field the
    /// item doesn't.
    #[allow(clippy::too_many_arguments)] // what is written, of what, when, and where to
    fn fill<R: Read>(
        &self,
        read: &R,
        kind: u8,
        values: &[u32],
        title: &[Bit],
        at: usize,
        deep: usize,
        out: &mut String,
    ) -> Option<()> {
        let value = |i: usize| {
            let v = values.get(i).filter(|v| **v != NONE)?;
            Some(read.value(ValueId(*v))).filter(|v| v.str() != Some(""))
        };
        let row = |f: &str| {
            let i = self.columns.fields(kind).iter().position(|o| o == f)?;
            value(i)
        };
        for bit in title {
            match bit {
                Bit::Text(t) => out.push_str(t),
                Bit::Title(i, place) => {
                    let naming = place.said(value(*i)?, None, &row, &|_| false)?.naming()?;
                    let mut name = String::new();
                    let mut first = None;
                    for (n, form) in naming.forms.iter().enumerate() {
                        if !naming.name(n, value(*i)?, &mut name) {
                            return None;
                        }
                        first = form.kind.and_then(|k| read.find_item(k, &name));
                        if first.is_some() {
                            break;
                        }
                    }
                    match first {
                        Some(item) => self.write(read, item, at, deep + 1, out),
                        None => out.push_str(&name),
                    }
                }
                Bit::Word(i, place) => {
                    let v = value(*i)?;
                    let meaning = &read.annals().schema.meaning;
                    let word = place
                        .as_ref()
                        .and_then(|p| p.said(v, None, &row, &|_| false))
                        .and_then(|s| meaning.word_of(s, v, None, &row));
                    match (word, v) {
                        (Some(w), _) => out.push_str(&w),
                        (None, Val::Text(t)) => out.push_str(&spaced(t)),
                        (None, v) => out.push_str(&v.int()?.to_string()),
                    }
                }
                Bit::Field {
                    at,
                    index,
                    shift,
                    spec,
                } => {
                    let v = value(*at)?;
                    let v = match index {
                        Some(i) => v.list()?.get(*i)?,
                        None => v,
                    };
                    let slot = Slot {
                        field: "",
                        index: None,
                        shift: *shift,
                        spec,
                    };
                    slot.write(given(Some(v)), out).ok()?;
                }
            }
        }
        Some(())
    }

    /// The items of `kinds` a person may mean by `text` in the month at `at`, the
    /// likeliest first and at most `most`: the one of that number; then those the world has that
    /// month, and after them those it has in another. Of each those called so, those whose title
    /// starts so, those with a word that does, and those that have it in them, the shortest title
    /// first.
    #[must_use]
    pub fn find<R: Read>(
        &self,
        read: &R,
        kinds: &[u8],
        text: &str,
        at: usize,
        most: usize,
    ) -> Vec<ItemId> {
        let text = text.trim().to_lowercase();
        if text.is_empty() {
            return Vec::new();
        }
        let schema = &read.annals().schema;
        let numbered = |kind: u8| {
            let k = schema.kinds.get(usize::from(kind))?;
            let word = k.item.split(' ').next()?;
            let name = item_in_form(&k.item, &text)
                .or_else(|| item_in_form(&k.item, &format!("{word} {text}")))?;
            read.find_item(kind, &name)
        };
        let numbered: Vec<ItemId> = kinds.iter().filter_map(|k| numbered(*k)).collect();
        let of_kinds = kinds.par_iter().flat_map(|k| {
            let all = read.annals().of_kind(*k).par_iter();
            all.with_min_len(1024)
        });
        let new = self.columns.made().into_iter();
        let new: Vec<ItemId> = new.filter(|i| kinds.contains(&read.kind_of(*i))).collect();
        let mut found: Vec<(bool, u8, usize, ItemId)> = of_kinds
            .chain(&new)
            .filter_map(|i| {
                let there = self.columns.there(*i, read.kind_of(*i), at)?;
                let title = self.title(read, *i, at).to_lowercase();
                let exact = numbered.contains(i);
                let rank = match title.find(&text) {
                    _ if exact => 0,
                    Some(0) if title.len() == text.len() => 1,
                    Some(0) => 2,
                    Some(n) if title[..n].ends_with(|c: char| !c.is_alphanumeric()) => 3,
                    Some(_) => 4,
                    None => return None,
                };
                Some((!there && !exact, rank, title.len(), *i))
            })
            .collect();
        found.sort_unstable();
        found.truncate(most);
        found.into_iter().map(|f| f.3).collect()
    }

    /// What a person reads for the value `v`, in a row whose other fields `row` gives, in the month
    /// at `at`: its word, or the title of the item it names. `None` when it says all there is to
    /// it itself.
    #[must_use]
    pub fn value<'v, R: Read>(
        &self,
        read: &R,
        spot: Spot<'_>,
        v: Val<'_>,
        row: &dyn Fn(&str) -> Option<Val<'v>>,
        at: usize,
    ) -> Option<Word> {
        let meaning = &read.annals().schema.meaning;
        let mut places = meaning.places(spot.kind, spot.name);
        let place = places.find(|p| !p.key && p.leads(spot.path))?;
        let never = |_: usize| false;
        let said = place.said(v, spot.beside, row, &never)?;
        let said = meaning.comes_to(said, v, spot.beside, row, &never)?;
        if let Some((e, value)) = meaning.of_enum(said, v) {
            let text = e.word(value);
            return Some(Word { text, item: None });
        }
        self.named(read, said, v, at)
    }

    /// The item `v` names, when that is what `said` says of it: of several it may be, the first the
    /// world has in the month at `at`, or ever has. Where it never has one, the word for what the
    /// server has of its own in its place.
    pub(crate) fn named<R: Read>(
        &self,
        read: &R,
        said: &Saying,
        v: Val<'_>,
        at: usize,
    ) -> Option<Word> {
        let naming = said.naming()?;
        let mut name = String::new();
        let mut ever = None;
        let mut there = None;
        for (n, form) in naming.forms.iter().enumerate() {
            if !naming.name(n, v, &mut name) {
                continue;
            }
            let Some((kind, item)) = form.kind.and_then(|k| Some((k, read.find_item(k, &name)?)))
            else {
                continue;
            };
            ever = ever.or(Some(item));
            if self.columns.there(item, kind, at) == Some(true) {
                there = Some(item);
                break;
            }
        }
        let Some(item) = there.or(ever) else {
            let own = read.annals().schema.meaning.named(naming.own.as_ref()?)?;
            let text = own.word(v.int()?);
            return Some(Word { text, item: None });
        };
        let text = self.title(read, item, at);
        Some(Word {
            text,
            item: Some(item),
        })
    }

    /// What a person calls the field `name` of things of the kind at `kind`, in the month at `at`:
    /// `Weapon Skill` of `int.WeaponSkill`, `Create list` of `create_list`, and of an entry of a
    /// table of anything but properties the table as well: `Skill: Heavy Weapons`.
    #[must_use]
    pub fn field<R: Read>(&self, read: &R, kind: u8, name: &str, at: usize) -> String {
        let schema = &read.annals().schema;
        let (table, key) = match (name.split_once('.'), schema.plain_of(name)) {
            (Some(of), None) => of,
            _ => return schema.word_in(kind, name),
        };
        let meaning = &read.annals().schema.meaning;
        let v = key.parse().map_or(Val::Text(key), Val::Int);
        let says = meaning.places(kind, name).filter(|p| p.key && p.is_whole());
        let says = says.flat_map(|p| &p.says).next();
        let word = says.and_then(|s| match &s.what {
            What::Property(of) => {
                let own = meaning.properties(of)?;
                let n = v.int().or_else(|| own.value(key))?;
                Some((own.word(n), true))
            }
            What::Enum(_) => meaning.of_enum(s, v).map(|(e, n)| (e.word(n), false)),
            _ => self.named(read, s, v, at).map(|w| (w.text, false)),
        });
        match word {
            Some((word, true)) => word,
            Some((word, false)) => format!("{}: {word}", field_word(table)),
            None => format!("{}: {}", field_word(table), spaced(key)),
        }
    }

    /// The items of any kind called just `title` in the month at `at`, that the world has then.
    #[must_use]
    pub fn titled<R: Read>(&self, read: &R, title: &str, at: usize) -> Vec<ItemId> {
        let title = title.trim();
        let kinds = 0..read.annals().schema.kinds.len();
        let kinds = kinds.filter_map(|k| u8::try_from(k).ok());
        let mut all: Vec<ItemId> = kinds
            .flat_map(|k| read.annals().of_kind(k))
            .copied()
            .collect();
        all.extend(self.columns.made());
        let is = |i: &ItemId| {
            self.columns.there(*i, read.kind_of(*i), at) == Some(true)
                && same_text(&self.title(read, *i, at), title)
        };
        all.into_par_iter().with_min_len(1024).filter(is).collect()
    }

    /// The items of the kind at `kind` called just `title` in the month at `at`, that the world has
    /// then.
    pub(crate) fn titled_of<R: Read>(
        &self,
        read: &R,
        kind: u8,
        title: &str,
        at: usize,
    ) -> Vec<ItemId> {
        let title = title.trim();
        let new = self.columns.made().into_iter();
        let new: Vec<ItemId> = new.filter(|i| read.kind_of(*i) == kind).collect();
        let all = read.annals().of_kind(kind).par_iter().with_min_len(1024);
        all.chain(new.par_iter())
            .copied()
            .filter(|i| {
                self.columns.there(*i, kind, at) == Some(true)
                    && same_text(&self.title(read, *i, at), title)
            })
            .collect()
    }

    /// What each number inside the field `field` of `item` is called in the month at `at`, where it
    /// is called anything: with the way to it (`emote[2].action[5].motion`).
    #[must_use]
    pub fn inside<R: Read>(
        &self,
        read: &R,
        item: ItemId,
        at: usize,
        field: &str,
    ) -> Vec<(String, String)> {
        let state = read.state(item, at);
        let row = |f: &str| {
            let s = state.get(read.find_name(f)?)?;
            Some(read.value(s.value))
        };
        let meaning = &read.annals().schema.meaning;
        let mut out = Vec::new();
        let Some(v) = row(field) else {
            return out;
        };
        for place in meaning.places(read.kind_of(item), field) {
            if place.key {
                continue;
            }
            place.each(v, &mut |v, beside, hops| {
                let said = place.said(v, beside, &row, &|_| false);
                if let Some(w) = said.and_then(|s| meaning.word_of(s, v, beside, &row)) {
                    out.push((place.path(field, hops), w));
                }
            });
        }
        out
    }
}

impl Meaning {
    /// What a person calls the value `v` of `field`, a field of the kind at `kind`, in a row whose
    /// other fields `row` gives: `None` when it is a number or text of no meaning of its own, or
    /// names an item ([`crate::refs`]).
    #[must_use]
    pub fn word<'a>(
        &self,
        kind: u8,
        field: &str,
        v: Val<'a>,
        row: &dyn Fn(&str) -> Option<Val<'a>>,
    ) -> Option<String> {
        let place = self.places(kind, field).find(|p| !p.key && p.is_whole())?;
        let said = place.said(v, None, row, &|_| false)?;
        self.word_of(said, v, None, row)
    }

    /// The number a person means by `text` in `field`, a field of the kind at `kind` whose values
    /// are an enum's.
    #[must_use]
    pub fn number(&self, kind: u8, field: &str, text: &str) -> Option<i64> {
        self.enums_of(kind, field).find_map(|(_, e)| e.value(text))
    }

    /// The word for `v` when `saying` is what it says.
    pub(crate) fn word_of<'a>(
        &self,
        saying: &Saying,
        v: Val<'_>,
        beside: Option<Table<'a>>,
        row: &dyn Fn(&str) -> Option<Val<'a>>,
    ) -> Option<String> {
        match &saying.what {
            What::Enum(_) => {
                let (of, value) = self.enum_value(saying, v)?;
                Some(self.named(of)?.word(value))
            }
            What::Property(of) => Some(self.properties(of)?.word(v.int()?)),
            What::ValueOf { of, at } => {
                let (kind, field) = self.property(of, at.int(beside, row)?)?;
                self.word(kind, &field, v, &|_| None)
            }
            What::Names(_) => None,
        }
    }
}

/// What the months of a year are called.
pub(crate) const MONTHS: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];

/// A month as a person says it: `February 2012`; the first is `Launch`.
#[must_use]
pub fn month(layer: &Layer) -> String {
    layer.called.clone()
}

/// The month that a person means by `text`, as `2003-08`: `August 2003`, `Aug 2003`, `8/2003` or
/// `2003-08`.
#[must_use]
pub fn read_month(text: &str) -> Option<String> {
    let apart = text.split(|c: char| !c.is_alphanumeric());
    let parts: Vec<&str> = apart.filter(|p| !p.is_empty()).collect();
    let [a, b] = parts[..] else { return None };
    let is_year = |p: &str| p.len() == 4 && p.bytes().all(|b| b.is_ascii_digit());
    let (month, year) = if is_year(a) { (b, a) } else { (a, b) };
    let month = match month.parse::<usize>() {
        Ok(n) => n,
        Err(_) => {
            let month = month.to_lowercase();
            let begins = |m: &str| month.len() > 2 && m.to_lowercase().starts_with(&month);
            MONTHS.iter().position(|m| begins(m))? + 1
        }
    };
    (is_year(year) && (1..=12).contains(&month)).then(|| format!("{year}-{month:02}"))
}

/// The month of the day `date`, `YYYY-MM-DD`, or of what begins so, as the id of a month: nothing
/// without one.
#[must_use]
pub fn dated(date: &str) -> Option<String> {
    let mut parts = date.split('-');
    let year = parts.next()?;
    let month: usize = parts.next()?.parse().ok()?;
    let month = MONTHS.get(month.checked_sub(1)?)?;
    Some(format!("{month} {year}"))
}

#[cfg(test)]
mod tests {
    //! Behaviour: none (tooling: a month as a person types it)
    use super::*;

    #[test]
    fn a_month_is_read_as_people_type_one() {
        for text in [
            "August 2003",
            "aug 2003",
            " August, 2003 ",
            "2003 August",
            "2003-08",
            "8/2003",
        ] {
            assert_eq!(read_month(text).as_deref(), Some("2003-08"), "{text}");
        }
        for text in [
            "",
            "August",
            "2003",
            "13/2003",
            "0/2003",
            "Ju 2003",
            "August 03",
            "1 August 2003",
        ] {
            assert_eq!(read_month(text), None, "{text}");
        }
        assert_eq!(
            read_month("2003-08"),
            read_month(&dated("2003-08-15").unwrap())
        );
    }
}
