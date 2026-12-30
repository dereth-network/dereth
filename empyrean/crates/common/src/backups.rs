//! Not ACE: the backups the server keeps of a data file before it upgrades or replaces it.
//!
//! A backup is a sibling of the file it copies, named
//! `<file name>.backup-<label>-<UTC timestamp>` (`shard.db.backup-shard-v1-v2-20260928T141503Z`),
//! or `<file name>.backup-<UTC timestamp>` without a label (`world.pack.backup-20260928T141503Z`).
//! The timestamp is the UTC time the backup was made, to the second, so names sort by age; two
//! backups made in the same second get `.2`, `.3`, ... after the timestamp.
//!
//! A backup that takes time is written as [`partial`] names it, and renamed once it is whole. A copy
//! cut short therefore never has a backup's name, and [`clear_partial`] removes it before the next
//! copy needs the room. Older releases copied a database straight to the
//! backup's name; there SQLite's own `-journal` file beside the copy marks one it never finished.
//!
//! Only the newest [`KEEP_BACKUPS`] backups of a file are kept: [`prune`] removes the older ones
//! once a new backup has done its job, and with them what copies cut short left.

use std::path::{Path, PathBuf};

use crate::dotnet::datetime::DotNetDateTime;

/// How many backups of one file are kept (the newest ones).
pub const KEEP_BACKUPS: usize = 3;

/// What follows a file's name in its backups' names.
const MARKER: &str = ".backup-";

/// What follows a backup's name while it is being written.
const PARTIAL: &str = ".partial";

/// What SQLite appends to a database's name for the journal of a transaction it hasn't finished.
const JOURNAL: &str = "-journal";

/// `t` (UTC) as a compact timestamp: `YYYYMMDDTHHMMSSZ`.
#[must_use]
pub fn utc_timestamp(t: DotNetDateTime) -> String {
    format!(
        "{:04}{:02}{:02}T{:02}{:02}{:02}Z",
        t.year(),
        t.month(),
        t.day(),
        t.hour(),
        t.minute(),
        t.second()
    )
}

fn file_name(file: &Path) -> String {
    file.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// Where a new backup of `file` goes: in `dir` (the file's own folder when `None`), named for
/// `label` and `now` (UTC), and not the name of anything already there.
#[must_use]
pub fn backup_path(
    file: &Path,
    dir: Option<&Path>,
    label: Option<&str>,
    now: DotNetDateTime,
) -> PathBuf {
    let dir = dir.map_or_else(
        || file.parent().map(Path::to_path_buf).unwrap_or_default(),
        Path::to_path_buf,
    );
    let mut base = format!("{}{MARKER}", file_name(file));
    if let Some(label) = label.filter(|l| !l.is_empty()) {
        base.push_str(label);
        base.push('-');
    }
    base.push_str(&utc_timestamp(now));
    let mut candidate = dir.join(&base);
    let mut n = 2;
    while candidate.exists() || partial(&candidate).exists() {
        candidate = dir.join(format!("{base}.{n}"));
        n += 1;
    }
    candidate
}

fn with_suffix(file: &Path, suffix: &str) -> PathBuf {
    let mut name = file.as_os_str().to_owned();
    name.push(suffix);
    PathBuf::from(name)
}

/// The name `backup` is written under until it is whole.
#[must_use]
pub fn partial(backup: &Path) -> PathBuf {
    with_suffix(backup, PARTIAL)
}

/// Removes the unfinished copy at `copy` and its journal.
pub fn discard(copy: &Path) {
    for file in [copy.to_path_buf(), with_suffix(copy, JOURNAL)] {
        let _ = std::fs::remove_file(file);
    }
}

/// The sort key of a backup's name: its timestamp (and same-second counter), or `None` when the
/// name is not a backup of `name`.
fn age_key(name: &str, backup: &str) -> Option<(String, u32)> {
    let rest = backup.strip_prefix(name)?.strip_prefix(MARKER)?;
    let last = rest.rsplit('-').next()?;
    let (stamp, counter) = match last.split_once('.') {
        Some((s, c)) => (s, c.parse().ok()?),
        None => (last, 1),
    };
    let ok = stamp.len() == 16
        && stamp.as_bytes()[8] == b'T'
        && stamp.ends_with('Z')
        && stamp[..8].bytes().all(|b| b.is_ascii_digit())
        && stamp[9..15].bytes().all(|b| b.is_ascii_digit());
    ok.then(|| (stamp.to_owned(), counter))
}

/// The files in `dir` (the folder of `file` when `None`), with their names.
fn files_beside(file: &Path, dir: Option<&Path>) -> Vec<(String, PathBuf)> {
    let dir = dir.map_or_else(
        || file.parent().map(Path::to_path_buf).unwrap_or_default(),
        Path::to_path_buf,
    );
    let read_dir = if dir.as_os_str().is_empty() {
        std::fs::read_dir(".")
    } else {
        std::fs::read_dir(&dir)
    };
    let Ok(entries) = read_dir else {
        return Vec::new();
    };
    entries
        .filter_map(Result::ok)
        .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
        .map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            let path = dir.join(&name);
            (name, path)
        })
        .collect()
}

