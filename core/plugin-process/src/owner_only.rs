//! Files only this account can read: the endpoint file a plugin the player starts reads the
//! endpoint and token from, and the folder it is kept in.
//!
//! On Unix the folder's mode is `0700` and the file's `0600`. On Windows each is given, as it is
//! made, a protected access list with one entry: full control for this account's user. Either way
//! the file is made new each time, never written through one already there.

use std::io::Write as _;
use std::path::Path;

#[cfg(windows)]
#[allow(unsafe_code)]
mod windows;

/// Make the folder `dir`, and the folders above it, entered by this account alone; a folder
/// already there is closed to the others.
///
/// # Errors
/// It could not be made, or something other than a folder is there.
pub fn create_dir(dir: &Path) -> std::io::Result<()> {
    if let Some(parent) = dir.parent() {
        std::fs::create_dir_all(parent)?;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::{DirBuilderExt as _, PermissionsExt as _};
        match std::fs::DirBuilder::new().mode(0o700).create(dir) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(e),
        }
        if !std::fs::symlink_metadata(dir)?.is_dir() {
            return Err(std::io::Error::other("not a folder"));
        }
        std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700))
    }
    #[cfg(windows)]
    {
        windows::create_dir(dir)
    }
    #[cfg(not(any(unix, windows)))]
    {
        std::fs::create_dir_all(dir)
    }
}

/// Write `bytes` as a new file at `path`, readable and writable by this account alone. Whatever
/// was at `path` is removed first.
///
/// # Errors
/// It could not be written.
pub fn write_file(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    match std::fs::remove_file(path) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(e),
    }
    #[cfg(unix)]
    let mut file = {
        use std::os::unix::fs::OpenOptionsExt as _;
        std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(path)?
    };
    #[cfg(windows)]
    let mut file = windows::create_file(path)?;
    #[cfg(not(any(unix, windows)))]
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)?;
    file.write_all(bytes)
}

/// The access list of the file or folder at `path`, in the system's descriptor language, and this
/// account's user, as it is written there: for a test to check that only this account is let in.
///
/// # Errors
/// It could not be read.
#[cfg(windows)]
pub fn access_list(path: &Path) -> std::io::Result<(String, String)> {
    windows::access_list(path)
}

#[cfg(test)]
mod tests {
    //! Behaviour: none (the owner-only files the socket binding names; the endpoint file's own
    //! behavior is pinned by the remote cases in the test kit).
    use super::{create_dir, write_file};

    fn scratch(tag: &str) -> std::path::PathBuf {
        let dir =
            std::env::temp_dir().join(format!("dereth-owner-only-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn a_file_is_written_new_where_this_account_alone_can_read_it() {
        let dir = scratch("file").join("inner");
        create_dir(&dir).expect("the folder");
        let path = dir.join("endpoint.json");
        std::fs::write(&path, b"planted").expect("a file already there");
        write_file(&path, b"{}").expect("written");
        assert_eq!(std::fs::read(&path).expect("read"), b"{}");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            let mode = |p: &std::path::Path| {
                std::fs::metadata(p).expect("metadata").permissions().mode() & 0o777
            };
            assert_eq!(mode(&dir), 0o700);
            assert_eq!(mode(&path), 0o600);
        }
        #[cfg(windows)]
        for p in [&dir, &path] {
            let (dacl, user) = super::access_list(p).expect("its access list");
            assert!(dacl.starts_with("D:P("), "{dacl}");
            assert_eq!(dacl.matches('(').count(), 1, "{dacl}");
            // Windows writes the built-in Administrator (account 500) by its alias, `LA`, not its SID.
            let alias = user.ends_with("-500") && dacl.contains(";;;LA)");
            assert!(
                dacl.contains(&format!(";;;{user})")) || alias,
                "{dacl} {user}"
            );
        }
        let _ = std::fs::remove_dir_all(dir.parent().expect("the scratch folder"));
    }

    #[cfg(unix)]
    #[test]
    fn a_folder_already_there_is_closed_to_the_others() {
        use std::os::unix::fs::PermissionsExt as _;
        let dir = scratch("open");
        std::fs::create_dir_all(&dir).expect("made");
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o755)).expect("opened");
        create_dir(&dir).expect("closed");
        let mode = std::fs::metadata(&dir)
            .expect("metadata")
            .permissions()
            .mode()
            & 0o777;
        assert_eq!(mode, 0o700);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
