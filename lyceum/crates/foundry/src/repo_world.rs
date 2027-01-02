//! A world repository opened as the world builder's world: the packs of its layers, up to the one
//! being edited, in order (the base's, then each patch's), laid over its land.
//!
//! The land is the converter's data overlay, which the repository names only by what it was built
//! from and by the SHA-256 of each of its four files (`[land]` in its `world.toml`); the overlay
//! itself is the server owner's own, never in the repository. The folder given for it must be
//! that land, file for file ([`check_land`]): one built otherwise is refused, with the command that
//! builds it from the repository's pins. The land lies over AC1's files, so the player's own must be
//! the ones it was built over, file for file too ([`check_inputs`]).
//!
//! The world builder's own edits of the land (`records/`, `edits/`) are in those packs beside their
//! rows, and its ids in `world.lock` at the repository's root, beside `world.toml`. What it builds
//! goes elsewhere: never into the repository.

use std::path::{Path, PathBuf};

use dereth_dat::ModernDat;
use dereth_pack::lineage::Lineage;
use dereth_pack::store::DiskStore;
use lyceum_annals::new_pack;
use sha2::{Digest, Sha256};

use crate::repo::{Repo, Repository};
use crate::world::{EraId, World};

/// The land overlay's files, each with the `[land]` key that pins it.
pub const LAND_FILES: [(&str, &str); 4] = [
    ("overlay_cell.dat", "cell_overlay_sha256"),
    ("overlay_portal.dat", "portal_overlay_sha256"),
    ("places.tsv", "places_sha256"),
    ("world.toml", "rules_sha256"),
];

/// Whether `world_toml` is a world repository's world file: one that names its layers
/// (`lineage`).
#[must_use]
pub fn is_repository(world_toml: &Path) -> bool {
    std::fs::read_to_string(world_toml)
        .ok()
        .and_then(|t| toml::from_str::<toml::Table>(&t).ok())
        .is_some_and(|t| t.contains_key("lineage"))
}

/// The repository's world file, read as a table.
fn world_table(repo: &Repo) -> Result<toml::Table, String> {
    let text =
        std::fs::read_to_string(&repo.path).map_err(|e| format!("{}: {e}", repo.path.display()))?;
    toml::from_str(&text).map_err(|e| format!("{}: {e}", repo.path.display()))
}

/// The AC1 files a converted land is built over, each with the `[land]` key that pins it: the
/// player's own files must be these, or the land isn't the repository's.
pub const INPUT_FILES: [(ModernDat, &str); 4] = [
    (ModernDat::Cell, "ac1_cell_sha256"),
    (ModernDat::Portal, "ac1_portal_sha256"),
    (ModernDat::Local, "ac1_local_sha256"),
    (ModernDat::HighRes, "ac1_highres_sha256"),
];

/// Each AC1 file's records digest in `[land]` ([`dereth_dat::overlay::records_digest`]): the same
/// in every layout of the same records, so a copy laid out otherwise than those the SHA-256 name
/// is the same file to the land.
pub const INPUT_RECORDS: [(ModernDat, &str); 4] = [
    (ModernDat::Cell, "ac1_cell_records"),
    (ModernDat::Portal, "ac1_portal_records"),
    (ModernDat::Local, "ac1_local_records"),
    (ModernDat::HighRes, "ac1_highres_records"),
];

/// The records digest of the data file at `path`, in hex; `None` for one that doesn't read.
fn records_of(path: &Path) -> Option<String> {
    let f = dereth_dat::DatFile::open(path).ok()?;
    let d = dereth_dat::overlay::records_digest(&f).ok()?;
    Some(dereth_dat::overlay::hex(&d))
}

/// Where the SHA-256 of files already hashed is kept, by each file's path, length and time of
/// change, so a land and its inputs (more than a gigabyte) are hashed again only when they change.
fn hash_cache() -> PathBuf {
    std::env::temp_dir().join("lyceum-file-hashes.tsv")
}

