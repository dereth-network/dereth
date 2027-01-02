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
    push(list, name);
    Ok(())
}

/// Puts `name` at the end of `list`, on a line of its own where the others have one. What is said
/// beside the one before stays there.
pub fn push(list: &mut toml_edit::Array, name: &str) {
    let text = |t: &toml_edit::RawString| t.as_str().unwrap_or_default().to_owned();
    let mut rest = text(list.trailing());
    let mut line = None;
    if let Some(last) = list.iter_mut().last() {
        let before = last.decor().prefix().map(text).unwrap_or_default();
        // Only the white space: what is said over the last is said of that one.
        line = before.rsplit_once('\n').map(|(_, space)| space.to_owned());
        if line.is_some() {
            rest.insert_str(0, &last.decor().suffix().map(text).unwrap_or_default());
            last.decor_mut().set_suffix("");
        }
    }
    list.push(name);
    if let (Some(space), Some(new)) = (line, list.iter_mut().last()) {
        *new.decor_mut() = toml_edit::Decor::new(format!("{}\n{space}", rest.trim_end()), "");
        list.set_trailing("\n");
    }
}

#[cfg(test)]
mod tests {
    //! Behaviour: none (tooling: a name added to a list in a file people write)
    use super::push;

    #[test]
    fn a_name_is_added_as_the_list_is_laid_out_and_what_is_said_beside_the_others_stays_there() {
        for (was, is) in [
            ("a = []\n", "a = [\"c\"]\n"),
            (
                "a = [\"a\", \"b\"] # both\n",
                "a = [\"a\", \"b\", \"c\"] # both\n",
            ),
            (
                "a = [\n  # first\n  \"a\", # one\n  \"b\", # two\n]\n",
                "a = [\n  # first\n  \"a\", # one\n  \"b\", # two\n  \"c\",\n]\n",
            ),
            (
                "a = [\n  # over it\n  \"b\"\n]\n",
                "a = [\n  # over it\n  \"b\",\n  \"c\"\n]\n",
            ),
        ] {
            let mut doc: toml_edit::DocumentMut = was.parse().unwrap();
            push(doc["a"].as_array_mut().unwrap(), "c");
            assert_eq!(doc.to_string(), is);
        }
    }
}
