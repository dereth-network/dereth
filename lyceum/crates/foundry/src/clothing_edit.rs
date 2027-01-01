//! A pack's own clothing ([`crate::clothing`]) changed in its records file, a row at a time: a
//! table started as a copy of another, a color scheme dyed, a part of a body given another model.
//! The file's other rows, and its comments, are kept.
//!
//! A dyed scheme is written as rows a person could have written: a palette set for each one the
//! scheme it starts as colors with, tinted, and the scheme that names them. The sets are named
//! after the table and the scheme, and go when it is dyed again or left as it was.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use toml_edit::{Array, ArrayOfTables, DocumentMut, InlineTable, Item, Table, Value};

/// The file of a pack's `records/` its clothing is written in.
pub const FILE: &str = "clothing.toml";

const CLOTHING: &str = "clothing";
const SET: &str = "palette-set";

/// How a scheme's colors are changed: a tint every color takes the hue of, `0xRRGGBB`, and what
/// its brightness is multiplied by.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Dye {
    pub tint: Option<u32>,
    pub brightness: f32,
}

/// The colors a dyed scheme starts as: those of scheme `like` of the table it is a copy of, its
/// palette sets each with the ranges it gives.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Undyed {
    pub like: u32,
    pub sets: Vec<(u32, Vec<(u32, u32)>)>,
}

/// A record as a row names it.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Named {
    Id(u32),
    /// A pack's own, by its name.
    Symbol(String),
}

/// As a row says it.
impl fmt::Display for Named {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", value(self).decorated("", ""))
    }
}

/// What a row does to a part of a body.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PartChange {
    /// It is given this model, these textures laid in the place of others.
    Wears(Named, Vec<(Named, Named)>),
    /// The table leaves it as the body has it.
    Bare,
}

/// What the pack's rows say of one of its tables.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Said {
    /// The table it is a copy of.
    pub like: Option<u32>,
    /// The table whose color schemes it has, when it is a copy of none.
    pub dyes: Option<u32>,
    /// Its schemes the pack changes: how each is dyed (`None` for one changed by hand), and
    /// whether it is taken out. One that only has another icon isn't among them.
    pub schemes: BTreeMap<u32, (Option<Dye>, bool)>,
    /// The icons it gives its schemes; id 0 for none of their own.
    pub icons: BTreeMap<u32, Named>,
    /// The parts it changes, each a body and the part's number.
    pub parts: BTreeSet<(Named, u32)>,
}

fn parse(text: Option<&str>) -> Result<DocumentMut, String> {
    text.unwrap_or_default().parse().map_err(|e| format!("{e}"))
}

fn finish(doc: &DocumentMut) -> Option<String> {
    let out = doc.to_string();
    (!out.trim().is_empty()).then_some(out)
}

fn hex(id: u32) -> Value {
    format!("0x{id:08X}").parse().expect("a number")
}

fn value(n: &Named) -> Value {
    match n {
        Named::Id(id) => hex(*id),
        Named::Symbol(s) => s.as_str().into(),
    }
}

/// The record that `i` names.
fn name_in(i: &Item) -> Option<Named> {
    let id = || u32::try_from(i.as_integer()?).ok().map(Named::Id);
    i.as_str().map(|s| Named::Symbol(s.to_owned())).or_else(id)
}

fn list(values: impl IntoIterator<Item = Value>) -> Value {
    Value::Array(values.into_iter().collect::<Array>())
}

fn rows<'a>(of: &'a mut Table, kind: &str) -> Result<&'a mut ArrayOfTables, String> {
    of.entry(kind)
        .or_insert_with(|| Item::ArrayOfTables(ArrayOfTables::new()))
        .as_array_of_tables_mut()
        .ok_or_else(|| format!("{kind} is not a list of rows"))
}

fn position(all: &ArrayOfTables, key: &str, is: &dyn Fn(&Item) -> bool) -> Option<usize> {
    all.iter().position(|t| t.get(key).is_some_and(is))
}

fn named(want: &str) -> impl Fn(&Item) -> bool + '_ {
    move |i| i.as_str() == Some(want)
}

fn numbered(want: u32) -> impl Fn(&Item) -> bool {
    move |i| i.as_integer() == Some(i64::from(want))
}

/// The row of the pack's table `name`.
/// The body `want`, by its name or its number as the row says it.
fn is_body(want: &Named) -> impl Fn(&Item) -> bool + '_ {
    move |i| name_in(i).as_ref() == Some(want)
}