/// The backups of `file` in `dir` (the file's own folder when `None`), oldest first. A copy cut
/// short is not one.
#[must_use]
pub fn list(file: &Path, dir: Option<&Path>) -> Vec<PathBuf> {
    let name = file_name(file);
    let mut found: Vec<((String, u32), PathBuf)> = files_beside(file, dir)
        .into_iter()
        .filter_map(|(n, path)| age_key(&name, &n).map(|k| (k, path)))
        .filter(|(_, path)| !with_suffix(path, JOURNAL).exists())
        .collect();
    found.sort();
    found.into_iter().map(|(_, p)| p).collect()
}

/// What copies cut short left of `file`'s backups in `dir`: the copies and their journals.
fn cut_short(file: &Path, dir: Option<&Path>) -> Vec<PathBuf> {
    let name = file_name(file);
    let mut found: Vec<PathBuf> = files_beside(file, dir)
        .into_iter()
        .filter(|(n, path)| {
            let copy = n.strip_suffix(JOURNAL).unwrap_or(n);
            match copy.strip_suffix(PARTIAL) {
                Some(backup) => age_key(&name, backup).is_some(),
                None => {
                    age_key(&name, copy).is_some()
                        && (copy != n || with_suffix(path, JOURNAL).exists())
                }
            }
        })
        .map(|(_, path)| path)
        .collect();
    // Each copy comes before its journal.
    found.sort();
    found
}

/// The newest backup of `file` in `dir` (the file's own folder when `None`).
#[must_use]
pub fn newest(file: &Path, dir: Option<&Path>) -> Option<PathBuf> {
    list(file, dir).pop()
}

/// Removes the unfinished copies of `file` in `dir` (the file's own folder when `None`) that are
/// named as such, with their journals. Returns the files removed; one that cannot be removed is
/// logged and left.
pub fn clear_partial(file: &Path, dir: Option<&Path>) -> Vec<PathBuf> {
    let named = |path: &PathBuf| {
        let name = path.to_string_lossy();
        name.strip_suffix(JOURNAL)
            .unwrap_or(&name)
            .ends_with(PARTIAL)
    };
    remove(cut_short(file, dir).into_iter().filter(named))
}

/// Removes `files`; the ones that went.
fn remove(files: impl IntoIterator<Item = PathBuf>) -> Vec<PathBuf> {
    let mut removed = Vec::new();
    for old in files {
        // Without its journal, a copy that could not be removed would pass for a whole one.
        let copy = old.to_str().and_then(|p| p.strip_suffix(JOURNAL));
        if copy.is_some_and(|copy| Path::new(copy).exists()) {
            continue;
        }
        match std::fs::remove_file(&old) {
            Ok(()) => removed.push(old),
            Err(e) => log::warn!("Could not remove the old backup {}: {e}", old.display()),
        }
    }
    removed
}

/// Removes all but the newest `keep` backups of `file` in `dir` (the file's own folder when
/// `None`), and what copies cut short left, once there is a whole backup. Returns the files
/// removed; one that cannot be removed is logged and left.
pub fn prune(file: &Path, dir: Option<&Path>, keep: usize) -> Vec<PathBuf> {
    let all = list(file, dir);
    let excess = all.len().saturating_sub(keep);
    let unfinished = if all.is_empty() {
        Vec::new()
    } else {
        cut_short(file, dir)
    };
    remove(all.into_iter().take(excess).chain(unfinished))
}
