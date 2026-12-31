//! The client's own small files: the preferences profile, the keymaps, the screen layouts and
//! the caches of work it can redo (the object identity verdicts).
//!
//! Every read and write of those goes through here, so a host without a disk can keep them
//! somewhere else. With nothing installed they are the disk, through `std::fs`, exactly as before;
//! a host installs a [`crate::platform::files::FileHost`] on the thread that runs the client and its store is used
//! instead. A web page keeps them in the browser's storage this way.
//!
//! The data files are not these: they are opened once, by the platform, and never written.

use std::cell::Cell;
use std::ffi::OsString;
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

/// A store for the client's own files: whole-file reads and writes by path, a listing of one
/// directory's files, the read-only question the keymap save dialog asks, and where caches go.
#[derive(Debug, Clone, Copy)]
pub struct FileHost {
    /// The whole file. A missing file is [`io::ErrorKind::NotFound`].
    pub read: fn(&Path) -> io::Result<Vec<u8>>,
    /// Replace the whole file, making it if it is not there.
    pub write: fn(&Path, &[u8]) -> io::Result<()>,
    /// The files directly in a directory.
    pub list: fn(&Path) -> io::Result<Vec<PathBuf>>,
    /// Whether the file is there.
    pub exists: fn(&Path) -> bool,
    /// Whether the path names a file, rather than a directory.
    pub is_file: fn(&Path) -> bool,
    /// Remove one file. A missing file is [`io::ErrorKind::NotFound`].
    pub remove_file: fn(&Path) -> io::Result<()>,
    /// Remove only an empty directory. `false` means entries remain, including subdirectories.
    pub remove_empty_dir: fn(&Path) -> io::Result<bool>,
    /// Whether the file may not be written.
    pub read_only: fn(&Path) -> io::Result<bool>,
    /// Make a directory and every directory above it; a store with no directories has nothing
    /// to make.
    pub make_dirs: fn(&Path) -> io::Result<()>,
    /// Where this store keeps caches: per user, kept between runs, and safe to lose (everything
    /// in them can be worked out again). `None` when it keeps none.
    pub cache_dir: fn() -> Option<PathBuf>,
}

thread_local! {
    static HOST: Cell<Option<FileHost>> = const { Cell::new(None) };
}

/// Keep this thread's files in `host` from now on.
pub fn install(host: FileHost) {
    HOST.with(|h| h.set(Some(host)));
}

/// The disk, which is the store when none is installed.
pub const DISK: FileHost = FileHost {
    read: |p| std::fs::read(p),
    write: |p, bytes| std::fs::write(p, bytes),
    list: |dir| {
        let mut files = Vec::new();
        for entry in std::fs::read_dir(dir)? {
            let path = entry?.path();
            if path.is_file() {
                files.push(path);
            }
        }
        Ok(files)
    },
    exists: Path::exists,
    is_file: Path::is_file,
    remove_file: |p| std::fs::remove_file(p),
    remove_empty_dir: |p| {
        if std::fs::read_dir(p)?.next().is_some() {
            return Ok(false);
        }
        std::fs::remove_dir(p)?;
        Ok(true)
    },
    read_only: |p| Ok(std::fs::metadata(p)?.permissions().readonly()),
    make_dirs: |p| std::fs::create_dir_all(p),
    cache_dir: disk_cache_dir,
};

/// The per-user cache folder of the disk: `%LOCALAPPDATA%\Dereth` on Windows,
/// `~/Library/Caches/Dereth` on macOS, and `$XDG_CACHE_HOME/dereth` (else `~/.cache/dereth`)
/// elsewhere. `None` when the variable it is found from is not an absolute path.
fn disk_cache_dir() -> Option<PathBuf> {
    let var = |n: &str| {
        std::env::var_os(n)
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
    };
    if cfg!(windows) {
        Some(var("LOCALAPPDATA")?.join("Dereth"))
    } else if cfg!(target_os = "macos") {
        Some(var("HOME")?.join("Library/Caches/Dereth"))
    } else {
        Some(
            var("XDG_CACHE_HOME")
                .or_else(|| var("HOME").map(|h| h.join(".cache")))?
                .join("dereth"),
        )
    }
}

fn host() -> FileHost {
    HOST.with(Cell::get).unwrap_or(DISK)
}

/// The whole file.
///
/// # Errors
/// The store's own; a missing file is [`io::ErrorKind::NotFound`].
pub fn read(path: &Path) -> io::Result<Vec<u8>> {
    (host().read)(path)
}

