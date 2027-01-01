//! Where a world's sources are kept: read as text, written whole.
//!
//! The format reads and writes its files through a [`SourceStore`], never by itself. A folder on
//! disk ([`DiskStore`]) is the usual one; a builder with no file system it can open by path (a
//! browser's) supplies its own, and the format behaves exactly as it does on disk.
//! [`MemoryStore`] keeps its files in memory.

use std::collections::BTreeMap;
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use crate::origins::Origins;

/// A world's sources, by path.
pub trait SourceStore {
    /// The file at `path`, as bytes.
    ///
    /// # Errors
    /// [`io::ErrorKind::NotFound`] when there is none, and the storage's own errors.
    fn read(&self, path: &Path) -> io::Result<Vec<u8>>;

    /// The file at `path`, as text.
    ///
    /// # Errors
    /// As [`SourceStore::read`], and [`io::ErrorKind::InvalidData`] for text that is not UTF-8.
    fn read_to_string(&self, path: &Path) -> io::Result<String> {
        String::from_utf8(self.read(path)?)
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))
    }

    /// Whether there is a file at `path`.
    fn is_file(&self, path: &Path) -> bool;

    /// Write a new file at `path`, made durable before this returns.
    ///
    /// # Errors
    /// [`io::ErrorKind::AlreadyExists`] when there is one, and the storage's own errors.
    fn create_new(&self, path: &Path, bytes: &[u8]) -> io::Result<()>;

    /// Put `bytes` at `path` in place of what is there, whole or not at all: a reader never sees
    /// half of them. `temp`, beside `path`, is where they wait until they replace it.
    ///
    /// # Errors
    /// The storage's own errors.
    fn replace(&self, path: &Path, temp: &Path, bytes: &[u8]) -> io::Result<()>;

    /// Write `bytes` at `path`, in place of any file there, making the folders it is in.
    ///
    /// # Errors
    /// The storage's own errors.
    fn write(&self, path: &Path, bytes: &[u8]) -> io::Result<()>;

    /// Remove the file at `path`.
    ///
    /// # Errors
    /// [`io::ErrorKind::NotFound`] when there is none, and the storage's own errors.
    fn remove(&self, path: &Path) -> io::Result<()>;

    /// Where the file is of the world whose key is `of`, which the world whose file is `world` and
    /// whose key is `key` started from, when that is kept apart from it ([`crate::origins`]).
    fn origin(&self, world: &Path, key: &str, of: &str) -> Option<PathBuf> {
        let _ = (world, key, of);
        None
    }
}

/// Why the file at `path` couldn't be read or written, in a sentence when the disk is full.
#[must_use]
pub fn failed(path: &Path, e: &io::Error) -> String {
    match e.kind() {
        io::ErrorKind::StorageFull | io::ErrorKind::QuotaExceeded => {
            format!("There is no room left on the disk for {}.", path.display())
        }
        _ => format!("{}: {e}", path.display()),
    }
}

/// Files on disk.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DiskStore;

impl SourceStore for DiskStore {
    fn read(&self, path: &Path) -> io::Result<Vec<u8>> {
        std::fs::read(path)
    }

    fn read_to_string(&self, path: &Path) -> io::Result<String> {
        std::fs::read_to_string(path)
    }

    fn is_file(&self, path: &Path) -> bool {
        path.is_file()
    }

    fn create_new(&self, path: &Path, bytes: &[u8]) -> io::Result<()> {
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(path)?;
        file.write_all(bytes).and_then(|()| file.sync_all())
    }

    fn replace(&self, path: &Path, temp: &Path, bytes: &[u8]) -> io::Result<()> {
        self.create_new(temp, bytes)?;
        std::fs::rename(temp, path)
    }

    fn write(&self, path: &Path, bytes: &[u8]) -> io::Result<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        // What is there stays until the new file is whole on the disk. A link stays one.
        let path = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_owned());
        let mode = std::fs::metadata(&path).map(|m| m.permissions()).ok();
        if mode.as_ref().is_some_and(|m| m.readonly()) {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        let part = path.with_file_name(format!(".{name}.{}.new", std::process::id()));
        let written = std::fs::File::create(&part)
            .and_then(|mut f| f.write_all(bytes).and_then(|()| f.sync_all()))
            .and_then(|()| mode.map_or(Ok(()), |m| std::fs::set_permissions(&part, m)))
            .and_then(|()| std::fs::rename(&part, &path));
        if written.is_err() {
            let _ = std::fs::remove_file(&part);
        }
        written
    }

    fn remove(&self, path: &Path) -> io::Result<()> {
        std::fs::remove_file(path)
    }

    fn origin(&self, world: &Path, key: &str, of: &str) -> Option<PathBuf> {
        Origins::here()?.find(world, key, of)
    }
}

/// Files kept in memory, by path.
#[derive(Debug, Default)]
pub struct MemoryStore {
    files: Mutex<BTreeMap<PathBuf, Vec<u8>>>,
}

impl MemoryStore {
    fn files(&self) -> std::sync::MutexGuard<'_, BTreeMap<PathBuf, Vec<u8>>> {
        self.files.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Every file, by path.
    #[must_use]
    pub fn snapshot(&self) -> BTreeMap<PathBuf, Vec<u8>> {
        self.files().clone()
    }
}

fn not_found(path: &Path) -> io::Error {
    io::Error::new(io::ErrorKind::NotFound, path.display().to_string())
}

impl SourceStore for MemoryStore {
    fn read(&self, path: &Path) -> io::Result<Vec<u8>> {
        self.files()
            .get(path)
            .cloned()
            .ok_or_else(|| not_found(path))
    }

    fn is_file(&self, path: &Path) -> bool {
        self.files().contains_key(path)
    }

    fn create_new(&self, path: &Path, bytes: &[u8]) -> io::Result<()> {
        let mut files = self.files();
        if files.contains_key(path) {
            return Err(io::Error::new(
                io::ErrorKind::AlreadyExists,
                path.display().to_string(),
            ));
        }
        files.insert(path.to_path_buf(), bytes.to_vec());
        Ok(())
    }

    fn replace(&self, path: &Path, _temp: &Path, bytes: &[u8]) -> io::Result<()> {
        self.files().insert(path.to_path_buf(), bytes.to_vec());
        Ok(())
    }

    fn write(&self, path: &Path, bytes: &[u8]) -> io::Result<()> {
        self.files().insert(path.to_path_buf(), bytes.to_vec());
        Ok(())
    }

    fn remove(&self, path: &Path) -> io::Result<()> {
        self.files()
            .remove(path)
            .map(|_| ())
            .ok_or_else(|| not_found(path))
    }
}

#[cfg(test)]
mod tests {
    //! Behaviour: none (tooling: how a pack's files are written)
    use super::*;

    /// What is written takes the file's place whole: a program that has the file open still reads
    /// all of what was there, and nothing is left beside it.
    #[test]
    fn a_file_is_replaced_by_a_whole_one() {
        let dir = std::env::temp_dir().join(format!("dereth-store-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("pack/ids.lock");
        DiskStore.write(&path, b"first").unwrap();
        let mut open = std::fs::File::open(&path).unwrap();
        DiskStore.write(&path, b"second").unwrap();
        let mut was = String::new();
        io::Read::read_to_string(&mut open, &mut was).unwrap();
        assert_eq!(was, "first");
        assert_eq!(DiskStore.read(&path).unwrap(), b"second");
        assert_eq!(std::fs::read_dir(dir.join("pack")).unwrap().count(), 1);
        drop(open);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
