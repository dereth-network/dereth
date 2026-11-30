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
//! recipe's generation ([`land_number`]): the same number on every machine for the same land, so a
//! client that built the land itself and a server that did are on the same land exactly when their
//! numbers agree. The land's overlay names its world by that number
//! (`dereth_dat::overlay::land_world`), and the built land says all of it in [`BUILT`].

use std::path::{Path, PathBuf};

/// The options of a world's `converter_args` whose value is a file of the repository.
pub const FILE_OPTIONS: [&str; 5] = [
    "--vaults",
    "--placements",
    "--start",
    "--vista",
    "--scenery-omit",
];

/// The source format from which a world names its land by format and recipe.
pub const LAND_BY_FORMAT: u32 = 2;

/// Recipe generations a world may have: the land number keeps the recipe's generation below this
/// ([`land_number`]).
pub const RECIPES: u32 = 1000;

/// The file a built land's overlay folder holds beside its containers: what land it is.
pub const BUILT: &str = "land.toml";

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
        Some(folder.join(r))
    } else {
        None
    };
    // Only a world that names its land by recipe has one: before format 2 the files its arguments
    // name are read by the converter alone.
    let recipe = if by_format {
        recipe_digest(&converter_args, read)?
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

/// Whether `name` is a file's path inside a repository: relative, `/`-separated, with no part
/// that leaves it.
fn inside(name: &str) -> bool {
    !name.is_empty()
        && !name.contains('\\')
        && !name.starts_with('/')
        && name
            .split('/')
            .all(|part| !part.is_empty() && part != "." && part != ".." && !part.contains(':'))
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
            if !inside(name) {
                return Err(format!(
                    "{}: [land] names {name}, outside the repository",
                    world.display()
                ));
            }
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
        if let Some(name) = recipe.files.keys().find(|n| !inside(n)) {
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
            if !inside(name) {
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

/// What a built land is, as its overlay folder's [`BUILT`] says.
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
    /// The world its overlay names (`<key> land <n>`).
    pub world: String,
    /// The digest of the records it holds, as hex: for its notes, never compared.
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

    /// The land the overlay folder `dir` holds, as its [`BUILT`] says; `None` for a folder with
    /// none (a land made before format 2, or no land).
    ///
    /// # Errors
    /// A file that is there but does not read.
    pub fn read(dir: &Path) -> Result<Option<Self>, String> {
        let path = dir.join(BUILT);
        let text = match std::fs::read_to_string(&path) {
            Ok(t) => t,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(format!("{}: {e}", path.display())),
        };
        Self::parse(&text)
            .map(Some)
            .map_err(|e| format!("{}: {e}", path.display()))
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
}
