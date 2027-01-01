//! Where on this computer the world is that another one started from: a world that begins at a month
//! of it ([`crate::begun`]), or a whole copy of it.
//!
//! A world's folder goes to other people as it is, so the path isn't in it. One file of the user's
//! keeps them all, by where each world is:
//!
//! ```toml
//! [[world]]
//! world = "/worlds/my-dereth/world.toml"     # the world's own file
//! key = "my-dereth"                          # and its key
//! of = "empyrean-world"                      # the key of the world it started from
//! from = "/library/dereth-v0.3.0/world.toml" # and where that one's file is
//! ```
//!
//! | system | the file |
//! |---|---|
//! | Windows | `%LOCALAPPDATA%\Dereth\world-origins.toml` |
//! | macOS | `~/Library/Application Support/Dereth/world-origins.toml` |
//! | Linux | `$XDG_DATA_HOME/dereth/world-origins.toml` (`~/.local/share`) |
//!
//! A world whose folder was renamed or moved is known by the two keys.

use std::ffi::OsString;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock, PoisonError};

use serde::{Deserialize, Serialize};

use crate::begun::{local, plain};
use crate::store::{DiskStore, SourceStore as _};

/// The name of the file.
pub const FILE: &str = "world-origins.toml";

const HEAD: &str = "# Where each world on this computer was started from.\n";

/// What is used in place of the user's file in this program.
static STAND_IN: OnceLock<PathBuf> = OnceLock::new();

/// One at a time in this program: a file read is written whole.
static WRITING: Mutex<()> = Mutex::new(());

/// The file that keeps them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Origins(PathBuf);

#[derive(Default, Deserialize, Serialize)]
struct Kept {
    #[serde(default)]
    world: Vec<Row>,
}

#[derive(Deserialize, Serialize)]
struct Row {
    world: PathBuf,
    key: String,
    of: String,
    from: PathBuf,
}

/// `path` from the root on, without the folders it goes into and out of again.
fn whole(path: &Path) -> PathBuf {
    plain(&std::path::absolute(path).unwrap_or_else(|_| path.to_owned()))
}

/// Whether two paths are of one file, as they are written.
fn same(a: &Path, b: &Path) -> bool {
    let (a, b) = (whole(a), whole(b));
    a == b
        || cfg!(windows) && a.to_string_lossy().to_lowercase() == b.to_string_lossy().to_lowercase()
}

impl Origins {
    /// The user's; `None` where they have no folder for it.
    #[must_use]
    pub fn here() -> Option<Self> {
        let stand_in = STAND_IN.get().cloned().map(Self);
        stand_in.or_else(|| Self::of(&|name| std::env::var_os(name)))
    }

    /// The one of the user whose variables `var` gives.
    #[must_use]
    pub fn of(var: &dyn Fn(&str) -> Option<OsString>) -> Option<Self> {
        let var = |name| var(name).map(PathBuf::from).filter(|p| p.is_absolute());
        let folder = if cfg!(windows) {
            var("LOCALAPPDATA")?.join("Dereth")
        } else if cfg!(target_os = "macos") {
            var("HOME")?.join("Library/Application Support/Dereth")
        } else {
            let data = || Some(var("HOME")?.join(".local/share"));
            var("XDG_DATA_HOME").or_else(data)?.join("dereth")
        };
        Some(Self(folder.join(FILE)))
    }

    /// The one in `file`.
    #[must_use]
    pub fn at(file: impl Into<PathBuf>) -> Self {
        Self(file.into())
    }

    /// Has this program use `file` for the user's own from here on, for tests. The first one named
    /// is the one used.
    #[must_use]
    pub fn stand_in(file: impl Into<PathBuf>) -> Self {
        Self(STAND_IN.get_or_init(|| file.into()).clone())
    }

    fn read(&self) -> Result<Kept, String> {
        match std::fs::read_to_string(&self.0) {
            // One that was spoiled is begun again.
            Ok(text) => Ok(toml::from_str(&text).unwrap_or_default()),
            Err(e) if e.kind() == ErrorKind::NotFound => Ok(Kept::default()),
            Err(e) => Err(format!("{}: {e}", self.0.display())),
        }
    }

    /// The file of the world whose key is `of`, which the world whose file is `world` and whose key
    /// is `key` started from; whether it is still there is another matter.
    #[must_use]
    pub fn find(&self, world: &Path, key: &str, of: &str) -> Option<PathBuf> {
        let rows = self.read().ok()?.world;
        let known = |r: &&Row| r.of == of && local(Path::new(""), &r.from).is_ok();
        let rows: Vec<&Row> = rows.iter().filter(known).collect();
        let here = rows.iter().find(|r| same(&r.world, world));
        // The last one written is the one that is worked in.
        let moved = || rows.iter().rev().find(|r| !key.is_empty() && r.key == key);
        here.or_else(moved).map(|r| r.from.clone())
    }

    /// Keeps that the world whose file is `world` and whose key is `key` started from the one whose
    /// file is `from` and whose key is `of`.
    ///
    /// # Errors
    /// A world on another computer ([`local`]), and a file that can't be read or written.
    pub fn keep(&self, world: &Path, key: &str, of: &str, from: &Path) -> Result<(), String> {
        local(Path::new(""), from)?;
        let _writing = WRITING.lock().unwrap_or_else(PoisonError::into_inner);
        let mut kept = self.read()?;
        let moved = |r: &Row| r.key == key && r.of == of && !r.world.is_file();
        kept.world.retain(|r| !same(&r.world, world) && !moved(r));
        kept.world.push(Row {
            world: whole(world),
            key: key.to_owned(),
            of: of.to_owned(),
            from: whole(from),
        });
        let text = toml::to_string(&kept).map_err(|e| e.to_string())?;
        DiskStore
            .write(&self.0, format!("{HEAD}{text}").as_bytes())
            .map_err(|e| format!("{}: {e}", self.0.display()))
    }
}
