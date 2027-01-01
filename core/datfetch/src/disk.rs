//! What a person reads when a disk is full.

use std::io::{Error, ErrorKind};
use std::path::{Path, PathBuf};

/// How the system's own words for a full disk, or for a person's share of one that is used up, end;
/// and how those of the characters' database do.
const FULL: &[&str] = if cfg!(windows) {
    &[
        "(os error 112)",
        "(os error 39)",
        "database or disk is full",
    ]
} else if cfg!(target_os = "macos") {
    &["(os error 28)", "(os error 69)", "database or disk is full"]
} else {
    &[
        "(os error 28)",
        "(os error 122)",
        "database or disk is full",
    ]
};

/// That the disk which holds `folder` is full, and what to do about it.
#[must_use]
pub fn full(folder: &Path) -> String {
    format!(
        "the disk that holds {} is full. Free some space, then try again.",
        folder.display()
    )
}

/// Why `path` couldn't be written, or read: `what` is what was being done to it.
#[must_use]
pub fn why(what: &str, path: &Path, e: &Error) -> String {
    if matches!(e.kind(), ErrorKind::StorageFull | ErrorKind::QuotaExceeded) {
        return full(path.parent().unwrap_or(path));
    }
    format!("could not {what} {}: {e}", path.display())
}

/// `said`, which a program says of what went wrong, in plain words when that is a full disk. The
/// disk is that of the file it names; of `folder` when that holds the file, or when it names none.
#[must_use]
pub fn plainly(said: &str, folder: &Path) -> String {
    let said = said.trim_end();
    if !FULL.iter().any(|end| said.ends_with(end)) {
        return said.to_owned();
    }
    let named = said.rsplit_once(": ").map_or("", |(before, _)| before);
    let file = Path::new(named);
    let elsewhere = file.is_absolute() && !file.starts_with(folder);
    let of = elsewhere
        .then(|| file.parent().map(PathBuf::from))
        .flatten();
    full(of.as_deref().unwrap_or(folder))
}

#[cfg(test)]
mod tests {
    //! Behaviour: none (tooling: what is said when a disk is full)
    use super::*;

    fn no_room() -> Error {
        let code = if cfg!(windows) { 112 } else { 28 };
        Error::from_raw_os_error(code)
    }

    #[test]
    fn a_full_disk_is_said_by_its_folder_and_what_to_do() {
        let folder = std::env::temp_dir().join("months");
        let file = folder.join(".making-7").join("world.pack");
        let plain = full(&folder);
        for said in [
            format!("{}: {}", file.display(), no_room()),
            format!("[cell]: i/o error: {}", no_room()),
            "the characters: database or disk is full".to_owned(),
        ] {
            assert_eq!(plainly(&said, &folder), plain, "{said}");
        }
        // Another disk than the one the folder is on is the one to make room on.
        let other = std::env::temp_dir().join("downloads");
        let said = format!("{}: {}", other.join("a.7z").display(), no_room());
        assert_eq!(plainly(&said, &folder), full(&other));
        assert_eq!(
            why("write", &file, &no_room()),
            full(file.parent().unwrap())
        );
        assert!(!plain.contains("os error"), "{plain}");
    }

    #[test]
    fn whatever_else_went_wrong_is_said_as_it_was() {
        let folder = std::env::temp_dir();
        for said in [
            "there is no month by that name",
            "a.toml: the disk is fuller",
        ] {
            assert_eq!(plainly(said, &folder), said);
        }
        let denied = Error::from(ErrorKind::PermissionDenied);
        let said = why("write", &folder.join("a"), &denied);
        assert!(said.starts_with("could not write "), "{said}");
    }
}
