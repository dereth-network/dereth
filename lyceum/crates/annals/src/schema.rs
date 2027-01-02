//! The rows' vocabulary, as the server's tools describe it at run time (`empyrean-import schema`'s
//! `rows` member): what kinds of row there are, the item each sets, the file it lives in, and
//! which of its tables fold key by key. The annals know no game's words but these.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use dereth_pack::conflict::Item;
use dereth_pack::records::{self, RowKinds};
use serde_json::Value as Json;

use crate::ask::{field_word, number};
use crate::crafts::Crafts;
use crate::find::as_named;
use crate::meaning::{fold, folds_to, Enum, Meaning};
use crate::tell::many;

/// One kind of row.
#[derive(Clone, Debug, PartialEq)]
pub struct Kind {
    pub name: String,
    /// What a person calls one: `cook book entry`.
    pub word: String,
    /// The item a row sets (`weenie {class}`), as [`records::item_from`] makes it from the row.
    pub item: String,
    /// The file a row lives in (`weenie/{class:05}.toml`).
    pub file: String,
    /// The tables that fold key by key.
    pub folds: BTreeSet<String>,
    /// The fields that name its item, which every row of it sets.
    pub keys: Vec<String>,
    /// Where the landblock a row stands in is read from, for a kind that stands somewhere.
    land: Option<Land>,
    /// The kind as the schema describes it: its fields, maps, tables and lists, with their types.
    pub described: serde_json::Value,
}

impl Kind {
    /// The field beside its keys that every row of it says, whatever else the row changes: the cell
    /// its file is named by. The server checks a moved thing against what stands in its landblock,
    /// which its number doesn't always tell.
    #[must_use]
    pub fn cell(&self) -> Option<&str> {
        match self.land.as_ref()? {
            Land::Cell(f) => Some(f),
            Land::Block(_) => None,
        }
    }
}

/// How a row says the landblock it stands in.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Land {
    /// A field that is a cell, the landblock its high half.
    Cell(String),
    /// A field that is the landblock.
    Block(String),
}

/// A field, or a table of them, that a kind of row can have.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FieldOf {
    /// The kind, by its place.
    pub kind: u8,
    /// Its whole name, as rows write it.
    pub name: String,
    /// Whether it is a table that folds key by key: its fields are the keys.
    pub table: bool,
}

