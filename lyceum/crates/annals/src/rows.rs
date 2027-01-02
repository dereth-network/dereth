//! An item's row in the layer being edited: what the layer writes so that the world at that layer
//! holds the item as wanted, over the world below it.
//!
//! The fold sees a row as its fields ([`fields`]): each key of a map or a table a field of its own
//! (`int.Level`), every other value whole. A layer's row of an item names the item's key, sets the
//! fields whose value differs from the world below, and unsets (`remove_fields`) those below that
//! the item no longer has ([`delta`]); a field set back to the value below is no longer the
//! layer's. Read back, the layer's row over the world below is the item ([`over`]).
//!
//! The row is written into its pack file as TOML ([`write_row`]): the other rows, the row's own
//! lines that stay the same and every comment are kept, and a field the server writes in
//! hexadecimal is written so. A layer takes an item away with a `[[remove]]` row
//! ([`write_removal`]).

use std::collections::{BTreeMap, BTreeSet, HashMap};

use serde_json::Value as J;
use toml::Value as T;

use dereth_pack::records::{item_from, RowKinds};

use crate::schema::Schema;

/// The grammar's own fields of a row, which are no field of the item.
const OWN: [&str; 2] = ["prov", "remove_fields"];

/// Row `row`'s fields as the fold sees them: a map's or a table's keys each a field
/// (`int.Level`), the rest whole; but `prov` and `remove_fields`.
#[must_use]
pub fn fields(schema: &Schema, kind: &str, row: &toml::Table) -> BTreeMap<String, T> {
    let mut out = BTreeMap::new();
    for (k, v) in row {
        if OWN.contains(&k.as_str()) {
            continue;
        }
        match v {
            T::Table(t) if schema.is_map(kind, k) => {
                for (key, v) in t {
                    out.insert(format!("{k}.{key}"), v.clone());
                }
            }
            v => {
                out.insert(k.clone(), v.clone());
            }
        }
    }
    out
}

/// Fields gathered back into a row: `int.Level` is `Level` of `int`.
#[must_use]
pub fn row_of(schema: &Schema, kind: &str, fields: &BTreeMap<String, T>) -> toml::Table {
    let mut row = toml::Table::new();
    for (name, v) in fields {
        match name.split_once('.') {
            Some((map, key)) if schema.is_map(kind, map) => {
                if let T::Table(t) = row
                    .entry(map)
                    .or_insert_with(|| T::Table(toml::Table::new()))
                {
                    t.insert(key.to_owned(), v.clone());
                }
            }
            _ => {
                row.insert(name.clone(), v.clone());
            }
        }
    }
    row
}

/// The key fields of `kind`, which name its item.
fn keys<'a>(schema: &'a Schema, kind: &str) -> &'a [String] {
    schema.named(kind).map_or(&[], |k| &k.keys)
}

/// The row a layer writes for the world at it to hold `wanted`, over `below` (the item in the
/// world below; `None`, an item new in the layer): the item's key, the cell it stands in
/// ([`Kind::cell`](crate::schema::Kind::cell)), the fields that differ, and in `remove_fields` those
/// below that `wanted` lacks. `None` when it would change nothing.
#[must_use]
pub fn delta(
    schema: &Schema,
    kind: &str,
    below: Option<&toml::Table>,
    wanted: &toml::Table,
) -> Option<toml::Table> {
    let want = fields(schema, kind, wanted);
    let was = below.map(|b| fields(schema, kind, b)).unwrap_or_default();
    let keys = keys(schema, kind);
    let mut set: BTreeMap<String, T> = want
        .iter()
        .filter(|(k, v)| was.get(*k) != Some(*v))
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect();
    let unset: Vec<T> = was
        .keys()
        .filter(|k| !want.contains_key(*k))
        .map(|k| T::String(k.clone()))
        .collect();
    if set.is_empty() && unset.is_empty() && below.is_some() {
        return None;
    }
    let cell = schema.named(kind).and_then(|k| k.cell());
    for k in keys.iter().map(String::as_str).chain(cell) {
        if let Some(v) = want.get(k) {
            set.insert(k.to_owned(), v.clone());
        }
    }
    // The key first, as a row is written.
    let mut row = toml::Table::new();
    let body = row_of(schema, kind, &set);
    for k in keys {
        if let Some(v) = body.get(k) {
            row.insert(k.clone(), v.clone());
        }
    }
    for (k, v) in body {
        row.entry(k).or_insert(v);
    }
    if !unset.is_empty() {
        row.insert("remove_fields".into(), T::Array(unset));
    }
    Some(row)
}

