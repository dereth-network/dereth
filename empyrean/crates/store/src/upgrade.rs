//! Not ACE: how a database file reaches the schema this build writes. ACE's MySQL schemas are
//! updated by SQL scripts the operator runs (`AutoApplyDatabaseUpdates`); Empyrean's SQLite files
//! upgrade themselves when they are opened.
//!
//! A schema is an ordered list of migrations; the database records how many have run (the shard in
//! `PRAGMA user_version`, the authentication tables in a table of their own, so both can share a
//! file). Opening a database:
//!
//! 1. reads its version. A version above this build's migration count means a newer release wrote
//!    the file: the open is refused ([`StoreError::NewerSchema`]), naming both versions, the newest
//!    backup this build can read and the release to use, and nothing is touched;
//! 2. with nothing pending, does nothing more;
//! 3. with migrations pending on a schema that already exists (version above 0), first copies the
//!    file beside itself with SQLite's online backup, as
//!    `<file>.backup-<schema>-v<from>-v<to>-<UTC timestamp>` ([`empyrean_common::backups`]), under
//!    that name only once the copy is whole; unfinished copies of earlier starts go first. A backup that fails stops the open before any
//!    migration runs ([`StoreError::Backup`]). A schema at
//!    version 0 has nothing to preserve (its first migration creates its tables), so it is not
//!    backed up;
//! 4. applies all pending migrations, and records the new version, in one transaction. A server
//!    stopped in the middle leaves the version it found, so a backup always holds a version a
//!    release wrote;
//! 5. keeps the newest [`KEEP_BACKUPS`] backups of the file and removes older ones, and what copies
//!    cut short left.

use empyrean_common::backups;
use empyrean_common::clock::{Clock, SystemClock};
use rusqlite::{backup, ffi, Connection, ErrorCode, OptionalExtension};
use std::path::{Path, PathBuf};

use crate::error::StoreError;

pub use empyrean_common::backups::KEEP_BACKUPS;

/// Where a schema records how many of its migrations have run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Versioning {
    /// `PRAGMA user_version` (the file's own version field).
    UserVersion,
    /// The largest `version` in the named table (created with the first migration).
    Table(&'static str),
}

/// A schema: its migrations, in order, and where its version is kept.
#[derive(Debug, Clone, Copy)]
pub struct Schema {
    /// What messages call it (`shard`, `authentication`).
    pub name: &'static str,
    /// Its part of a backup's name (`shard`, `auth`).
    pub label: &'static str,
    /// The migrations; schema version `n` is the first `n` applied.
    pub migrations: &'static [&'static str],
    /// Where the version is recorded.
    pub versioning: Versioning,
}

impl Schema {
    /// The version this build brings a database to.
    #[must_use]
    pub fn current(&self) -> i64 {
        i64::try_from(self.migrations.len()).unwrap_or(i64::MAX)
    }
}

/// How an upgrade keeps its backups.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpgradePolicy {
    /// The folder backups go in; `None` puts them beside the database file.
    pub backup_dir: Option<PathBuf>,
    /// How many backups of the file are kept (the newest).
    pub keep_backups: usize,
}

impl Default for UpgradePolicy {
    fn default() -> Self {
        Self {
            backup_dir: None,
            keep_backups: KEEP_BACKUPS,
        }
    }
}

/// What opening a database did to its schema.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Upgraded {
    /// The version found.
    pub from: i64,
    /// The version it is at now.
    pub to: i64,
    /// The backup made first, when one was.
    pub backup: Option<PathBuf>,
}

/// The version `schema` records in `conn`.
///
/// # Errors
/// When SQLite cannot read it.
pub fn version(conn: &Connection, schema: &Schema) -> Result<i64, StoreError> {
    Ok(match schema.versioning {
        Versioning::UserVersion => conn.pragma_query_value(None, "user_version", |r| r.get(0))?,
        Versioning::Table(table) => {
            let exists = conn
                .query_row(
                    "SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = ?1",
                    [table],
                    |_| Ok(()),
                )
                .optional()?
                .is_some();
            if exists {
                conn.query_row(&format!("SELECT MAX(version) FROM {table}"), [], |r| {
                    r.get::<_, Option<i64>>(0)
                })?
                .unwrap_or(0)
            } else {
                0
            }
        }
    })
}

/// The version `schema` records in `conn`, refused when it is newer than this build's.
fn upgrade_check(
    conn: &Connection,
    file: Option<&Path>,
    schema: &Schema,
    policy: &UpgradePolicy,
) -> Result<i64, StoreError> {
    let found = version(conn, schema)?;
    let known = schema.current();
    if found > known {
        return Err(StoreError::NewerSchema {
            database: schema.name,
            path: file.map(Path::to_path_buf),
            found,
            known,
            backup: file.and_then(|f| readable_backup(f, schema, policy)),
        });
    }
    Ok(found)
}

