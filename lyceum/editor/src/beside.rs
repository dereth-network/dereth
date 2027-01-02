//! Edit Land & Dungeons and Edit Content ask each other to show something: the window that is open
//! on the world goes there, and where none is, one is started at it.
//!
//! The two are programs of their own. Each holds a lock in the world's folder of the user's cache
//! as long as its window is open, and looks for a file beside it that says what is asked of it.
//! Without anyone to hold the lock, there is no window to ask.

use std::ffi::OsString;
use std::fs::{File, TryLockError};
use std::marker::PhantomData;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::Duration;

use lyceum_desk::{At, Land};
use toml::Value;

/// How often a window looks whether something is asked of it.
const LOOK_EVERY: Duration = Duration::from_millis(150);

/// What one of the two windows is asked to show.
pub trait Shows: Sized + Send + 'static {
    /// The file that window holds while it is open.
    const LOCK: &'static str;
    /// The file that says what is asked of it.
    const ASKED: &'static str;

    fn write(&self) -> toml::Table;

    /// What `table` asks for; nothing when it says nothing that can be shown.
    fn read(table: &toml::Table) -> Option<Self>;
}

/// Edit Content is asked for a thing and a month.
impl Shows for At {
    const LOCK: &'static str = "edit-content.lock";
    const ASKED: &'static str = "edit-content-asked.toml";

    fn write(&self) -> toml::Table {
        let all = [("item", &self.item), ("month", &self.month)];
        let said = all.into_iter().filter_map(|(key, value)| {
            let value = Value::String(value.clone()?);
            Some((key.to_owned(), value))
        });
        said.collect()
    }

    fn read(table: &toml::Table) -> Option<Self> {
        let of = |key: &str| Some(table.get(key)?.as_str()?.to_owned());
        Some(Self {
            item: of("item"),
            month: of("month"),
        })
    }
}

/// Edit Land & Dungeons is asked for a landblock (`landblock = "A9B4"`), and a place in it, in its
/// own meters (`at = [84.5, 120.0]`).
impl Shows for Land {
    const LOCK: &'static str = "edit-land.lock";
    const ASKED: &'static str = "edit-land-asked.toml";

    fn write(&self) -> toml::Table {
        let mut out = toml::Table::new();
        let block = format!("{:04X}", self.block);
        out.insert("landblock".to_owned(), Value::String(block));
        if let Some(at) = self.at {
            let at = at.map(Value::Float).to_vec();
            out.insert("at".to_owned(), Value::Array(at));
        }
        out
    }

    fn read(table: &toml::Table) -> Option<Self> {
        let block = table.get("landblock")?.as_str().filter(|b| b.len() == 4)?;
        let number = |v: &Value| v.as_float().or_else(|| v.as_integer().map(|n| n as f64));
        let at = table.get("at").and_then(Value::as_array);
        let at: Option<Vec<f64>> = at.and_then(|all| all.iter().map(number).collect());
        Some(Self {
            block: u16::from_str_radix(block, 16).ok()?,
            at: at.and_then(|at| at.try_into().ok()),
        })
    }
}

/// Where the two meet for the world whose file is `world`, however its path is written.
#[must_use]
pub fn folder(world: &Path) -> PathBuf {
    let whole = std::fs::canonicalize(world).or_else(|_| std::path::absolute(world));
    let whole = whole.unwrap_or_else(|_| world.to_owned());
    crate::world_home::kept(&crate::world_home::plain_path(&whole))
}

/// The open window's side: it is the one that is asked as long as this is held.
#[derive(Debug)]
pub struct Listener<T> {
    _lock: File,
    asked: PathBuf,
    shows: PhantomData<fn() -> T>,
}

