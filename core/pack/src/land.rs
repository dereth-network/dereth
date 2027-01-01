//! A world repository's land, from source format 2 on: what `world.toml`'s `[land]` asks of the
//! land a world is served on, and what a built land says it is.
//!
//! A land is made from a server owner's (or a player's) own installs by a converter, and never
//! kept in a repository. From format 2 a world names the land it needs by what makes it, not by
//! the bytes made:
//!
//! - **its format** (`land_format`): what the world's rows depend on (cell ids, dungeon places,
//!   collision, floors). A converter makes one format; it builds a world's land only when the
//!   world asks for that format.
//! - **its recipe** ([`recipe_digest`]): the converter's arguments and the bytes of every file
//!   they name, numbered in the world's recipe ledger (`[land] recipes`).
//!
//! A built land is numbered by the converter's own revision (any change to what it makes) and the
//! recipe's generation ([`land_number`]): the same number on every machine for the same land. The
//! land's overlay names its world by that number and by what the land holds
//! (`dereth_dat::overlay::land_content_world`), so a client that built the land itself and a server
//! that did are on the same land exactly when their world names agree, and a land built again
//! holding other content is another world. The built land says all of it in its portal overlay's
//! [`LAND_RECORD`]; its named places are its [`PLACES_RECORD`]. A land built before those records
//! said the same in two files beside its containers, [`BUILT`] and [`PLACES_FILE`], which are
//! still read when the records are not there.

use std::path::{Path, PathBuf};

use dereth_dat::{DatError, DatFile, DatFolder, DiskFolder, ModernDat};
use dereth_primitives::DataId;

use crate::symbol::is_inside;

/// The options of a world's `converter_args` whose value is a file of the repository.
pub const FILE_OPTIONS: [&str; 6] = [
    "--vaults",
    "--placements",
    "--start",
    "--vista",
    "--scenery-omit",
    "--objects",
];

/// The source format from which a world names its land by format and recipe.
pub const LAND_BY_FORMAT: u32 = 2;

/// Recipe generations a world may have: the land number keeps the recipe's generation below this
/// ([`land_number`]).
pub const RECIPES: u32 = 1000;

/// The file a land built before [`LAND_RECORD`] held beside its containers: what land it is.
/// Read only when the portal overlay holds no such record.
pub const BUILT: &str = "land.toml";

/// The portal overlay's record that says what land it is ([`BuiltLand::record`]): in the
/// material-instance range, below the scenery layer's tiles, where the game's files hold nothing.
pub const LAND_RECORD: u32 = 0x1800_0001;

/// The portal overlay's record holding the world's named places: a places document
/// (`dereth-places-store`), whole ([`places_record`]).
pub const PLACES_RECORD: u32 = 0x1800_0002;

/// The file an overlay folder names its world's places in when its portal overlay holds no
/// [`PLACES_RECORD`]: a land built before the record, or a world made by a builder.
pub const PLACES_FILE: &str = "places.tsv";

/// The records' format version, each record's second word.
pub const RECORD_VERSION: u32 = 1;

const LAND_MAGIC: u32 = u32::from_le_bytes(*b"LAND");
const PLACES_MAGIC: u32 = u32::from_le_bytes(*b"PLCS");

/// What a world's `world.toml` asks of its land.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorldLand {
    /// The world's source format.
    pub format_version: u32,
    /// The world's key (`key`).
    pub key: String,
    /// The land format the world needs (`[land] land_format`); `None` before format 2.
    pub land_format: Option<u32>,
    /// The converter's arguments as the world gives them (`[land] converter_args`).
    pub converter_args: Vec<String>,
    /// The digest of the arguments and the files they name ([`recipe_digest`]); zero before
    /// format 2.
    pub recipe: [u8; 32],
    /// The recipe ledger (`[land] recipes`), in the repository's folder; `None` before format 2.
    pub recipes: Option<PathBuf>,
}

impl WorldLand {
    /// Whether the world names its land by format and recipe (format 2 on) rather than by its
    /// exact bytes.
    #[must_use]
    pub const fn by_format(&self) -> bool {
        self.format_version >= LAND_BY_FORMAT
    }

    /// The recipe's digest, as hex.
    #[must_use]
    pub fn recipe_hex(&self) -> String {
        dereth_dat::generations::hex(&self.recipe)
    }
}

/// Whether world repository `world` stands on a land of its own, which its `[land]` names by its
/// format or its built files, rather than on the game's.
#[must_use]
pub fn is_own(world: &Path) -> bool {
    std::fs::read_to_string(world)
        .ok()
        .and_then(|t| toml::from_str::<toml::Table>(&t).ok())
        .and_then(|t| {
            let land = t.get("land")?.as_table()?;
            Some(land.keys().any(|k| {
                k == "land_format" || k == "content_sha256" || k.ends_with("_overlay_sha256")
            }))
        })
        .unwrap_or(false)
}

/// The land world `world` (a `world.toml`) asks for; `None` for a world with no `[land]`.
///
/// # Errors
/// A file that does not read, a `[land]` whose keys are not what they should be, or a file its
/// arguments name that does not read.
pub fn read(world: &Path) -> Result<Option<WorldLand>, String> {
    let text = std::fs::read_to_string(world).map_err(|e| format!("{}: {e}", world.display()))?;
    of_text(&text, world.parent().unwrap_or(Path::new(".")))
        .map_err(|e| format!("{}: {e}", world.display()))
}