fn table<'a>(doc: &'a mut DocumentMut, name: &str) -> Result<&'a mut Table, String> {
    let all = rows(doc, CLOTHING)?;
    let at = position(all, "name", &named(name));
    at.and_then(|i| all.get_mut(i))
        .ok_or_else(|| format!("the pack has no clothing named {name}"))
}

/// Takes the list `kind` out of `of` when it is left with no rows.
fn drop_empty(of: &mut Table, kind: &str) {
    let empty = |i: &Item| match i {
        Item::ArrayOfTables(a) => a.is_empty(),
        Item::Value(Value::Array(a)) => a.is_empty(),
        _ => false,
    };
    if of.get(kind).is_some_and(empty) {
        of.remove(kind);
    }
}

/// `text` with a new table `name`, a copy of `like`.
///
/// # Errors
/// A name the file has, or a file that isn't TOML.
pub fn copy(text: Option<&str>, name: &str, like: u32) -> Result<Option<String>, String> {
    let mut doc = parse(text)?;
    let all = rows(&mut doc, CLOTHING)?;
    if position(all, "name", &named(name)).is_some() {
        return Err(format!("the pack has clothing named {name} already"));
    }
    let mut t = Table::new();
    t.insert("name", name.into());
    t.insert("like", Item::Value(hex(like)));
    all.push(t);
    Ok(finish(&doc))
}

/// `text` with a new table `name` that is a copy of none. It dresses the body `setup` in `parts`, each
/// with the model there.
///
/// # Errors
/// A name the file has, or a file that isn't TOML.
pub fn start(
    text: Option<&str>,
    name: &str,
    setup: &Named,
    parts: &[(u32, Named)],
) -> Result<Option<String>, String> {
    let mut doc = parse(text)?;
    let all = rows(&mut doc, CLOTHING)?;
    if position(all, "name", &named(name)).is_some() {
        return Err(format!("the pack has clothing named {name} already"));
    }
    let mut t = Table::new();
    t.insert("name", name.into());
    all.push(t);
    let mut out = finish(&doc);
    for (part, model) in parts {
        let own = PartChange::Wears(model.clone(), Vec::new());
        out = set_part(out.as_deref(), name, setup, *part, Some(&own))?;
    }
    Ok(out)
}

/// `text` with the color schemes of the table `from` for table `name`, which is a copy of none and
/// has none yet.
///
/// # Errors
/// No table of that name, one that has color schemes, or a file that isn't TOML.
pub fn take_colors(text: Option<&str>, name: &str, from: u32) -> Result<Option<String>, String> {
    let mut doc = parse(text)?;
    let t = table(&mut doc, name)?;
    let has = ["like", "replace", "dyes_like", "scheme"];
    if has.iter().any(|key| t.contains_key(key)) {
        return Err(format!("{name} has colors already"));
    }
    t.insert("dyes_like", Item::Value(hex(from)));
    Ok(finish(&doc))
}

/// `text` without table `name`, nor what its schemes were dyed with.
///
/// # Errors
/// No table of that name, or a file that isn't TOML.
pub fn delete(text: Option<&str>, name: &str) -> Result<Option<String>, String> {
    let mut doc = parse(text)?;
    let dyed: Vec<u32> = schemes(table(&mut doc, name)?);
    for s in dyed {
        undye(&mut doc, name, s)?;
    }
    let all = rows(&mut doc, CLOTHING)?;
    if let Some(i) = position(all, "name", &named(name)) {
        all.remove(i);
    }
    drop_empty(&mut doc, CLOTHING);
    Ok(finish(&doc))
}

/// The schemes table row `t` says something of.
fn schemes(t: &Table) -> Vec<u32> {
    let all = t.get("scheme").and_then(Item::as_array_of_tables);
    all.into_iter()
        .flatten()
        .filter_map(|s| u32::try_from(s.get("scheme")?.as_integer()?).ok())
        .collect()
}

/// What a scheme of a table is dyed with is named, before the number that tells several apart.
fn stem(name: &str, scheme: u32) -> String {
    format!("{name}-{scheme}")
}

/// Whether `s` was made for `stem`: it, or it with a number after.
fn made_for(s: &str, stem: &str) -> bool {
    s.strip_prefix(stem).is_some_and(|rest| {
        rest.is_empty()
            || rest
                .strip_prefix('-')
                .is_some_and(|n| n.parse::<u32>().is_ok())
    })
}