/// The item as the world holds it with a layer's row `layer` over `below`: the fields it sets
/// replace those below, and those it unsets are gone.
#[must_use]
pub fn over(
    schema: &Schema,
    kind: &str,
    below: Option<&toml::Table>,
    layer: &toml::Table,
) -> toml::Table {
    let mut f = below.map(|b| fields(schema, kind, b)).unwrap_or_default();
    if let Some(T::Array(gone)) = layer.get("remove_fields") {
        for g in gone.iter().filter_map(T::as_str) {
            f.remove(g);
        }
    }
    f.extend(fields(schema, kind, layer));
    row_of(schema, kind, &f)
}

/// The rows of `kind` in pack file `text` and the place of the one setting `item`.
fn find(
    schema: &Schema,
    kind: &str,
    text: &str,
    item: &str,
) -> Result<(toml::Table, Option<usize>), String> {
    let all: toml::Table = toml::from_str(text).map_err(|e| e.to_string())?;
    let at = all.get(kind).and_then(T::as_array).and_then(|rows| {
        rows.iter().position(|r| {
            r.as_table()
                .and_then(|r| schema.item(kind, r).ok())
                .is_some_and(|i| i.name == item)
        })
    });
    Ok((all, at))
}

/// Item `item`'s `[[kind]]` row in pack file `text`, when it has one.
///
/// # Errors
/// Text that isn't TOML.
pub fn row_in(
    schema: &Schema,
    kind: &str,
    text: &str,
    item: &str,
) -> Result<Option<toml::Table>, String> {
    let (all, at) = find(schema, kind, text, item)?;
    Ok(at.and_then(|i| all[kind].as_array()?.get(i)?.as_table().cloned()))
}

/// Pack file `text` (`None`, no file yet) with item `item`'s `[[kind]]` row made `row`, or taken
/// away (`None`): the other rows, the lines of the row that stay the same, and every comment kept.
/// `None` when the file is left with nothing in it.
///
/// # Errors
/// Text that isn't TOML.
pub fn write_row(
    schema: &Schema,
    kind: &str,
    text: Option<&str>,
    item: &str,
    row: Option<&toml::Table>,
) -> Result<Option<String>, String> {
    let mut rows = Rows::read(schema, text)?;
    rows.set(kind, item, row)?;
    Ok(rows.text())
}

/// Pack file `text` with item `item` taken away by its `[[remove]]` rows (`gone`), or no longer
/// (`!gone`). `None` when the file is left with nothing in it.
///
/// # Errors
/// Text that isn't TOML.
pub fn write_removal(text: Option<&str>, item: &str, gone: bool) -> Result<Option<String>, String> {
    let schema = Schema::default();
    let mut rows = Rows::read(&schema, text)?;
    rows.removal(item, gone, None);
    Ok(rows.text())
}

/// A pack file being changed, each row found by the item it sets: many changes of one file cost
/// one reading and one writing of it.
#[derive(Clone, Debug)]
pub struct Rows<'a> {
    schema: &'a Schema,
    doc: toml_edit::DocumentMut,
    /// The rows as they were read, by kind.
    read: toml::Table,
    /// Where the row that sets each item is: its kind, and its place among the kind's rows.
    at: HashMap<String, (String, usize)>,
    /// How many rows of each kind there are, the ones taken away with them.
    len: HashMap<String, usize>,
    /// The rows taken away, by kind.
    gone: BTreeMap<String, BTreeSet<usize>>,
    /// The items the file takes away, as it was read.
    removed: BTreeSet<String>,
    /// Those it does no longer, and those it does now, in runs with one source each.
    back: BTreeSet<String>,
    taken: Vec<(Option<T>, Vec<String>)>,
}

