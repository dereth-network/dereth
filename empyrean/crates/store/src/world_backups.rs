//! Not ACE: backups of a world's players and accounts, its shard and authentication databases
//! together, made while the server runs, and restoring one while it is stopped.
//!
//! **Making one** ([`back_up`]) holds up nobody. Both files are read as they were at one moment (a
//! read transaction on each, which SQLite's write-ahead log lets the server write past), copied a
//! few pages at a time with a rest between, by the same copy an upgrade makes ([`crate::upgrade`]),
//! and checked with SQLite's `quick_check`. Only when all of them are whole do they get a backup's
//! name, the same one behind each file's (`shard.db.backup-daily-20270101T120000Z` and
//! `auth.db.backup-daily-20270101T120000Z`). Before anything is written the disk must have room for
//! them and [`ROOM_LEFT`] more. Then the oldest with the same label go, and no others
//! ([`empyrean_common::backups`]).
//!
//! **Restoring one** ([`restore`]) copies it beside the databases and checks it before it touches
//! them. The databases it replaces are renamed, not deleted: they become a backup of their own,
//! labelled [`BEFORE_RESTORE`], even when they are damaged.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use empyrean_common::backups::{self, BEFORE_RESTORE, DAILY, KEEP_BACKUPS};
use empyrean_common::dotnet::datetime::DotNetDateTime;
use rusqlite::{Connection, OpenFlags};

use crate::upgrade::{copy_in_steps, database_size, size_text};

/// How many pages are copied between two rests: 4 MiB of a database of SQLite's usual pages.
const STEP_PAGES: std::ffi::c_int = 1024;

/// What a backup leaves free on the disk for the world itself.
pub const ROOM_LEFT: u64 = 256 << 20;

/// What making a backup needs from whoever asks for it.
#[derive(Clone, Copy)]
pub struct Work<'a> {
    /// The time it is made (UTC), which names it.
    pub now: DotNetDateTime,
    /// How many bytes are free where a folder is, when that can be told.
    pub free_space: &'a dyn Fn(&Path) -> Option<u64>,
    /// Called between two steps of the copy with how long the last one took, to rest.
    pub rest: &'a dyn Fn(Duration),
    /// Set to stop the backup; what it wrote is removed.
    pub stop: &'a Arc<AtomicBool>,
}

impl std::fmt::Debug for Work<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Work")
            .field("now", &self.now)
            .finish_non_exhaustive()
    }
}

/// Why no backup was made.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NotMade {
    /// The disk hasn't the room.
    NoRoom {
        /// What the backup takes, and what it leaves free.
        needs: u64,
        /// What is free.
        free: u64,
    },
    /// [`Work::stop`] was set.
    Stopped,
    /// Anything else, as a sentence.
    Failed(String),
}

impl std::fmt::Display for NotMade {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NoRoom { needs, free } => write!(
                f,
                "the disk has {} free, and a backup needs {}",
                size_text(*free),
                size_text(*needs)
            ),
            Self::Stopped => f.write_str("the server is stopping"),
            Self::Failed(why) => f.write_str(why),
        }
    }
}

/// A backup of a world's databases.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorldBackup {
    /// What names it: its label and its timestamp.
    pub id: String,
    /// When it was made (UTC).
    pub made: DotNetDateTime,
    /// Made before another was restored.
    pub before_restore: bool,
    /// How many bytes it takes.
    pub bytes: u64,
}

/// `files` with each file once: the shard and the accounts may share one.
fn each_once(files: &[PathBuf]) -> Vec<PathBuf> {
    let mut once: Vec<PathBuf> = Vec::new();
    for file in files {
        if !once.contains(file) {
            once.push(file.clone());
        }
    }
    once
}

/// The bytes the backup `backup` takes, with what SQLite keeps beside it.
fn bytes_of(backup: &Path) -> u64 {
    std::iter::once(backup.to_path_buf())
        .chain(backups::companions(backup))
        .filter_map(|f| std::fs::metadata(f).ok())
        .map(|m| m.len())
        .sum()
}

/// The world's backups, newest first: those made daily or when asked for, and those made before one
/// was restored. One that isn't there for each of `files` is left out.
#[must_use]
pub fn list(files: &[PathBuf]) -> Vec<WorldBackup> {
    let files = each_once(files);
    let Some(first) = files.first() else {
        return Vec::new();
    };
    let mut found: Vec<WorldBackup> = [DAILY, BEFORE_RESTORE]
        .into_iter()
        .flat_map(|label| {
            backups::list_of(first, None, label)
                .into_iter()
                .map(move |b| (label, b))
        })
        .filter_map(|(label, backup)| {
            let id = backups::id_of(first, &backup)?;
            let all: Vec<PathBuf> = files.iter().map(|f| backups::named(f, &id)).collect();
            all.iter().all(|b| b.is_file()).then(|| WorldBackup {
                made: backups::made_at(first, &backup).unwrap_or(DotNetDateTime::UNIX_EPOCH),
                before_restore: label == BEFORE_RESTORE,
                bytes: all.iter().map(|b| bytes_of(b)).sum(),
                id,
            })
        })
        .collect();
    // Those of one second keep their order of age, the last made first.
    found.reverse();
    found.sort_by_key(|b| std::cmp::Reverse(b.made.ticks()));
    found
}