/// The palette sets the schemes of `doc` name.
fn sets_in(doc: &DocumentMut) -> BTreeSet<String> {
    let all = doc.get(CLOTHING).and_then(Item::as_array_of_tables);
    let schemes = all
        .into_iter()
        .flatten()
        .filter_map(|t| t.get("scheme")?.as_array_of_tables())
        .flatten();
    schemes.flat_map(sets_of).collect()
}

/// The palette sets scheme row `s` names.
fn sets_of(s: &Table) -> Vec<String> {
    // Written inline, or as rows of their own.
    match s.get("colors") {
        Some(Item::Value(Value::Array(a))) => a
            .iter()
            .filter_map(|c| c.as_inline_table()?.get("set")?.as_str())
            .map(str::to_owned)
            .collect(),
        Some(Item::ArrayOfTables(a)) => a
            .iter()
            .filter_map(|c| c.get("set")?.as_str())
            .map(str::to_owned)
            .collect(),
        _ => Vec::new(),
    }
}

/// Take what the rows say of scheme `scheme` of table `name` away, with the palette sets it was
/// dyed with that no other scheme in the file names. What they said, for what of it stays.
fn undye(doc: &mut DocumentMut, name: &str, scheme: u32) -> Result<Table, String> {
    let t = table(doc, name)?;
    let all = rows(t, "scheme")?;
    let mut was = Table::new();
    if let Some(i) = position(all, "scheme", &numbered(scheme)) {
        was = all.get(i).cloned().unwrap_or_default();
        all.remove(i);
    }
    drop_empty(t, "scheme");
    let stem = stem(name, scheme);
    let used = sets_in(doc);
    let all = rows(doc, SET)?;
    all.retain(|t| {
        let name = t.get("name").and_then(Item::as_str);
        !name.is_some_and(|n| made_for(n, &stem) && !used.contains(n))
    });
    drop_empty(doc, SET);
    Ok(was)
}

/// The first name for `stem` that no palette set has.
fn free(doc: &DocumentMut, stem: &str) -> String {
    let all = doc.get(SET).and_then(Item::as_array_of_tables);
    let taken: BTreeSet<&str> = all
        .into_iter()
        .flatten()
        .filter_map(|t| t.get("name")?.as_str())
        .collect();
    let mut name = stem.to_owned();
    let mut n = 2;
    while taken.contains(name.as_str()) {
        name = format!("{stem}-{n}");
        n += 1;
    }
    name
}

/// `text` with scheme `scheme` of table `name` dyed: the colors `from`, changed by `dye`.
///
/// # Errors
/// No table of that name, or a file that isn't TOML.
pub fn dye(
    text: Option<&str>,
    name: &str,
    scheme: u32,
    from: &Undyed,
    dye: Dye,
) -> Result<Option<String>, String> {
    let mut doc = parse(text)?;
    let icon = undye(&mut doc, name, scheme)?.remove("icon");
    let stem = stem(name, scheme);
    let mut colors = Array::new();
    for (like, ranges) in &from.sets {
        let set = free(&doc, &stem);
        let mut t = Table::new();
        t.insert("name", set.as_str().into());
        t.insert("like", Item::Value(hex(*like)));
        if let Some(c) = dye.tint {
            let c: Value = format!("0x{c:06X}").parse().expect("a number");
            t.insert("tint", Item::Value(c));
        }
        if dye.brightness != 1.0 {
            // As it was typed, not the nearest a wider number has.
            let b: f64 = dye.brightness.to_string().parse().unwrap_or(1.0);
            t.insert("brightness", b.into());
        }
        rows(&mut doc, SET)?.push(t);
        let mut c = InlineTable::new();
        c.insert("set", set.as_str().into());
        let pair = |(a, b): &(u32, u32)| list([i64::from(*a).into(), i64::from(*b).into()]);
        c.insert("ranges", list(ranges.iter().map(pair)));
        colors.push(c);
    }
    let mut s = Table::new();
    s.insert("scheme", i64::from(scheme).into());
    if from.like != scheme {
        s.insert("like", i64::from(from.like).into());
    }
    if let Some(icon) = icon {
        s.insert("icon", icon);
    }
    s.insert("colors", colors.into());
    rows(table(&mut doc, name)?, "scheme")?.push(s);
    Ok(finish(&doc))
}

