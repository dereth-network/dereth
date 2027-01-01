//! A new world that begins at a month of another ([`dereth_pack::begun`]): its world file, which
//! names the other world and the month, and a first update of its own to work in. The other world
//! is only read. Where it is on this computer is kept outside the new world
//! ([`dereth_pack::origins`]), whose folder can be given to others as it is.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use dereth_pack::begun::{plain, release_of};
use dereth_pack::lineage::{LayerDef, Lineage, PATCHES};
pub use dereth_pack::origins::Origins;
use dereth_pack::store::{failed, DiskStore};
use lyceum_annals::repository::{self, home, own_classes};

use crate::sample::month_start;

/// What a new world's first update is called, and how its folder ends.
const FIRST: (&str, &str) = ("First Update", "first-update");

/// Where the classes of such a world start, past those of the worlds there are, and how many it
/// has.
const CLASSES: (i64, i64) = (3_000_000, 1_000_000);

/// Makes the world called `title` in the new folder `dir`, beginning at `month` of the world whose
/// file is `from`: a layer's id, or a year and a month (`2003-06`). Its world file. `origins` keeps
/// where the other one is.
///
/// # Errors
/// A folder whose name isn't one a world can have, or that has something in it; a world that
/// doesn't read, or hasn't the month finished; and files that can't be written.
pub fn begin(
    dir: &Path,
    from: &Path,
    month: &str,
    title: &str,
    origins: &Origins,
) -> Result<PathBuf, String> {
    begin_at(dir, from, month, title, origins, SystemTime::now())
}

/// [`begin`], made at `now`.
///
/// # Errors
/// As [`begin`].
pub fn begin_at(
    dir: &Path,
    from: &Path,
    month: &str,
    title: &str,
    origins: &Origins,
    now: SystemTime,
) -> Result<PathBuf, String> {
    let title = self::called(title)?;
    let (dir, from) = (whole(dir)?, whole(from)?);
    let key = new_key(&dir)?;
    let key = key.as_str();
    let lineage = repository::lineage(&from)?;
    let its = home(&from);
    if its.key.is_empty() {
        return Err(format!("{} has no key to know it by", from.display()));
    }
    if its.key == key {
        return Err(format!(
            "{key} is the world it starts from: use another name"
        ));
    }
    let called = if its.title.is_empty() {
        &its.key
    } else {
        &its.title
    };
    let layer = (lineage.layers.iter().find(|l| l.id == month))
        .or_else(|| {
            let is_month = |l: &&LayerDef| date(&lineage, l).get(..7) == Some(month);
            lineage.layers.iter().find(is_month)
        })
        .ok_or_else(|| format!("{called} has no month {month}"))?;
    if layer.patch.as_ref().is_some_and(|p| !p.written) {
        return Err(format!("{called} hasn't finished {}", layer.id));
    }
    let day = match next(&date(&lineage, layer)) {
        Some(day) => day,
        None => month_start(now).chars().take(10).collect(),
    };
    let first = format!("{}-{}", &day[..7], FIRST.1);
    let after = layer.patch.as_ref().map_or("", |p| p.id.as_str());
    let mut worlds: Vec<PathBuf> = vec![from.clone(), lineage.base_file.clone()];
    worlds.extend(lineage.layers.iter().map(|l| l.world.join("world.toml")));
    worlds.dedup();
    let last = worlds
        .iter()
        .filter_map(|w| own_classes(w))
        .map(|c| *c.end());
    let classes = last.max().map_or(CLASSES.0, |n| (n + 1).max(CLASSES.0));

    let mut world = toml::Table::new();
    let mut put = |k: &str, v: toml::Value| {
        world.insert(k.to_owned(), v);
    };
    put("format_version", 1.into());
    put("key", key.into());
    put("game", dereth_pack::DEFAULT_GAME.into());
    put("title", title.into());
    put("lineage", vec![toml::Value::from(first.as_str())].into());
    let mut ids = toml::Table::new();
    let span = [classes, classes + CLASSES.1 - 1].map(toml::Value::from);
    ids.insert("classes".into(), span.to_vec().into());
    put("ids", ids.into());
    let mut link = toml::Table::new();
    link.insert("key".into(), its.key.as_str().into());
    link.insert("title".into(), called.as_str().into());
    let folder = from.parent().unwrap_or(Path::new("."));
    if let Some(release) = release_of(&DiskStore, folder) {
        link.insert("release".into(), release.into());
    }
    link.insert("month".into(), layer.id.as_str().into());
    put("from", link.into());

    let mut patch = toml::Table::new();
    for (k, v) in [
        ("id", first.as_str()),
        ("title", FIRST.0),
        ("date", day.as_str()),
        ("after", after),
        ("status", "written"),
    ] {
        patch.insert(k.to_owned(), v.into());
    }
    patch.insert("packs".to_owned(), toml::Value::Array(Vec::new()));

    let at = |p: &Path, e: std::io::Error| failed(p, &e);
    let write = |rel: &Path, text: &str| {
        let path = dir.join(rel);
        let within = path.parent().unwrap_or(&dir);
        std::fs::create_dir_all(within).map_err(|e| at(within, e))?;
        std::fs::write(&path, text).map_err(|e| at(&path, e))
    };
    let world_toml = dir.join("world.toml");
    origins.keep(&world_toml, key, &its.key, &from)?;
    let names = [PATCHES, "LICENSE", "world.toml"].map(Into::into);
    all_or_nothing(&dir, &names, || {
        let text = |t: &toml::Table| toml::to_string(t).map_err(|e| e.to_string());
        write(
            &Path::new(PATCHES).join(&first).join("patch.toml"),
            &text(&patch)?,
        )?;
        // What is made over the other world is under its terms.
        let terms = folder.join("LICENSE");
        if terms.is_file() {
            let text = std::fs::read_to_string(&terms).map_err(|e| at(&terms, e))?;
            write(Path::new("LICENSE"), &text)?;
        }
        // Last, for with it the folder is a world.
        let head = "# A world that starts from a month of another one. Everything up to that month is read from\n\
                    # the world named under [from]; this folder has only what is its own.\n";
        write(Path::new("world.toml"), &format!("{head}{}", text(&world)?))
    })?;
    Ok(world_toml)
}

