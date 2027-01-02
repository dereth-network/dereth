//! Not ACE: the backups the server keeps of a data file before it upgrades or replaces it, and
//! those of its players and accounts it makes once a day.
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
//!
//! The daily backups ([`DAILY`]), and those made before one is restored ([`BEFORE_RESTORE`]), are
//! kept and counted on their own: [`list_of`], [`clear_partial_of`] and [`prune_of`] see the ones
//! with the label they are given and nothing else, and [`list`], [`clear_partial`] and [`prune`]
//! see none of them. Neither kind can push out the other.

use std::path::{Path, PathBuf};

use crate::dotnet::datetime::DotNetDateTime;

/// How many backups of one file are kept (the newest ones).
pub const KEEP_BACKUPS: usize = 3;

/// The label of a backup made once a day, or when asked for.
pub const DAILY: &str = "daily";

/// The label of a backup made before an earlier one is restored.
pub const BEFORE_RESTORE: &str = "before-restore";

/// What follows a file's name in its backups' names.
const MARKER: &str = ".backup-";

/// What follows a backup's name while it is being written.
const PARTIAL: &str = ".partial";

/// What SQLite appends to a database's name for the journal of a transaction it hasn't finished.
const JOURNAL: &str = "-journal";

/// What SQLite appends to a database's name for the files it keeps beside it.
const COMPANIONS: [&str; 3] = [JOURNAL, "-wal", "-shm"];

/// `name` without what SQLite appended to it.
fn without_companion(name: &str) -> &str {
    COMPANIONS
        .iter()
        .find_map(|end| name.strip_suffix(end))
        .unwrap_or(name)
}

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

/// Removes the unfinished copy at `copy` and what SQLite keeps beside it.
pub fn discard(copy: &Path) {
    let _ = std::fs::remove_file(copy);
    for file in companions(copy) {
        let _ = std::fs::remove_file(file);
    }
}

/// Which backups of a file are meant.
#[derive(Clone, Copy)]
enum Which<'a> {
    /// Those made before the file was upgraded or replaced.
    Before,
    /// Those with this label.
    Of(&'a str),
}

impl Which<'_> {
    /// Whether `backup`, the name of a backup of `name`, is one of them.
    fn takes(self, name: &str, backup: &str) -> bool {
        let label = backup
            .strip_prefix(name)
            .and_then(|rest| rest.strip_prefix(MARKER))
            .and_then(|rest| rest.rsplit_once('-'))
            .map_or("", |(label, _)| label);
        match self {
            Self::Before => label != DAILY && label != BEFORE_RESTORE,
            Self::Of(wanted) => label == wanted,
        }
    }
}

/// When the backup at `backup` of `file` was made (UTC, to the second), as its name says.
#[must_use]
pub fn made_at(file: &Path, backup: &Path) -> Option<DotNetDateTime> {
    let (t, _) = age_key(&file_name(file), &file_name(backup))?;
    crate::calendar::parse_utc(&format!(
        "{}-{}-{}T{}:{}:{}Z",
        &t[..4],
        &t[4..6],
        &t[6..8],
        &t[9..11],
        &t[11..13],
        &t[13..15]
    ))
    .ok()
}

/// The backup of `file`, beside it, that `id` (a label and a timestamp) names.
#[must_use]
pub fn named(file: &Path, id: &str) -> PathBuf {
    with_suffix(file, &format!("{MARKER}{id}"))
}

/// What the backup at `backup` of `file` is called without the file's name: its label and its
/// timestamp, which the backups of several files made together share.
#[must_use]
pub fn id_of(file: &Path, backup: &Path) -> Option<String> {
    let name = file_name(backup);
    let id = name.strip_prefix(&file_name(file))?.strip_prefix(MARKER)?;
    Some(id.to_owned())
}