/// The land a `world.toml` reading `text` asks for, its files read from `folder`.
///
/// # Errors
/// As [`read`].
pub fn of_text(text: &str, folder: &Path) -> Result<Option<WorldLand>, String> {
    of_text_reading(text, folder, &|name| {
        let path = folder.join(name);
        std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))
    })
}

/// `name`, a file that `[land]` names, when it is one of the repository's.
fn inside(name: &str) -> Result<&str, String> {
    let why = || format!("[land] names {name}, outside the repository");
    is_inside(name).then_some(name).ok_or_else(why)
}

/// The land a `world.toml` reading `text` asks for, in the repository folder `folder`, each file
/// its arguments name read by `read` (by its name there).
///
/// # Errors
/// As [`read`].
fn of_text_reading(
    text: &str,
    folder: &Path,
    read: &dyn Fn(&str) -> Result<Vec<u8>, String>,
) -> Result<Option<WorldLand>, String> {
    let doc: toml::Table = toml::from_str(text).map_err(|e| e.to_string())?;
    let Some(land) = doc.get("land").and_then(toml::Value::as_table) else {
        return Ok(None);
    };
    let format_version = match doc.get("format_version") {
        None => 0,
        Some(v) => v
            .as_integer()
            .and_then(|v| u32::try_from(v).ok())
            .ok_or("format_version must be a nonnegative integer")?,
    };
    let key = doc
        .get("key")
        .and_then(toml::Value::as_str)
        .unwrap_or_default()
        .to_owned();
    let converter_args = match land.get("converter_args") {
        None => Vec::new(),
        Some(v) => v
            .as_array()
            .and_then(|a| {
                a.iter()
                    .map(|x| x.as_str().map(str::to_owned))
                    .collect::<Option<Vec<_>>>()
            })
            .ok_or("[land] converter_args is not a list of words")?,
    };
    let by_format = format_version >= LAND_BY_FORMAT;
    let land_format = if by_format {
        let f = land
            .get("land_format")
            .ok_or("[land] names no land_format, which a world of format 2 must")?;
        Some(
            f.as_integer()
                .and_then(|v| u32::try_from(v).ok())
                .ok_or("[land] land_format must be a nonnegative integer")?,
        )
    } else {
        None
    };
    let recipes = if by_format {
        let r = land
            .get("recipes")
            .and_then(toml::Value::as_str)
            .ok_or("[land] names no recipes ledger, which a world of format 2 must")?;
        Some(folder.join(inside(r)?))
    } else {
        None
    };
    // Only a world that names its land by recipe has one: before format 2 the files its arguments
    // name are read by the converter alone.
    let recipe = if by_format {
        recipe_digest(&converter_args, &|name| read(inside(name)?))?
    } else {
        [0; 32]
    };
    Ok(Some(WorldLand {
        format_version,
        key,
        land_format,
        converter_args,
        recipe,
        recipes,
    }))
}

/// The file a world's release carries its land's recipe in ([`Recipe`]), so a land is built from
/// the release alone, without the world's repository.
pub const RECIPE: &str = "land-recipe.json";

/// The world file's name in a repository and in a [`Recipe`].
pub const WORLD_FILE: &str = "world.toml";

/// A land's recipe on its own: the world file, every file its converter's arguments name and its
/// ledger, by each one's path in the repository (`/`-separated), as text. Written into a folder
/// ([`Recipe::write_into`]), it is a world the converter builds the land from as it builds it from
/// the repository.
#[derive(Debug, Clone, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub struct Recipe {
    pub files: std::collections::BTreeMap<String, String>,
}

impl Recipe {
    /// The recipe of the world whose world file is `world`, read from its folder: the world file,
    /// each file a [`FILE_OPTIONS`] option of `[land] converter_args` names, and the ledger
    /// (`[land] recipes`, or `ledger` before format 2) when there is one.
    ///
    /// # Errors
    /// A world file with no `[land]`, a file that doesn't read or isn't text, or a name that
    /// leaves the repository.
    pub fn of_world(world: &Path) -> Result<Self, String> {
        let folder = world.parent().unwrap_or(Path::new("."));
        let text =
            std::fs::read_to_string(world).map_err(|e| format!("{}: {e}", world.display()))?;
        let doc: toml::Table =
            toml::from_str(&text).map_err(|e| format!("{}: {e}", world.display()))?;
        let land = doc
            .get("land")
            .and_then(toml::Value::as_table)
            .ok_or_else(|| format!("{}: no [land]", world.display()))?;
        let mut files = std::collections::BTreeMap::from([(WORLD_FILE.to_owned(), text.clone())]);
        let mut take = |name: &str, needed: bool| -> Result<(), String> {
            inside(name).map_err(|e| format!("{}: {e}", world.display()))?;
            let path = folder.join(name);
            match std::fs::read(&path) {
                Ok(bytes) => {
                    let text = String::from_utf8(bytes)
                        .map_err(|_| format!("{}: not text", path.display()))?;
                    files.insert(name.to_owned(), text);
                    Ok(())
                }
                Err(e) if !needed && e.kind() == std::io::ErrorKind::NotFound => Ok(()),
                Err(e) => Err(format!("{}: {e}", path.display())),
            }
        };
        for key in ["recipes", "ledger"] {
            if let Some(name) = land.get(key).and_then(toml::Value::as_str) {
                take(name, false)?;
            }
        }
        let words: Vec<&str> = land
            .get("converter_args")
            .and_then(toml::Value::as_array)
            .map(|a| a.iter().filter_map(toml::Value::as_str).collect())
            .unwrap_or_default();
        let mut words = words.into_iter();
        while let Some(w) = words.next() {
            if FILE_OPTIONS.contains(&w) {
                if let Some(name) = words.next() {
                    take(name, true)?;
                }
            }
        }
        Ok(Self { files })
    }

