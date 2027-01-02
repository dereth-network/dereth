//! An update at the end of a world: its folder with what its `patch.toml` says, and its place in the
//! world file's `lineage`. A world's first is made with it ([`crate::begin`]), and the next ones here.

use std::path::{Path, PathBuf};

use dereth_pack::lineage::{LayerDef, Lineage, PACKS, PATCHES};
use lyceum_annals::writing::{alone, replace};
use lyceum_annals::{new_pack, repository, words};

/// The most letters of an update's name that its folder has.
const LONG: usize = 40;

/// Adds the update called `title`, of the month `month` (`yyyy-mm`), at the end of the world whose
/// file is `world_toml`: all of its files, or none. What is said in the world file stays as it is,
/// its comments among it. The update's id.
///
/// In a world that starts from a month of another it has no pack until somebody writes in it, as
/// that world's first one. In any other it has an empty one, and a file for what players are told of
/// it.
///
/// # Errors
/// No name, a month that isn't one or comes before the world's last, a world that doesn't read or
/// that another program writes in, and files that can't be written.
pub fn add(world_toml: &Path, title: &str, month: &str) -> Result<String, String> {
    let title = title.trim();
    if title.is_empty() {
        return Err("an update needs a name".to_owned());
    }
    let called = words::dated(month)
        .filter(|_| month.len() == 7)
        .ok_or_else(|| format!("{month:?} isn't a month, such as 2003-08"))?;
    let root = world_toml.parent().unwrap_or(Path::new(""));
    let _alone = alone(root)?;
    let lineage = repository::lineage(world_toml)?;
    let layers = &lineage.layers;
    let last = layers.last().ok_or("the world has nothing in it")?;
    let begun = date(&lineage, last);
    let first = format!("{month}-01");
    if begun.get(..7).is_some_and(|m| month < m) {
        let last = words::dated(&begun).unwrap_or_default();
        return Err(format!("{called} is before the last update, in {last}"));
    }
    // One in the month of the last comes after it.
    let day = if begun.len() == first.len() && begun > first {
        begun
    } else {
        first
    };

    let patches = root.join(PATCHES);
    let name = plain(title);
    let named = (1..).map(|n| match n {
        1 => format!("{month}-{name}"),
        n => format!("{month}-{name}-{n}"),
    });
    let free = |id: &String| !layers.iter().any(|l| l.id == *id) && !patches.join(id).exists();
    let id = named.into_iter().find(free).unwrap_or_default();
    let dir = patches.join(&id);
    let pack = lineage
        .begun
        .is_none()
        .then(|| own_pack(layers, &id, title, world_toml));
    let after = last.patch.as_ref().map_or("", |p| p.id.as_str());
    let packs: Vec<&str> = pack.iter().map(|p| p.0.as_str()).collect();
    let mut files = vec![(
        dir.join("patch.toml"),
        patch_toml(&id, title, &day, after, &packs),
    )];
    if let Some((name, header)) = &pack {
        files.push((dir.join(PACKS).join(name).join("pack.toml"), header.clone()));
        files.push((dir.join("NOTES.md"), format!("# {title}\n")));
    }

    let failed = |e: &dyn std::fmt::Display| format!("{}: {e}", world_toml.display());
    let was = std::fs::read_to_string(world_toml).map_err(|e| failed(&e))?;
    let now = listed(&was, &id).map_err(|e| failed(&e))?;
    let had = patches.is_dir();
    let made = || {
        for (path, text) in &files {
            replace(path, text.as_bytes())?;
        }
        // Last, for with it the world has the update.
        replace(world_toml, now.as_bytes())?;
        repository::lineage(world_toml).map(drop)
    };
    made().inspect_err(|_| {
        if std::fs::read_to_string(world_toml).is_ok_and(|text| text != was) {
            let _ = replace(world_toml, was.as_bytes());
        }
        let _ = std::fs::remove_dir_all(&dir);
        if !had {
            let _ = std::fs::remove_dir(&patches);
        }
    })?;
    Ok(id)
}

/// The name and the header of the pack an update gets with it, in a world whose packs are all its
/// own.
fn own_pack(layers: &[LayerDef], id: &str, title: &str, world_toml: &Path) -> (String, String) {
    let read = |path: PathBuf| -> toml::Table {
        let text = std::fs::read_to_string(path).unwrap_or_default();
        text.parse().unwrap_or_default()
    };
    let mut all = layers.iter().flat_map(|l| &l.packs);
    let taken = |n: &str| all.clone().any(|p| p.file_name().is_some_and(|p| p == n));
    let name = new_pack::name(id, "", &taken);
    let base = all.next().map(|p| read(p.join("pack.toml")));
    let world = read(world_toml.to_path_buf());
    let authors = world.get("authors").and_then(toml::Value::as_array);
    let author = authors.and_then(|a| a.last()?.as_str());
    let header = new_pack::header(&name, &base.unwrap_or_default(), author, title);
    (name, header.to_string())
}

/// The text of a world file `text` whose lineage has `id` at its end.
fn listed(text: &str, id: &str) -> Result<String, String> {
    let mut world: toml_edit::DocumentMut = text
        .parse()
        .map_err(|e: toml_edit::TomlError| e.to_string())?;
    let lineage = world
        .entry("lineage")
        .or_insert(toml_edit::value(toml_edit::Array::new()))
        .as_array_mut()
        .ok_or("its lineage isn't a list")?;
    new_pack::push(lineage, id);
    Ok(world.to_string())
}

/// What the `patch.toml` of a finished update says.
pub(crate) fn patch_toml(id: &str, title: &str, day: &str, after: &str, packs: &[&str]) -> String {
    let mut patch = toml::Table::new();
    for (k, v) in [
        ("id", id),
        ("title", title),
        ("date", day),
        ("after", after),
        ("status", "written"),
    ] {
        patch.insert(k.to_owned(), v.into());
    }
    let packs = packs.iter().map(|p| toml::Value::from(*p)).collect();
    patch.insert("packs".to_owned(), toml::Value::Array(packs));
    patch.to_string()
}

/// The name a folder has for what is called `title`: its letters small, and hyphens for what is
/// neither a letter nor a digit. `update` where that leaves nothing.
#[must_use]
pub fn plain(title: &str) -> String {
    let mut out = String::new();
    for c in title.chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c.to_ascii_lowercase());
        } else if !out.ends_with('-') && !out.is_empty() {
            out.push('-');
        }
    }
    out.truncate(LONG);
    match out.trim_end_matches('-') {
        "" => "update".to_owned(),
        name => name.to_owned(),
    }
}

/// The day layer `l` began, `YYYY-MM-DD`; of a base, what its world file says; empty when it
/// doesn't.
pub(crate) fn date(lineage: &Lineage, l: &LayerDef) -> String {
    if let Some(p) = &l.patch {
        return p.date.clone();
    }
    let text = std::fs::read_to_string(&lineage.base_file).unwrap_or_default();
    let file: toml::Table = text.parse().unwrap_or_default();
    let of = |k: &str| Some(file.get("base")?.get(k)?.as_str()?.to_owned());
    of("date").or_else(|| of("month")).unwrap_or_default()
}

/// The month after that of `date`, `yyyy-mm`.
#[must_use]
pub fn month_after(date: &str) -> Option<String> {
    let year: u32 = date.get(..4)?.parse().ok()?;
    let month: u32 = date.get(5..7)?.parse().ok()?;
    let (year, month) = if month == 12 {
        (year + 1, 1)
    } else {
        (year, month + 1)
    };
    Some(format!("{year:04}-{month:02}"))
}
