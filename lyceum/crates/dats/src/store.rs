//! Every version of every record that some month has and its base pair hasn't, once for all months.
//!
//! The months of a world are mostly each other: what a month's files are is then a list of which
//! version it has of what ([`crate::month`]), and the versions are kept here, their bytes one after
//! another in one file that only grows, and a row for each of its hash and where it is. Programs may
//! read it at any time; one at a time adds to it.

use std::collections::HashMap;
use std::fs::{File, OpenOptions, TryLockError};
use std::io::{Seek as _, SeekFrom, Write as _};
use std::path::{Path, PathBuf};
use std::time::Duration;

use dereth_dat::DatStorage as _;

/// A record's hash, as the data files' tools have it.
pub(crate) type Hash = [u8; 32];

const RECORDS: &str = "records";
const ROWS: &str = "versions";
const LOCK: &str = "lock";
/// The folders of the lists that name versions: which each month has, and each capture.
pub(crate) const MONTHS: &str = "months";
pub(crate) const CAPTURES: &str = "captures";
/// A row: the hash, and where the bytes begin and how many they are.
const ROW: usize = 40;

/// Where the bytes of a version are.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Spot {
    pub at: u32,
    pub size: u32,
}

/// The versions, to read.
#[derive(Debug)]
pub(crate) struct Records {
    file: File,
    size: u64,
}

impl Records {
    pub fn open(folder: &Path) -> std::io::Result<Self> {
        let file = File::open(folder.join(RECORDS))?;
        let size = file.metadata()?.len();
        Ok(Self { file, size })
    }

    /// Whether what `spot` names is there, as far as the file reaches.
    pub fn has(&self, spot: Spot) -> bool {
        u64::from(spot.at) + u64::from(spot.size) <= self.size
    }

    pub fn read(&self, spot: Spot) -> std::io::Result<Vec<u8>> {
        // A file that was cut short is no reason to make room for what it hasn't.
        if !self.has(spot) {
            return Err(std::io::ErrorKind::UnexpectedEof.into());
        }
        let mut out = vec![0; spot.size as usize];
        self.file.read_exact_at(u64::from(spot.at), &mut out)?;
        Ok(out)
    }
}

/// The versions, to add to: there is one of these at a time, in all programs.
pub(crate) struct Writer {
    folder: PathBuf,
    /// The rows, in the order of where their versions begin.
    rows: Vec<(Hash, Spot)>,
    places: HashMap<Hash, Spot>,
    /// How many of the rows are on disk, and where the next version goes.
    written: usize,
    end: u64,
    new: Vec<u8>,
    records: File,
    _lock: File,
}

impl Writer {
    /// Opens the versions in `folder`, which is made when there is none. While another program adds
    /// to them this waits, until `stops` says not to.
    ///
    /// # Errors
    /// A folder that can't be written, or that `stops` said so.
    pub fn open(folder: &Path, stops: &dyn Fn() -> bool) -> std::io::Result<Self> {
        std::fs::create_dir_all(folder)?;
        let open = |name: &str| {
            let mut how = OpenOptions::new();
            how.read(true).write(true).create(true).truncate(false);
            how.open(folder.join(name))
        };
        let lock = open(LOCK)?;
        loop {
            match lock.try_lock() {
                Ok(()) => break,
                Err(TryLockError::WouldBlock) if stops() => {
                    return Err(std::io::ErrorKind::Interrupted.into());
                }
                Err(TryLockError::WouldBlock) => std::thread::sleep(Duration::from_millis(100)),
                Err(TryLockError::Error(e)) => return Err(e),
            }
        }
        let records = open(RECORDS)?;
        let end = records.metadata()?.len();
        let kept = std::fs::read(folder.join(ROWS)).or_else(|e| match e.kind() {
            std::io::ErrorKind::NotFound => Ok(Vec::new()),
            _ => Err(e),
        })?;
        let mut rows = Vec::with_capacity(kept.len() / ROW);
        for row in kept.as_chunks::<ROW>().0 {
            let number =
                |at: usize| u32::from_le_bytes([row[at], row[at + 1], row[at + 2], row[at + 3]]);
            let (at, size) = (number(32), number(36));
            if u64::from(at) + u64::from(size) > end {
                // Bytes are written before their row, so these were lost: other versions come in
                // their place, and no list may go on naming them.
                for lists in [MONTHS, CAPTURES] {
                    match std::fs::remove_dir_all(folder.join(lists)) {
                        Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e),
                        _ => {}
                    }
                }
                break;
            }
            let mut hash = [0; 32];
            hash.copy_from_slice(&row[..32]);
            rows.push((hash, Spot { at, size }));
        }
        let mut out = Self {
            folder: folder.to_owned(),
            places: rows.iter().copied().collect(),
            written: rows.len(),
            rows,
            end,
            new: Vec::new(),
            records,
            _lock: lock,
        };
        if kept.len() != out.written * ROW {
            open(ROWS)?.set_len((out.written * ROW) as u64)?;
        }
        out.records.seek(SeekFrom::Start(end))?;
        Ok(out)
    }

    /// Where the version of this hash is, when it is kept.
    pub fn place(&self, hash: &Hash) -> Option<Spot> {
        self.places.get(hash).copied()
    }

    /// The hash of the version at `spot`.
    pub fn hash(&self, spot: Spot) -> Option<Hash> {
        let i = self.rows.binary_search_by_key(&spot.at, |r| r.1.at).ok()?;
        Some(self.rows[i].0)
    }

    /// Keeps `bytes`, whose hash is `hash`, unless they are kept.
    ///
    /// # Errors
    /// A disk that takes no more.
    pub fn keep(&mut self, hash: Hash, bytes: &[u8]) -> std::io::Result<Spot> {
        if let Some(spot) = self.place(&hash) {
            return Ok(spot);
        }
        let full = || std::io::Error::other("the store is full");
        let spot = Spot {
            at: u32::try_from(self.end).map_err(|_| full())?,
            size: u32::try_from(bytes.len()).map_err(|_| full())?,
        };
        // Two versions never begin at one place, not even one of no bytes: the row is found by it.
        self.new.extend_from_slice(bytes);
        self.end += bytes.len().max(1) as u64;
        if bytes.is_empty() {
            self.new.push(0);
        }
        self.rows.push((hash, spot));
        self.places.insert(hash, spot);
        if self.new.len() > 1 << 24 {
            self.records.write_all(&self.new)?;
            self.new.clear();
        }
        Ok(spot)
    }

    /// Sees to it that all that was kept is on disk: what names it may be written from then on.
    ///
    /// # Errors
    /// A disk that takes no more.
    pub fn finish(&mut self) -> std::io::Result<()> {
        if self.written == self.rows.len() {
            return Ok(());
        }
        self.records.write_all(&self.new)?;
        self.new.clear();
        self.records.sync_data()?;
        let mut kept = Vec::new();
        for (hash, spot) in &self.rows[self.written..] {
            kept.extend_from_slice(hash);
            kept.extend_from_slice(&spot.at.to_le_bytes());
            kept.extend_from_slice(&spot.size.to_le_bytes());
        }
        let mut how = OpenOptions::new();
        let mut file = how.append(true).create(true).open(self.folder.join(ROWS))?;
        file.write_all(&kept)?;
        file.sync_data()?;
        self.written = self.rows.len();
        Ok(())
    }

    /// What is kept, to read: all that was there at the last [`Self::finish`].
    ///
    /// # Errors
    /// A file that doesn't open.
    pub fn records(&self) -> std::io::Result<Records> {
        Records::open(&self.folder)
    }
}