impl<'a> Rows<'a> {
    /// The rows of a pack file whose text is `text` (`None`, no file yet).
    ///
    /// # Errors
    /// Text that isn't TOML.
    pub fn read(schema: &'a Schema, text: Option<&str>) -> Result<Self, String> {
        let text = text.unwrap_or_default();
        let read: toml::Table = toml::from_str(text).map_err(|e| e.to_string())?;
        let mut out = Self {
            schema,
            doc: text.parse().map_err(|e| format!("{e}"))?,
            read,
            at: HashMap::new(),
            len: HashMap::new(),
            gone: BTreeMap::new(),
            removed: BTreeSet::new(),
            back: BTreeSet::new(),
            taken: Vec::new(),
        };
        for (kind, rows) in &out.read {
            let rows = rows.as_array().map(Vec::as_slice).unwrap_or_default();
            if kind == "remove" {
                for r in rows.iter().filter_map(T::as_table) {
                    let many = r.get("items").and_then(T::as_array).into_iter().flatten();
                    out.removed.extend(
                        many.chain(r.get("item"))
                            .filter_map(|i| i.as_str().map(str::to_owned)),
                    );
                }
                continue;
            }
            out.len.insert(kind.clone(), rows.len());
            for (n, r) in rows.iter().enumerate() {
                if let Some(item) = r.as_table().and_then(|r| schema.item(kind, r).ok()) {
                    // Of two rows that set one item, the first stands.
                    out.at.entry(item.name).or_insert((kind.clone(), n));
                }
            }
        }
        Ok(out)
    }

    /// The vocabulary the file is read in.
    #[must_use]
    pub fn schema(&self) -> &'a Schema {
        self.schema
    }

    /// The row that sets `item`, as the file was read.
    #[must_use]
    pub fn row(&self, item: &str) -> Option<&toml::Table> {
        let (kind, n) = self.at.get(item)?;
        self.read.get(kind)?.as_array()?.get(*n)?.as_table()
    }

    /// Whether the file, as it was read, takes `item` away.
    #[must_use]
    pub fn removes(&self, item: &str) -> bool {
        self.removed.contains(item)
    }

    /// Make the row of `kind` that sets `item` `row`, or (`None`) take it away: what of it stays the
    /// same is left as it is written, and so is its `prov` when `row` says none.
    ///
    /// # Errors
    /// A file whose `kind` isn't a list of rows.
    pub fn set(&mut self, kind: &str, item: &str, row: Option<&toml::Table>) -> Result<(), String> {
        let at = self.at.get(item).filter(|(k, _)| k == kind).map(|a| a.1);
        let described = self.schema.described(kind);
        match (at, row) {
            (Some(i), Some(row)) => {
                let t = rows_of(&mut self.doc, kind)?.get_mut(i);
                let t =
                    t.ok_or_else(|| format!("the row of {item} has moved since it was read"))?;
                update_row(t, row, described);
            }
            (None, Some(row)) => {
                rows_of(&mut self.doc, kind)?.push(new_row(row, described));
                let len = self.len.entry(kind.to_owned()).or_default();
                self.at.insert(item.to_owned(), (kind.to_owned(), *len));
                *len += 1;
            }
            (Some(i), None) => {
                rows_of(&mut self.doc, kind)?;
                self.gone.entry(kind.to_owned()).or_default().insert(i);
                self.at.remove(item);
            }
            (None, None) => {}
        }
        Ok(())
    }

    /// Make the file take `item` away (`gone`), `prov` where that comes from, or not.
    pub fn removal(&mut self, item: &str, gone: bool, prov: Option<&T>) {
        if !gone {
            self.back.insert(item.to_owned());
            for (_, items) in &mut self.taken {
                items.retain(|i| i != item);
            }
            return;
        }
        self.back.remove(item);
        if self.removed.contains(item) || self.taken.iter().any(|t| t.1.iter().any(|i| i == item)) {
            return;
        }
        // Items taken away for one reason are one row; without one, each is its own.
        match self
            .taken
            .iter_mut()
            .find(|(p, _)| p.is_some() && p.as_ref() == prov)
        {
            Some((_, items)) => items.push(item.to_owned()),
            None => self.taken.push((prov.cloned(), vec![item.to_owned()])),
        }
    }

    /// The file's text with its changes; `None` when it is left with nothing in it.
    #[must_use]
    pub fn text(mut self) -> Option<String> {
        for (kind, gone) in &self.gone {
            if let Some(a) = self.doc[kind].as_array_of_tables_mut() {
                let mut at = 0..;
                a.retain(|_| at.next().is_none_or(|i| !gone.contains(&i)));
                if a.is_empty() {
                    self.doc.remove(kind);
                }
            }
        }
        if self.back.iter().any(|i| self.removed.contains(i)) {
            take_back(&mut self.doc, &self.back);
        }
        for (prov, items) in self.taken.iter().filter(|t| !t.1.is_empty()) {
            if let Ok(a) = rows_of(&mut self.doc, "remove") {
                a.push(removal_row(items, prov.as_ref()));
            }
        }
        let out = self.doc.to_string();
        (!out.trim().is_empty()).then_some(out)
    }
}