/// Removes what daily backups of `files` that were cut short left.
pub fn clear_unfinished(files: &[PathBuf]) {
    for file in each_once(files) {
        for old in backups::clear_partial_of(&file, None, DAILY) {
            log::info!("Removed the unfinished backup {}", old.display());
        }
    }
}

/// Opens the database at `file`, which must exist, as it is at this moment: what is written later
/// isn't seen on the connection.
fn open_at_this_moment(file: &Path) -> Result<Connection, NotMade> {
    let failed = |e: rusqlite::Error| NotMade::Failed(format!("{}: {e}", file.display()));
    let flags = OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX;
    let conn = Connection::open_with_flags(file, flags).map_err(failed)?;
    conn.busy_timeout(Duration::from_secs(5)).map_err(failed)?;
    // The transaction begins with its first read.
    conn.execute_batch("BEGIN; SELECT COUNT(*) FROM sqlite_master;")
        .map_err(failed)?;
    Ok(conn)
}

/// That SQLite finds nothing wrong with the whole copy on `conn`.
fn check(conn: &Connection, stop: &Arc<AtomicBool>) -> Result<(), String> {
    let stop = Arc::clone(stop);
    conn.progress_handler(10_000, Some(move || stop.load(Ordering::Relaxed)));
    crate::collation::register(conn)
        .and_then(|()| conn.query_row("PRAGMA quick_check(1)", [], |r| r.get::<_, String>(0)))
        .map_err(|e| e.to_string())
        .and_then(|said| match said.as_str() {
            "ok" => Ok(()),
            _ => Err(format!("the copy is damaged: {said}")),
        })
}

/// Backs up `files` together, as they are now, and keeps the newest `keep` made this way. Nothing
/// is left of a backup that fails.
///
/// # Errors
/// When there is too little room, [`Work::stop`] is set, or a file can't be read or copied.
pub fn back_up(files: &[PathBuf], keep: usize, work: &Work) -> Result<WorldBackup, NotMade> {
    let files = each_once(files);
    clear_unfinished(&files);
    let sources = files
        .iter()
        .map(|f| open_at_this_moment(f).map(|conn| (f, conn)))
        .collect::<Result<Vec<_>, _>>()?;
    let mut bytes = 0;
    for (file, conn) in &sources {
        bytes +=
            database_size(conn).map_err(|e| NotMade::Failed(format!("{}: {e}", file.display())))?;
    }
    has_room(&files, bytes, work)?;

    let id = backups::new_id(&files, DAILY, work.now);
    let mut copies: Vec<PathBuf> = Vec::new();
    let made = sources.iter().try_for_each(|(file, conn)| {
        let copy = backups::partial(&backups::named(file, &id));
        copies.push(copy.clone());
        copy_gently(conn, &copy, work)
    });
    let named = made.and_then(|()| {
        files.iter().try_for_each(|file| {
            let backup = backups::named(file, &id);
            std::fs::rename(backups::partial(&backup), &backup)
                .map_err(|e| NotMade::Failed(format!("{}: {e}", backup.display())))
        })
    });
    if let Err(why) = named {
        for (file, copy) in files.iter().zip(&copies) {
            backups::discard(copy);
            backups::discard(&backups::named(file, &id));
        }
        return Err(why);
    }
    drop(sources);
    for file in &files {
        for old in backups::prune_of(file, None, DAILY, keep.max(1)) {
            log::debug!("Removed the old backup {}", old.display());
        }
    }
    Ok(WorldBackup {
        id,
        made: work.now,
        before_restore: false,
        bytes,
    })
}

/// That each folder of `files` has room for `bytes` and [`ROOM_LEFT`] more, where that can be told.
fn has_room(files: &[PathBuf], bytes: u64, work: &Work) -> Result<(), NotMade> {
    let needs = bytes.saturating_add(ROOM_LEFT);
    let free = files
        .iter()
        .filter_map(|f| (work.free_space)(f.parent().unwrap_or(Path::new("."))))
        .min();
    match free {
        Some(free) if free < needs => Err(NotMade::NoRoom { needs, free }),
        _ => Ok(()),
    }
}

