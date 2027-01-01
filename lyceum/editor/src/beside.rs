//! Edit Land & Dungeons asks Edit Content to show a thing: the window that is open on the world
//! goes there, and where none is, one is started at it.
//!
//! The two are programs of their own. The one that shows holds a lock in the world's folder of the
//! user's cache as long as its window is open, and looks for a file beside it that says what is
//! asked for. Without anyone to hold the lock, there is no window to ask.

use std::ffi::OsString;
use std::fs::{File, TryLockError};
use std::path::{Path, PathBuf};
use std::sync::mpsc::Sender;
use std::time::Duration;

use lyceum_desk::At;

/// The file the window holds while it is open.
const LOCK: &str = "edit-content.lock";
/// The file that says what is asked for.
const ASKED: &str = "edit-content-asked.toml";
/// How often the window looks whether something is asked for.
const LOOK_EVERY: Duration = Duration::from_millis(150);

/// Where the two meet for the world whose file is `world`, however its path is written.
#[must_use]
pub fn folder(world: &Path) -> PathBuf {
    let whole = std::fs::canonicalize(world).or_else(|_| std::path::absolute(world));
    crate::world_home::kept(&whole.unwrap_or_else(|_| world.to_owned()))
}

/// The open window's side: it is the one that is asked as long as this is held.
#[derive(Debug)]
pub struct Listener {
    _lock: File,
    asked: PathBuf,
}

impl Listener {
    /// The one that is asked in `folder`; none while another window is, or where no file can be
    /// made.
    #[must_use]
    pub fn new(folder: &Path) -> Option<Self> {
        std::fs::create_dir_all(folder).ok()?;
        let lock = lock(folder)?;
        // One that asks holds it for a moment to see whether anybody else does.
        let held = (0..10).any(|n| {
            if n > 0 {
                std::thread::sleep(Duration::from_millis(10));
            }
            lock.try_lock().is_ok()
        });
        held.then_some(())?;
        Some(Self {
            _lock: lock,
            asked: folder.join(ASKED),
        })
    }

    /// What was asked for since this was called last.
    #[must_use]
    pub fn next(&self) -> Option<At> {
        let text = std::fs::read_to_string(&self.asked).ok()?;
        std::fs::remove_file(&self.asked).ok()?;
        let table: toml::Table = toml::from_str(&text).ok()?;
        let of = |key: &str| Some(table.get(key)?.as_str()?.to_owned());
        Some(At {
            item: of("item"),
            month: of("month"),
        })
    }

    /// Hands on what is asked for, on a thread of its own, until nobody takes it any more; `wake`
    /// is called for each.
    pub fn hand_on(self, to: Sender<At>, wake: impl Fn() + Send + 'static) {
        let listens = move || loop {
            if let Some(at) = self.next() {
                if to.send(at).is_err() {
                    return;
                }
                wake();
            }
            std::thread::sleep(LOOK_EVERY);
        };
        let _ = std::thread::Builder::new()
            .name("lyceum asked".to_owned())
            .spawn(listens);
    }
}

fn lock(folder: &Path) -> Option<File> {
    let open = File::options()
        .create(true)
        .truncate(false)
        .write(true)
        .open(folder.join(LOCK));
    open.ok()
}

/// Asks the window that is open for `folder`'s world to show `at`; whether there is one.
///
/// # Errors
/// What is asked for can't be written.
pub fn ask(folder: &Path, at: &At) -> Result<bool, String> {
    let open = lock(folder).is_some_and(|l| matches!(l.try_lock(), Err(TryLockError::WouldBlock)));
    if !open {
        // Nobody is to come upon what was asked of a window that closed.
        let _ = std::fs::remove_file(folder.join(ASKED));
        return Ok(false);
    }
    let mut table = toml::Table::new();
    for (key, value) in [("item", &at.item), ("month", &at.month)] {
        if let Some(value) = value {
            table.insert(key.to_owned(), toml::Value::String(value.clone()));
        }
    }
    // It is there whole or not at all.
    let text = toml::to_string(&table).map_err(|e| e.to_string())?;
    lyceum_annals::writing::replace(&folder.join(ASKED), text.as_bytes())?;
    Ok(true)
}

/// The command line that opens the world `world` at `at` in Edit Content, with the server's
/// programs in `empyrean` and data files in the folders `dats`; what it downloads stays in `keep`.
#[must_use]
pub fn argv(
    world: &Path,
    at: &At,
    empyrean: Option<&Path>,
    dats: &[PathBuf],
    keep: Option<&Path>,
) -> Vec<OsString> {
    let mut out: Vec<OsString> = vec!["--months".into(), world.into()];
    let empyrean = empyrean.map(|e| ("--empyrean", e));
    let dats = dats.iter().map(|d| ("--dats", d.as_path()));
    let keep = keep.map(|k| ("--keep", k));
    for (switch, value) in empyrean.into_iter().chain(dats).chain(keep) {
        out.extend([switch.into(), value.into()]);
    }
    for (switch, value) in [("--at", &at.item), ("--month", &at.month)] {
        if let Some(value) = value {
            out.extend([switch.into(), value.into()]);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    //! Behaviour: none (tooling: the world builder's two windows)
    use super::*;

    fn at(item: &str) -> At {
        At {
            item: Some(item.to_owned()),
            month: Some("2003-07-mine".to_owned()),
        }
    }

    #[test]
    fn an_open_window_is_asked_and_a_closed_one_isnt() {
        let dir = std::env::temp_dir().join(format!("lyceum-beside-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        // Nobody ever listened here.
        assert_eq!(ask(&dir, &at("weenie 1")), Ok(false));
        let first = Listener::new(&dir).expect("nobody else listens");
        assert!(Listener::new(&dir).is_none(), "one window is asked");
        assert_eq!(first.next(), None);
        assert_eq!(ask(&dir, &at("weenie 1")), Ok(true));
        assert_eq!(ask(&dir, &at("quest \"a\" b")), Ok(true));
        assert_eq!(first.next(), Some(at("quest \"a\" b")), "the last one");
        assert_eq!(first.next(), None, "once");
        // What can't be asked leaves nothing beside it.
        let files = || std::fs::read_dir(&dir).unwrap().count();
        let before = files();
        std::fs::create_dir_all(dir.join(ASKED).join("in the way")).unwrap();
        assert!(ask(&dir, &at("weenie 1")).is_err());
        assert_eq!(files(), before + 1);
        std::fs::remove_dir_all(dir.join(ASKED)).unwrap();
        assert_eq!(ask(&dir, &At::default()), Ok(true));
        // What it didn't get to is nothing to the next window.
        drop(first);
        assert_eq!(ask(&dir, &at("weenie 2")), Ok(false));
        let next = Listener::new(&dir).expect("the window is closed");
        assert_eq!(next.next(), None);
        drop(next);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_window_that_is_started_reads_what_it_was_started_with() {
        let world = Path::new("w.toml");
        let dats: [PathBuf; 2] = ["d".into(), "land".into()];
        let argv = argv(world, &at("weenie 1"), None, &dats, Some(Path::new("kept")));
        let argv: Vec<String> = argv
            .into_iter()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        let read = crate::args::months(&argv)
            .expect("months")
            .expect("a world");
        assert_eq!((read.world, read.dats), (world.into(), dats.to_vec()));
        assert_eq!(read.at, at("weenie 1"));
        assert_eq!(read.keep.as_deref(), Some(Path::new("kept")));
    }
}