/// Copies the sample world in the folder `sample` into the new folder `dir`, called `title`: a world
/// like any other from then on. Its world file. `from` is the world the sample begins in, which is
/// only read, and `origins` keeps where that is.
///
/// # Errors
/// As [`begin`], and a `from` that isn't the world the sample begins in.
pub fn copy_sample(
    sample: &Path,
    dir: &Path,
    from: &Path,
    title: &str,
    origins: &Origins,
) -> Result<PathBuf, String> {
    let (dir, from) = (whole(dir)?, whole(from)?);
    let (key, title) = (new_key(&dir)?, called(title)?);
    let at = |p: &Path, e: std::io::Error| failed(p, &e);
    let file = sample.join("world.toml");
    let text = std::fs::read_to_string(&file).map_err(|e| at(&file, e))?;
    let mut world: toml_edit::DocumentMut = text
        .parse()
        .map_err(|e| format!("{}: {e}", file.display()))?;
    let said = |k: &str| world["from"][k].as_str().unwrap_or_default().to_owned();
    let (of, month) = (said("key"), said("month"));
    let its = home(&from);
    if its.key != of {
        return Err(format!("{} isn't {}", from.display(), said("title")));
    }
    let lineage = repository::lineage(&from)?;
    if !lineage.layers.iter().any(|l| l.id == month) {
        return Err(format!("{} has no month {month}", said("title")));
    }
    world["key"] = toml_edit::value(key.as_str());
    world["title"] = toml_edit::value(title);

    let names = std::fs::read_dir(sample).map_err(|e| at(sample, e))?;
    let names: Vec<OsString> = names.flatten().map(|e| e.file_name()).collect();
    let world_toml = dir.join("world.toml");
    all_or_nothing(&dir, &names, || {
        let mut folders = vec![sample.to_path_buf()];
        while let Some(folder) = folders.pop() {
            let to = dir.join(folder.strip_prefix(sample).map_err(|e| e.to_string())?);
            std::fs::create_dir_all(&to).map_err(|e| at(&to, e))?;
            for entry in std::fs::read_dir(&folder).map_err(|e| at(&folder, e))? {
                let entry = entry.map_err(|e| at(&folder, e))?;
                let path = entry.path();
                if entry.file_type().map_err(|e| at(&path, e))?.is_dir() {
                    folders.push(path);
                } else if path != file {
                    let bytes = std::fs::read(&path).map_err(|e| at(&path, e))?;
                    let to = to.join(entry.file_name());
                    std::fs::write(&to, bytes).map_err(|e| at(&to, e))?;
                }
            }
        }
        origins.keep(&world_toml, &key, &its.key, &from)?;
        // Last, for with it the folder is a world.
        std::fs::write(&world_toml, world.to_string()).map_err(|e| at(&world_toml, e))
    })?;
    Ok(world_toml)
}