/// The rows of `kind` in `doc`, none when it has none yet. Ones written as a list in line are
/// written as rows from here on: only so can one be changed without the others.
fn rows_of<'a>(
    doc: &'a mut toml_edit::DocumentMut,
    kind: &str,
) -> Result<&'a mut toml_edit::ArrayOfTables, String> {
    let rows = &mut doc[kind];
    if rows.is_none() {
        *rows = toml_edit::Item::ArrayOfTables(<_>::default());
    }
    if rows.is_value() {
        match std::mem::take(rows).into_array_of_tables() {
            Ok(all) => *rows = toml_edit::Item::ArrayOfTables(all),
            Err(was) => *rows = was,
        }
    }
    rows.as_array_of_tables_mut()
        .ok_or_else(|| format!("{kind} isn't a list of rows"))
}

/// A `[[remove]]` row that takes `items` away.
fn removal_row(items: &[String], prov: Option<&T>) -> toml_edit::Table {
    let mut t = toml_edit::Table::new();
    if let [one] = items {
        t["item"] = toml_edit::value(one.as_str());
    } else {
        let mut list: toml_edit::Array = items.iter().map(String::as_str).collect();
        if items.len() > 4 {
            // One to a line, so a change of the list is a change of its own lines.
            for v in list.iter_mut() {
                v.decor_mut().set_prefix("\n  ");
            }
            list.set_trailing("\n");
            list.set_trailing_comma(true);
        }
        t["items"] = toml_edit::value(list);
    }
    if let Some(p) = prov {
        t["prov"] = toml_edit::Item::Value(value_of(p, None));
    }
    t
}

/// The `[[remove]]` rows of `doc` without the items `back`.
fn take_back(doc: &mut toml_edit::DocumentMut, back: &BTreeSet<String>) {
    let named = |v: Option<&str>| v.is_some_and(|i| back.contains(i));
    let Ok(a) = rows_of(doc, "remove") else {
        return;
    };
    for t in a.iter_mut() {
        if named(t.get("item").and_then(toml_edit::Item::as_str)) {
            t.remove("item");
        }
        if let Some(items) = t.get_mut("items").and_then(toml_edit::Item::as_array_mut) {
            items.retain(|v| !named(v.as_str()));
        }
    }
    a.retain(|t| {
        t.get("item").is_some()
            || t.get("items")
                .and_then(toml_edit::Item::as_array)
                .is_some_and(|i| !i.is_empty())
    });
    if a.is_empty() {
        doc.remove("remove");
    }
}

/// A new pack file of `rows`, each its kind and row, in order: what [`write_row`] writes of them
/// one after another into no file, written at once.
#[must_use]
pub fn new_file(schema: &Schema, rows: &[(&str, &toml::Table)]) -> String {
    let mut doc = toml_edit::DocumentMut::new();
    for (kind, row) in rows {
        let described = schema.described(kind);
        if doc.get(kind).is_none() {
            doc[*kind] = toml_edit::Item::ArrayOfTables(toml_edit::ArrayOfTables::new());
        }
        if let Some(a) = doc[*kind].as_array_of_tables_mut() {
            a.push(new_row(row, described));
        }
    }
    doc.to_string()
}

/// A new pack file taking `items` away, a `[[remove]]` row each, in order: what
/// [`write_removal`] writes of them one after another into no file, written at once.
#[must_use]
pub fn removals_file(items: &[&str]) -> String {
    let mut doc = toml_edit::DocumentMut::new();
    let mut a = toml_edit::ArrayOfTables::new();
    for item in items {
        let mut t = toml_edit::Table::new();
        t["item"] = toml_edit::value(*item);
        a.push(t);
    }
    if !a.is_empty() {
        doc["remove"] = toml_edit::Item::ArrayOfTables(a);
    }
    doc.to_string()
}