/// Copies `conn`'s database to `copy` a step at a time, and checks the copy.
fn copy_gently(conn: &Connection, copy: &Path, work: &Work) -> Result<(), NotMade> {
    let stopped = || work.stop.load(Ordering::Relaxed);
    let mut began = Instant::now();
    let copied = copy_in_steps(
        conn,
        copy,
        |_| Ok(()),
        STEP_PAGES,
        &mut || {
            (work.rest)(began.elapsed());
            began = Instant::now();
            if stopped() {
                Err(NotMade::Stopped.to_string())
            } else {
                Ok(())
            }
        },
        |to| check(to, work.stop),
    );
    copied.map_err(|why| {
        if stopped() {
            NotMade::Stopped
        } else {
            NotMade::Failed(format!("{}: {why}", copy.display()))
        }
    })
}

/// Restores the backup `id` of `files`, which no server may have open: the databases go back to how
/// they were when it was made. What they are now is kept as a backup of its own, whose id is
/// returned; the newest [`KEEP_BACKUPS`] of those are kept.
///
/// # Errors
/// When there is no such backup, it is damaged, there is too little room, or a file can't be
/// replaced. The databases are then as they were.
pub fn restore(files: &[PathBuf], id: &str, work: &Work) -> Result<String, NotMade> {
    let files = each_once(files);
    let wanted = list(&files)
        .into_iter()
        .find(|b| b.id == id)
        .ok_or_else(|| NotMade::Failed("There is no such backup.".to_owned()))?;
    has_room(&files, wanted.bytes, work)?;

    // The backup is copied beside the databases, whole and checked, before they are touched.
    let aside = backups::new_id(&files, BEFORE_RESTORE, work.now);
    let copy_of = |file: &Path| backups::partial(&backups::named(file, &aside));
    let copied = files.iter().try_for_each(|file| {
        let from = open_at_this_moment(&backups::named(file, id))?;
        copy_gently(&from, &copy_of(file), work)
    });
    let replaced = copied.and_then(|()| {
        let mut done = Vec::new();
        for file in &files {
            done.push(file);
            if let Err(e) = swap(file, &copy_of(file), &backups::named(file, &aside)) {
                for file in done {
                    unswap(file, &backups::named(file, &aside));
                }
                return Err(NotMade::Failed(format!("{}: {e}", file.display())));
            }
        }
        Ok(())
    });
    if let Err(why) = replaced {
        for file in &files {
            backups::discard(&copy_of(file));
        }
        return Err(why);
    }
    for file in &files {
        backups::prune_of(file, None, BEFORE_RESTORE, KEEP_BACKUPS);
    }
    Ok(aside)
}

/// The database `file` and what SQLite keeps beside it, each with its name as `to`'s.
fn moves(file: &Path, to: &Path) -> Vec<(PathBuf, PathBuf)> {
    backups::companions(file)
        .into_iter()
        .zip(backups::companions(to))
        // The file itself comes last: until it has moved, it has what belongs to it.
        .chain([(file.to_path_buf(), to.to_path_buf())])
        .collect()
}

/// Puts `copy` in the place of the database `file`, which becomes `aside` with what SQLite keeps
/// beside it.
fn swap(file: &Path, copy: &Path, aside: &Path) -> std::io::Result<()> {
    for (from, to) in moves(file, aside) {
        if from.exists() {
            std::fs::rename(from, to)?;
        }
    }
    std::fs::rename(copy, file)
}

/// Undoes [`swap`], whatever it got to.
fn unswap(file: &Path, aside: &Path) {
    for (from, to) in moves(aside, file) {
        if from.exists() {
            if let Err(e) = std::fs::rename(&from, &to) {
                log::error!(
                    "{} could not be renamed to {}: {e}",
                    from.display(),
                    to.display()
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    //! Divergence: V-daily-backup
    //! A database whose place its restored copy can't take goes back to it, with its log.
    //! Fixture: plain files in a temporary folder.

    use super::*;

    #[test]
    fn a_database_that_cannot_be_replaced_goes_back_to_its_place_with_its_log() {
        let dir = std::env::temp_dir().join(format!("backup-swap-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let (file, aside) = (dir.join("game.db"), dir.join("aside"));
        let log = &backups::companions(&file)[1];
        std::fs::write(&file, b"players").unwrap();
        std::fs::write(log, b"log").unwrap();
        assert!(swap(&file, &dir.join("no copy"), &aside).is_err());
        assert!(!file.exists() && aside.exists());
        unswap(&file, &aside);
        assert_eq!(std::fs::read(&file).unwrap(), b"players");
        assert_eq!(std::fs::read(log).unwrap(), b"log");
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 2);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