/// What a value is, as the schema has it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Type<'s> {
    Whole,
    /// A whole number read in sixteens.
    Hex,
    Real,
    Text,
    YesNo,
    /// A day and its time, as text or as TOML writes one.
    Time,
    /// The name of a value of this enum.
    Name(&'s str),
    /// Entries of one type, and how many it takes where it says.
    List(&'s Json, Option<usize>),
    /// Values by name, each of its own type.
    Table(&'s Json),
    /// Any of these.
    Either(&'s [Json]),
}

impl<'s> Type<'s> {
    /// The type `said` says; `None` for one the annals don't know.
    #[must_use]
    pub fn read(said: &'s Json) -> Option<Self> {
        match said {
            Json::String(t) => Some(match t.as_str() {
                "int" => Self::Whole,
                "hex" | "block" => Self::Hex,
                "float" => Self::Real,
                "text" => Self::Text,
                "bool" => Self::YesNo,
                "time" => Self::Time,
                _ => return None,
            }),
            Json::Object(o) => {
                if let Some(e) = o.get("name").and_then(Json::as_str) {
                    return Some(Self::Name(e));
                }
                if let Some(each) = o.get("list") {
                    let len = o.get("len").and_then(Json::as_u64);
                    return Some(Self::List(each, len.and_then(|n| n.try_into().ok())));
                }
                if let Some(all) = o.get("either").and_then(Json::as_array) {
                    return Some(Self::Either(all));
                }
                o.contains_key("fields").then_some(Self::Table(said))
            }
            _ => None,
        }
    }

    /// The type of a list's entries.
    #[must_use]
    pub fn each(self) -> Option<Self> {
        match self {
            Self::List(each, _) => Self::read(each),
            _ => None,
        }
    }

    /// The parts of a table, each with its type, in the order of their names.
    pub fn parts(self) -> impl Iterator<Item = (&'s str, Self)> {
        let of = |of: &str| {
            let all = match self {
                Self::Table(t) => t.get(of).and_then(Json::as_object),
                _ => None,
            };
            all.into_iter().flatten()
        };
        let own = of("fields").filter_map(|(name, t)| Some((name.as_str(), Self::read(t)?)));
        // A list a table has is said by what its entries are.
        let lists = of("lists").map(|(name, each)| (name.as_str(), Self::List(each, None)));
        own.chain(lists)
    }

    /// The type of the value `path`, names as [`fold`] has them, leads to: into a table by name,
    /// into every entry of a list.
    #[must_use]
    pub fn at(self, path: &[String]) -> Option<Self> {
        let Some((first, rest)) = path.split_first() else {
            return Some(self);
        };
        match self {
            Self::List(..) => self.each()?.at(path),
            Self::Either(all) => all.iter().find_map(|t| Self::read(t)?.at(path)),
            _ => {
                let mut parts = self.parts();
                parts.find(|(name, _)| folds_to(name, first))?.1.at(rest)
            }
        }
    }

    /// Its part a person calls `said`, as [`fold`] has it: the name rows write, and its type.
    pub(crate) fn part(self, said: &str) -> Option<(&'s str, Self)> {
        match self {
            Self::List(..) => self.each()?.part(said),
            Self::Either(all) => all.iter().find_map(|t| Self::read(t)?.part(said)),
            _ => self.parts().find(|(name, _)| folds_to(name, said)),
        }
    }

    /// `v` as a value of the type: a whole number where it takes any is one, and its parts are
    /// what theirs take.
    ///
    /// # Errors
    /// Another sort of value, as a sentence.
    pub fn takes(self, v: toml::Value) -> Result<toml::Value, String> {
        use toml::Value;
        let not = |what: &str| Err(format!("{v} isn't {what}"));
        match (self, &v) {
            (Self::Whole | Self::Hex, Value::Integer(_))
            | (Self::Real, Value::Float(_))
            | (Self::Text | Self::Name(_), Value::String(_))
            | (Self::YesNo, Value::Boolean(_))
            | (Self::Time, Value::Datetime(_)) => Ok(v),
            #[allow(clippy::cast_precision_loss)] // whole numbers a person writes for one
            (Self::Real, Value::Integer(i)) => Ok(Value::Float(*i as f64)),
            (Self::Whole | Self::Hex, _) => not("a whole number"),
            (Self::Real, _) => not("a number"),
            (Self::Text | Self::Name(_), _) => not("text"),
            (Self::YesNo, _) => not("yes or no"),
            (Self::Time, Value::String(s)) if s.parse::<toml::value::Datetime>().is_ok() => Ok(v),
            (Self::Time, _) => not("a valid time"),
            (Self::List(_, len), Value::Array(a)) => {
                if let Some(len) = len.filter(|n| *n != a.len()) {
                    return Err(format!("needs {len} values, not {}", a.len()));
                }
                let Some(each) = self.each() else {
                    return Ok(v);
                };
                let all = a.iter().map(|v| each.takes(v.clone()));
                Ok(Value::Array(all.collect::<Result<_, _>>()?))
            }
            (Self::List(..), _) => not("a list"),
            (Self::Table(_), Value::Table(t)) => {
                let mut out = toml::Table::new();
                for (name, v) in t {
                    let mut parts = self.parts();
                    let part = parts.find(|p| p.0 == name);
                    let (_, of) = part.ok_or_else(|| format!("there's no field called {name}"))?;
                    let v = of.takes(v.clone()).map_err(|e| format!("{name}: {e}"))?;
                    out.insert(name.clone(), v);
                }
                Ok(Value::Table(out))
            }
            (Self::Table(_), _) => not("a table"),
            (Self::Either(all), _) => {
                let mut wrong = String::new();
                for t in all.iter().filter_map(Self::read) {
                    match t.takes(v.clone()) {
                        Ok(v) => return Ok(v),
                        Err(e) => wrong = e,
                    }
                }
                Err(wrong)
            }
        }
    }
}

/// Every kind of row, by its place in the list.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Schema {
    pub kinds: Vec<Kind>,
    /// What the values in their rows say.
    pub meaning: Meaning,
    /// How its rows say what is made of what, where a game has such a thing.
    pub crafts: Option<Crafts>,
    /// What the game makes of a spell's page that has nothing over 2, where it says so.
    pub pages: Option<Pages>,
    by_name: BTreeMap<String, u8>,
    /// The fields and tables rows can have, by what a person may call them ([`fold`]).
    called: HashMap<String, Vec<FieldOf>>,
    /// What a person calls the fields whose own names are short for it.
    plain: HashMap<String, String>,
    /// The same of the fields of a kind that are called otherwise than its others', by the kind.
    own: HashMap<u8, HashMap<String, String>>,
    /// The same the other way, both as [`fold`] has them: several may be called the same.
    short: HashMap<String, Vec<String>>,
    /// The parts of tables the game notes for itself.
    noted: BTreeSet<String>,
    /// What fields are for, by the names of their kinds and their own.
    about: HashMap<String, HashMap<String, String>>,
    /// The fields that say of a named thing which of a few types it is of: the kind, the field and
    /// the enum.
    sorts: Vec<(u8, String, String)>,
    /// All of it that says how rows are read, to know a cache made under another.
    reads: String,
}

/// The chance of a spell whose page has nothing over 2, as the server's tools say it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pages {
    /// That of a page of just 2.
    pub two: f64,
    /// That of a page below 2, for each 1 it has.
    pub below: f64,
}

impl Pages {
    /// What a schema document's `spell_pages` says; `None` from a server too old to say.
    #[must_use]
    pub fn read(said: &Json) -> Option<Self> {
        Some(Self {
            two: said["two"].as_f64()?,
            below: said["below"].as_f64()?,
        })
    }

    /// The chance, 0 to 1, of a page `written` as 2 or less.
    #[must_use]
    pub fn chance(&self, written: f64) -> f64 {
        match written >= 2.0 {
            true => self.two,
            false => (written * self.below).max(0.0),
        }
    }
}

impl Schema {
    /// The vocabulary in the schema document `text`, as `empyrean-import schema` writes it.
    ///
    /// # Errors
    /// Text that isn't a schema document, or one without rows (a server too old to say).
    pub fn of_text(text: &str) -> Result<Self, String> {
        Self::read(text)?
            .ok_or_else(|| "the server's tools are too old for this version of Lyceum".to_owned())
    }

    /// The vocabulary in the schema document `text`; `None` when it has no `rows` member.
    ///
    /// # Errors
    /// Text that isn't a schema document.
    pub fn read(text: &str) -> Result<Option<Self>, String> {
        let doc: serde_json::Value = serde_json::from_str(text).map_err(|e| e.to_string())?;
        Self::of_schema(&doc)
    }

    /// The vocabulary in a schema document (`empyrean-import schema`'s JSON); `None` when it has
    /// no `rows` member (a server too old to say).
    ///
    /// # Errors
    /// A `rows` member that doesn't read.
    pub fn of_schema(schema: &serde_json::Value) -> Result<Option<Self>, String> {
        let Some(rows) = schema.get("rows") else {
            return Ok(None);
        };
        let rows = rows.as_object().ok_or(
            "the server's tools don't match this version of Lyceum: the rows aren't a table",
        )?;
        let mut out = Self::default();
        for (name, k) in rows {
            let text = |f: &str| {
                k.get(f)
                    .and_then(serde_json::Value::as_str)
                    .map(str::to_owned)
                    .ok_or_else(|| format!("the server's tools don't match this version of Lyceum: {name} has no {f}"))
            };
            let named = |f: &str| {
                k.get(f)
                    .and_then(serde_json::Value::as_object)
                    .into_iter()
                    .flat_map(serde_json::Map::keys)
                    .cloned()
            };
            let word = schema["kinds"][name.as_str()].as_str();
            let place = u8::try_from(out.kinds.len())
                .map_err(|_| "the server's tools have too many kinds of content")?;
            out.by_name.insert(name.clone(), place);
            out.kinds.push(Kind {
                name: name.clone(),
                word: word.map_or_else(|| name.replace('_', " "), str::to_owned),
                item: text("item")?,
                file: text("file")?,
                folds: named("maps").chain(named("tables")).collect(),
                keys: k
                    .get("key")
                    .and_then(serde_json::Value::as_array)
                    .into_iter()
                    .flatten()
                    .filter_map(serde_json::Value::as_str)
                    .map(str::to_owned)
                    .collect(),
                land: land_of(&text("file")?, k),
                described: k.clone(),
            });
        }
        out.reads = (out.kinds.iter())
            .map(|k| format!("{} {} {:?}\n", k.name, k.item, k.folds))
            .collect();
        out.meaning = Meaning::read(schema, &out.kinds);
        out.crafts = Crafts::read(schema, |kind| out.by_name.get(kind).copied());
        out.pages = Pages::read(&schema["spell_pages"]);
        let plain = schema.get("called").and_then(serde_json::Value::as_object);
        out.plain = (plain.into_iter().flatten())
            .filter_map(|(f, w)| Some((f.clone(), w.as_str()?.to_owned())))
            .collect();
        for (kind, all) in plain.into_iter().flatten() {
            let Some((kind, all)) = out.kind(kind).zip(all.as_object()) else {
                continue;
            };
            let all = all.iter();
            let all = all.filter_map(|(f, w)| Some((f.clone(), w.as_str()?.to_owned())));
            out.own.insert(kind, all.collect());
        }
        for (f, w) in &out.plain {
            out.short.entry(fold(w)).or_default().push(fold(f));
        }
        let about = schema.get("about").and_then(serde_json::Value::as_object);
        for (kind, all) in about.into_iter().flatten() {
            let all = all.as_object().into_iter().flatten();
            let own = all.filter_map(|(f, w)| Some((f.clone(), w.as_str()?.to_owned())));
            let own = own.filter(|(_, w)| !w.is_empty());
            out.about.insert(kind.clone(), own.collect());
        }
        let noted = schema.get("noted").and_then(serde_json::Value::as_array);
        out.noted = (noted.into_iter().flatten())
            .filter_map(|n| Some(n.as_str()?.to_owned()))
            .collect();
        out.called = out.vocabulary();
        out.sorts = out.types();
        Ok(Some(out))
    }

    /// The fields of [`Schema::sorts`]: the named things' own, not those of a table.
    fn types(&self) -> Vec<(u8, String, String)> {
        let kinds = (0..self.kinds.len()).filter_map(|k| u8::try_from(k).ok());
        let mut out = Vec::new();
        for kind in kinds.filter(|k| self.names_by(*k).is_some()) {
            let of = &self.kinds[usize::from(kind)].described;
            let fields = of.get("fields").and_then(Json::as_object);
            for (field, of) in fields.into_iter().flatten() {
                if let Some(Type::Name(of)) = Type::read(of) {
                    out.push((kind, field.clone(), of.to_owned()));
                }
            }
        }
        out
    }

    /// What a person may call each field a row can have: its whole name, and its last part.
    fn vocabulary(&self) -> HashMap<String, Vec<FieldOf>> {
        let mut out: HashMap<String, Vec<FieldOf>> = HashMap::new();
        let mut add = |kind: u8, name: String, table: bool| {
            let last = name.rsplit('.').next().unwrap_or(&name);
            let (whole, last) = (fold(&name), fold(last));
            let plain = self.plain_in(kind, &name).map(fold);
            // Where another field of the kind is called as this one is written, that one is meant.
            let taken = |w: &str| {
                let all = &self.kinds[usize::from(kind)].described["fields"];
                let mut others = self.short.get(w).into_iter().flatten();
                let is = |f: &String| {
                    let mut own = all.as_object().into_iter().flatten();
                    own.any(|(n, _)| *n != name && folds_to(n, f))
                };
                plain.is_some() && others.any(is)
            };
            let (hides, plain) = (taken(&whole), plain.filter(|w| *w != last));
            let field = FieldOf { kind, name, table };
            if last != whole {
                out.entry(last).or_default().push(field.clone());
            }
            if let Some(plain) = plain {
                out.entry(plain).or_default().push(field.clone());
            }
            if !hides {
                out.entry(whole).or_default().push(field);
            }
        };
        for (kind, k) in (0_u8..).zip(&self.kinds) {
            let all = |of: &str| {
                let all = k.described.get(of).and_then(serde_json::Value::as_object);
                all.into_iter().flatten()
            };
            for (name, _) in all("fields").chain(all("lists")) {
                add(kind, name.clone(), false);
            }
            for (map, m) in all("maps") {
                add(kind, map.clone(), true);
                let of = |f: &str| m.pointer(f).and_then(serde_json::Value::as_str);
                let keys = of("/key/property").and_then(|p| self.meaning.properties(p));
                let keys = keys.or_else(|| self.meaning.named(of("/key/name")?));
                for (_, name, _) in keys.into_iter().flat_map(Enum::iter) {
                    add(kind, format!("{map}.{name}"), false);
                }
            }
            for (table, t) in all("tables") {
                add(kind, table.clone(), true);
                for (name, _) in t.as_object().into_iter().flatten() {
                    add(kind, format!("{table}.{name}"), false);
                }
            }
        }
        out
    }

    /// The fields a person may mean by `said`, each with the way on into its value: `Weapon
    /// skill`, `int.WeaponSkill`, `create_list.shade`, `Heavy Weapons level`.
    #[must_use]
    pub fn fields_called(&self, said: &str) -> Vec<(&FieldOf, Vec<String>)> {
        let said = &*as_named(said);
        let of = |said: &str| self.called.get(&fold(said)).into_iter().flatten();
        let whole: Vec<_> = of(said).map(|f| (f, Vec::new())).collect();
        if !whole.is_empty() {
            return whole;
        }
        let cuts = said.rmatch_indices('.').map(|(i, _)| i);
        for cut in cuts {
            let rest: Vec<String> = said[cut + 1..].split('.').map(fold).collect();
            let found: Vec<_> = of(&said[..cut])
                .filter(|f| !f.table)
                .map(|f| {
                    let way = self.way(f.kind, &f.name, &rest);
                    (f, way.unwrap_or_else(|| rest.clone()))
                })
                .collect();
            if !found.is_empty() {
                return found;
            }
        }
        // A part named after its field, where the field has one called so.
        for (cut, _) in said.rmatch_indices(' ') {
            let rest = [fold(&said[cut + 1..])];
            let all = of(&said[..cut]).filter(|f| !f.table);
            let found: Vec<_> = all
                .filter_map(|f| Some((f, self.way(f.kind, &f.name, &rest)?)))
                .collect();
            if !found.is_empty() {
                return found;
            }
        }
        Vec::new()
    }

    /// Whether a row of the kind at `kind` can have a field whose whole name is `name`.
    #[must_use]
    pub fn can_have(&self, kind: u8, name: &str) -> bool {
        let Some(kind) = self.kinds.get(usize::from(kind)) else {
            return false;
        };
        let (first, rest) = name
            .split_once('.')
            .map_or((name, None), |(a, b)| (a, Some(b)));
        let said = |of: &str| {
            let all = kind
                .described
                .get(of)
                .and_then(serde_json::Value::as_object);
            all.is_some_and(|m| m.contains_key(first))
        };
        if rest.is_some() {
            said("maps") || said("tables")
        } else {
            said("fields") || said("lists")
        }
    }

    /// The whole name of the field of the kind at `kind` a person calls `said`, one no row need
    /// have yet: by its whole name or by its words.
    #[must_use]
    pub fn field_of(&self, kind: u8, said: &str) -> Option<String> {
        if self.can_have(kind, said) {
            return Some(said.to_owned());
        }
        let found = self.fields_called(said);
        let own = |f: &&(&FieldOf, Vec<String>)| f.0.kind == kind && !f.0.table && f.1.is_empty();
        found.iter().find(own).map(|f| f.0.name.clone())
    }

    /// Every field a row of the kind at `kind` can have, by their whole names: its own, its lists,
    /// and of each table whose keys are words one for each of them. A table of anything else (the
    /// spells of a spell book) is not among them.
    #[must_use]
    pub fn fields_of(&self, kind: u8) -> Vec<String> {
        let Some(k) = self.kinds.get(usize::from(kind)) else {
            return Vec::new();
        };
        let of = |of: &str| {
            let all = k.described.get(of).and_then(serde_json::Value::as_object);
            all.into_iter().flatten()
        };
        let mut out: Vec<String> = of("fields")
            .chain(of("lists"))
            .map(|f| f.0.clone())
            .collect();
        for (table, m) in of("maps") {
            let key = |by: &str| m.get("key")?.get(by)?.as_str();
            let words = (key("name").and_then(|n| self.meaning.named(n)))
                .or_else(|| self.meaning.properties(key("property")?));
            let all = words.into_iter().flat_map(Enum::iter);
            out.extend(all.map(|(_, name, _)| format!("{table}.{name}")));
        }
        for (table, parts) in of("tables") {
            let parts = parts.as_object().into_iter().flatten();
            out.extend(parts.map(|(name, _)| format!("{table}.{name}")));
        }
        out
    }

    /// What the value `path` leads to in the field `name` of the kind at `kind` is, `name` its
    /// whole name; `None` when the schema doesn't say.
    #[must_use]
    pub fn type_of(&self, kind: u8, name: &str, path: &[String]) -> Option<Type<'_>> {
        let of = &self.kinds.get(usize::from(kind))?.described;
        let whole = match name.split_once('.') {
            Some((table, key)) => {
                let map = of.get("maps").and_then(|m| m.get(table));
                // A map says what its values are, or what each has in it.
                let map = map.map(|m| m.get("value").unwrap_or(m));
                map.or_else(|| of.get("tables")?.get(table)?.get(key))
                    .and_then(Type::read)
            }
            None => {
                let field = of.get("fields").and_then(|f| f.get(name));
                let list = || {
                    let each = of.get("lists")?.get(name)?;
                    Some(Type::List(each, None))
                };
                field.and_then(Type::read).or_else(list)
            }
        };
        whole?.at(path)
    }

    /// The ways to every text there can be in what `path` leads to in the field `name` of the kind
    /// at `kind`, however deep its lists go; `path` itself, for a text.
    #[must_use]
    pub fn texts_in(&self, kind: u8, name: &str, path: &[String]) -> Vec<Vec<String>> {
        fn within(of: Type<'_>, way: &[String], out: &mut Vec<Vec<String>>) {
            match of {
                Type::Text => out.push(way.to_vec()),
                Type::Either(all) => {
                    let all = all.iter().filter_map(Type::read);
                    all.for_each(|of| within(of, way, out));
                }
                // The texts a list is of are its entries: there is no way into those.
                Type::List(..) => {
                    if let Some(each) = of.each().filter(|e| !matches!(e, Type::Text)) {
                        within(each, way, out);
                    }
                }
                _ => {
                    for (part, of) in of.parts() {
                        within(of, &[way, &[fold(part)]].concat(), out);
                    }
                }
            }
        }
        let mut out = Vec::new();
        if let Some(of) = self.type_of(kind, name, path) {
            within(of, path, &mut out);
        }
        out.sort_unstable();
        out.dedup();
        out
    }

    /// Whether the field `name` of things of `kind` is a list that is one value: as many numbers as
    /// it takes, each in its place, such as where something stands. Of another list each entry is
    /// one by itself.
    #[must_use]
    pub fn is_one(&self, kind: u8, name: &str) -> bool {
        matches!(self.type_of(kind, name, &[]), Some(Type::List(_, Some(_))))
    }

    /// Whether some row can have a field a person calls `said`.
    #[must_use]
    pub fn is_field(&self, said: &str) -> bool {
        !self.fields_called(said).is_empty()
    }

    /// Whether every field they may mean by `said` is a text.
    #[must_use]
    pub fn is_text(&self, said: &str) -> bool {
        let all = self.fields_called(said);
        let text = |(f, path): &(&FieldOf, Vec<String>)| {
            !f.table && matches!(self.type_of(f.kind, &f.name, path), Some(Type::Text))
        };
        !all.is_empty() && all.iter().all(text)
    }

    /// What a person calls the field they may mean by `said`: `Weapon Skill`.
    #[must_use]
    pub fn called(&self, said: &str) -> String {
        let all = self.fields_called(said);
        let word = |(f, path): &(&FieldOf, Vec<String>)| match path.last() {
            Some(part) => self.word(part),
            None => self.word_in(f.kind, &f.name),
        };
        let Some(first) = all.first().map(word) else {
            return said.to_owned();
        };
        // Where kinds call it otherwise it is what the person calls it.
        let own = |f: &(&FieldOf, Vec<String>)| self.own_word(f.0.kind, &f.0.name).is_some();
        if all.iter().any(own) && all.iter().any(|f| word(f) != first) {
            let same = all.iter().map(word).find(|w| fold(w) == fold(said));
            return same.unwrap_or_else(|| field_word(said));
        }
        first
    }

    /// What a person calls the field `name` of the kind at `kind`.
    #[must_use]
    pub fn word_in(&self, kind: u8, name: &str) -> String {
        match self.own_word(kind, name) {
            Some(own) => field_word(own),
            None => self.word(name),
        }
    }

    /// What a person calls the field `name` of things of `kinds`.
    #[must_use]
    pub fn word_among(&self, kinds: impl IntoIterator<Item = u8>, name: &str) -> String {
        let of = |k: &u8| self.can_have(*k, name);
        let mut all = (kinds.into_iter().filter(of)).map(|k| self.word_in(k, name));
        let first = all.next().filter(|first| all.all(|w| w == *first));
        first.unwrap_or_else(|| self.called(name))
    }

    /// What the field `name` of the kind at `kind` is called, where that is another word than for
    /// other kinds'.
    pub(crate) fn own_word(&self, kind: u8, name: &str) -> Option<&str> {
        self.own.get(&kind)?.get(name).map(String::as_str)
    }

    /// What the field `name` of the kind at `kind` is called, where its own name is short for that.
    fn plain_in(&self, kind: u8, name: &str) -> Option<&str> {
        self.own_word(kind, name).or_else(|| self.plain_of(name))
    }

    /// What a person calls the field `name`, by its last part: `Weapon Skill` of
    /// `int.WeaponSkill`, `Training` of a skill's `sac` where the world's schema says so.
    #[must_use]
    pub fn word(&self, name: &str) -> String {
        let last = name.rsplit('.').next().unwrap_or(name);
        let known = self.plain.get(name).or_else(|| self.plain.get(last));
        let known = known.or_else(|| {
            // As a question has it, folded.
            let mut all = self.plain.iter();
            all.find(|(f, _)| folds_to(f, last)).map(|(_, w)| w)
        });
        field_word(known.map_or(last, |w| w))
    }

    /// What the field `name` of the kind at `kind` is for, in a sentence or two, where the world's
    /// tools say.
    #[must_use]
    pub fn about(&self, kind: u8, name: &str) -> Option<&str> {
        let kind = self.kinds.get(usize::from(kind))?;
        self.about.get(&kind.name)?.get(name).map(String::as_str)
    }

    /// What a person calls the field `name`, where its own name is short for that.
    pub(crate) fn plain_of(&self, name: &str) -> Option<&str> {
        self.plain.get(name).map(String::as_str)
    }

    /// The way on into the value of the field `name` of the kind at `kind` a person means by the
    /// names `said`, as [`fold`] has them: each by its own name, or by what it is called. `None`
    /// when it has no such part.
    #[must_use]
    pub fn way(&self, kind: u8, name: &str, said: &[String]) -> Option<Vec<String>> {
        let mut out: Vec<String> = Vec::with_capacity(said.len());
        for part in said {
            let mut tries = std::iter::once(part).chain(self.short.get(part).into_iter().flatten());
            let is = |n: &&String| {
                let path = [&out[..], &[(*n).clone()]].concat();
                self.type_of(kind, name, &path).is_some()
            };
            let own = tries.find(is)?.clone();
            out.push(own);
        }
        Some(out)
    }

    /// The words the entries of the table `table` of the kind at `kind` go by; `None` where they
    /// go by anything else, or there is no such table.
    #[must_use]
    pub fn entries_of(&self, kind: u8, table: &str) -> Option<&Enum> {
        let map = (self.kinds.get(usize::from(kind))?.described).pointer("/maps")?;
        let key = map.get(table)?.get("key")?;
        let of = |f: &str| key.get(f).and_then(Json::as_str);
        let property = of("property").and_then(|p| self.meaning.properties(p));
        property.or_else(|| self.meaning.named(of("name")?))
    }

    /// The enums the values of the fields a person calls `said` may be of.
    #[must_use]
    pub fn values_called(&self, said: &str) -> Vec<&Enum> {
        let mut out: Vec<&Enum> = Vec::new();
        for (f, path) in self.fields_called(said) {
            for (place, e) in self.meaning.enums_of(f.kind, &f.name) {
                if !place.key && place.leads(&path) && !out.iter().any(|o| std::ptr::eq(*o, e)) {
                    out.push(e);
                }
            }
        }
        out
    }

    /// Whether the values of the field `name` of the kind at `kind` are words, one for each of them.
    #[must_use]
    pub fn is_worded(&self, kind: u8, name: &str) -> bool {
        let mut all = self.meaning.enums_of(kind, name);
        all.any(|(place, e)| !place.key && place.is_whole() && !e.flags)
    }

    /// Whether every value of every field a person calls `said` is one of an enum's.
    pub(crate) fn has_only_words(&self, said: &str) -> bool {
        let all = self.fields_called(said);
        !all.is_empty()
            && all.iter().all(|(f, path)| {
                let places = self.meaning.places(f.kind, &f.name);
                let mut own = places.filter(|p| !p.key && p.leads(path)).peekable();
                own.peek().is_some() && own.all(|p| p.is_of_enums())
            })
    }

    /// The kind called `name`.
    #[must_use]
    pub fn kind(&self, name: &str) -> Option<u8> {
        self.by_name.get(name).copied()
    }

    /// The field the things of the kind at `kind` are numbered by, where a number is all that
    /// tells them apart.
    #[must_use]
    pub fn own_number(&self, kind: u8) -> Option<&str> {
        let [key] = &self.kinds.get(usize::from(kind))?.keys[..] else {
            return None;
        };
        let of = self.type_of(kind, key, &[]);
        matches!(of, Some(Type::Whole | Type::Hex)).then_some(key.as_str())
    }

    /// The kind a person calls `said`: by its name, of one or of many, or by the word its things'
    /// own names begin with.
    #[must_use]
    pub fn kind_said(&self, said: &str) -> Option<u8> {
        let same = |a: &str| fold(a) == fold(said) || fold(a) == fold(said.trim_end_matches('s'));
        let first = |k: &Kind| k.item.split(' ').next().is_some_and(same);
        let word = |k: &Kind| same(&k.word) || fold(&many(&k.word)) == fold(said);
        let at = |is: &dyn Fn(&Kind) -> bool| self.kinds.iter().position(is);
        let at = at(&|k| same(&k.name))
            .or_else(|| at(&word))
            .or_else(|| at(&first))?;
        u8::try_from(at).ok()
    }

    /// The kind called `name`, whole.
    #[must_use]
    pub fn named(&self, name: &str) -> Option<&Kind> {
        self.kind(name).map(|k| &self.kinds[usize::from(k)])
    }

    /// What the schema says of the kind called `name`: nothing of one it doesn't know.
    #[must_use]
    pub fn described(&self, name: &str) -> &serde_json::Value {
        self.named(name)
            .map_or(&serde_json::Value::Null, |k| &k.described)
    }

    /// The field that names a thing of `kind` to a person: its name in the game, or its own.
    #[must_use]
    pub fn names_by(&self, kind: u8) -> Option<&'static str> {
        let k = &self.kinds.get(usize::from(kind))?.described;
        if k.pointer("/maps/string").is_some() {
            return Some("string.Name");
        }
        (k.pointer("/fields/name")?.as_str() == Some("text")).then_some("name")
    }

    /// The types called `word` of things that have names of their own: of which kind, the field
    /// that says it, the words of that field's values, and the value.
    pub fn sorts<'a>(
        &'a self,
        word: &'a str,
    ) -> impl Iterator<Item = (u8, &'a str, &'a Enum, i64)> + 'a {
        // What is written like a number is one.
        let all = self.sorts.iter().filter(|_| number(word).is_none());
        all.filter_map(|(kind, field, of)| {
            let of = self.meaning.named(of)?;
            Some((*kind, field.as_str(), of, of.value(word)?))
        })
    }

    /// For a kind whose things are each one of another kind's (a placement is one of its class):
    /// the field that says which, and that kind's name.
    #[must_use]
    pub fn one_of(&self, kind: u8) -> Option<(&'static str, &str)> {
        const CLASS: &str = "class";
        let k = self.kinds.get(usize::from(kind))?;
        k.described.pointer("/fields/class")?;
        let whole = self.kinds.iter().find(|k| k.keys == [CLASS])?;
        (whole.name != k.name).then_some((CLASS, whole.name.as_str()))
    }

    /// Whether the values of the field `name` of `kind` are amounts: numbers that are no words, no
    /// numbers of things and no addresses.
    #[must_use]
    pub fn is_amount(&self, kind: u8, name: &str) -> bool {
        let mut says = self.meaning.places(kind, name);
        matches!(
            self.type_of(kind, name, &[]),
            Some(Type::Whole | Type::Real)
        ) && !says.any(|p| !p.key && p.is_whole())
    }

    /// The kind whose things others are one of ([`Schema::one_of`]).
    #[must_use]
    pub fn classes(&self) -> Option<u8> {
        let i = self.kinds.iter().position(|k| k.keys == ["class"])?;
        u8::try_from(i).ok()
    }

    /// Whether the field `name` of `kind` says only when its row was last written, which is
    /// nothing about the thing.
    #[must_use]
    pub fn is_stamp(&self, kind: u8, name: &str) -> bool {
        self.kinds
            .get(usize::from(kind))
            .and_then(|k| k.described.get("fields")?.get(name)?.as_str())
            == Some("time")
    }

    /// Whether the part `name` of a table is what the game notes there for itself: nobody who
    /// reads the table looks for it.
    #[must_use]
    pub fn is_noted(&self, name: &str) -> bool {
        self.noted.contains(name)
    }

    /// What tells this vocabulary from any under which the same rows would read otherwise: the
    /// kinds in their order, what a row of each is of, and the tables that fold key by key. What
    /// fields mean and are called isn't kept with the rows.
    pub(crate) fn reads(&self) -> &str {
        &self.reads
    }

    /// The item a row of `kind` sets.
    ///
    /// # Errors
    /// A row that names no item.
    pub fn name(&self, kind: u8, row: &toml::Table) -> Result<String, String> {
        records::item_from(&self.kinds[usize::from(kind)].item, row)
    }

    /// The field a row of `kind` says its landblock with, and how far down the number it is, for a
    /// kind that stands somewhere.
    #[must_use]
    pub fn land(&self, kind: u8) -> Option<(&str, u32)> {
        match self.kinds.get(usize::from(kind))?.land.as_ref()? {
            Land::Cell(f) => Some((f, 16)),
            Land::Block(f) => Some((f, 0)),
        }
    }

    /// The fields a row of `kind` says with where it stands and as what: its cell, its place in
    /// the meters of the cell's landblock, and the class it is one of. `None` for a kind that
    /// stands nowhere.
    #[must_use]
    pub fn stands(&self, kind: u8) -> Option<[&str; 3]> {
        let s = self.meaning.kind(kind)?.stands.as_ref()?;
        Some([&s.cell, &s.at, &s.what])
    }

    /// What the thing of `kind` with the number `number` is called: `weenie 273`. `None` for a
    /// kind whose things aren't named by one number.
    #[must_use]
    pub fn numbered(&self, kind: u8, number: i64) -> Option<String> {
        let [key] = &self.kinds.get(usize::from(kind))?.keys[..] else {
            return None;
        };
        let row = toml::Table::from_iter([(key.clone(), toml::Value::Integer(number))]);
        self.name(kind, &row).ok()
    }

    /// The landblock a row of `kind` stands in, when it says.
    pub(crate) fn landblock(&self, kind: u8, row: &toml::Table) -> Option<u16> {
        let int = |f: &str| row.get(f).and_then(toml::Value::as_integer);
        match self.kinds[usize::from(kind)].land.as_ref()? {
            Land::Cell(f) => u16::try_from(int(f)? >> 16 & 0xFFFF).ok(),
            Land::Block(f) => u16::try_from(int(f)? & 0xFFFF).ok(),
        }
    }
}