/// A file's SHA-256, read through: `None` when it doesn't read.
fn sha256_of(path: &Path) -> Option<String> {
    let meta = std::fs::metadata(path).ok()?;
    let when = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_nanos());
    let whole = std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
    let key = format!("{}\t{}\t{when}\t", whole.display(), meta.len());
    let cache = hash_cache();
    let whole_hash = |h: &str| h.len() == 64 && h.bytes().all(|b| b.is_ascii_hexdigit());
    if let Some(found) = std::fs::read_to_string(&cache).ok().and_then(|t| {
        t.lines().rev().find_map(|l| {
            l.strip_prefix(key.as_str())
                .filter(|h| whole_hash(h))
                .map(str::to_owned)
        })
    }) {
        return Some(found);
    }
    let mut h = Sha256::new();
    std::io::copy(&mut std::fs::File::open(path).ok()?, &mut h).ok()?;
    let hex: String = h.finalize().iter().map(|b| format!("{b:02x}")).collect();
    // One write a line, so lines written at once by several builders don't run into each other.
    use std::io::Write as _;
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&cache)
    {
        let _ = f.write_all(format!("{key}{hex}\n").as_bytes());
    }
    Some(hex)
}

/// Refused unless the player's own AC1 files in `dats` are those the repository's land is built
/// over: each one of the copies `[land]`'s `ac1_*_sha256` names (a SHA-256, or a list of them),
/// or one holding the records `ac1_*_records` names, however laid out. Each that isn't is named,
/// with what was expected and found. A repository that pins none of them (or no land) checks
/// nothing.
///
/// # Errors
/// Any pinned file that isn't the one named.
pub fn check_inputs(repo: &Repo, dats: &Path) -> Result<(), String> {
    let world = world_table(repo)?;
    let Some(land) = world.get("land").and_then(toml::Value::as_table) else {
        return Ok(());
    };
    let mut wrong = Vec::new();
    for ((role, key), (_, records_key)) in INPUT_FILES.into_iter().zip(INPUT_RECORDS) {
        let expected: Vec<&str> = match land.get(key) {
            Some(toml::Value::String(s)) => vec![s.as_str()],
            Some(toml::Value::Array(a)) => a.iter().filter_map(toml::Value::as_str).collect(),
            _ => continue,
        };
        let records = land.get(records_key).and_then(toml::Value::as_str);
        let path = role.in_dir(dats);
        let found = sha256_of(&path);
        let same = found.as_deref().is_some_and(|f| expected.contains(&f))
            || records.is_some_and(|r| records_of(&path).as_deref() == Some(r));
        if !same {
            wrong.push(format!(
                "  {}: expected {}{}, found {}",
                role.file_name(),
                expected.join(" or "),
                records.map_or_else(String::new, |r| format!(" (or the records {r})")),
                found.as_deref().unwrap_or("no file")
            ));
        }
    }
    if wrong.is_empty() {
        return Ok(());
    }
    Err(format!(
        "{} aren't the files {}'s land is built over, so its land wouldn't be the one the server sends:\n{}\nUse acclient 00.00.11.6096's own files.",
        dats.display(),
        repo.path.display(),
        wrong.join("\n")
    ))
}