/// The id ([`id_of`]) of a backup of all of `files` made together at `now` (UTC), which none of
/// them has yet.
#[must_use]
pub fn new_id(files: &[PathBuf], label: &str, now: DotNetDateTime) -> String {
    let base = format!("{label}-{}", utc_timestamp(now));
    let taken = |id: &str| {
        files.iter().any(|f| {
            let backup = named(f, id);
            backup.exists() || partial(&backup).exists()
        })
    };
    let mut id = base.clone();
    let mut n = 2;
    while taken(&id) {
        id = format!("{base}.{n}");
        n += 1;
    }
    id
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

/// The backups of `file` in `dir` (the file's own folder when `None`) made before it was upgraded
/// or replaced, oldest first. A copy cut short is not one.
#[must_use]
pub fn list(file: &Path, dir: Option<&Path>) -> Vec<PathBuf> {
    listed(file, dir, Which::Before)
}

/// The backups of `file` labelled `label` in `dir` (the file's own folder when `None`), oldest
/// first. A copy cut short is not one.
#[must_use]
pub fn list_of(file: &Path, dir: Option<&Path>, label: &str) -> Vec<PathBuf> {
    listed(file, dir, Which::Of(label))
}

fn listed(file: &Path, dir: Option<&Path>, which: Which) -> Vec<PathBuf> {
    let name = file_name(file);
    let mut found: Vec<((String, u32), PathBuf)> = files_beside(file, dir)
        .into_iter()
        .filter(|(n, _)| which.takes(&name, n))
        .filter_map(|(n, path)| age_key(&name, &n).map(|k| (k, path)))
        .filter(|(_, path)| !with_suffix(path, JOURNAL).exists())
        .collect();
    found.sort();
    found.into_iter().map(|(_, p)| p).collect()
}

/// What copies cut short left of `file`'s backups in `dir`: the copies and what SQLite kept beside
/// them.
fn cut_short(file: &Path, dir: Option<&Path>, which: Which) -> Vec<PathBuf> {
    let name = file_name(file);
    let mut found: Vec<PathBuf> = files_beside(file, dir)
        .into_iter()
        .filter(|(n, path)| {
            let copy = without_companion(n);
            if let Some(backup) = copy.strip_suffix(PARTIAL) {
                return which.takes(&name, backup) && age_key(&name, backup).is_some();
            }
            // Only a journal marks a copy that has a backup's name as one never finished.
            match n.strip_suffix(JOURNAL).unwrap_or(n) {
                copy if !which.takes(&name, copy) => false,
                copy => {
                    age_key(&name, copy).is_some()
                        && (copy != n || with_suffix(path, JOURNAL).exists())
                }
            }
        })
        .map(|(_, path)| path)
        .collect();
    // Each copy comes before what is beside it.
    found.sort();
    found
}

/// The newest backup of `file` in `dir` (the file's own folder when `None`).
#[must_use]
pub fn newest(file: &Path, dir: Option<&Path>) -> Option<PathBuf> {
    list(file, dir).pop()
}

/// Removes the unfinished copies of `file` in `dir` (the file's own folder when `None`) that are
/// named as such, with what SQLite kept beside them: those begun before it was upgraded or
/// replaced. Returns the files removed; one that cannot be removed is logged and left.
pub fn clear_partial(file: &Path, dir: Option<&Path>) -> Vec<PathBuf> {
    clear(file, dir, Which::Before)
}

/// [`clear_partial`] for the copies labelled `label`.
pub fn clear_partial_of(file: &Path, dir: Option<&Path>, label: &str) -> Vec<PathBuf> {
    clear(file, dir, Which::Of(label))
}

fn clear(file: &Path, dir: Option<&Path>, which: Which) -> Vec<PathBuf> {
    let named = |path: &PathBuf| without_companion(&path.to_string_lossy()).ends_with(PARTIAL);
    remove(cut_short(file, dir, which).into_iter().filter(named))
}

/// The files SQLite keeps beside the database at `file`, whether or not they are there.
#[must_use]
pub fn companions(file: &Path) -> [PathBuf; 3] {
    COMPANIONS.map(|end| with_suffix(file, end))
}

/// Removes `files`, each with what SQLite kept beside it; the ones that went.
fn remove(files: impl IntoIterator<Item = PathBuf>) -> Vec<PathBuf> {
    let mut removed = Vec::new();
    for old in files {
        // Without its journal, a copy that could not be removed would pass for a whole one.
        let copy = old.to_str().map(|p| (p, without_companion(p)));
        if copy.is_some_and(|(p, copy)| copy != p && Path::new(copy).exists()) {
            continue;
        }
        match std::fs::remove_file(&old) {
            Ok(()) => {
                for file in companions(&old) {
                    let _ = std::fs::remove_file(file);
                }
                removed.push(old);
            }
            // It went with the copy it was beside.
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => log::warn!("Could not remove the old backup {}: {e}", old.display()),
        }
    }
    removed
}

/// Removes all but the newest `keep` backups of `file` in `dir` (the file's own folder when
/// `None`) of those made before it was upgraded or replaced, and what copies cut short left, once
/// there is a whole backup. Returns the files removed; one that cannot be removed is logged and
/// left.
pub fn prune(file: &Path, dir: Option<&Path>, keep: usize) -> Vec<PathBuf> {
    prune_which(file, dir, Which::Before, keep)
}

/// [`prune`] for the backups labelled `label`.
pub fn prune_of(file: &Path, dir: Option<&Path>, label: &str, keep: usize) -> Vec<PathBuf> {
    prune_which(file, dir, Which::Of(label), keep)
}

fn prune_which(file: &Path, dir: Option<&Path>, which: Which, keep: usize) -> Vec<PathBuf> {
    let all = listed(file, dir, which);
    let excess = all.len().saturating_sub(keep);
    let unfinished = if all.is_empty() {
        Vec::new()
    } else {
        cut_short(file, dir, which)
    };
    remove(all.into_iter().take(excess).chain(unfinished))
}