/// Where a kind's rows say the landblock they stand in: its file is named by the landblock of one
/// of its fields, or a field is said to be one.
fn land_of(file: &str, kind: &serde_json::Value) -> Option<Land> {
    if let Some((field, _)) = file
        .strip_prefix("landblock/{")
        .and_then(|r| r.split_once(">>"))
    {
        return Some(Land::Cell(field.trim().to_owned()));
    }
    kind.get("fields")?
        .as_object()?
        .iter()
        .find(|(_, t)| t.as_str() == Some("block"))
        .map(|(f, _)| Land::Block(f.clone()))
}

impl RowKinds for Schema {
    fn item(&self, kind: &str, row: &toml::Table) -> Result<Item, String> {
        let k = self
            .kind(kind)
            .ok_or_else(|| format!("there's no kind of row called {kind}"))?;
        let item = Item::new(self.name(k, row)?);
        Ok(match self.landblock(k, row) {
            Some(lb) => item.in_landblock(lb),
            None => item,
        })
    }

    fn is_map(&self, kind: &str, field: &str) -> bool {
        self.kind(kind)
            .is_some_and(|k| self.kinds[usize::from(k)].folds.contains(field))
    }

    fn removal(&self, text: &str) -> Result<String, String> {
        // The kind whose pattern starts with the text's first word, then any.
        let word = text.split_whitespace().next().unwrap_or_default();
        let first = |k: &&Kind| k.item.split_whitespace().next() == Some(word);
        self.kinds
            .iter()
            .filter(first)
            .chain(self.kinds.iter().filter(|k| !first(k)))
            .find_map(|k| records::item_in_form(&k.item, text))
            .ok_or_else(|| format!("{text:?} isn't a valid item name"))
    }
}