/// Refused unless `overlay` is the land the repository pins (`[land]`): each of its four files
/// as the pins say, the expected and found SHA-256 of each that isn't named, with the command that
/// builds the land from the pins. A repository that pins no land takes none (`overlay` `None`).
///
/// # Errors
/// A land pinned and none given, one given and none pinned, or one that isn't the pinned land.
pub fn check_land(repo: &Repo, overlay: Option<&Path>) -> Result<(), String> {
    // From source format 2 a world names its land by format and recipe, and the land says what it
    // is in its overlay.
    if let Some(asked) =
        dereth_pack::land::read(&repo.path)?.filter(dereth_pack::land::WorldLand::by_format)
    {
        let Some(overlay) = overlay else {
            return Err(format!(
                "{} is built on a converted land: give its overlay folder (--on <folder>)",
                repo.path.display()
            ));
        };
        let built = dereth_pack::land::BuiltLand::read(overlay)?.ok_or_else(|| {
            format!(
                "{} says no land it is (its portal overlay has no land record): build the land for {}:\n  dereth-art newdereth-world --world {} --dats <AC1 install> --ac2-dats <AC2 install> --out <folder>",
                overlay.display(),
                repo.path.display(),
                repo.path.display(),
            )
        })?;
        return match built.mismatch(&asked) {
            None => Ok(()),
            Some(why) => Err(format!(
                "{} isn't a land {} can be served on: {why}:\n  dereth-art newdereth-world --world {} --dats <AC1 install> --ac2-dats <AC2 install> --out <folder>",
                overlay.display(),
                repo.path.display(),
                repo.path.display(),
            )),
        };
    }
    let world = world_table(repo)?;
    // A land is pinned by its files' hashes: a `[land]` that pins none (a ledger alone) takes none.
    let land = world
        .get("land")
        .and_then(toml::Value::as_table)
        .filter(|l| LAND_FILES.iter().any(|(_, key)| l.contains_key(*key)));
    let (land, overlay) = match (land, overlay) {
        (None, None) => return Ok(()),
        (None, Some(o)) => {
            return Err(format!(
                "{} pins no land, so it takes no overlay ({})",
                repo.path.display(),
                o.display()
            ))
        }
        (Some(_), None) => {
            return Err(format!(
                "{} is built on a converted land: give its overlay folder (--on <folder>)",
                repo.path.display()
            ))
        }
        (Some(l), Some(o)) => (l, o),
    };
    let mut wrong = Vec::new();
    for (file, key) in LAND_FILES {
        let expected = land.get(key).and_then(toml::Value::as_str).unwrap_or("");
        let found = sha256_of(&overlay.join(file));
        if found.as_deref() != Some(expected) {
            wrong.push(format!(
                "  {file}: expected {expected}, found {}",
                found.as_deref().unwrap_or("no file")
            ));
        }
    }
    if wrong.is_empty() {
        return Ok(());
    }
    // The converter reads the rest of what it needs from the repository's `[land]`.
    let s = |k: &str| land.get(k).and_then(toml::Value::as_str).unwrap_or("");
    Err(format!(
        "{} isn't the land {} pins:\n{}\nBuild it from the pins, with the converter at dereth commit {}:\n  {} --world {} --dats <AC1 install> --ac2-dats <AC2 install> --out <folder>",
        overlay.display(),
        repo.path.display(),
        wrong.join("\n"),
        s("converter_commit"),
        s("converter"),
        repo.path.display(),
    ))
}

/// Refused when the repository's `world.lock` holds a merge's conflict markers: it is regenerated
/// (`lyceum lock`, [`crate::lock_merge::rebuild`]), never put right by hand; `land` is the land
/// the command is to name.
///
/// # Errors
/// A lockfile in conflict, with the command that regenerates it.
pub fn check_lock(repo: &Repo, land: Option<&Path>) -> Result<(), String> {
    let lock = repo.path.with_file_name("world.lock");
    if std::fs::read_to_string(&lock).is_ok_and(|t| t.lines().any(|l| l.starts_with("<<<<<<<"))) {
        return Err(format!(
            "{} holds a merge's conflict: regenerate it, never by hand: lyceum lock {} --dats <client folder>{}",
            lock.display(),
            repo.path.display(),
            land.map_or_else(String::new, |l| format!(" --on {}", l.display()))
        ));
    }
    Ok(())
}