/// Runs `make`, which writes `names` into the new folder `dir`. When it fails they are taken away
/// again: a folder with half a world in it would be in the way of the next try.
fn all_or_nothing(
    dir: &Path,
    names: &[OsString],
    make: impl FnOnce() -> Result<(), String>,
) -> Result<(), String> {
    let was_there = dir.is_dir();
    make().inspect_err(|_| {
        for path in names.iter().map(|name| dir.join(name)) {
            let _ = match path.is_dir() {
                true => std::fs::remove_dir_all(&path),
                false => std::fs::remove_file(&path),
            };
        }
        if !was_there {
            let _ = std::fs::remove_dir(dir);
        }
    })
}

/// `p` from the root of its disk.
fn whole(p: &Path) -> Result<PathBuf, String> {
    let p = std::path::absolute(p).map_err(|e| format!("{}: {e}", p.display()))?;
    Ok(plain(&p))
}

/// What a new world is called.
fn called(title: &str) -> Result<&str, String> {
    match title.trim() {
        "" => Err("a world needs a name".to_owned()),
        title => Ok(title),
    }
}

/// The key of a new world in the folder `dir`, which is the folder's name.
fn new_key(dir: &Path) -> Result<String, String> {
    let key = dir.file_name().and_then(|n| n.to_str()).unwrap_or_default();
    if !crate::symbol::is_name(key) {
        return Err(format!(
            "{key:?} can't be a world's folder: use lowercase letters, digits and hyphens"
        ));
    }
    if std::fs::read_dir(dir).is_ok_and(|mut d| d.next().is_some()) {
        return Err(format!("{} already has files in it", dir.display()));
    }
    Ok(key.to_owned())
}

/// The day layer `l` began, `YYYY-MM-DD`; of a base, what its world file says; empty when it
/// doesn't.
fn date(lineage: &Lineage, l: &LayerDef) -> String {
    if let Some(p) = &l.patch {
        return p.date.clone();
    }
    let text = std::fs::read_to_string(&lineage.base_file).unwrap_or_default();
    let file: toml::Table = text.parse().unwrap_or_default();
    let of = |k: &str| Some(file.get("base")?.get(k)?.as_str()?.to_owned());
    of("date").or_else(|| of("month")).unwrap_or_default()
}

/// The first day of the month after that of `date`.
fn next(date: &str) -> Option<String> {
    let year: u32 = date.get(..4)?.parse().ok()?;
    let month: u32 = date.get(5..7)?.parse().ok()?;
    let (year, month) = if month == 12 {
        (year + 1, 1)
    } else {
        (year, month + 1)
    };
    Some(format!("{year:04}-{month:02}-01"))
}