/// The newest backup of `file` this build can read: of those an upgrade of `schema` made, which
/// name the version they hold, the newest that isn't above this build's; without one, the newest
/// of any other kind.
fn readable_backup(file: &Path, schema: &Schema, policy: &UpgradePolicy) -> Option<PathBuf> {
    let made = format!(".backup-{}-v", schema.label);
    let held = |backup: &PathBuf| -> Option<i64> {
        let name = backup.file_name()?.to_str()?;
        let (_, versions) = name.rsplit_once(&made)?;
        versions.split('-').next()?.parse().ok()
    };
    let all = backups::list(file, policy.backup_dir.as_deref());
    let newest =
        |wanted: &dyn Fn(Option<i64>) -> bool| all.iter().rev().find(|b| wanted(held(b))).cloned();
    newest(&|held| held.is_some_and(|v| v <= schema.current()))
        .or_else(|| newest(&|held| held.is_none()))
}

fn record_version(conn: &Connection, schema: &Schema, v: i64) -> rusqlite::Result<()> {
    match schema.versioning {
        Versioning::UserVersion => conn.pragma_update(None, "user_version", v),
        Versioning::Table(table) => {
            conn.execute_batch(&format!(
                "CREATE TABLE IF NOT EXISTS {table} (version INTEGER NOT NULL)"
            ))?;
            conn.execute(&format!("INSERT INTO {table} (version) VALUES (?1)"), [v])
                .map(|_| ())
        }
    }
}

/// Brings `conn` to `schema`'s current version, as the module documentation describes. `file` is
/// the database's path (`None` for an in-memory database, which is never backed up).
///
/// # Errors
/// [`StoreError::NewerSchema`] for a database a newer release wrote, [`StoreError::Backup`] when
/// the backup failed (nothing was migrated), or the SQLite error of a failed migration (nothing
/// was migrated either).
pub fn upgrade(
    conn: &Connection,
    file: Option<&Path>,
    schema: &Schema,
    policy: &UpgradePolicy,
) -> Result<Upgraded, StoreError> {
    upgrade_copying(conn, file, schema, policy, copy_online)
}

/// [`upgrade`], with the backup written by `copy`.
fn upgrade_copying(
    conn: &Connection,
    file: Option<&Path>,
    schema: &Schema,
    policy: &UpgradePolicy,
    copy: impl FnOnce(&Connection, &Path) -> Result<(), String>,
) -> Result<Upgraded, StoreError> {
    let from = upgrade_check(conn, file, schema, policy)?;
    let to = schema.current();
    if from == to {
        return Ok(Upgraded {
            from,
            to,
            backup: None,
        });
    }

    let backup = match file {
        Some(file) if from > 0 => Some(back_up(conn, file, schema, (from, to), policy, copy)?),
        _ => None,
    };

    let applied = usize::try_from(from).unwrap_or(0);
    conn.execute_batch("BEGIN IMMEDIATE")?;
    let result = schema
        .migrations
        .iter()
        .zip(1..)
        .skip(applied)
        .try_for_each(|(sql, version)| {
            conn.execute_batch(sql)?;
            record_version(conn, schema, version)
        })
        .and_then(|()| conn.execute_batch("COMMIT"));
    if let Err(e) = result {
        let _ = conn.execute_batch("ROLLBACK");
        return Err(e.into());
    }

    if let Some(file) = file {
        if backup.is_some() {
            log::info!(
                "{} database {}: schema upgraded from version {from} to {to}",
                capitalised(schema.name),
                file.display()
            );
            for old in backups::prune(file, policy.backup_dir.as_deref(), policy.keep_backups) {
                log::info!("Removed the old backup {}", old.display());
            }
        }
    }
    Ok(Upgraded { from, to, backup })
}

/// Copies the database to its backup with SQLite's online backup.
fn back_up(
    conn: &Connection,
    file: &Path,
    schema: &Schema,
    (from, to): (i64, i64),
    policy: &UpgradePolicy,
    copy: impl FnOnce(&Connection, &Path) -> Result<(), String>,
) -> Result<PathBuf, StoreError> {
    clear_partial(file, policy);
    let label = format!("{}-v{from}-v{to}", schema.label);
    let target = backups::backup_path(
        file,
        policy.backup_dir.as_deref(),
        Some(&label),
        SystemClock::new().utc_now(),
    );
    log::info!(
        "{} database {}: copying it ({}) to {} before upgrading its schema from version {from} to {to}",
        capitalised(schema.name),
        file.display(),
        size_text(database_size(conn)?),
        target.display()
    );
    if let Err(e) = copy(conn, &target) {
        return Err(StoreError::Backup {
            database: schema.name,
            path: file.to_path_buf(),
            backup: target.clone(),
            from,
            to,
            reason: e,
        });
    }
    log::info!(
        "{} database {}: backed up to {}",
        capitalised(schema.name),
        file.display(),
        target.display()
    );
    Ok(target)
}