/// The moment the repository's world's calendar starts, in UTC (`2026-12-01T00:00:00Z`): its
/// `[calendar] starts_at` once it has launched, else the first moment of the month its base opens
/// (`[base] month`); `None` when it names neither.
///
/// # Errors
/// A world file that doesn't read.
pub fn launched_at(repo: &Repo) -> Result<Option<String>, String> {
    let world = world_table(repo)?;
    let s = |table: &str, key: &str| {
        world
            .get(table)
            .and_then(|t| t.get(key))
            .and_then(toml::Value::as_str)
            .map(str::trim)
            .filter(|v| !v.is_empty())
            .map(str::to_owned)
    };
    Ok(s("calendar", "starts_at")
        .or_else(|| s("base", "month").map(|m| format!("{m}-01T00:00:00Z"))))
}

/// What a repository's own starting areas are named by: a point of interest named this and the
/// area's name (`Start: Arwic`), as the server finds them, case aside.
pub const START_PREFIX: &str = "Start: ";

/// A spot of one of a repository's own starting areas: the point of interest `Start: <area>` (or
/// `Start: <area> #<n>`, another spot of it), and the destination of the weenie it names (its
/// cell, its place in the cell's landblock and its turn, `w x y z`), when that weenie has one.
#[derive(Clone, Debug, PartialEq)]
pub struct WorldStart {
    pub area: String,
    /// The point's own name (`Start: Arwic #2`) and the weenie it names.
    pub point: String,
    pub class: i64,
    pub cell: Option<u32>,
    pub at: Option<[f64; 3]>,
    pub turn: Option<[f64; 4]>,
}

/// The spots of the repository's own starting areas, by their points' names (case aside), each as
/// the newest layer that sets it has it: where a world that starts its characters from its own
/// points puts them ([`start_for`]).
#[must_use]
pub fn world_starts(repo: &Repo) -> Vec<WorldStart> {
    let mut starts: std::collections::BTreeMap<String, (String, String, i64)> =
        std::collections::BTreeMap::new();
    type Place = (i64, Option<[f64; 3]>, Option<[f64; 4]>);
    let mut places: std::collections::BTreeMap<i64, Place> = std::collections::BTreeMap::new();
    for pack in repo.layers.iter().flat_map(|l| &l.packs) {
        for text in pack.files.values() {
            // Only a point of interest, a weenie with a destination or a removal is read.
            if !text.contains("[[poi]]")
                && !text.contains("Destination")
                && !text.contains("[[remove]]")
            {
                continue;
            }
            let Ok(t) = toml::from_str::<toml::Table>(text) else {
                continue;
            };
            let rows = |kind: &str| {
                t.get(kind)
                    .and_then(toml::Value::as_array)
                    .into_iter()
                    .flatten()
                    .filter_map(toml::Value::as_table)
            };
            for poi in rows("poi") {
                let (Some(name), Some(class)) = (
                    poi.get("name").and_then(toml::Value::as_str),
                    poi.get("weenie_class_id").and_then(toml::Value::as_integer),
                ) else {
                    continue;
                };
                if let Some(area) = dereth_assets::tables::world_start_area(name) {
                    starts.insert(
                        name.to_lowercase(),
                        (area.to_owned(), name.to_owned(), class),
                    );
                }
            }
            // A patch's `[[remove]]` of a point (`poi <name>`, the name in lower case).
            for r in rows("remove") {
                let named = r.get("item").into_iter().chain(
                    r.get("items")
                        .and_then(toml::Value::as_array)
                        .into_iter()
                        .flatten(),
                );
                for item in named.filter_map(toml::Value::as_str) {
                    if let Some(name) = item.strip_prefix("poi ") {
                        starts.remove(name);
                    }
                }
            }
            for weenie in rows("weenie") {
                let destination = weenie.get("position").and_then(|p| p.get("Destination"));
                let (Some(class), Some(cell)) = (
                    weenie.get("class").and_then(toml::Value::as_integer),
                    destination
                        .and_then(|d| d.get("cell"))
                        .and_then(toml::Value::as_integer),
                ) else {
                    continue;
                };
                let numbers = |field: &str| -> Option<Vec<f64>> {
                    destination
                        .and_then(|d| d.get(field))
                        .and_then(toml::Value::as_array)
                        .map(|a| {
                            a.iter()
                                .filter_map(|x| {
                                    x.as_float().or_else(|| x.as_integer().map(|i| i as f64))
                                })
                                .collect()
                        })
                };
                let at = numbers("at").and_then(|v| <[f64; 3]>::try_from(v).ok());
                let turn = numbers("rotation").and_then(|v| <[f64; 4]>::try_from(v).ok());
                places.insert(class, (cell, at, turn));
            }
        }
    }
    starts
        .into_values()
        .map(|(area, point, class)| {
            let place = places.get(&class);
            WorldStart {
                area,
                point,
                class,
                cell: place.and_then(|(c, _, _)| u32::try_from(*c).ok()),
                at: place.and_then(|(_, a, _)| *a),
                turn: place.and_then(|(_, _, t)| *t),
            }
        })
        .collect()
}