/// What becomes of a scheme whose colors are to be left.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Left {
    /// It has those of the table it is a copy of, and keeps an icon it was given.
    AsItWas,
    /// It is taken out, though that table has it.
    Out,
    /// Nothing is said of it any more: that table has none of its number.
    Gone,
}

/// `text` with nothing said of the colors of scheme `scheme` of table `name`, which is `left` so.
///
/// # Errors
/// No table of that name, or a file that isn't TOML.
pub fn leave_scheme(
    text: Option<&str>,
    name: &str,
    scheme: u32,
    left: Left,
) -> Result<Option<String>, String> {
    let mut doc = parse(text)?;
    let mut was = undye(&mut doc, name, scheme)?;
    let says = match left {
        Left::AsItWas => was.remove("icon").map(|icon| ("icon", icon)),
        Left::Out => Some(("remove", true.into())),
        Left::Gone => None,
    };
    if let Some((key, is)) = says {
        let mut s = Table::new();
        s.insert("scheme", i64::from(scheme).into());
        s.insert(key, is);
        rows(table(&mut doc, name)?, "scheme")?.push(s);
    }
    Ok(finish(&doc))
}

/// `text` with the icon that items in the colors `all` have: the picture `icon`, for [`Named::Id`] 0
/// the item's own, and for `None` what the table it is a copy of has. A scheme that is taken out
/// gets none.
///
/// # Errors
/// No table of that name, or a file that isn't TOML.
pub fn set_icon(
    text: Option<&str>,
    name: &str,
    all: &[u32],
    icon: Option<&Named>,
) -> Result<Option<String>, String> {
    let mut doc = parse(text)?;
    let t = table(&mut doc, name)?;
    let schemes = rows(t, "scheme")?;
    for n in all {
        let at = position(schemes, "scheme", &numbered(*n));
        let Some(icon) = icon else {
            let Some(at) = at else { continue };
            let row = schemes.get_mut(at).ok_or("no scheme")?;
            row.remove("icon");
            if row.iter().all(|(key, _)| key == "scheme") {
                schemes.remove(at);
            }
            continue;
        };
        let at = at.unwrap_or_else(|| {
            let mut row = Table::new();
            row.insert("scheme", i64::from(*n).into());
            schemes.push(row);
            schemes.len() - 1
        });
        let row = schemes.get_mut(at).ok_or("no scheme")?;
        if row.get("remove").and_then(Item::as_bool) != Some(true) {
            row.insert("icon", Item::Value(value(icon)));
        }
    }
    drop_empty(t, "scheme");
    Ok(finish(&doc))
}

/// `text` with part `part` of body `setup` of table `name` changed; `None` leaves it as the table
/// it is a copy of has it.
///
/// # Errors
/// No table of that name, a body whose parts are not written in one list, or a file that isn't
/// TOML.
pub fn set_part(
    text: Option<&str>,
    name: &str,
    setup: &Named,
    part: u32,
    change: Option<&PartChange>,
) -> Result<Option<String>, String> {
    let mut doc = parse(text)?;
    let t = table(&mut doc, name)?;
    let bodies = rows(t, "body")?;
    let at = position(bodies, "setup", &is_body(setup)).unwrap_or_else(|| {
        let mut b = Table::new();
        b.insert("setup", Item::Value(value(setup)));
        bodies.push(b);
        bodies.len() - 1
    });
    let body = bodies.get_mut(at).ok_or("no body")?;
    let parts = body
        .entry("parts")
        .or_insert_with(|| Item::Value(Array::new().into()))
        .as_array_mut()
        .ok_or("the body's parts are not one list")?;
    let of = |v: &Value| v.as_inline_table()?.get("part")?.as_integer();
    parts.retain(|v| of(v) != Some(i64::from(part)));
    if let Some(change) = change {
        let mut p = InlineTable::new();
        p.insert("part", i64::from(part).into());
        match change {
            PartChange::Bare => {
                p.insert("remove", true.into());
            }
            PartChange::Wears(model, textures) => {
                p.insert("model", value(model));
                let pair = |(old, new): &(Named, Named)| list([value(old), value(new)]);
                p.insert("textures", list(textures.iter().map(pair)));
            }
        }
        parts.push(p);
        // One to a line.
        for p in parts.iter_mut() {
            p.decor_mut().set_prefix("\n  ");
        }
        parts.set_trailing("\n");
        parts.set_trailing_comma(true);
    }
    drop_empty(body, "parts");
    if body.iter().all(|(k, _)| k == "setup") {
        bodies.remove(at);
    }
    drop_empty(t, "body");
    Ok(finish(&doc))
}

