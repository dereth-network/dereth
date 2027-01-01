//! Whose turn it is in a world's folder: one program at a time writes into it, whether that merges
//! a person's changes or puts a newer release in its place.

use std::fs::{File, TryLockError};
use std::path::{Path, PathBuf};

/// Holds the world in the folder `root` for one program to write in, until it is let go of;
/// `None` while another one does.
///
/// # Errors
/// A lock file that can't be made.
pub fn hold(root: &Path) -> Result<Option<File>, String> {
    let root = whole(root);
    let path = std::fs::canonicalize(&root).unwrap_or(root);
    let name = number(path.to_string_lossy().to_lowercase().as_bytes());
    let path = std::env::temp_dir().join(format!("dereth-world-{name:016x}.lock"));
    let said = |e: std::io::Error| format!("{}: {e}", path.display());
    let open = File::options()
        .create(true)
        .truncate(false)
        .write(true)
        .open(&path);
    let lock = open.map_err(said)?;
    match lock.try_lock() {
        // On a disk that knows no locks nobody can say that another writes.
        Ok(()) | Err(TryLockError::Error(_)) => Ok(Some(lock)),
        Err(TryLockError::WouldBlock) => Ok(None),
    }
}

/// `root` from the top: a world opened from within its own folder has an empty one.
fn whole(root: &Path) -> PathBuf {
    let root = if root.as_os_str().is_empty() {
        Path::new(".")
    } else {
        root
    };
    std::path::absolute(root).unwrap_or_else(|_| root.to_owned())
}

/// A number that stands for `bytes` in every program and on every start (FNV-1a).
fn number(bytes: &[u8]) -> u64 {
    let more = |n: u64, b: &u8| (n ^ u64::from(*b)).wrapping_mul(0x0100_0000_01b3);
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, more)
}

/// The folder in which a newer release of the world in `root` is made before it takes its place.
#[must_use]
pub fn coming(root: &Path) -> PathBuf {
    beside(root, "fetching")
}

/// The folder the world in `root` is moved to while the newer release takes its place.
#[must_use]
pub fn before(root: &Path) -> PathBuf {
    beside(root, "before")
}

fn beside(root: &Path, what: &str) -> PathBuf {
    let root = whole(root);
    let name = root.file_name();
    let name = name.map_or_else(|| "world".into(), |n| n.to_string_lossy().into_owned());
    root.with_file_name(format!(".{name}-{what}"))
}

/// Whether a newer release is only partly in the place of the world in `root`: some of its files
/// may be in the other folders.
#[must_use]
pub fn is_partly_updated(root: &Path) -> bool {
    coming(root).exists() || before(root).exists()
}

#[cfg(test)]
mod tests {
    //! Behaviour: none (tooling: two programs in one world's folder)
    use super::*;

    #[test]
    fn one_program_at_a_time_has_a_world_however_its_folder_is_named() {
        let dir = std::env::temp_dir().join(format!("dereth-turns-{}", std::process::id()));
        let (one, two) = (dir.join("one"), dir.join("two"));
        std::fs::create_dir_all(&one).unwrap();
        std::fs::create_dir_all(&two).unwrap();
        let held = hold(&one).unwrap();
        assert!(held.is_some());
        assert!(hold(&two.join("../one")).unwrap().is_none());
        assert!(hold(&two).unwrap().is_some());
        drop(held);
        assert!(hold(&one).unwrap().is_some());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// A world opened from within its own folder is named by an empty one.
    #[test]
    fn the_folder_a_program_runs_in_is_known_by_its_name_too() {
        let here = std::env::current_dir().unwrap();
        for root in ["", "."] {
            assert_eq!(coming(Path::new(root)), coming(&here));
            assert_eq!(before(Path::new(root)), before(&here));
        }
        let held = hold(Path::new("")).unwrap();
        assert!(held.is_some());
        assert!(hold(&here).unwrap().is_none());
    }

    #[test]
    fn a_world_is_partly_updated_while_there_is_a_folder_of_its_update() {
        let dir = std::env::temp_dir().join(format!("dereth-partly-{}", std::process::id()));
        let root = dir.join("world");
        std::fs::create_dir_all(&root).unwrap();
        assert!(!is_partly_updated(&root));
        for folder in [coming(&root), before(&root)] {
            std::fs::create_dir_all(&folder).unwrap();
            assert!(is_partly_updated(&root));
            std::fs::remove_dir(&folder).unwrap();
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