/// Makes room for a copy of `file`: what earlier ones cut short left goes first.
fn clear_partial(file: &Path, policy: &UpgradePolicy) {
    for old in backups::clear_partial(file, policy.backup_dir.as_deref()) {
        log::info!("Removed the unfinished backup {}", old.display());
    }
}

/// How many bytes `conn`'s main database takes, and so a copy of it.
pub(crate) fn database_size(conn: &Connection) -> rusqlite::Result<u64> {
    let pages: u64 = conn.pragma_query_value(None, "page_count", |r| r.get(0))?;
    let page: u64 = conn.pragma_query_value(None, "page_size", |r| r.get(0))?;
    Ok(pages * page)
}

/// `bytes` in whole MiB, or in KiB below one MiB, rounded up.
#[must_use]
pub fn size_text(bytes: u64) -> String {
    const KIB: u64 = 1024;
    const MIB: u64 = KIB * 1024;
    if bytes < MIB {
        format!("{} KiB", bytes.div_ceil(KIB))
    } else {
        format!("{} MiB", bytes.div_ceil(MIB))
    }
}

/// Copies `conn`'s main database to `target` with SQLite's online backup. The copy has another
/// name until it is whole ([`backups::partial`]), and a failed one leaves no file behind.
fn copy_online(conn: &Connection, target: &Path) -> Result<(), String> {
    copy_online_to(conn, target, |_| Ok(()))
}

/// [`copy_online`], with `prepare` run on the new file's connection first.
fn copy_online_to(
    conn: &Connection,
    target: &Path,
    prepare: impl FnOnce(&Connection) -> rusqlite::Result<()>,
) -> Result<(), String> {
    let partial = backups::partial(target);
    copy_in_steps(conn, &partial, prepare, -1, &mut || Ok(()), |_| Ok(()))?;
    std::fs::rename(&partial, target).map_err(|e| {
        backups::discard(&partial);
        e.to_string()
    })
}

/// Copies `conn`'s main database to the new file `copy` with SQLite's online backup, `pages` pages
/// at a time (-1 for all of them), with `between` run between two steps: an error from it ends the
/// copy. `prepare` is run on the new file's connection first, and `check` once it is whole. A copy
/// that failed leaves no file behind.
///
/// While the source is written to, each step needs the same pages the first one saw: `conn` must
/// then hold a read transaction, or SQLite begins again from the first page.
pub(crate) fn copy_in_steps(
    conn: &Connection,
    copy: &Path,
    prepare: impl FnOnce(&Connection) -> rusqlite::Result<()>,
    pages: std::ffi::c_int,
    between: &mut dyn FnMut() -> Result<(), String>,
    check: impl FnOnce(&Connection) -> Result<(), String>,
) -> Result<(), String> {
    let failed = |e: rusqlite::Error| copy_failure(&e, database_size(conn).ok());
    let copied = (|| {
        let mut to = Connection::open(copy).map_err(failed)?;
        prepare(&to).map_err(failed)?;
        let steps = backup::Backup::new(conn, &mut to).map_err(failed)?;
        loop {
            match steps.step(pages).map_err(failed)? {
                backup::StepResult::Done => break,
                backup::StepResult::More => between()?,
                _ => {
                    return Err(failed(rusqlite::Error::SqliteFailure(
                        ffi::Error::new(ffi::SQLITE_BUSY),
                        None,
                    )))
                }
            }
        }
        drop(steps);
        check(&to)
    })();
    if copied.is_err() {
        backups::discard(copy);
    }
    copied
}

/// Why a copy of a database of `size` bytes failed. A copy that stops halfway leaves SQLite's
/// message at "not an error", so there the code says it.
fn copy_failure(e: &rusqlite::Error, size: Option<u64>) -> String {
    match e {
        rusqlite::Error::SqliteFailure(code, _) if code.code == ErrorCode::DiskFull => size
            .map_or_else(
                || "the disk is full".to_owned(),
                |size| format!("the disk is full; the copy needs {}", size_text(size)),
            ),
        rusqlite::Error::SqliteFailure(code, Some(message)) if message == "not an error" => {
            ffi::code_to_str(code.extended_code).to_owned()
        }
        e => e.to_string(),
    }
}