/// The start of a character who chose starter area `area`, as the server picks it: the world's own
/// of that name (case aside), else its first by name; `None` when it has none.
#[must_use]
pub fn start_for<'a>(starts: &'a [WorldStart], area: &str) -> Option<&'a WorldStart> {
    starts
        .iter()
        .find(|s| s.area.eq_ignore_ascii_case(area))
        .or_else(|| starts.first())
}

/// The landblock of the repository's first starting area, where new characters appear: the
/// destination of the weenie its first `Start: <name>` point of interest names, as the newest layer
/// that sets each has it. `None` when it has none.
#[must_use]
pub fn start_landblock(repo: &Repo) -> Option<u16> {
    world_starts(repo)
        .iter()
        .find_map(|s| s.cell)
        .and_then(|cell| u16::try_from(cell >> 16).ok())
}

/// The repository's key: its world file's, else its folder's name.
///
/// # Errors
/// A world file that doesn't read.
pub fn key_of(repo: &Repo) -> Result<String, String> {
    let world = world_table(repo)?;
    Ok(world
        .get("key")
        .and_then(toml::Value::as_str)
        .map(str::to_owned)
        .or_else(|| {
            repo.path
                .parent()
                .and_then(|p| p.file_name())
                .map(|n| n.to_string_lossy().into_owned())
        })
        .unwrap_or_default())
}

/// The world builder's world of `repo` at layer `layer`: every layer's packs up to it, in order,
/// over the land `land` (checked: [`check_land`]), its build going to `out`. Its files are the end
/// of retail's, which the land is built over; the rules the repository plays are its own
/// ([`Repo::era`]).
///
/// # Errors
/// A layer that can't be shown, two packs of one name (the world builder names what it makes by
/// pack), or a land that isn't the one pinned.
pub fn world_of(
    repo: &Repo,
    layer: usize,
    land: Option<&Path>,
    out: &Path,
) -> Result<World, String> {
    if layer >= repo.shown_layers() {
        return Err(format!(
            "{}: the world after a checkpoint comes from its pinned release, which Lyceum doesn't edit",
            repo.layers.get(layer).map_or("?", |l| l.id.as_str())
        ));
    }
    check_land(repo, land)?;
    let mut packs: Vec<PathBuf> = Vec::new();
    let mut names: Vec<&str> = Vec::new();
    let mut overrides = Vec::new();
    for l in repo.layers.iter().take(layer + 1) {
        // What a layer sets stands over what the layers before it set, as with the rows: its
        // land and records are the world's from then on. Between its own packs its word stands.
        overrides.extend(l.overrides.iter().cloned());
        for (over, p) in names
            .iter()
            .flat_map(|n| l.packs.iter().map(move |p| (n, p)))
        {
            overrides.push(dereth_pack::conflict::Override {
                pack: p.name.clone(),
                over: (*over).to_owned(),
                items: None,
                at: crate::error::Loc::new(&repo.path, 1),
            });
        }
        for p in &l.packs {
            if names.contains(&p.name.as_str()) {
                return Err(format!(
                    "two packs are named {}: the world builder names what it makes by its pack, so a repository's pack names are its own (in {})",
                    p.name, l.id
                ));
            }
            names.push(&p.name);
            packs.push(p.dir.clone());
        }
    }
    Ok(World {
        path: repo.path.clone(),
        key: key_of(repo)?,
        era: EraId::Eor,
        packs,
        imports: land.map(Path::to_path_buf).into_iter().collect(),
        out: out.to_path_buf(),
        ids: std::collections::BTreeMap::new(),
        overrides,
        base: None,
        lineage: Vec::new(),
        land_steps: None,
        starts_at: None,
    })
}