    /// The recipe its [`RECIPE`] file's text says.
    ///
    /// # Errors
    /// Text that isn't a recipe, one with no world file, or a name that leaves the repository.
    pub fn parse(text: &str) -> Result<Self, String> {
        let recipe: Self = serde_json::from_str(text)
            .map_err(|e| format!("{RECIPE} is not a land recipe: {e}"))?;
        if !recipe.files.contains_key(WORLD_FILE) {
            return Err(format!("{RECIPE} holds no {WORLD_FILE}"));
        }
        if let Some(name) = recipe.files.keys().find(|n| !is_inside(n)) {
            return Err(format!("{RECIPE} names {name}, outside the repository"));
        }
        Ok(recipe)
    }

    /// The text of its [`RECIPE`] file: the same recipe always the same bytes.
    #[must_use]
    pub fn text(&self) -> String {
        let mut text = serde_json::to_string_pretty(self).unwrap_or_default();
        text.push('\n');
        text
    }

    /// The land its world file asks for, its files read from the recipe itself.
    ///
    /// # Errors
    /// A world file whose `[land]` doesn't read, or a file its arguments name that the recipe
    /// lacks.
    pub fn land(&self) -> Result<Option<WorldLand>, String> {
        let world = self
            .files
            .get(WORLD_FILE)
            .ok_or("the recipe holds no world file")?;
        of_text_reading(world, Path::new(""), &|name| {
            self.files
                .get(name)
                .map(|t| t.as_bytes().to_vec())
                .ok_or_else(|| format!("the recipe holds no {name}"))
        })
    }

    /// The digest a release names its land by ([`land_digest`]), for a world that names its land
    /// by format and recipe; `None` for one that doesn't.
    ///
    /// # Errors
    /// As [`Self::land`].
    pub fn release_digest(&self) -> Result<Option<String>, String> {
        Ok(self
            .land()?
            .filter(WorldLand::by_format)
            .map(|w| land_digest(w.land_format.unwrap_or_default(), &w.recipe_hex())))
    }

    /// Write its files into the folder `dir`, each at its path there: a world the converter builds
    /// the land from. Answers the world file.
    ///
    /// # Errors
    /// A name that leaves the folder, or a file that won't be written.
    pub fn write_into(&self, dir: &Path) -> Result<PathBuf, String> {
        for (name, text) in &self.files {
            if !is_inside(name) {
                return Err(format!("the recipe names {name}, outside its folder"));
            }
            let to = dir.join(name);
            if let Some(d) = to.parent() {
                std::fs::create_dir_all(d).map_err(|e| format!("{}: {e}", d.display()))?;
            }
            std::fs::write(&to, text).map_err(|e| format!("{}: {e}", to.display()))?;
        }
        Ok(dir.join(WORLD_FILE))
    }
}

/// The digest of a land's recipe: the converter's arguments `words`, in order, with the bytes of
/// each file a [`FILE_OPTIONS`] option names (`read` reads it by its name in the repository). Two
/// worlds with the same arguments and the same files have the same recipe, wherever they are
/// checked out.
///
/// # Errors
/// A file that does not read.
pub fn recipe_digest(
    words: &[String],
    read: &dyn Fn(&str) -> Result<Vec<u8>, String>,
) -> Result<[u8; 32], String> {
    // Each part a record of its own, tagged by what it is: the version, a word, a file's name, a
    // file's bytes.
    let mut parts: Vec<(u32, Vec<u8>)> = vec![(0, b"dereth land recipe 1".to_vec())];
    let mut words = words.iter();
    while let Some(w) = words.next() {
        parts.push((1, w.as_bytes().to_vec()));
        if FILE_OPTIONS.contains(&w.as_str()) {
            if let Some(name) = words.next() {
                parts.push((2, name.as_bytes().to_vec()));
                parts.push((3, read(name)?));
            }
        }
    }
    Ok(dereth_dat::generations::digest(
        parts.iter().map(|(tag, bytes)| (*tag, bytes.as_slice())),
    ))
}

/// The number of the land a converter of revision `revision` makes from a recipe of generation
/// `recipe` (1 the first): `revision × 1000 + recipe`. Either rising raises it, so a newer land
/// always has a higher number; no two lands share one.
///
/// # Errors
/// A recipe generation of [`RECIPES`] or more, or a number past the 32 bits a land's takes.
pub fn land_number(revision: u32, recipe: u32) -> Result<u32, String> {
    if recipe >= RECIPES {
        return Err(format!(
            "the world's recipe ledger numbers this recipe {recipe}: a world has at most {} recipes",
            RECIPES - 1
        ));
    }
    revision
        .checked_mul(RECIPES)
        .and_then(|n| n.checked_add(recipe))
        .ok_or_else(|| format!("land revision {revision} is past the numbers a land takes"))
}