// ---- writing TOML ------------------------------------------------------------------------------

/// A value written as TOML, a number the server writes in hexadecimal in it, as wide as the server
/// writes it (`ty` is `"hex"`: eight digits; `"block"`, a landblock: four); of a type that is one of
/// several (`either`), as the one of its shape.
fn value_of(v: &T, ty: Option<&J>) -> toml_edit::Value {
    if let Some(alts) = ty.and_then(|t| t.get("either")).and_then(J::as_array) {
        let shape = alts.iter().find(|a| match v {
            T::Table(_) => a.get("fields").is_some(),
            T::Array(_) => a.get("list").is_some(),
            _ => a.is_string(),
        });
        return value_of(v, shape);
    }
    match v {
        T::Integer(n) if matches!(ty.and_then(J::as_str), Some("hex" | "block")) && *n >= 0 => {
            let block = ty.and_then(J::as_str) == Some("block");
            let text = match u32::try_from(*n) {
                Ok(u) if block && u <= 0xFFFF => format!("0x{u:04X}"),
                Ok(u) => format!("0x{u:08X}"),
                Err(_) => format!("0x{n:X}"),
            };
            text.parse().unwrap_or_else(|_| toml_edit::Value::from(*n))
        }
        T::Integer(n) => toml_edit::Value::from(*n),
        T::Float(f) => toml_edit::Value::from(*f),
        T::Boolean(b) => toml_edit::Value::from(*b),
        T::String(s) => toml_edit::Value::from(s.as_str()),
        T::Datetime(d) => d
            .to_string()
            .parse()
            .unwrap_or_else(|_| toml_edit::Value::from(d.to_string())),
        T::Array(a) => {
            let each = ty.and_then(|t| t.get("list"));
            toml_edit::Value::Array(a.iter().map(|v| value_of(v, each)).collect())
        }
        T::Table(t) => {
            let fields = ty.and_then(|t| t.get("fields"));
            let mut it = toml_edit::InlineTable::new();
            for (k, v) in t {
                it.insert(k, value_of(v, fields.and_then(|f| f.get(k))));
            }
            toml_edit::Value::InlineTable(it)
        }
    }
}

