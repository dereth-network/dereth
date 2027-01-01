//! The merges of a person's pieces of work into a world's files that can be taken back: of each, in
//! `merged/<name>.json` of their folder for the world, the files it wrote, as they were before and
//! after ([`crate::writing`] notes them down so while it writes).
//!
//! A merge is taken back while each of its files is as it left it, and as carefully as it was made:
//! all of it or nothing, whatever happens meanwhile.

use std::path::{Path, PathBuf};
use std::time::SystemTime;

use crate::pieces::{note, undoing};
use crate::tell::count;
use crate::writing::{alone, forget, Note, Unwritten};

/// How many are kept at most.
const MOST: usize = 10;

/// How many bytes they are at most, all together.
const ROOM: u64 = 500 << 20;

/// The merge of the piece of work `name` in `folder`.
fn file(folder: &Path, name: &str) -> PathBuf {
    folder.join("merged").join(format!("{name}.json"))
}

/// Keeps what the note says of the piece of work `name` in `folder`, which is in the world's files
/// now, and lets go of the oldest merges.
///
/// # Errors
/// A file that can't be moved there; the note is where it was.
pub fn keep(folder: &Path, name: &str) -> Result<(), String> {
    let (note, to) = (note(folder, name), file(folder, name));
    let said = |e: std::io::Error| format!("{}: {e}", to.display());
    std::fs::create_dir_all(folder.join("merged")).map_err(said)?;
    std::fs::rename(&note, &to).map_err(said)?;
    prune(&folder.join("merged"), MOST, ROOM);
    Ok(())
}

/// Lets go of all in the folder `merged` but the newest `most`, which are no more than `room`
/// bytes.
fn prune(merged: &Path, most: usize, room: u64) {
    let there = std::fs::read_dir(merged).into_iter().flatten().flatten();
    let mut all: Vec<(SystemTime, PathBuf, u64)> = there
        .filter(|e| e.path().extension().is_some_and(|e| e == "json"))
        .filter_map(|e| {
            let m = e.metadata().ok()?;
            Some((m.modified().ok()?, e.path(), m.len()))
        })
        .collect();
    all.sort_by(|a, b| b.cmp(a));
    let mut bytes = 0;
    for (n, (_, path, len)) in all.iter().enumerate() {
        bytes += len;
        if n >= most || bytes > room {
            let _ = std::fs::remove_file(path);
        }
    }
}

/// Whether the merge of the piece of work `name` in `folder` is kept.
#[must_use]
pub fn has(folder: &Path, name: &str) -> bool {
    file(folder, name).is_file()
}

/// Whether the merge of the piece of work `name` in `folder` can be taken back in the world in the
/// folder `root`.
///
/// # Errors
/// Why it can't, as a sentence.
pub fn can_undo(folder: &Path, name: &str, root: &Path) -> Result<(), String> {
    noted(folder, name, root).map(|_| ())
}

fn noted(folder: &Path, name: &str, root: &Path) -> Result<Note, String> {
    let note = Note::read(&file(folder, name))?;
    let note = note.ok_or("Only the latest merges can be undone.")?;
    let others = note.others(root)?;
    match &others[..] {
        [] => Ok(note),
        [one] => Err(format!("{} has changed since.", one.display())),
        [one, more @ ..] => Err(format!(
            "{} and {} have changed since.",
            one.display(),
            count(more.len(), "other file")
        )),
    }
}

/// Puts the world's files back as they were before the piece of work `name` in `folder` was merged
/// into them; `root` is the world's folder. What it does is noted down ([`undoing`]) until the
/// piece of work is seen to and [`undone`] says so.
///
/// # Errors
/// As [`crate::draft::View::write`], and a merge that can't be taken back ([`can_undo`]).
pub fn undo(folder: &Path, name: &str, root: &Path) -> Result<(), Unwritten> {
    let _alone = alone(root)?;
    let back = noted(folder, name, root)?.back();
    let note = undoing(folder, name);
    back.keep(&note)?;
    back.write(&note, root)
}

/// The piece of work `name` in `folder` is one to go on with again: its merge is no more.
pub fn undone(folder: &Path, name: &str) {
    forget(&file(folder, name));
    forget(&undoing(folder, name));
}

#[cfg(test)]
mod tests {
    //! Behaviour: none (tooling: how many merges are kept)
    use super::*;

    #[test]
    fn the_newest_merges_are_kept_as_far_as_there_is_room() {
        let dir = std::env::temp_dir().join(format!("lyceum-merges-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let there = || {
            let names = std::fs::read_dir(&dir).unwrap().flatten();
            let mut names: Vec<_> = names
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .collect();
            names.sort();
            names
        };
        for n in 0..5 {
            let file = std::fs::File::create(dir.join(format!("{n}.json"))).unwrap();
            file.set_len(10).unwrap();
            let at = SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(n);
            file.set_modified(at).unwrap();
        }
        prune(&dir, 4, 1000);
        assert_eq!(there(), ["1.json", "2.json", "3.json", "4.json"]);
        prune(&dir, 4, 25);
        assert_eq!(there(), ["3.json", "4.json"]);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