/// The land digest a world's release names for a world of format 2 (`docs/formats/51-world-release.md`):
/// the SHA-256, as hex, of `dereth-world-land 2`, the land format and the recipe's digest, a line
/// each. It moves with the format or the recipe, and with nothing the land's provenance says, so a
/// host holding a land of that format and recipe ([`BuiltLand::release_digest`]) serves it.
#[must_use]
pub fn land_digest(format: u32, recipe_hex: &str) -> String {
    let text = format!(
        "dereth-world-land 2\nformat {format}\nrecipe {}\n",
        recipe_hex.to_ascii_lowercase()
    );
    dereth_dat::generations::hex(&dereth_dat::generations::digest([(0, text.as_bytes())]))
}

/// What a built land is, as its portal overlay's [`LAND_RECORD`] (or, for a land built before
/// it, its overlay folder's [`BUILT`]) says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BuiltLand {
    /// The land format it was made in.
    pub format: u32,
    /// The converter's revision that made it.
    pub revision: u32,
    /// Its recipe's digest, as hex.
    pub recipe: String,
    /// Its recipe's generation in the world's recipe ledger.
    pub recipe_generation: u32,
    /// Its number ([`land_number`]).
    pub land: u32,
    /// The world its overlay names (`<key> land <n> <c>`, or `<key> land <n>` for a land built
    /// before its name carried its content).
    pub world: String,
    /// The digest of the records it holds, as hex, whose first sixteen digits its world names.
    pub content: String,
}

impl BuiltLand {
    /// The file's text.
    #[must_use]
    pub fn text(&self) -> String {
        format!(
            "# What land this is: the converter wrote it with the overlay beside it.\n\
             format = {}\nrevision = {}\nrecipe = \"{}\"\nrecipe_generation = {}\nland = {}\n\
             world = \"{}\"\ncontent = \"{}\"\n",
            self.format,
            self.revision,
            self.recipe,
            self.recipe_generation,
            self.land,
            self.world.replace('\\', "\\\\").replace('"', "\\\""),
            self.content
        )
    }

    /// The land the overlay folder `dir` on disk holds ([`Self::read_in`]).
    ///
    /// # Errors
    /// As [`Self::read_in`].
    pub fn read(dir: &Path) -> Result<Option<Self>, String> {
        Self::read_in(&DiskFolder::new(dir))
    }

    /// The land the overlay folder `folder` holds, as its portal overlay's [`LAND_RECORD`] says,
    /// else its [`BUILT`]; `None` for a folder with neither (a land made before format 2, or no
    /// land).
    ///
    /// # Errors
    /// A record or file that is there but does not read.
    pub fn read_in(folder: &dyn DatFolder) -> Result<Option<Self>, String> {
        if let Some(bytes) = portal_record(folder, LAND_RECORD)? {
            return Self::from_record(&bytes)
                .map(Some)
                .map_err(|e| format!("{}: the land record: {e}", portal_path(folder).display()));
        }
        let Some(text) = folder_text(folder, BUILT)? else {
            return Ok(None);
        };
        Self::parse(&text)
            .map(Some)
            .map_err(|e| format!("{}: {e}", folder.path().join(BUILT).display()))
    }

    /// The land as its [`LAND_RECORD`] holds it (`docs/formats/52-converted-land.md`): every
    /// number a little-endian `u32`, every text a `u32` byte count and UTF-8.
    #[must_use]
    pub fn record(&self) -> Vec<u8> {
        let mut out = Vec::new();
        for v in [LAND_MAGIC, RECORD_VERSION, self.format, self.revision] {
            out.extend_from_slice(&v.to_le_bytes());
        }
        put_text(&mut out, &self.recipe);
        for v in [self.recipe_generation, self.land] {
            out.extend_from_slice(&v.to_le_bytes());
        }
        put_text(&mut out, &self.world);
        put_text(&mut out, &self.content);
        out
    }

    /// The land a [`LAND_RECORD`]'s bytes say.
    ///
    /// # Errors
    /// Bytes that are not a land record of [`RECORD_VERSION`], or that end early or run over.
    pub fn from_record(bytes: &[u8]) -> Result<Self, String> {
        let mut r = Reader(bytes);
        if r.u32()? != LAND_MAGIC {
            return Err("not a land record".into());
        }
        let version = r.u32()?;
        if version != RECORD_VERSION {
            return Err(format!("a land record of version {version}"));
        }
        let land = Self {
            format: r.u32()?,
            revision: r.u32()?,
            recipe: r.text()?,
            recipe_generation: r.u32()?,
            land: r.u32()?,
            world: r.text()?,
            content: r.text()?,
        };
        r.end()?;
        Ok(land)
    }

    /// The land a [`BUILT`] file's text says.
    ///
    /// # Errors
    /// A key missing or of the wrong kind.
    pub fn parse(text: &str) -> Result<Self, String> {
        let doc: toml::Table = toml::from_str(text).map_err(|e| e.to_string())?;
        let int = |k: &str| {
            doc.get(k)
                .and_then(toml::Value::as_integer)
                .and_then(|v| u32::try_from(v).ok())
                .ok_or_else(|| format!("no {k}"))
        };
        let string = |k: &str| {
            doc.get(k)
                .and_then(toml::Value::as_str)
                .map(str::to_owned)
                .ok_or_else(|| format!("no {k}"))
        };
        Ok(Self {
            format: int("format")?,
            revision: int("revision")?,
            recipe: string("recipe")?,
            recipe_generation: int("recipe_generation")?,
            land: int("land")?,
            world: string("world")?,
            content: string("content")?,
        })
    }