/// A world that begins at a month of another, as the world builder has it.
#[derive(Clone, Debug)]
pub struct Begun {
    pub world: World,
    /// The last of its packs, when it isn't in the world yet: its newest update has none.
    pub new_pack: Option<NewPack>,
    /// The update what is changed goes in: the newest, by its id.
    pub update: String,
}

/// A pack an update of a world is to get, once something is to be kept in it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NewPack {
    /// Its folder.
    pub dir: PathBuf,
    /// What its `pack.toml` says.
    pub header: String,
    /// The file of the update that lists its packs.
    pub patch: PathBuf,
}

impl NewPack {
    /// Puts the pack in its world, with nothing in it but what it says of itself, and answers the
    /// files written. What another program put there meanwhile, the same pack, stays.
    ///
    /// # Errors
    /// An update's file that doesn't read, or a file that can't be written.
    pub fn write(&self) -> Result<Vec<PathBuf>, String> {
        let failed = |p: &Path, e: std::io::Error| format!("{}: {e}", p.display());
        let mut written = Vec::new();
        let header = self.dir.join("pack.toml");
        if !header.is_file() {
            std::fs::create_dir_all(&self.dir).map_err(|e| failed(&self.dir, e))?;
            std::fs::write(&header, &self.header).map_err(|e| failed(&header, e))?;
            written.push(header);
        }
        let text = std::fs::read_to_string(&self.patch).map_err(|e| failed(&self.patch, e))?;
        let mut doc: toml_edit::DocumentMut = text
            .parse()
            .map_err(|e| format!("{}: {e}", self.patch.display()))?;
        new_pack::list(&mut doc, &self.patch, &named(&self.dir))?;
        let now = doc.to_string();
        if now != text {
            std::fs::write(&self.patch, now).map_err(|e| failed(&self.patch, e))?;
            written.push(self.patch.clone());
        }
        Ok(written)
    }
}

/// The name of the folder `p`.
fn named(p: &Path) -> String {
    (p.file_name().unwrap_or_default().to_string_lossy()).into_owned()
}

