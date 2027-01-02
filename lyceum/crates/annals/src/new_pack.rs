//! A pack an update gets when somebody first writes in it: what it is called, what its `pack.toml`
//! says, and its name in the list its update's file has. Every program that writes in a world makes
//! it alike, so that what is changed in one is in the same pack as what is changed in another.

use std::path::Path;

/// What a pack of the layer called `layer` is called: as the layer is without its date, then `end`,
/// numbered where `taken` has that one.
#[must_use]
pub fn name(layer: &str, end: &str, taken: &dyn Fn(&str) -> bool) -> String {
    let dated = |c: char| c.is_ascii_digit() || c == '-';
    let plain = layer.trim_start_matches(dated);
    let own = if plain.is_empty() { layer } else { plain };
    let named = (1..).map(|n| match n {
        1 => format!("{own}{end}"),
        n => format!("{own}-{n}{end}"),
    });
    let mut free = named.filter(|n| !taken(n));
    free.next().unwrap_or_default()
}

/// What the `pack.toml` of a new pack called `name` says: made by `author`, under the license of
/// the world's base, whose pack's own is `base`, and about `said`.
#[must_use]
pub fn header(name: &str, base: &toml::Table, author: Option<&str>, said: &str) -> toml::Table {
    let mut header = toml::Table::new();
    header.insert("format_version".into(), toml::Value::Integer(1));
    header.insert("name".into(), name.into());
    header.insert("version".into(), "0.1.0".into());
    for k in ["game", "license"] {
        if let Some(v) = base.get(k) {
            header.insert(k.into(), v.clone());
        }
    }
    if let Some(by) = author {
        header.insert("authors".into(), vec![toml::Value::from(by)].into());
    }
    header.insert("description".into(), said.into());
    header
}

/// Puts `name` at the end of the packs the update's file `doc`, at `path`, lists, laid out as the
/// list is. One it has already is left as it is.
///
/// # Errors
/// A file whose `packs` isn't a list.
pub fn list(doc: &mut toml_edit::DocumentMut, path: &Path, name: &str) -> Result<(), String> {
    let list = doc
        .entry("packs")
        .or_insert(toml_edit::value(toml_edit::Array::new()))
        .as_array_mut()
        .ok_or_else(|| format!("{}: packs isn't a list", path.display()))?;
    if list.iter().any(|v| v.as_str() == Some(name)) {
        return Ok(());
    }
    // A line of its own where the others have one.
    let line = list.iter().last().map(|v| v.decor().clone()).filter(|d| {
        let before = d.prefix().and_then(toml_edit::RawString::as_str);
        before.is_some_and(|t| t.contains('\n'))
    });
    list.push(name);
    if let (Some(d), Some(v)) = (line, list.iter_mut().last()) {
        *v.decor_mut() = d;
    }
    Ok(())
}