    /// The land digest a release names for this land ([`land_digest`]).
    #[must_use]
    pub fn release_digest(&self) -> String {
        land_digest(self.format, &self.recipe)
    }

    /// Whether this is a land world `w` can be served on: the format it needs, made from its
    /// recipe. `false` for a world that names its land by its bytes (before format 2).
    #[must_use]
    pub fn serves(&self, w: &WorldLand) -> bool {
        w.by_format()
            && w.land_format == Some(self.format)
            && self.recipe.eq_ignore_ascii_case(&w.recipe_hex())
    }

    /// Why this land isn't one world `w` can be served on, in a sentence; `None` when it is.
    #[must_use]
    pub fn mismatch(&self, w: &WorldLand) -> Option<String> {
        if !w.by_format() {
            return Some("the world names its land by its exact files, not by format".into());
        }
        match w.land_format {
            Some(f) if f != self.format => {
                return Some(format!(
                    "the world needs land format {f}, and this land is format {}: {}",
                    self.format,
                    if f > self.format {
                        "build it with a newer Dereth"
                    } else {
                        "the world is older than this Dereth: update the world"
                    }
                ))
            }
            _ => {}
        }
        (!self.recipe.eq_ignore_ascii_case(&w.recipe_hex())).then(|| {
            "the land was made from another recipe than the world's (its converter arguments or \
             their files changed): build it again"
                .to_owned()
        })
    }
}

/// A world's places document as its [`PLACES_RECORD`] holds it: the document whole, a `u32` byte
/// count and UTF-8, after the record's magic and version.
#[must_use]
pub fn places_record(document: &str) -> Vec<u8> {
    let mut out = Vec::new();
    for v in [PLACES_MAGIC, RECORD_VERSION] {
        out.extend_from_slice(&v.to_le_bytes());
    }
    put_text(&mut out, document);
    out
}

/// The places document a [`PLACES_RECORD`]'s bytes hold.
///
/// # Errors
/// Bytes that are not a places record of [`RECORD_VERSION`], or that end early or run over.
pub fn places_of_record(bytes: &[u8]) -> Result<String, String> {
    let mut r = Reader(bytes);
    if r.u32()? != PLACES_MAGIC {
        return Err("not a places record".into());
    }
    let version = r.u32()?;
    if version != RECORD_VERSION {
        return Err(format!("a places record of version {version}"));
    }
    let document = r.text()?;
    r.end()?;
    Ok(document)
}

/// The places document of the overlay folder `dir` on disk ([`places_in`]).
///
/// # Errors
/// As [`places_in`].
pub fn places(dir: &Path) -> Result<Option<String>, String> {
    places_in(&DiskFolder::new(dir))
}

/// The places document the overlay folder `folder` names its world's towns and landmarks in: its
/// portal overlay's [`PLACES_RECORD`], else its [`PLACES_FILE`]; `None` for a folder with neither.
///
/// # Errors
/// A record or file that is there but does not read as text.
pub fn places_in(folder: &dyn DatFolder) -> Result<Option<String>, String> {
    if let Some(bytes) = portal_record(folder, PLACES_RECORD)? {
        return places_of_record(&bytes)
            .map(Some)
            .map_err(|e| format!("{}: the places record: {e}", portal_path(folder).display()));
    }
    folder_text(folder, PLACES_FILE)
}

/// Where `folder`'s portal overlay is, for messages.
fn portal_path(folder: &dyn DatFolder) -> PathBuf {
    folder
        .path()
        .join(dereth_dat::overlay::container_name(ModernDat::Portal))
}

/// Record `id` of `folder`'s portal overlay; `None` for a folder without one, or an overlay
/// without the record.
fn portal_record(folder: &dyn DatFolder, id: u32) -> Result<Option<Vec<u8>>, String> {
    let name = dereth_dat::overlay::container_name(ModernDat::Portal);
    let storage = match folder.open(name) {
        Ok(s) => s,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(format!("{}: {e}", portal_path(folder).display())),
    };
    let file = DatFile::from_storage(portal_path(folder), storage)
        .map_err(|e| format!("{}: {e}", portal_path(folder).display()))?;
    match file.read(DataId(id)) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(DatError::NotFound(_)) => Ok(None),
        Err(e) => Err(format!(
            "{}: {id:#010X}: {e}",
            portal_path(folder).display()
        )),
    }
}

/// The file `name` of `folder`, as text; `None` when there is none.
fn folder_text(folder: &dyn DatFolder, name: &str) -> Result<Option<String>, String> {
    let path = folder.path().join(name);
    let file = match folder.open(name) {
        Ok(f) => f,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(format!("{}: {e}", path.display())),
    };
    let mut bytes = Vec::new();
    let mut chunk = [0u8; 4096];
    // The storage fills whole buffers only: past the last whole one, a byte at a time.
    while file.read_exact_at(bytes.len() as u64, &mut chunk).is_ok() {
        bytes.extend_from_slice(&chunk);
    }
    let mut byte = [0u8; 1];
    while file.read_exact_at(bytes.len() as u64, &mut byte).is_ok() {
        bytes.push(byte[0]);
    }
    String::from_utf8(bytes)
        .map(Some)
        .map_err(|_| format!("{}: not UTF-8 text", path.display()))
}

/// A text as the records hold it: a `u32` byte count and UTF-8.
fn put_text(out: &mut Vec<u8>, text: &str) {
    let len = u32::try_from(text.len()).expect("a text the records hold is under 4 GiB");
    out.extend_from_slice(&len.to_le_bytes());
    out.extend_from_slice(text.as_bytes());
}