/// The whole file, as UTF-8 text.
///
/// # Errors
/// As [`read`], or [`io::ErrorKind::InvalidData`] for text that is not UTF-8.
pub fn read_to_string(path: &Path) -> io::Result<String> {
    String::from_utf8(read(path)?).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))
}

/// Replace the whole file.
///
/// # Errors
/// The store's own.
pub fn write(path: &Path, bytes: impl AsRef<[u8]>) -> io::Result<()> {
    (host().write)(path, bytes.as_ref())
}

/// Replace the whole file in one step, for a file whose loss would cost what cannot be redone: a
/// crash or a failed write leaves the old file whole, never part of the new one.
///
/// On the disk (no store installed) the bytes go to a new file beside it, written through to the
/// device, which is then renamed over it; a failure removes the new file. An installed store's own
/// write is taken to replace a file whole, as the browser's storage does. [`write()`] writes in
/// place instead, which keeps a link or a read-only file what it was.
///
/// # Errors
/// The store's own; on the disk, the folder's when the new file cannot be made beside the old.
pub fn replace(path: &Path, bytes: impl AsRef<[u8]>) -> io::Result<()> {
    let bytes = bytes.as_ref();
    match HOST.with(Cell::get) {
        Some(host) => (host.write)(path, bytes),
        None => replace_on_disk(path, |f| f.write_all(bytes)),
    }
}

/// Change a file several clients may write: `change` is given what it holds now (`None` where
/// there is no file) and returns the whole new text, which replaces it in one step as
/// [`replace`] does.
///
/// On the disk one client at a time does this to a file, so of two that close in the same moment
/// the second starts from what the first wrote. A client that waits long for its turn goes ahead
/// without it. A link stays a link, and a read-only file is refused.
///
/// # Errors
/// The store's own, `change`'s, or [`io::ErrorKind::PermissionDenied`] for a read-only file.
pub fn update(
    path: &Path,
    change: impl FnOnce(Option<&[u8]>) -> io::Result<String>,
) -> io::Result<()> {
    update_within(path, Turn::TRIES, change)
}

/// [`update`], asking for its turn `tries` times.
fn update_within(
    path: &Path,
    tries: u32,
    change: impl FnOnce(Option<&[u8]>) -> io::Result<String>,
) -> io::Result<()> {
    let on_disk = HOST.with(Cell::get).is_none();
    let target = if on_disk {
        std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
    } else {
        path.to_path_buf()
    };
    let _turn = on_disk.then(|| Turn::take(&target, tries));
    let old = match read(&target) {
        Ok(bytes) => Some(bytes),
        Err(e) if e.kind() == io::ErrorKind::NotFound => None,
        Err(e) => return Err(e),
    };
    if exists(&target) && read_only(&target)? {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "the file is read-only",
        ));
    }
    replace(&target, change(old.as_deref())?)
}

/// One client's turn at a file on the disk: a lock on the file `<name>.lock` beside it, which the
/// system lets go of when this is dropped or the client ends, however it ends. The lock's file
/// stays, since one taken away under a client that waits for it would let two in.
struct Turn {
    _lock: Option<std::fs::File>,
}

impl Turn {
    /// How often a turn is asked for, and how long between: two seconds in all.
    const TRIES: u32 = 200;
    const BETWEEN: std::time::Duration = std::time::Duration::from_millis(10);

    fn take(path: &Path, tries: u32) -> Self {
        let mut name = path.as_os_str().to_owned();
        name.push(".lock");
        let Ok(file) = std::fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(false)
            .open(PathBuf::from(name))
        else {
            return Self { _lock: None };
        };
        for _ in 0..tries {
            match file.try_lock() {
                Ok(()) => return Self { _lock: Some(file) },
                Err(std::fs::TryLockError::WouldBlock) => std::thread::sleep(Self::BETWEEN),
                // A disk that keeps no locks.
                Err(std::fs::TryLockError::Error(_)) => break,
            }
        }
        tracing::debug!("{}: written without a turn", path.display());
        Self { _lock: None }
    }
}

