//! A month's files as files on the disk, for a program that opens data files itself: the folder of
//! the pair they are made over, and the folder of an overlay that makes the pair the month's.

use std::collections::BTreeMap;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use dereth_dat::overlay::{container_name, fingerprint};
use dereth_dat::ModernDat;
use dereth_primitives::asset::ContainerEra;
use sha2::{Digest as _, Sha256};

use crate::month::Month;
use crate::pair::{File, Pair};
use crate::store::Writer;

/// The folder of the overlays, each in a folder of its own.
const OVERLAYS: &str = "overlays";
/// Named with what an overlay is made from: another one is written once this is another.
const MADE: &str = "a month's overlay 1";

/// Where a month's files are.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Laid {
    /// The folder of the pair they are made over. It is only ever read.
    pub pair: PathBuf,
    /// Which of the pairs in that folder it is, for a folder can have one of each layout.
    pub era: ContainerEra,
    /// The folder of the overlay that makes them the month's; nothing for a month whose files are
    /// the pair as it is. It is the cache's: it is read, and never written into.
    pub overlay: Option<PathBuf>,
}

impl File {
    /// What it is called where files are told apart.
    const fn target(self) -> ModernDat {
        match self {
            Self::Portal => ModernDat::Portal,
            Self::Cell => ModernDat::Cell,
            Self::Local => ModernDat::Local,
        }
    }
}

/// What a world borrows from other months, for the overlay of one of its own.
#[derive(Default)]
pub(crate) struct Lent {
    /// The world's file.
    pub(crate) to: PathBuf,
    /// The records, all of the portal file, by their numbers.
    pub(crate) records: BTreeMap<u32, Arc<[u8]>>,
}

/// The first digits of a sum.
fn digits(hash: Sha256) -> String {
    let hash = hash.finalize();
    hash[..8].iter().map(|b| format!("{b:02x}")).collect()
}

/// The overlay that makes its pair the month `month`, in the folder of overlays in `store`, written
/// now unless it is there; nothing when the month is its pair. `called` is what a person calls the
/// month, and `made` what its files are made from. Of what a world brings it has only `lent`; then
/// it is that world's, in place of the one the world had for the month before.
///
/// While another program adds to the store this waits, until `stops` says not to.
///
/// # Errors
/// A record that doesn't read, and a disk that takes no more, in words.
pub(crate) fn overlay(
    store: &Path,
    (called, made): (&str, &str),
    month: &Month,
    lent: &Lent,
    stops: &dyn Fn() -> bool,
) -> Result<Option<PathBuf>, String> {
    let none = BTreeMap::new();
    let also = |file: File| match file {
        File::Portal => &lent.records,
        _ => &none,
    };
    let other = File::ALL.into_iter();
    let other = other.filter(|f| month.is_otherwise(*f) || !also(*f).is_empty());
    let other: Vec<File> = other.collect();
    if other.is_empty() {
        return Ok(None);
    }
    // An overlay lies over the very files it was made against.
    let mut hash = Sha256::new();
    hash.update(MADE);
    hash.update(made);
    for file in &other {
        hash.update(fingerprint(month.pair().file(*file)?));
    }
    for (id, bytes) in &lent.records {
        hash.update(id.to_le_bytes());
        hash.update(Sha256::digest(bytes));
    }
    let print = digits(hash);
    let to = (!lent.records.is_empty()).then(|| {
        let world = lent.to.as_os_str().as_encoded_bytes();
        digits(Sha256::new().chain_update(world))
    });
    let name = match &to {
        Some(to) => format!("{called}-{to}-{print}"),
        None => format!("{called}-{print}"),
    };
    let all = store.join(OVERLAYS);
    let done = all.join(&name);
    if done.is_dir() {
        return Ok(Some(done));
    }
    let words = |e: std::io::Error| e.to_string();
    // One program at a time writes one, and whoever waited for it finds it.
    let _one = Writer::open(store, stops).map_err(words)?;
    if done.is_dir() {
        return Ok(Some(done));
    }
    // It has its name once it is whole.
    let new = all.join("new");
    if new.exists() {
        std::fs::remove_dir_all(&new).map_err(words)?;
    }
    std::fs::create_dir_all(&new).map_err(words)?;
    let write = || {
        for file in &other {
            let bytes = month.overlay(*file, &name, also(*file))?;
            let at = new.join(container_name(file.target()));
            let put = std::fs::File::create(at).and_then(|mut f| {
                f.write_all(&bytes)?;
                f.sync_all()
            });
            put.map_err(words)?;
        }
        std::fs::rename(&new, &done).map_err(words)
    };
    let written = write();
    if written.is_err() {
        let _ = std::fs::remove_dir_all(&new);
    } else if let Some(to) = to {
        remove_but(&all, &format!("{called}-{to}-"), &name);
    }
    written.map(|()| Some(done))
}

/// Removes the folders in `all` whose names start with `with`, but for `name`. One that a program
/// has open stays, and goes another time.
fn remove_but(all: &Path, with: &str, name: &str) {
    let old = std::fs::read_dir(all).into_iter().flatten().flatten();
    for old in old {
        let called = old.file_name();
        let called = called.to_string_lossy();
        if called.starts_with(with) && called != name {
            // It can't be given another name while it is open, and else it goes as a whole.
            let gone = all.join("new");
            if std::fs::rename(old.path(), &gone).is_ok() {
                let _ = std::fs::remove_dir_all(&gone);
            }
        }
    }
}

impl Laid {
    /// The files of `pair` with the folder `overlay` over them, or with the land that lies on it.
    pub(crate) fn over(pair: &Pair, overlay: Option<PathBuf>) -> Self {
        Self {
            pair: pair.folder().to_owned(),
            era: pair.era,
            overlay: overlay.or_else(|| pair.land().map(Path::to_owned)),
        }
    }
}