/// The records' fields, read in order.
struct Reader<'a>(&'a [u8]);

impl Reader<'_> {
    fn take(&mut self, n: usize) -> Result<&[u8], String> {
        if self.0.len() < n {
            return Err("the record ends early".into());
        }
        let (head, rest) = self.0.split_at(n);
        self.0 = rest;
        Ok(head)
    }

    fn u32(&mut self) -> Result<u32, String> {
        let b = self.take(4)?;
        Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }

    fn text(&mut self) -> Result<String, String> {
        let n = usize::try_from(self.u32()?).map_err(|e| e.to_string())?;
        String::from_utf8(self.take(n)?.to_vec()).map_err(|_| "a text that is not UTF-8".into())
    }

    fn end(&self) -> Result<(), String> {
        if self.0.is_empty() {
            Ok(())
        } else {
            Err(format!("{} bytes past the record's end", self.0.len()))
        }
    }
}

#[cfg(test)]
mod tests {
    //! Behaviour: none (tooling: a world repository's land named by format and recipe)

    use super::*;

    fn world(text: &str, files: &[(&str, &str)]) -> (tempdir::Dir, Option<WorldLand>) {
        let dir = tempdir::Dir::new();
        for (name, body) in files {
            std::fs::write(dir.0.join(name), body).unwrap();
        }
        std::fs::write(dir.0.join("world.toml"), text).unwrap();
        let land = read(&dir.0.join("world.toml")).unwrap();
        (dir, land)
    }

    mod tempdir {
        pub struct Dir(pub std::path::PathBuf);
        impl Dir {
            pub fn new() -> Self {
                use std::sync::atomic::{AtomicU32, Ordering};
                static N: AtomicU32 = AtomicU32::new(0);
                let p = std::env::temp_dir().join(format!(
                    "dereth-pack-land-{}-{}",
                    std::process::id(),
                    N.fetch_add(1, Ordering::Relaxed)
                ));
                let _ = std::fs::remove_dir_all(&p);
                std::fs::create_dir_all(&p).unwrap();
                Self(p)
            }
        }
        impl Drop for Dir {
            fn drop(&mut self) {
                let _ = std::fs::remove_dir_all(&self.0);
            }
        }
    }

    #[test]
    fn a_land_with_a_format_or_built_files_is_the_worlds_own() {
        let dir = tempdir::Dir::new();
        let path = dir.0.join("world.toml");
        for (land, own) in [
            ("[land]\nland_format = 1", true),
            ("[land]\ncell_overlay_sha256 = \"00\"", true),
            ("[land]\ncontent_sha256 = \"00\"", true),
            // The game's own files, which a month of it is played on.
            ("[land]\ncell_iteration = 1593\ncell_sha256 = \"00\"", false),
            ("", false),
        ] {
            std::fs::write(&path, format!("lineage = []\n{land}\n")).unwrap();
            assert_eq!(is_own(&path), own, "{land}");
        }
        assert!(!is_own(&dir.0.join("none.toml")));
    }

    const FORMAT_2: &str = "format_version = 2\nkey = \"a-world\"\n[land]\nland_format = 3\n\
        recipes = \"recipes.tsv\"\nconverter_args = [\"--vaults\", \"vaults.txt\", \"--sky\", \"ac2\"]\n";

    #[test]
    fn a_format_2_world_names_its_land_by_format_and_by_a_recipe_of_its_arguments_and_files() {
        let (_d, land) = world(FORMAT_2, &[("vaults.txt", "a vault\n")]);
        let land = land.expect("a land");
        assert!(land.by_format());
        assert_eq!(land.land_format, Some(3));
        assert_eq!(land.key, "a-world");
        // The same arguments and files elsewhere: the same recipe.
        let (_e, again) = world(FORMAT_2, &[("vaults.txt", "a vault\n")]);
        assert_eq!(again.unwrap().recipe, land.recipe);
        // A file's bytes changed, or an argument: another recipe.
        let (_f, other) = world(FORMAT_2, &[("vaults.txt", "two vaults\n")]);
        assert_ne!(other.unwrap().recipe, land.recipe);
        let args = FORMAT_2.replace("\"ac2\"", "\"ac1\"");
        let (_g, other) = world(&args, &[("vaults.txt", "a vault\n")]);
        assert_ne!(other.unwrap().recipe, land.recipe);
    }

    #[test]
    fn a_format_2_world_must_name_its_land_format_and_recipe_ledger_and_a_format_1_world_need_not()
    {
        let no_format = FORMAT_2.replace("land_format = 3\n", "");
        let dir = tempdir::Dir::new();
        std::fs::write(dir.0.join("vaults.txt"), "v").unwrap();
        std::fs::write(dir.0.join("world.toml"), &no_format).unwrap();
        let e = read(&dir.0.join("world.toml")).unwrap_err();
        assert!(e.contains("land_format"), "{e}");
        let one = "format_version = 1\nkey = \"a-world\"\n[land]\nledger = \"g.tsv\"\n";
        let (_d, land) = world(one, &[]);
        let land = land.unwrap();
        assert!(!land.by_format());
        assert_eq!((land.land_format, land.recipes), (None, None));
    }

    const RECIPE_WORLD: &str = "format_version = 2\nkey = \"w\"\n[land]\nland_format = 1\n\
        recipes = \"land/recipes.tsv\"\n\
        converter_args = [\"--table\", \"fitted\", \"--vaults\", \"land/vaults.txt\", \"--start\", \"land/start.toml\"]\n";

