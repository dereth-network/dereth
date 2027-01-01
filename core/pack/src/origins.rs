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
//!
//! Several programs write it, one at a time by the lock on `world-origins.toml.lock` beside it. Of a
//! file somebody spoiled every world that still reads is kept, and the next write puts the file as
//! it was in `world-origins.toml.bad`.

use std::ffi::OsString;
use std::fs::{File, TryLockError};
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock, PoisonError};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::begun::{local, plain};
use crate::store::{failed, DiskStore, SourceStore as _};

/// The name of the file.
pub const FILE: &str = "world-origins.toml";

const HEAD: &str = "# Where each world on this computer was started from.\n";

/// What is used in place of the user's file in this program.
static STAND_IN: OnceLock<PathBuf> = OnceLock::new();

/// One at a time in this program: a file read is written whole.
static WRITING: Mutex<()> = Mutex::new(());

/// How long another program may take to write it before it is taken to hang.
const PATIENCE: Duration = Duration::from_secs(20);

/// The file that keeps them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Origins(PathBuf);

#[derive(Default, Deserialize, Serialize)]
struct Kept {
    #[serde(default)]
    world: Vec<Row>,
    /// Whether some of the file didn't read.
    #[serde(skip)]
    spoiled: bool,
}

impl Kept {
    /// What `text` says: of one that doesn't read, every world that does on its own.
    fn of(text: &str) -> Self {
        if let Ok(kept) = toml::from_str(text) {
            return kept;
        }
        let mut each: Vec<String> = Vec::new();
        for line in text.lines() {
            if line.trim_start().starts_with("[[") {
                each.push(String::new());
            }
            if let Some(one) = each.last_mut() {
                one.push_str(line);
                one.push('\n');
            }
        }
        let read = each
            .iter()
            .filter_map(|one| toml::from_str::<Self>(one).ok());
        Self {
            world: read.flat_map(|one| one.world).collect(),
            spoiled: true,
        }
    }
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
        match std::fs::read(&self.0) {
            Ok(bytes) => Ok(Kept::of(&String::from_utf8_lossy(&bytes))),
            Err(e) if e.kind() == ErrorKind::NotFound => Ok(Kept::default()),
            Err(e) => Err(self.failed(&e)),
        }
    }

    fn failed(&self, e: &std::io::Error) -> String {
        failed(&self.0, e)
    }

    /// The file's own name with `more` after it.
    fn beside(&self, more: &str) -> PathBuf {
        let mut name = self.0.as_os_str().to_owned();
        name.push(more);
        name.into()
    }

    /// Has the file to this program alone until what it gives is dropped. The file it locks stays,
    /// for one that is removed can be locked twice.
    fn alone(&self) -> Result<Option<File>, String> {
        let why = |e| self.failed(&e);
        if let Some(folder) = self.0.parent() {
            std::fs::create_dir_all(folder).map_err(why)?;
        }
        let mut open = File::options();
        let open = open.create(true).truncate(false).write(true);
        let lock = open.open(self.beside(".lock")).map_err(why)?;
        let since = Instant::now();
        loop {
            match lock.try_lock() {
                Ok(()) => return Ok(Some(lock)),
                Err(TryLockError::WouldBlock) if since.elapsed() < PATIENCE => {
                    std::thread::sleep(Duration::from_millis(5));
                }
                Err(TryLockError::WouldBlock) => {
                    let what = "another program has been writing it for too long";
                    return Err(format!("{}: {what}", self.0.display()));
                }
                // A disk that has no locks.
                Err(TryLockError::Error(_)) => return Ok(None),
            }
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
        let _alone = self.alone()?;
        let mut kept = self.read()?;
        if kept.spoiled {
            std::fs::copy(&self.0, self.beside(".bad")).map_err(|e| self.failed(&e))?;
        }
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
            .map_err(|e| self.failed(&e))
    }
}