/// Backs up the database file at `file` as the schema upgrade does (SQLite's online backup, a
/// sibling named `<file>.backup-<label>-<UTC timestamp>`, or in `policy`'s folder), whatever its
/// schema, and keeps the newest `policy.keep_backups` backups of it. Used before a release is
/// installed over the file. The backup's path.
///
/// # Errors
/// When the file cannot be opened or copied; no backup is left behind.
pub fn snapshot(file: &Path, label: &str, policy: &UpgradePolicy) -> Result<PathBuf, String> {
    if !file.is_file() {
        return Err(format!("{}: no such database file", file.display()));
    }
    clear_partial(file, policy);
    let conn = Connection::open(file).map_err(|e| format!("{}: {e}", file.display()))?;
    let target = backups::backup_path(
        file,
        policy.backup_dir.as_deref(),
        Some(label),
        SystemClock::new().utc_now(),
    );
    copy_online(&conn, &target).map_err(|e| format!("{}: {e}", target.display()))?;
    drop(conn);
    for old in backups::prune(file, policy.backup_dir.as_deref(), policy.keep_backups) {
        if old != target {
            log::info!("Removed the old backup {}", old.display());
        }
    }
    Ok(target)
}

/// Puts the backup at `backup` back as the database file `file`: the file's `-wal` and `-shm`
/// companions are removed first (they belong to the file being replaced), then the backup is
/// copied over it. The database must not be open.
///
/// # Errors
/// When a file cannot be removed or copied.
pub fn restore(backup: &Path, file: &Path) -> std::io::Result<()> {
    for suffix in ["-wal", "-shm", "-journal"] {
        let mut companion = file.as_os_str().to_owned();
        companion.push(suffix);
        match std::fs::remove_file(PathBuf::from(companion)) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(e),
        }
    }
    std::fs::copy(backup, file).map(|_| ())
}

fn capitalised(s: &str) -> String {
    let mut c = s.chars();
    c.next().map_or_else(String::new, |f| {
        f.to_uppercase().collect::<String>() + c.as_str()
    })
}

/// Opens (creating when absent) the database file at `path` for `schema`: the connection prepared
/// as every empyrean-store connection is (collation, foreign keys, WAL), then [`upgrade`]d.
///
/// # Errors
/// As [`upgrade`], or when the file cannot be opened.
pub fn open(
    path: &Path,
    schema: &Schema,
    policy: &UpgradePolicy,
) -> Result<(Connection, Upgraded), StoreError> {
    let conn = Connection::open(path)?;
    // Refused before the connection is set up, so a newer release's file is left as it was.
    upgrade_check(&conn, Some(path), schema, policy)?;
    crate::sqlite_shard::prepare_connection(&conn, true)?;
    let upgraded = upgrade(&conn, Some(path), schema, policy)?;
    Ok((conn, upgraded))
}

#[cfg(test)]
mod tests {
    //! Divergence: V3
    //! A disk that fills while the backup is written: the upgrade doesn't run, and says so.
    //! Fixture: a temporary SQLite file, its copy capped at a few pages.

    use super::*;

    #[test]
    fn a_full_disk_is_named_with_the_room_the_copy_needs_and_nothing_is_left_or_migrated() {
        const V1: Schema = Schema {
            name: "test",
            label: "test",
            migrations: &["CREATE TABLE hero (name TEXT NOT NULL);"],
            versioning: Versioning::UserVersion,
        };
        const V2: Schema = Schema {
            migrations: &[V1.migrations[0], "CREATE TABLE foe (name TEXT NOT NULL);"],
            ..V1
        };
        let dir = std::env::temp_dir().join(format!("upgrade-disk-full-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("folder");
        let file = dir.join("game.db");
        let policy = UpgradePolicy::default();
        let (conn, _) = open(&file, &V1, &policy).expect("version 1");
        conn.execute("INSERT INTO hero VALUES (?1)", ["x".repeat(2 << 20)])
            .expect("two MiB");
        // An earlier start's copy was cut short, and takes room of its own.
        for end in ["", "-journal"] {
            let name = format!("game.db.backup-test-v1-v2-20260101T000000Z.partial{end}");
            std::fs::write(dir.join(name), b"x").expect("unfinished copy");
        }

        // SQLite answers a write past the cap as it answers one the disk has no room for.
        let err = upgrade_copying(&conn, Some(&file), &V2, &policy, |conn, target| {
            copy_online_to(conn, target, |to| {
                to.pragma_update(None, "max_page_count", 8)
            })
        })
        .expect_err("no room for the backup");
        let message = err.to_string();
        assert!(
            message.contains("the disk is full; the copy needs 3 MiB")
                && message.contains("Nothing was migrated"),
            "{message}"
        );
        assert_eq!(version(&conn, &V2).expect("version"), 1);
        let left: Vec<String> = std::fs::read_dir(&dir)
            .expect("folder")
            .map(|e| e.expect("entry").file_name().to_string_lossy().into_owned())
            .filter(|n| n.contains("backup"))
            .collect();
        assert!(left.is_empty(), "{left:?}");

        // With room again, the same upgrade runs.
        let up = upgrade(&conn, Some(&file), &V2, &policy).expect("room again");
        assert_eq!((up.from, up.to), (1, 2));
        drop(conn);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