/// What a row's field `k` is, as its kind (or a list's entry) is `described`: a field's type, a
/// map's, a table's or a list's description.
enum Part<'a> {
    Field(Option<&'a J>),
    Map(&'a J),
    Table(&'a J),
    List(&'a J),
}

fn part<'a>(described: &'a J, k: &str) -> Part<'a> {
    if let Some(m) = described.get("maps").and_then(|m| m.get(k)) {
        Part::Map(m)
    } else if let Some(t) = described.get("tables").and_then(|t| t.get(k)) {
        Part::Table(t)
    } else if let Some(l) = described.get("lists").and_then(|l| l.get(k)) {
        Part::List(l)
    } else {
        Part::Field(described.get("fields").and_then(|f| f.get(k)))
    }
}

/// A field `k` of a row (or a list's entry) as written, as its kind is `described`.
fn item_of(described: &J, k: &str, v: &T) -> toml_edit::Item {
    match (part(described, k), v) {
        (Part::Map(m), T::Table(t)) => {
            let mut out = toml_edit::Table::new();
            for (key, v) in t {
                out.insert(key, toml_edit::Item::Value(value_of(v, m.get("value"))));
            }
            toml_edit::Item::Table(out)
        }
        (Part::Table(fields), T::Table(t)) => {
            let mut out = toml_edit::Table::new();
            for (key, v) in t {
                out.insert(key, toml_edit::Item::Value(value_of(v, fields.get(key))));
            }
            toml_edit::Item::Table(out)
        }
        // An empty list of rows would be written as nothing: it is written as an empty list.
        (Part::List(l), T::Array(a)) if !a.is_empty() && a.iter().all(T::is_table) => {
            let mut out = toml_edit::ArrayOfTables::new();
            for e in a.iter().filter_map(T::as_table) {
                out.push(new_row(e, l));
            }
            toml_edit::Item::ArrayOfTables(out)
        }
        (Part::Field(ty), v) => toml_edit::Item::Value(value_of(v, ty)),
        (_, v) => toml_edit::Item::Value(value_of(v, None)),
    }
}

/// A new row (or a list's entry) written from `row`, as its kind is `described`.
fn new_row(row: &toml::Table, described: &J) -> toml_edit::Table {
    let mut t = toml_edit::Table::new();
    for (k, v) in row {
        t.insert(k, item_of(described, k, v));
    }
    t
}

/// What a written item holds, read back as a value.
fn read_back(item: &toml_edit::Item) -> Option<T> {
    let text = match item {
        toml_edit::Item::Value(v) => format!("v = {v}"),
        toml_edit::Item::Table(t) => {
            let mut d = toml_edit::DocumentMut::new();
            d["v"] = toml_edit::Item::Table(t.clone());
            d.to_string()
        }
        toml_edit::Item::ArrayOfTables(a) => {
            let mut d = toml_edit::DocumentMut::new();
            d["v"] = toml_edit::Item::ArrayOfTables(a.clone());
            d.to_string()
        }
        toml_edit::Item::None => return None,
    };
    toml::from_str::<toml::Table>(&text).ok()?.remove("v")
}

/// Written row `t` made `row`: a field that stays the same is left as written, a map's or a
/// table's keys each so, and its `prov` kept.
fn update_row(t: &mut toml_edit::Table, row: &toml::Table, described: &J) {
    let gone: Vec<String> = t
        .iter()
        .map(|(k, _)| k.to_owned())
        .filter(|k| k != "prov" && !row.contains_key(k))
        .collect();
    for k in gone {
        t.remove(&k);
    }
    for (k, v) in row {
        if t.get(k).and_then(read_back).as_ref() == Some(v) {
            continue;
        }
        let keyed = matches!(part(described, k), Part::Map(_) | Part::Table(_));
        match (t.get_mut(k), v) {
            (Some(toml_edit::Item::Table(old)), T::Table(new)) if keyed => {
                let ty = match part(described, k) {
                    Part::Map(m) => m.get("value"),
                    _ => None,
                };
                let gone: Vec<String> = old
                    .iter()
                    .map(|(k, _)| k.to_owned())
                    .filter(|k| !new.contains_key(k))
                    .collect();
                for g in gone {
                    old.remove(&g);
                }
                for (key, v) in new {
                    if old.get(key).and_then(read_back).as_ref() == Some(v) {
                        continue;
                    }
                    let vt = match part(described, k) {
                        Part::Table(f) => f.get(key),
                        _ => ty,
                    };
                    old.insert(key, toml_edit::Item::Value(value_of(v, vt)));
                }
            }
            _ => {
                t.insert(k, item_of(described, k, v));
            }
        }
    }
}

/// The file a new row of `kind` goes in, by its kind's file rule. It is one of its pack's: what a
/// row says may name a file, and never a way out of the pack's folder.
///
/// # Errors
/// A kind the schema doesn't know, or a row its rule can't name.
pub fn file_of(schema: &Schema, kind: &str, row: &toml::Table) -> Result<String, String> {
    let k = schema
        .named(kind)
        .ok_or_else(|| format!("there's no kind of row called {kind}"))?;
    let file = item_from(&k.file, row)?;
    match file.split('/').all(is_plain_name) {
        true => Ok(file),
        false => Err(format!("{file:?} isn't a valid file name")),
    }
}

/// Whether `name` is a file's or a folder's own name on every system, and leads nowhere else.
#[must_use]
pub fn is_plain_name(name: &str) -> bool {
    /// What Windows takes for a device, whatever ending it has.
    const DEVICES: [&str; 6] = ["con", "prn", "aux", "nul", "conin$", "conout$"];
    let stem = name.split('.').next().unwrap_or("").trim_end();
    let stem = stem.to_ascii_lowercase();
    let numbered = |of: &str| {
        let n = stem.strip_prefix(of);
        n.is_some_and(|n| n.chars().count() == 1 && !n.starts_with('0'))
    };
    let odd = |c: char| c.is_control() || r#"/\:*?"<>|"#.contains(c);
    !name.is_empty()
        && !name.ends_with(['.', ' '])
        && !name.contains(odd)
        && !DEVICES.contains(&stem.as_str())
        && !numbered("com")
        && !numbered("lpt")
}