    /// A world's recipe holds the world file, every file its arguments name and its ledger, and
    /// nothing else of the repository; written into another folder it asks for the same land.
    #[test]
    fn a_recipe_carries_the_world_file_and_the_files_its_land_is_built_from_alone() {
        let dir = tempdir::Dir::new();
        std::fs::create_dir_all(dir.0.join("land")).unwrap();
        for (name, body) in [
            ("land/vaults.txt", "a vault\n"),
            ("land/start.toml", "east = 1.0\n"),
            ("land/recipes.tsv", "1\tabc\n"),
            ("rows.txt", "not the land's"),
        ] {
            std::fs::write(dir.0.join(name), body).unwrap();
        }
        std::fs::write(dir.0.join("world.toml"), RECIPE_WORLD).unwrap();
        let recipe = Recipe::of_world(&dir.0.join("world.toml")).unwrap();
        assert_eq!(
            recipe.files.keys().collect::<Vec<_>>(),
            [
                "land/recipes.tsv",
                "land/start.toml",
                "land/vaults.txt",
                "world.toml"
            ]
        );
        let asked = read(&dir.0.join("world.toml")).unwrap().unwrap();
        let held = recipe.land().unwrap().unwrap();
        assert_eq!(
            (held.recipe, held.land_format, held.recipes),
            (
                asked.recipe,
                Some(1),
                Some(PathBuf::from("land/recipes.tsv"))
            )
        );
        assert_eq!(
            recipe.release_digest().unwrap(),
            Some(land_digest(1, &asked.recipe_hex()))
        );
        // Through its file and into a folder of its own: the same recipe, the same land.
        let again = Recipe::parse(&recipe.text()).unwrap();
        assert_eq!(again, recipe);
        let other = tempdir::Dir::new();
        let world = again.write_into(&other.0).unwrap();
        assert_eq!(read(&world).unwrap().unwrap().recipe, asked.recipe);
        assert!(!other.0.join("rows.txt").exists());
        // A file of the land's changed: another digest.
        std::fs::write(dir.0.join("land/vaults.txt"), "another vault\n").unwrap();
        let changed = Recipe::of_world(&dir.0.join("world.toml")).unwrap();
        assert_ne!(
            changed.release_digest().unwrap(),
            recipe.release_digest().unwrap()
        );
    }