impl<T: Shows> Listener<T> {
    /// The one that is asked in `folder`; none while another window is, or where no file can be
    /// made.
    #[must_use]
    pub fn new(folder: &Path) -> Option<Self> {
        std::fs::create_dir_all(folder).ok()?;
        let lock = lock::<T>(folder)?;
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
            asked: folder.join(T::ASKED),
            shows: PhantomData,
        })
    }

    /// What was asked for since this was called last.
    #[must_use]
    pub fn next(&self) -> Option<T> {
        let text = std::fs::read_to_string(&self.asked).ok()?;
        std::fs::remove_file(&self.asked).ok()?;
        T::read(&toml::from_str(&text).ok()?)
    }

    /// Hands on what is asked for, on a thread of its own, until nobody takes it any more; `wake`
    /// is called for each.
    pub fn hand_on(self, to: Sender<T>, wake: impl Fn() + Send + 'static) {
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

/// What the window on the world that keeps in `folder` is asked to show: this one is asked as soon
/// as no other window is.
#[must_use]
pub fn asked<T: Shows>(folder: PathBuf) -> Receiver<T> {
    let (to, asked) = channel();
    let waits = move || loop {
        if let Some(listener) = Listener::new(&folder) {
            return listener.hand_on(to, || ());
        }
        std::thread::sleep(LOOK_EVERY);
    };
    let _ = std::thread::Builder::new()
        .name("lyceum asks".to_owned())
        .spawn(waits);
    asked
}

fn lock<T: Shows>(folder: &Path) -> Option<File> {
    let open = File::options()
        .create(true)
        .truncate(false)
        .write(true)
        .open(folder.join(T::LOCK));
    open.ok()
}

/// Asks the window that is open for `folder`'s world to show `what`; whether there is one.
///
/// # Errors
/// What is asked for can't be written.
pub fn ask<T: Shows>(folder: &Path, what: &T) -> Result<bool, String> {
    let held = |l: File| matches!(l.try_lock(), Err(TryLockError::WouldBlock));
    let asked = folder.join(T::ASKED);
    if !lock::<T>(folder).is_some_and(held) {
        // Nobody is to come upon what was asked of a window that closed.
        let _ = std::fs::remove_file(asked);
        return Ok(false);
    }
    // It is there whole or not at all.
    let text = toml::to_string(&what.write()).map_err(|e| e.to_string())?;
    lyceum_annals::writing::replace(&asked, text.as_bytes())?;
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

/// The command line that opens the world `world` at `land` in Edit Land & Dungeons, with the server's
/// programs in `empyrean` and the data files it is made over in the folders `dats`; what it, or the
/// Edit Content that is opened from there, downloads stays in `keep`.
#[must_use]
pub fn land_argv(
    world: &Path,
    land: &Land,
    empyrean: Option<&Path>,
    dats: &[PathBuf],
    keep: Option<&Path>,
) -> Vec<OsString> {
    let block = format!("{:04X}", land.block);
    let mut out: Vec<OsString> = vec![world.into(), "--landblock".into(), block.into()];
    if let Some([x, y]) = land.at {
        out.extend(["--at".into(), format!("{x},{y}").into()]);
    }
    let empyrean = empyrean.map(|e| ("--empyrean", e));
    let dats = dats.iter().map(|d| ("--dats", d.as_path()));
    let keep = keep.map(|k| ("--keep", k));
    for (switch, value) in empyrean.into_iter().chain(dats).chain(keep) {
        out.extend([switch.into(), value.into()]);
    }
    out
}

#[cfg(test)]
mod tests {
    //! Behaviour: none (tooling: the world builder's two windows)
    use super::*;

    #[test]
    fn the_two_meet_in_the_folder_the_world_has_in_the_cache() {
        let dir = dereth_dat::testing::ScratchDir::new("lyceum-beside-folder").unwrap();
        let root = crate::world_home::plain_path(&dir.path().canonicalize().unwrap());
        let world = root.join("world.toml");
        std::fs::write(&world, "").unwrap();
        assert_eq!(folder(&world), crate::world_home::kept(&world));
        let other = root.join(".").join("world.toml");
        assert_eq!(folder(&other), folder(&world));
        assert_eq!(folder(&world.canonicalize().unwrap()), folder(&world));
    }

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
        assert!(Listener::<At>::new(&dir).is_none(), "one window is asked");
        assert_eq!(first.next(), None);
        assert_eq!(ask(&dir, &at("weenie 1")), Ok(true));
        assert_eq!(ask(&dir, &at("quest \"a\" b")), Ok(true));
        assert_eq!(first.next(), Some(at("quest \"a\" b")), "the last one");
        assert_eq!(first.next(), None, "once");
        // What can't be asked leaves nothing beside it.
        let files = || std::fs::read_dir(&dir).unwrap().count();
        let before = files();
        std::fs::create_dir_all(dir.join(At::ASKED).join("in the way")).unwrap();
        assert!(ask(&dir, &at("weenie 1")).is_err());
        assert_eq!(files(), before + 1);
        std::fs::remove_dir_all(dir.join(At::ASKED)).unwrap();
        assert_eq!(ask(&dir, &At::default()), Ok(true));
        // What it didn't get to is nothing to the next window.
        drop(first);
        assert_eq!(ask(&dir, &at("weenie 2")), Ok(false));
        let next = Listener::<At>::new(&dir).expect("the window is closed");
        assert_eq!(next.next(), None);
        drop(next);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_landblock_and_a_place_in_it_are_asked_of_the_window_that_edits_land() {
        let dir = std::env::temp_dir().join(format!("lyceum-beside-land-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let content = Listener::<At>::new(&dir).expect("nobody else listens");
        let land = Land {
            block: 0x09B4,
            at: Some([84.5, 120.0]),
        };
        // The other window isn't asked for land.
        assert_eq!(ask(&dir, &land), Ok(false));
        let lands = Listener::<Land>::new(&dir).expect("nobody else listens");
        assert_eq!(ask(&dir, &land), Ok(true));
        let said = std::fs::read_to_string(dir.join("edit-land-asked.toml")).unwrap();
        assert!(said.contains("landblock = \"09B4\""), "{said}");
        assert_eq!((lands.next(), content.next()), (Some(land), None));
        let read = |text: &str| Land::read(&toml::from_str(text).unwrap());
        let whole = Land { at: None, ..land };
        assert_eq!(read("landblock = \"09B4\""), Some(whole));
        let at = Some([1.0, -2.5]);
        let other = Land { at, ..land };
        assert_eq!(read("landblock = \"09B4\"\nat = [1, -2.5]"), Some(other));
        for wrong in ["at = [1, 2]", "landblock = \"9B4\"", "landblock = \"none\""] {
            assert_eq!(read(wrong), None, "{wrong}");
        }
        drop((content, lands));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn edit_land_and_dungeons_is_started_at_the_place_with_every_folder_of_data_files() {
        let dir = std::env::temp_dir().join(format!("lyceum-beside-argv-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let (library, files) = (dir.join("library"), dir.join("files"));
        for folder in [&library, &files] {
            std::fs::create_dir_all(folder).unwrap();
        }
        std::fs::write(dereth_dat::ModernDat::Portal.in_dir(&files), "").unwrap();
        let land = Land {
            block: 0x09B4,
            at: Some([84.5, 120.0]),
        };
        let dats = [library.clone(), files.clone()];
        let argv = land_argv(Path::new("w.toml"), &land, None, &dats, Some(&library));
        let argv: Vec<String> = argv
            .into_iter()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        let read = crate::args::parse(&argv).expect("the editor reads it");
        assert_eq!(read.world, Path::new("w.toml"));
        assert_eq!((read.landblock, read.at), (Some(land.block), land.at));
        assert_eq!(read.folders, dats);
        // Those it is made over are the last ones, wherever they were named.
        assert_eq!((read.dats, read.keep), (Some(files), Some(library)));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_second_window_is_asked_once_the_first_has_closed() {
        let dir = std::env::temp_dir().join(format!("lyceum-beside-two-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let first = Listener::<Land>::new(&dir).expect("nobody else listens");
        let second = asked::<Land>(dir.clone());
        let land = Land {
            block: 0xA9B4,
            at: Some([1.0, 2.0]),
        };
        let whole = Land { at: None, ..land };
        assert_eq!(ask(&dir, &land), Ok(true));
        assert_eq!(first.next(), Some(land));
        // What the first didn't get to before it closed is the second's.
        assert_eq!(ask(&dir, &whole), Ok(true));
        drop(first);
        assert_eq!(second.recv(), Ok(whole));
        drop(second);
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