/// `text` without the row `name` of the list `kind`.
///
/// # Errors
/// No row of that name, or a file that isn't TOML.
pub fn remove(text: Option<&str>, kind: &str, name: &str) -> Result<Option<String>, String> {
    let mut doc = parse(text)?;
    let all = rows(&mut doc, kind)?;
    let at = position(all, "name", &named(name));
    all.remove(at.ok_or_else(|| format!("the pack has no {kind} named {name}"))?);
    drop_empty(&mut doc, kind);
    Ok(finish(&doc))
}

/// `text` with the row `name` of the list `kind` called `title`; with no title it goes by its name.
///
/// # Errors
/// No row of that name, or a file that isn't TOML.
pub fn call(
    text: Option<&str>,
    kind: &str,
    name: &str,
    title: &str,
) -> Result<Option<String>, String> {
    let mut doc = parse(text)?;
    let all = rows(&mut doc, kind)?;
    let at = position(all, "name", &named(name)).and_then(|i| all.get_mut(i));
    let t = at.ok_or_else(|| format!("the pack has no {kind} named {name}"))?;
    match title.trim() {
        "" => drop(t.remove("title")),
        title => drop(t.insert("title", title.into())),
    }
    Ok(finish(&doc))
}

/// The scheme of the table it is a copy of that scheme `scheme` of table `name` starts as, when the
/// file says it is another.
#[must_use]
pub fn starts_as(text: Option<&str>, name: &str, scheme: u32) -> Option<u32> {
    let mut doc = parse(text).ok()?;
    let all = table(&mut doc, name).ok()?;
    let all = all.get("scheme")?.as_array_of_tables()?;
    let one = all.get(position(all, "scheme", &numbered(scheme))?)?;
    u32::try_from(one.get("like")?.as_integer()?).ok()
}

/// What the file says table `name` does to part `part` of body `setup`; `None` when it leaves it as
/// the table it is a copy of has it.
#[must_use]
pub fn part(text: Option<&str>, name: &str, setup: &Named, part: u32) -> Option<PartChange> {
    let mut doc = parse(text).ok()?;
    let all = table(&mut doc, name).ok()?;
    let all = all.get("body")?.as_array_of_tables()?;
    let body = all.get(position(all, "setup", &is_body(setup))?)?;
    let mut all = body.get("parts")?.as_array()?.iter();
    let is = |p: &&InlineTable| p.get("part").and_then(Value::as_integer) == Some(part.into());
    let own = all.by_ref().filter_map(Value::as_inline_table).find(is)?;
    if own.get("remove").and_then(Value::as_bool) == Some(true) {
        return Some(PartChange::Bare);
    }
    let of = |v: &Value| match v.as_str() {
        Some(s) => Some(Named::Symbol(s.to_owned())),
        None => Some(Named::Id(u32::try_from(v.as_integer()?).ok()?)),
    };
    let laid = own.get("textures").and_then(Value::as_array);
    let laid = laid.into_iter().flatten().filter_map(|pair| {
        let pair = pair.as_array()?;
        Some((of(pair.get(0)?)?, of(pair.get(1)?)?))
    });
    Some(PartChange::Wears(of(own.get("model")?)?, laid.collect()))
}