    /// A recipe naming a file outside its folder is refused, read or written, and so is one with
    /// no world file or a land file it lacks.
    #[test]
    fn a_recipe_never_names_a_file_outside_its_folder() {
        for name in ["../x", "/x", "a/../../x", "a\\x", "c:x", ""] {
            let text = serde_json::json!({ "files": { "world.toml": "", name: "x" } }).to_string();
            assert!(Recipe::parse(&text).is_err(), "{name}");
            let recipe = Recipe {
                files: [(name.to_owned(), "x".to_owned())].into(),
            };
            let dir = tempdir::Dir::new();
            assert!(recipe.write_into(&dir.0.join("in")).is_err(), "{name}");
        }
        assert!(Recipe::parse(r#"{"files":{"land/a.txt":"x"}}"#).is_err());
        let lacking = Recipe {
            files: [(WORLD_FILE.to_owned(), RECIPE_WORLD.to_owned())].into(),
        };
        assert!(lacking.release_digest().is_err());
        let dir = tempdir::Dir::new();
        std::fs::write(
            dir.0.join("world.toml"),
            "[land]\nconverter_args = [\"--vaults\", \"../vaults.txt\"]\n",
        )
        .unwrap();
        assert!(Recipe::of_world(&dir.0.join("world.toml")).is_err());
    }

    #[test]
    fn a_lands_files_are_the_worlds_own_and_none_beside_its_folder() {
        let dir = tempdir::Dir::new();
        let world = dir.0.join("world");
        std::fs::create_dir(&world).unwrap();
        std::fs::write(dir.0.join("vaults.txt"), "not the world's").unwrap();
        std::fs::write(world.join("vaults.txt"), "a vault").unwrap();
        assert!(of_text(FORMAT_2, &world).unwrap().is_some());
        for (own, other) in [
            ("\"vaults.txt\"", "\"../vaults.txt\""),
            ("\"recipes.tsv\"", "\"../recipes.tsv\""),
        ] {
            let why = of_text(&FORMAT_2.replace(own, other), &world).unwrap_err();
            assert!(why.contains("outside the repository"), "{why}");
        }
    }

    #[test]
    fn a_releases_land_digest_moves_with_the_format_and_the_recipe_alone() {
        let d = land_digest(1, "AB12");
        assert_eq!(d, land_digest(1, "ab12"), "the recipe in either case");
        assert_ne!(d, land_digest(2, "ab12"));
        assert_ne!(d, land_digest(1, "ab13"));
        let built = BuiltLand {
            format: 1,
            revision: 9,
            recipe: "ab12".into(),
            recipe_generation: 4,
            land: 9004,
            world: "w land 9004".into(),
            content: "cc".into(),
        };
        assert_eq!(built.release_digest(), d, "whatever converter built it");
    }

    #[test]
    fn a_land_number_rises_with_the_revision_and_the_recipe_and_no_two_lands_share_one() {
        assert_eq!(land_number(1, 1), Ok(1001));
        assert_eq!(land_number(2, 0), Ok(2000));
        assert!(land_number(2, 1) > land_number(1, 999));
        assert!(land_number(1, 1000).is_err());
        assert!(land_number(u32::MAX, 1).is_err());
    }

    #[test]
    fn a_built_land_serves_a_world_of_its_format_and_recipe_and_says_why_another() {
        let (_d, land) = world(FORMAT_2, &[("vaults.txt", "a vault\n")]);
        let w = land.unwrap();
        let built = BuiltLand {
            format: 3,
            revision: 7,
            recipe: w.recipe_hex().to_uppercase(),
            recipe_generation: 2,
            land: 7002,
            world: "a-world land 7002".into(),
            content: "00".into(),
        };
        assert_eq!(BuiltLand::parse(&built.text()), Ok(built.clone()));
        assert!(built.serves(&w));
        assert_eq!(built.mismatch(&w), None);
        let older = BuiltLand {
            format: 2,
            ..built.clone()
        };
        assert!(!older.serves(&w));
        assert!(older.mismatch(&w).unwrap().contains("newer Dereth"));
        let other = BuiltLand {
            recipe: "ab".into(),
            ..built
        };
        assert!(other.mismatch(&w).unwrap().contains("recipe"));
    }

    /// A portal overlay in `dir` holding `records`, as a converter leaves one.
    fn portal_overlay(dir: &Path, records: &[(u32, Vec<u8>)]) {
        let mut w = dereth_dat::DatWriter::create(
            &dir.join(dereth_dat::overlay::container_name(ModernDat::Portal)),
            0x400,
            1,
            0,
            0x400 + 0x400 * 64,
        )
        .unwrap();
        for (id, bytes) in records {
            w.save(DataId(*id), bytes, 1, 2, 0).unwrap();
        }
    }

    fn a_land() -> BuiltLand {
        BuiltLand {
            format: 1,
            revision: 1,
            recipe: "ab12".into(),
            recipe_generation: 1,
            land: 1001,
            world: "a-world land 1001".into(),
            content: "cd34".into(),
        }
    }

    const PLACES: &str = "dereth-places-store\t1\nworld\ta-world\n\
        place\ttown\tpublished\t-\tKehan\t0x12340001 1.000 2.000 3.000\t0\t0\t-\t-\n";

    #[test]
    fn a_lands_record_holds_what_its_file_held_and_reads_back_as_written() {
        let land = a_land();
        let bytes = land.record();
        assert_eq!(&bytes[..8], b"LAND\x01\0\0\0", "its magic and version");
        assert_eq!(BuiltLand::from_record(&bytes), Ok(land.clone()));
        assert_eq!(BuiltLand::parse(&land.text()), Ok(land));
        // Cut short, run over, another record's or a later version's: refused.
        assert!(BuiltLand::from_record(&bytes[..bytes.len() - 1]).is_err());
        assert!(BuiltLand::from_record(&[bytes.as_slice(), &[0]].concat()).is_err());
        assert!(BuiltLand::from_record(&places_record(PLACES)).is_err());
        let mut later = bytes;
        later[4] = 2;
        assert!(BuiltLand::from_record(&later)
            .unwrap_err()
            .contains("version 2"));
        let record = places_record(PLACES);
        assert_eq!(&record[..8], b"PLCS\x01\0\0\0");
        assert_eq!(places_of_record(&record).as_deref(), Ok(PLACES));
        assert!(places_of_record(&a_land().record()).is_err());
    }

    #[test]
    fn a_land_and_its_places_read_the_same_from_its_records_as_from_the_files_of_an_older_land() {
        let land = a_land();
        // A land built now: both in its portal overlay, nothing beside it.
        let now = tempdir::Dir::new();
        portal_overlay(
            &now.0,
            &[
                (LAND_RECORD, land.record()),
                (PLACES_RECORD, places_record(PLACES)),
            ],
        );
        // A land built before the records: its portal overlay without them, the two files beside.
        let before = tempdir::Dir::new();
        portal_overlay(&before.0, &[(0x0600_0001, vec![1, 2, 3])]);
        std::fs::write(before.0.join(BUILT), land.text()).unwrap();
        std::fs::write(before.0.join(PLACES_FILE), PLACES).unwrap();
        for dir in [&now.0, &before.0] {
            assert_eq!(BuiltLand::read(dir), Ok(Some(land.clone())), "{dir:?}");
            assert_eq!(places(dir), Ok(Some(PLACES.to_owned())), "{dir:?}");
        }
        // The records stand over stale files, and a folder with neither names nothing.
        std::fs::write(now.0.join(BUILT), a_land().text().replace("1001", "1002")).unwrap();
        std::fs::write(now.0.join(PLACES_FILE), "dereth-places-store\t1\n").unwrap();
        assert_eq!(BuiltLand::read(&now.0), Ok(Some(land)));
        assert_eq!(places(&now.0), Ok(Some(PLACES.to_owned())));
        let none = tempdir::Dir::new();
        assert_eq!(BuiltLand::read(&none.0), Ok(None));
        assert_eq!(places(&none.0), Ok(None));
        // A record that is there but broken is said, not passed over for a file.
        let broken = tempdir::Dir::new();
        portal_overlay(&broken.0, &[(LAND_RECORD, b"LAND".to_vec())]);
        std::fs::write(broken.0.join(BUILT), a_land().text()).unwrap();
        assert!(BuiltLand::read(&broken.0)
            .unwrap_err()
            .contains("the land record"));
    }
}