#[cfg(test)]
mod tests {
    //! Behaviour: none (tooling: how the editor keeps the months' data files)
    use dereth_dat::overlay::record_hash;
    use dereth_dat::testing::ScratchDir;

    use super::*;

    fn open(dir: &ScratchDir) -> Writer {
        Writer::open(dir.path(), &|| true).unwrap()
    }

    #[test]
    fn a_version_is_kept_once_and_read_back_by_whoever_opens_it() {
        let dir = ScratchDir::new("dats-store").unwrap();
        let all: [&[u8]; 4] = [b"a hill", b"", b"a house", b"a hill"];
        let mut w = open(&dir);
        let spots = all.map(|b| w.keep(record_hash(b), b).unwrap());
        assert_eq!(spots[0], spots[3]);
        w.finish().unwrap();
        let read = w.records().unwrap();
        for (bytes, spot) in all.iter().zip(spots) {
            assert_eq!(read.read(spot).unwrap(), *bytes);
            assert_eq!(w.hash(spot), Some(record_hash(bytes)));
        }
        drop(w);
        let mut again = open(&dir);
        assert_eq!(
            again.keep(record_hash(b"a house"), b"a house").unwrap(),
            spots[2]
        );
        let more = again.keep(record_hash(b"a tree"), b"a tree").unwrap();
        again.finish().unwrap();
        assert_eq!(again.records().unwrap().read(more).unwrap(), b"a tree");
        assert_eq!(again.records().unwrap().read(spots[0]).unwrap(), b"a hill");
    }

    #[test]
    fn what_was_cut_short_is_kept_again() {
        let dir = ScratchDir::new("dats-store-cut").unwrap();
        let mut w = open(&dir);
        let one = w.keep(record_hash(b"one"), b"one").unwrap();
        w.keep(record_hash(b"two"), b"two").unwrap();
        w.finish().unwrap();
        drop(w);
        // The second's row was half written, and then its bytes not at all.
        let rows = dir.path().join(ROWS);
        let kept = std::fs::read(&rows).unwrap();
        std::fs::write(&rows, &kept[..ROW + 7]).unwrap();
        let list = dir.path().join(MONTHS).join("a month");
        std::fs::create_dir_all(dir.path().join(MONTHS)).unwrap();
        std::fs::write(&list, "a list").unwrap();
        assert_eq!(open(&dir).place(&record_hash(b"two")), None);
        // No list is written before its versions' rows, so none can name it.
        assert!(list.exists());
        std::fs::write(&rows, &kept).unwrap();
        std::fs::write(dir.path().join(RECORDS), b"onetw").unwrap();
        let mut w = open(&dir);
        assert_eq!(w.place(&record_hash(b"one")), Some(one));
        assert_eq!(w.place(&record_hash(b"two")), None);
        assert!(!list.exists());
        let two = w.keep(record_hash(b"two"), b"two").unwrap();
        w.finish().unwrap();
        assert_eq!(w.records().unwrap().read(two).unwrap(), b"two");
        assert_eq!(w.records().unwrap().read(one).unwrap(), b"one");
    }

    #[test]
    fn one_at_a_time_adds_to_it() {
        let dir = ScratchDir::new("dats-store-lock").unwrap();
        let first = open(&dir);
        let second = Writer::open(dir.path(), &|| true);
        assert_eq!(
            second.err().map(|e| e.kind()),
            Some(std::io::ErrorKind::Interrupted)
        );
        drop(first);
        open(&dir);
    }
}