/// What `text` says of table `name`: `None` when it has none of that name.
#[must_use]
pub fn said(text: Option<&str>, name: &str) -> Option<Said> {
    let mut doc = parse(text).ok()?;
    let sets: BTreeMap<String, Dye> = doc
        .get(SET)
        .and_then(Item::as_array_of_tables)
        .into_iter()
        .flatten()
        .filter(|t| t.contains_key("like"))
        .filter_map(|t| {
            #[allow(clippy::cast_possible_truncation)] // written from one as wide
            let brightness = t.get("brightness").map_or(Some(1.0), |b| {
                let n = b.as_integer().and_then(|n| i32::try_from(n).ok());
                b.as_float().or(n.map(f64::from)).map(|b| b as f32)
            })?;
            let tint = t.get("tint").and_then(Item::as_integer);
            let tint = tint.and_then(|c| u32::try_from(c).ok());
            Some((
                t.get("name")?.as_str()?.to_owned(),
                Dye { tint, brightness },
            ))
        })
        .collect();
    let t = table(&mut doc, name).ok()?;
    let id = |i: &Item| u32::try_from(i.as_integer()?).ok();
    let mut out = Said {
        like: t.get("like").and_then(id),
        dyes: t.get("dyes_like").and_then(id),
        ..Said::default()
    };
    let rows = |kind: &str| t.get(kind).and_then(Item::as_array_of_tables);
    for s in rows("scheme").into_iter().flatten() {
        let Some(n) = s.get("scheme").and_then(id) else {
            continue;
        };
        if let Some(icon) = s.get("icon").and_then(name_in) {
            out.icons.insert(n, icon);
        }
        if s.iter().all(|(key, _)| matches!(key, "scheme" | "icon")) {
            continue;
        }
        let stem = stem(name, n);
        let first = sets_of(s).into_iter().next();
        let dye = first
            .filter(|f| made_for(f, &stem))
            .and_then(|f| sets.get(&f).copied());
        let gone = s.get("remove").and_then(Item::as_bool) == Some(true);
        out.schemes.insert(n, (dye, gone));
    }
    for b in rows("body").into_iter().flatten() {
        let Some(setup) = b.get("setup").and_then(name_in) else {
            continue;
        };
        let parts = b.get("parts").and_then(Item::as_array);
        for p in parts.into_iter().flatten() {
            let part = p
                .as_inline_table()
                .and_then(|p| p.get("part")?.as_integer());
            if let Some(n) = part.and_then(|n| u32::try_from(n).ok()) {
                out.parts.insert((setup.clone(), n));
            }
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    //! Behaviour: none (tooling: a pack's clothing changed by the world editor)
    use super::*;

    #[test]
    fn a_table_that_is_a_copy_of_none_says_what_every_part_has() {
        let parts = [(0, Named::Id(0x0100_0010)), (1, Named::Id(0x0100_0011))];
        let text = start(None, "drudge", &Named::Id(0x0200_0007), &parts).unwrap();
        let text = text.as_deref();
        let said = said(text, "drudge").unwrap();
        assert_eq!(said.like, None);
        assert!(said
            .parts
            .iter()
            .eq(&[(Named::Id(0x0200_0007), 0), (Named::Id(0x0200_0007), 1)]));
        let first = part(text, "drudge", &Named::Id(0x0200_0007), 1);
        let own = PartChange::Wears(Named::Id(0x0100_0011), Vec::new());
        assert_eq!(first, Some(own));
        assert!(start(text, "drudge", &Named::Id(0x0200_0007), &parts).is_err());
    }

    const HAND: &str = "# The guard's things.\n\n[[palette-set]]\nname = \"mail-1-mine\" # by hand\nlike = 0x0F000001\n\n[[clothing]]\nname = \"other\"\nlike = 0x10000009\n";

    fn from() -> Undyed {
        Undyed {
            like: 4,
            sets: vec![
                (0x0F00_0010, vec![(0, 64), (96, 8)]),
                (0x0F00_0011, vec![(128, 8)]),
            ],
        }
    }

    fn blue() -> Dye {
        Dye {
            tint: Some(0x20_60C0),
            brightness: 1.2,
        }
    }

    #[test]
    fn a_copy_is_a_row_after_the_others_and_a_name_is_taken_once() {
        let text = copy(Some(HAND), "mail", 0x1000_0010).unwrap().unwrap();
        assert!(text.starts_with(HAND), "{text}");
        assert!(
            text.contains("name = \"mail\"\nlike = 0x10000010"),
            "{text}"
        );
        assert_eq!(said(Some(&text), "mail").unwrap().like, Some(0x1000_0010));
        assert!(copy(Some(&text), "mail", 0x1000_0010).is_err());
        assert_eq!(delete(Some(&text), "mail").unwrap().as_deref(), Some(HAND));
        assert!(delete(Some(HAND), "mail").is_err());
    }

    #[test]
    fn a_table_is_called_otherwise_and_keeps_its_name() {
        let start = copy(Some(HAND), "mail", 0x1000_0010).unwrap();
        let one = call(start.as_deref(), CLOTHING, "mail", " Azure Mail ").unwrap();
        let text = one.clone().unwrap();
        assert!(text.contains("title = \"Azure Mail\""), "{text}");
        assert!(said(Some(&text), "mail").is_some());
        assert_eq!(call(one.as_deref(), CLOTHING, "mail", "").unwrap(), start);
        assert!(call(one.as_deref(), CLOTHING, "nail", "x").is_err());
    }

    /// Dyed again, the rows are written again and no more; left as it was, they go.
    #[test]
    fn a_table_that_is_a_copy_of_none_takes_the_colors_of_another_once() {
        let own = start(
            None,
            "crate",
            &Named::Id(0x0200_0001),
            &[(0, Named::Id(0x0100_0001))],
        )
        .expect("a table");
        let text = take_colors(own.as_deref(), "crate", 0x1000_0055).expect("its colors");
        let text = text.expect("rows");
        assert!(text.contains("dyes_like = 0x10000055"), "{text}");
        let of = said(Some(&text), "crate").expect("it is there");
        assert_eq!((of.like, of.dyes), (None, Some(0x1000_0055)));
        assert_eq!(of.parts, BTreeSet::from([(Named::Id(0x0200_0001), 0)]));
        assert!(take_colors(Some(&text), "crate", 0x1000_0055).is_err());
        let copy = copy(None, "mail", 0x1000_0001).expect("a copy");
        assert!(take_colors(copy.as_deref(), "mail", 0x1000_0055).is_err());
    }

    #[test]
    fn a_dyed_scheme_is_a_palette_set_for_each_of_its_own_and_goes_whole() {
        let start = copy(Some(HAND), "mail", 0x1000_0010).unwrap();
        let one = dye(start.as_deref(), "mail", 1, &from(), blue()).unwrap();
        let text = one.clone().unwrap();
        assert_eq!(text.matches("[[palette-set]]").count(), 3, "{text}");
        assert!(
            text.contains("like = 0x0F000010\ntint = 0x2060C0\nbrightness = 1.2"),
            "{text}"
        );
        assert!(text.contains("like = 4"), "{text}");
        assert_eq!(starts_as(Some(&text), "mail", 1), Some(4));
        assert_eq!(starts_as(Some(&text), "mail", 2), None);
        assert!(
            text.contains(
                "colors = [{ set = \"mail-1\", ranges = [[0, 64], [96, 8]] }, { set = \"mail-1-2\", ranges = [[128, 8]] }]"
            ),
            "{text}"
        );
        let own = said(one.as_deref(), "mail").unwrap();
        assert_eq!(own.schemes, [(1, (Some(blue()), false))].into());
        let again = dye(one.as_deref(), "mail", 1, &from(), blue()).unwrap();
        let again = again.unwrap();
        assert_eq!(again.matches("[[palette-set]]").count(), 3, "{again}");
        assert_eq!(
            leave_scheme(Some(&again), "mail", 1, Left::AsItWas).unwrap(),
            start
        );
        assert_eq!(delete(Some(&again), "mail").unwrap().as_deref(), Some(HAND));
    }

    #[test]
    fn a_schemes_icon_stays_while_its_colors_are_changed_and_reset() {
        let row = "[[clothing]]\nname = \"mail\"\nlike = 0x10000010\n\n\
                   [[clothing.scheme]]\nscheme = 4\nicon = \"mail-icon\"\n";
        assert!(said(Some(row), "mail").unwrap().schemes.is_empty());
        let dyed = dye(Some(row), "mail", 4, &from(), blue()).unwrap();
        let text = dyed.as_deref().unwrap();
        assert!(text.contains("icon = \"mail-icon\""), "{text}");
        let again = dye(dyed.as_deref(), "mail", 4, &from(), blue()).unwrap();
        assert_eq!(again, dyed);
        let reset = leave_scheme(dyed.as_deref(), "mail", 4, Left::AsItWas).unwrap();
        assert_eq!(reset.as_deref(), Some(row));
        let out = leave_scheme(dyed.as_deref(), "mail", 4, Left::Out).unwrap();
        assert!(!out.unwrap().contains("icon"));
        // One that was made from another scheme keeps it too.
        let other = row.replace("icon =", "like = 1\nicon =");
        let reset = leave_scheme(Some(&other), "mail", 4, Left::AsItWas).unwrap();
        assert_eq!(reset.as_deref(), Some(row));
        // One that the other table hasn't goes whole.
        let gone = leave_scheme(Some(&other), "mail", 4, Left::Gone).unwrap();
        assert!(!gone.unwrap().contains("scheme"));
    }

    #[test]
    fn colors_get_an_icon_of_their_own_or_none_and_what_else_is_said_of_them_stays() {
        let start = copy(Some(HAND), "mail", 0x1000_0010).unwrap();
        let dyed = dye(start.as_deref(), "mail", 1, &from(), blue()).unwrap();
        let dyed = leave_scheme(dyed.as_deref(), "mail", 3, Left::Out).unwrap();
        let crest = Named::Symbol("crest".to_owned());
        let one = set_icon(dyed.as_deref(), "mail", &[1, 2, 3], Some(&crest)).unwrap();
        let of = said(one.as_deref(), "mail").unwrap();
        assert_eq!(of.icons, [(1, crest.clone()), (2, crest)].into());
        // Color 2 is changed in nothing but that, and 3 is still taken out.
        let all = [(1, (Some(blue()), false)), (3, (None, true))];
        assert_eq!(of.schemes, all.into());
        let none = set_icon(one.as_deref(), "mail", &[2], Some(&Named::Id(0))).unwrap();
        let of = said(none.as_deref(), "mail").unwrap();
        assert_eq!(of.icons.get(&2), Some(&Named::Id(0)));
        let back = set_icon(none.as_deref(), "mail", &[1, 2, 3], None).unwrap();
        assert_eq!(back, dyed);
        let bare = set_icon(start.as_deref(), "mail", &[7], Some(&Named::Id(5))).unwrap();
        let bare = set_icon(bare.as_deref(), "mail", &[7, 8], None).unwrap();
        assert_eq!(bare, start);
    }

    /// Scheme 1 of `mail` and scheme 2 of `mail-1` are named alike up to a number.
    #[test]
    fn what_another_scheme_is_dyed_with_stays() {
        let t = copy(None, "mail", 0x1000_0010).unwrap();
        let t = copy(t.as_deref(), "mail-1", 0x1000_0010).unwrap();
        let t = dye(t.as_deref(), "mail-1", 2, &from(), blue()).unwrap();
        let t = dye(t.as_deref(), "mail", 1, &from(), blue()).unwrap();
        let left = leave_scheme(t.as_deref(), "mail", 1, Left::AsItWas).unwrap();
        let own = said(left.as_deref(), "mail-1").unwrap();
        assert_eq!(own.schemes, [(2, (Some(blue()), false))].into());
        let left = left.unwrap();
        assert_eq!(left.matches("[[palette-set]]").count(), 2, "{left}");
    }

    #[test]
    fn a_scheme_taken_out_says_so_and_nothing_else() {
        let t = copy(None, "mail", 0x1000_0010).unwrap();
        let dyed = dye(t.as_deref(), "mail", 1, &from(), blue()).unwrap();
        let out = leave_scheme(dyed.as_deref(), "mail", 1, Left::Out).unwrap();
        assert!(!out.as_deref().unwrap().contains("palette"), "{out:?}");
        let own = said(out.as_deref(), "mail").unwrap();
        assert_eq!(own.schemes, [(1, (None, true))].into());
    }

    #[test]
    fn a_parts_row_is_changed_in_place_and_a_body_with_none_left_goes() {
        let body = Named::Id(0x0200_0001);
        let start = copy(None, "mail", 0x1000_0010).unwrap();
        let wears = PartChange::Wears(
            Named::Id(0x0100_0ABC),
            vec![(Named::Id(0x0500_0001), Named::Symbol("stripes".into()))],
        );
        let one = set_part(start.as_deref(), "mail", &body, 9, Some(&wears)).unwrap();
        let two = set_part(one.as_deref(), "mail", &body, 0, Some(&PartChange::Bare)).unwrap();
        let text = two.clone().unwrap();
        assert!(
            text.contains(
                "parts = [\n  { part = 9, model = 0x01000ABC, textures = [[0x05000001, \"stripes\"]] },\n  { part = 0, remove = true },\n]"
            ),
            "{text}"
        );
        let own = said(two.as_deref(), "mail").unwrap();
        assert_eq!(own.parts, [(body.clone(), 9), (body.clone(), 0)].into());
        let is = |n| part(two.as_deref(), "mail", &body, n);
        let all = [is(9), is(0), is(1)];
        assert_eq!(all, [Some(wears), Some(PartChange::Bare), None]);
        let back = set_part(two.as_deref(), "mail", &body, 0, None).unwrap();
        assert_eq!(said(back.as_deref(), "mail").unwrap().parts.len(), 1);
        assert_eq!(
            set_part(back.as_deref(), "mail", &body, 9, None).unwrap(),
            start
        );
    }
}