/// The world builder's world of `world_toml`, a world that begins at a month of another
/// ([`dereth_pack::begun`]): the packs of its own updates, in order, over the files of that month,
/// its build going to `out`. `month` is the folder of an overlay that makes the files of the client
/// of `era` those of the month; `None` where they are as they came. The months themselves bring no land and no
/// records, only rows, so none of their packs is among the world's. `None` for a world that
/// begins in no other.
///
/// Where the newest of its updates has no pack, the last of the world's is one it is to get
/// ([`NewPack`]), called and described as Edit Content does it.
///
/// # Errors
/// A world that doesn't read, one with no update of its own yet, or two packs of one name.
pub fn begun_world(
    world_toml: &Path,
    (era, month): (EraId, Option<&Path>),
    out: &Path,
) -> Result<Option<Begun>, String> {
    let lineage = Lineage::read_world_file::<Repository>(&DiskStore, world_toml)
        .map_err(|e| e.to_string())?;
    if lineage.begun.is_none() {
        return Ok(None);
    }
    let table = |path: &Path| -> Result<toml::Table, String> {
        let said = |e: &dyn std::fmt::Display| format!("{}: {e}", path.display());
        let text = std::fs::read_to_string(path).map_err(|e| said(&e))?;
        toml::from_str(&text).map_err(|e| said(&e))
    };
    let top = table(world_toml)?;
    let home = world_toml.parent().unwrap_or(Path::new("."));
    let own = || lineage.layers.iter().filter(|l| l.world == home);
    let Some(newest) = own().next_back() else {
        return Err(format!(
            "{} has no update of its own yet",
            world_toml.display()
        ));
    };
    let mut world = World {
        path: world_toml.to_path_buf(),
        key: (top.get("key").and_then(toml::Value::as_str))
            .unwrap_or_default()
            .to_owned(),
        era,
        packs: Vec::new(),
        imports: month.map(Path::to_path_buf).into_iter().collect(),
        out: out.to_path_buf(),
        ids: std::collections::BTreeMap::new(),
        overrides: Vec::new(),
        base: None,
        lineage: Vec::new(),
        land_steps: None,
        starts_at: None,
    };
    let new_pack = newest.packs.is_empty().then(|| {
        let taken = |n: &str| (lineage.layers.iter().flat_map(|l| &l.packs)).any(|p| named(p) == n);
        let name = new_pack::name(&newest.id, "", &taken);
        // The license is that of the world it all began with.
        let base = lineage.layers.first().and_then(|l| l.packs.first());
        let base = base.and_then(|p| table(&p.join("pack.toml")).ok());
        let author = top.get("authors").and_then(toml::Value::as_array);
        let author = author.and_then(|a| a.last()?.as_str());
        let title = newest.patch.as_ref().map(|p| p.title.as_str());
        let title = title.filter(|t| !t.is_empty()).unwrap_or(&newest.id);
        NewPack {
            header: new_pack::header(&name, &base.unwrap_or_default(), author, title).to_string(),
            dir: newest.dir.join(dereth_pack::lineage::PACKS).join(name),
            patch: newest.dir.join("patch.toml"),
        }
    });
    for l in own() {
        world.overrides.extend(l.overrides.iter().cloned());
        let new = new_pack
            .iter()
            .map(|n| &n.dir)
            .filter(|_| l.id == newest.id);
        for p in l.packs.iter().chain(new) {
            let before: Vec<String> = world.packs.iter().map(|p| named(p)).collect();
            if before.contains(&named(p)) {
                return Err(format!("two packs are named {} (in {})", named(p), l.id));
            }
            let later = before
                .into_iter()
                .map(|over| dereth_pack::conflict::Override {
                    pack: named(p),
                    over,
                    items: None,
                    at: crate::error::Loc::new(world_toml, 1),
                });
            world.overrides.extend(later);
            world.packs.push(p.clone());
        }
    }
    Ok(Some(Begun {
        world,
        new_pack,
        update: newest.id.clone(),
    }))
}

/// World repository `world_toml` opened to edit as the editor opens it: its world at its newest
/// layer over land `land` ([`world_of`], building into `out`), the player's files `dats` checked
/// against its pins ([`check_inputs`]), with the server's `schema`, and its newest layer the one
/// edited ([`crate::edit::Session::open_repository`]), so that its spawns are written as that
/// layer's placement rows. `pack` names the pack edits go into, as for any world.
///
/// # Errors
/// A lockfile in conflict, a land or files that aren't the repository's, a world that doesn't
/// open, or a layer that can't be edited.
pub fn open_to_edit(
    world_toml: &Path,
    dats: &Path,
    land: Option<&Path>,
    out: &Path,
    pack: Option<&str>,
    schema: crate::content::Schema,
) -> Result<crate::edit::Session, String> {
    let repo = Repo::open(world_toml)?;
    check_lock(&repo, land)?;
    let layer = repo
        .shown_layers()
        .checked_sub(1)
        .ok_or_else(|| format!("{}: no layer can be edited", repo.path.display()))?;
    let world = world_of(&repo, layer, land, out)?;
    check_inputs(&repo, dats)?;
    let mut s =
        crate::edit::Session::open_world(world, dats, pack, None).map_err(|e| e.to_string())?;
    s.set_schema(Some(schema));
    s.open_repository(&repo, layer).map_err(|e| e.to_string())?;
    Ok(s)
}