/// Replace `path` on the disk with what `fill` writes, by a new file beside it renamed over it.
/// The old file is never opened for writing.
fn replace_on_disk(
    path: &Path,
    fill: impl FnOnce(&mut std::fs::File) -> io::Result<()>,
) -> io::Result<()> {
    let name = path
        .file_name()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "not a file's path"))?;
    let dir = path.parent().unwrap_or_else(|| Path::new(""));
    // The new file is closed before it is renamed over the old.
    let (new, written) = {
        let (new, mut file) = new_file_beside(dir, name)?;
        let written = fill(&mut file).and_then(|()| file.sync_all());
        (new, written)
    };
    // On Windows the rename replaces the old file too; where it cannot (a read-only file, or one
    // another program holds open), the old file stays and this fails.
    if let Err(e) = written.and_then(|()| std::fs::rename(&new, path)) {
        let _ = std::fs::remove_file(&new);
        return Err(e);
    }
    // The rename itself is made lasting with the folder's entry.
    #[cfg(unix)]
    if let Ok(folder) = std::fs::File::open(if dir.as_os_str().is_empty() {
        Path::new(".")
    } else {
        dir
    }) {
        let _ = folder.sync_all();
    }
    Ok(())
}

/// A new, empty file in `dir` named for the file `name` it will replace, never one already there:
/// each process and each call picks its own name, and one taken moves on to the next.
fn new_file_beside(dir: &Path, name: &std::ffi::OsStr) -> io::Result<(PathBuf, std::fs::File)> {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    // A page has no process id, and no disk to write either.
    #[cfg(target_family = "wasm")]
    let process = 0;
    #[cfg(not(target_family = "wasm"))]
    let process = std::process::id();
    for _ in 0..100 {
        let mut temp = OsString::from(".");
        temp.push(name);
        temp.push(format!(
            ".{process}-{}.new",
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let path = dir.join(temp);
        match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
        {
            Ok(file) => return Ok((path, file)),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(e),
        }
    }
    Err(io::Error::new(
        io::ErrorKind::AlreadyExists,
        "no free name for a new file beside the old",
    ))
}

/// The files directly in `dir`.
///
/// # Errors
/// The store's own.
pub fn list(dir: &Path) -> io::Result<Vec<PathBuf>> {
    (host().list)(dir)
}

/// Whether the file is there.
#[must_use]
pub fn exists(path: &Path) -> bool {
    (host().exists)(path)
}

/// Whether the path names a file, rather than a directory.
#[must_use]
pub fn is_file(path: &Path) -> bool {
    (host().is_file)(path)
}

/// Remove one file.
///
/// # Errors
/// The store's own; a missing file is [`io::ErrorKind::NotFound`].
pub fn remove_file(path: &Path) -> io::Result<()> {
    (host().remove_file)(path)
}

/// Remove an empty directory, or return `false` if any entry remains. Never removes contents.
///
/// # Errors
/// The store cannot inspect or remove the directory.
pub fn remove_empty_dir(path: &Path) -> io::Result<bool> {
    (host().remove_empty_dir)(path)
}

/// Whether the file may not be written.
///
/// # Errors
/// The store's own.
pub fn read_only(path: &Path) -> io::Result<bool> {
    (host().read_only)(path)
}

/// Make `dir` and every directory above it.
///
/// # Errors
/// The store's own.
pub fn make_dirs(dir: &Path) -> io::Result<()> {
    (host().make_dirs)(dir)
}

/// Where the store keeps caches; `None` when it keeps none.
#[must_use]
pub fn cache_dir() -> Option<PathBuf> {
    (host().cache_dir)()
}

#[cfg(test)]
mod tests {
    //! Behaviour: none (host file routing preserves whole-file operations).
    use super::*;
    use std::cell::RefCell;
    use std::collections::BTreeMap;

    thread_local! {
        static MEMORY: RefCell<BTreeMap<PathBuf, Vec<u8>>> = const { RefCell::new(BTreeMap::new()) };
    }

    const IN_MEMORY: FileHost = FileHost {
        read: |p| {
            MEMORY
                .with(|m| m.borrow().get(p).cloned())
                .ok_or_else(|| io::ErrorKind::NotFound.into())
        },
        write: |p, bytes| {
            MEMORY.with(|m| m.borrow_mut().insert(p.to_path_buf(), bytes.to_vec()));
            Ok(())
        },
        list: |dir| {
            Ok(MEMORY.with(|m| {
                m.borrow()
                    .keys()
                    .filter(|p| p.parent() == Some(dir))
                    .cloned()
                    .collect()
            }))
        },
        exists: |p| MEMORY.with(|m| m.borrow().contains_key(p)),
        is_file: |p| MEMORY.with(|m| m.borrow().contains_key(p)),
        remove_file: |p| {
            MEMORY
                .with(|m| m.borrow_mut().remove(p))
                .map(|_| ())
                .ok_or_else(|| io::ErrorKind::NotFound.into())
        },
        remove_empty_dir: |dir| Ok(MEMORY.with(|m| !m.borrow().keys().any(|p| p.starts_with(dir)))),
        read_only: |_| Ok(false),
        make_dirs: |_| Ok(()),
        cache_dir: || Some(PathBuf::from("/nowhere-on-disk/cache")),
    };

    /// With nothing installed the files are the disk's: what `std::fs` wrote is what is read, and
    /// a missing file is not found.
    #[test]
    fn with_nothing_installed_the_files_are_the_disk_s() {
        let dir = std::env::temp_dir().join(format!("dereth-files-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("a scratch directory");
        let path = dir.join("UserPreferences.ini");
        std::fs::write(&path, "[Display]\r\nWidth=800\r\n").expect("written");
        assert_eq!(
            read_to_string(&path).expect("read"),
            "[Display]\r\nWidth=800\r\n"
        );
        assert!(exists(&path));
        assert_eq!(list(&dir).expect("listed"), vec![path.clone()]);
        assert_eq!(
            read(&dir.join("absent.keymap")).map_err(|e| e.kind()),
            Err(io::ErrorKind::NotFound)
        );
        std::fs::remove_dir_all(&dir).expect("cleared");
    }

    /// An installed store is the one written and read, on the thread that installed it, and the
    /// disk is not touched.
    #[test]
    fn an_installed_store_takes_every_read_and_write() {
        install(IN_MEMORY);
        let dir = Path::new("/nowhere-on-disk/settings");
        let path = dir.join("acclient.keymap");
        assert!(!exists(&path));
        write(&path, "keymap text").expect("written");
        assert_eq!(read_to_string(&path).expect("read"), "keymap text");
        assert_eq!(list(dir).expect("listed"), vec![path.clone()]);
        assert!(!path.exists(), "nothing reached the disk");
    }
    #[test]
    fn removing_files_and_retiring_directories_uses_the_installed_store() {
        install(IN_MEMORY);
        let dir = Path::new("/virtual/retirement");
        let nested = dir.join("child/keep.keymap");
        write(&nested, "keep").unwrap();
        assert!(is_file(&nested));
        assert!(!is_file(dir));
        assert!(
            list(dir).unwrap().is_empty(),
            "the child is not a direct file"
        );
        assert!(
            !remove_empty_dir(dir).unwrap(),
            "nested content prevents retirement"
        );
        remove_file(&nested).unwrap();
        assert!(!exists(&nested));
        assert!(remove_empty_dir(dir).unwrap());
        assert_eq!(
            remove_file(&nested).unwrap_err().kind(),
            io::ErrorKind::NotFound
        );
        install(DISK);
    }

    /// A new folder of the test's own under the system's temporary folder, never one another
    /// test made.
    fn new_folder(kind: &str) -> PathBuf {
        for n in 0u32.. {
            let dir = std::env::temp_dir()
                .join(format!("dereth-files-{kind}-{}-{n}", std::process::id()));
            match std::fs::create_dir(&dir) {
                Ok(()) => return dir,
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
                Err(e) => panic!("a scratch folder: {e}"),
            }
        }
        unreachable!("a free folder name")
    }

    /// Behaviour: plugins.nav.a-learned-store-survives-a-write-cut-short
    /// A replace whose writing fails part way (as a crash or a full disk would cut it short)
    /// leaves the old file byte for byte, with nothing left beside it; one that completes leaves
    /// the new file alone.
    #[test]
    fn a_replace_cut_short_leaves_the_old_file_whole_and_nothing_beside_it() {
        let dir = new_folder("replace");
        let path = dir.join("navigation-places-World.tsv");
        let old = "dereth-places-store\t1\nworld\tWorld\n\
                   place\tlifestone\tlearned\t509\tLife Stone\t0xA9B40021 30.000 30.000 94.000\t10\t20\t-\t-\n";
        let new = format!("{old}place\tvendor\tlearned\t-\tShopkeeper\t0xA9B40022 1.000 1.000 94.000\t30\t30\t-\t-\n");
        std::fs::write(&path, old).expect("the old file");
        let cut = replace_on_disk(&path, |f| {
            f.write_all(&new.as_bytes()[..new.len() / 2])?;
            Err(io::Error::other("the disk is full"))
        });
        assert!(cut.is_err(), "the failure is reported");
        assert_eq!(std::fs::read_to_string(&path).expect("read"), old);
        assert_eq!(
            list(&dir).expect("listed"),
            vec![path.clone()],
            "nothing left beside it"
        );
        replace(&path, &new).expect("replaced");
        assert_eq!(read_to_string(&path).expect("read"), new);
        assert_eq!(list(&dir).expect("listed"), vec![path.clone()]);
        std::fs::remove_dir_all(&dir).expect("cleared");
    }

    #[test]
    fn disk_directory_retirement_keeps_empty_child_directories() {
        let dir = std::env::temp_dir().join(format!(
            "dereth-directory-retirement-{}",
            std::process::id()
        ));
        let child = dir.join("child");
        std::fs::create_dir_all(&child).unwrap();
        assert!(!(DISK.remove_empty_dir)(&dir).unwrap());
        assert!(child.is_dir());
        assert!((DISK.remove_empty_dir)(&child).unwrap());
        assert!((DISK.remove_empty_dir)(&dir).unwrap());
        assert_eq!(
            (DISK.remove_empty_dir)(&dir).unwrap_err().kind(),
            io::ErrorKind::NotFound
        );
    }

    /// Clients that change one file at once take turns: each starts from what the one before it
    /// wrote, so none of their changes is lost, and nobody else gets a turn while one is at it.
    #[test]
    fn clients_that_change_a_file_at_once_each_start_from_the_last_one_s_text() {
        let dir = scratch("turns");
        let path = dir.join("UserPreferences.ini");
        std::thread::scope(|s| {
            for client in 0..4 {
                let path = &path;
                s.spawn(move || {
                    for n in 0..5 {
                        update_within(path, u32::MAX, |now| {
                            let other = std::fs::File::open(dir_lock(path)).expect("the lock");
                            assert!(
                                matches!(other.try_lock(), Err(std::fs::TryLockError::WouldBlock)),
                                "one at a time"
                            );
                            Ok(format!("{}{client}-{n}\n", text(now)))
                        })
                        .expect("changed");
                    }
                });
            }
        });
        let text = std::fs::read_to_string(&path).expect("written");
        for client in 0..4 {
            for n in 0..5 {
                assert!(text.lines().any(|l| l == format!("{client}-{n}")), "{text}");
            }
        }
        assert_eq!(text.lines().count(), 20);
        let mut left: Vec<_> = list(&dir).expect("listed");
        left.sort();
        assert_eq!(
            left,
            [path.clone(), dir_lock(&path)],
            "no half-written file"
        );
        std::fs::remove_dir_all(&dir).expect("cleared");
    }

    /// An empty folder of this test's own.
    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("dereth-files-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("a scratch directory");
        dir
    }

    fn text(now: Option<&[u8]>) -> &str {
        std::str::from_utf8(now.unwrap_or_default()).expect("text")
    }

    fn dir_lock(path: &Path) -> PathBuf {
        PathBuf::from(format!("{}.lock", path.display()))
    }

    /// A read-only file is left as it is, a change that fails leaves the file whole, and a link
    /// goes on naming the file it named.
    #[test]
    fn a_change_keeps_a_read_only_file_a_link_and_the_text_a_failed_one_would_replace() {
        let dir = scratch("kept");
        let path = dir.join("UserPreferences.ini");
        std::fs::write(&path, "old").expect("written");
        let failed = update(&path, |_| Err(io::ErrorKind::InvalidData.into()));
        assert_eq!(
            failed.map_err(|e| e.kind()),
            Err(io::ErrorKind::InvalidData)
        );
        assert_eq!(read_to_string(&path).expect("read"), "old");
        #[cfg(unix)]
        {
            let link = dir.join("link.ini");
            std::os::unix::fs::symlink(&path, &link).expect("linked");
            update(&link, |now| Ok(format!("{} new", text(now)))).expect("changed");
            assert_eq!(read_to_string(&path).expect("read"), "old new");
            assert!(link.is_symlink());
            std::fs::write(&path, "old").expect("written");
        }
        let mut access = std::fs::metadata(&path).expect("there").permissions();
        access.set_readonly(true);
        std::fs::set_permissions(&path, access.clone()).expect("read-only");
        let refused = update(&path, |_| Ok("new".to_owned()));
        assert_eq!(
            refused.map_err(|e| e.kind()),
            Err(io::ErrorKind::PermissionDenied)
        );
        assert_eq!(read_to_string(&path).expect("read"), "old");
        // Windows takes no read-only file away with its folder.
        #[cfg(windows)]
        {
            #[expect(
                clippy::permissions_set_readonly_false,
                reason = "Windows has no modes"
            )]
            access.set_readonly(false);
            std::fs::set_permissions(&path, access).expect("writable");
        }
        std::fs::remove_dir_all(&dir).expect("cleared");
    }
}
