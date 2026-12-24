//! A draft written into a world's files so that nothing is lost by it, whatever happens meanwhile.
//!
//! Someone else may have written in the world since the annals read it: another window, or the
//! repository's own tools. What a draft says of a thing was worked out from all the world says of
//! it, in every month, so a draft is written only into the world it was made over
//! ([`Annals::is_as_read`]), and by one program at a time.
//!
//! The program may be stopped in the middle, or right after, when nothing says yet that the
//! person's changes are in: done a second time, a damage that was doubled would be doubled again.
//! So what is about to be written is noted down first, beside the person's work, and whoever finds
//! that note ends what was begun ([`resume`]).

use std::collections::BTreeSet;
use std::fs::{File, TryLockError};
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use dereth_pack::lineage::Lineage;
use rayon::prelude::*;

use crate::compile::{list, pack_names, stamp};
use crate::draft::View;
use crate::intern::Interned;
use crate::save::{self, Files};
use crate::store::Annals;

/// The files beside a layer's rows that the annals read, or that say how its rows are folded.
const HEADERS: [&str; 5] = [
    "patch.toml",
    "checkpoint.toml",
    "drift.toml",
    "features.toml",
    "restore.toml",
];

/// How the files a world was read from stood then: what tells that someone has written in them
/// since.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Stood {
    /// The folders of packs whose rows were read together, and what told their files.
    pub rows: Vec<(Vec<PathBuf>, u64)>,
    /// The files that aren't rows, and what told each; `None` for one that wasn't there.
    pub headers: Vec<(PathBuf, Option<[u64; 2]>)>,
}

/// What tells that a file is another by now: how long it is, and when it was written.
pub(crate) fn told(m: &std::fs::Metadata) -> [u64; 2] {
    let changed = m.modified().ok();
    let changed = changed.and_then(|t| t.duration_since(UNIX_EPOCH).ok());
    let changed = changed.map_or(0, |t| {
        t.as_secs() * 1_000_000_000 + u64::from(t.subsec_nanos())
    });
    [m.len(), changed]
}

fn now(path: &Path) -> Option<[u64; 2]> {
    std::fs::metadata(path).ok().map(|m| told(&m))
}

impl Stood {
    /// How the files of `lineage` that aren't rows stand.
    pub fn headers(lineage: &Lineage) -> Vec<(PathBuf, Option<[u64; 2]>)> {
        let mut all = Vec::new();
        for l in &lineage.layers {
            all.push(l.dir.join("world.toml"));
            all.extend(HEADERS.iter().map(|h| l.dir.join(h)));
            all.extend(l.packs.iter().map(|p| p.join("pack.toml")));
        }
        let stands = |path: PathBuf| {
            let now = now(&path);
            (path, now)
        };
        all.into_par_iter().map(stands).collect()
    }
}

impl Annals {
    /// The world's folder.
    #[must_use]
    pub fn root(&self) -> &Path {
        self.world.parent().unwrap_or(Path::new(""))
    }

    /// Whether the world's files are still those that were read. It looks at every one of them.
    #[must_use]
    pub fn is_as_read(&self) -> bool {
        let rows = |(dirs, was): &(Vec<PathBuf>, u64)| {
            list(dirs).is_ok_and(|files| stamp(&self.schema, &pack_names(dirs), &files) == *was)
        };
        let headers = |(path, was): &(PathBuf, Option<[u64; 2]>)| now(path) == *was;
        self.stood.headers.par_iter().all(headers) && self.stood.rows.par_iter().all(rows)
    }
}

/// Why nothing of a draft was written.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Unwritten {
    /// The world's files are others than those that were read: it is to be opened again first.
    Moved,
    Failed(String),
}

impl std::fmt::Display for Unwritten {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Moved => {
                "the world's files have changed since it was opened: open it again, and look at the \
                 changes once more"
            }
            Self::Failed(why) => why,
        })
    }
}

impl From<String> for Unwritten {
    fn from(why: String) -> Self {
        Self::Failed(why)
    }
}

impl View<'_> {
    /// Writes the draft into the world's files: all of it, or nothing; the files it wrote. What it
    /// writes is noted in the file `note` first. That stays when it is done: whoever has seen to it
    /// that the draft isn't done again takes it away ([`forget`]).
    ///
    /// # Errors
    /// A world that has changed since it was read, a draft that says nothing new, or a file that
    /// can't be written.
    pub fn write(&self, note: &Path) -> Result<Files, Unwritten> {
        let root = self.annals.root();
        let _alone = alone(root)?;
        if !self.annals.is_as_read() {
            return Err(Unwritten::Moved);
        }
        let mut files = self.files()?;
        let mut noted = Note::of(&files)?;
        noted.files.retain(|f| f.was != f.now);
        let changed: BTreeSet<&PathBuf> = noted.files.iter().map(|f| &f.path).collect();
        files.retain(|path, _| changed.contains(path));
        if files.is_empty() {
            let why = "there is nothing in them that the world doesn't say already";
            return Err(why.to_owned().into());
        }
        noted.keep(note)?;
        if let Err(why) = save::write(&files) {
            // Every file was put back, unless that failed too: then the note is still needed.
            if noted.stands()?.iter().all(|s| *s == Stands::Before) {
                forget(note);
            }
            return Err(why.into());
        }
        Ok(files)
    }
}

/// Holds the world in the folder `root` for one program to write in, until it is let go of.
fn alone(root: &Path) -> Result<File, String> {
    let path = std::fs::canonicalize(root).unwrap_or_else(|_| root.to_owned());
    let mut t = Interned::default();
    t.intern(path.to_string_lossy().to_lowercase().as_bytes());
    let name = format!("lyceum-{:08x}.lock", t.parts().2[0]);
    let path = std::env::temp_dir().join(name);
    let said = |e: std::io::Error| format!("{}: {e}", path.display());
    let open = File::options()
        .create(true)
        .truncate(false)
        .write(true)
        .open(&path);
    let lock = open.map_err(said)?;
    match lock.try_lock() {
        // On a disk that knows no locks nobody can say that another writes.
        Ok(()) | Err(TryLockError::Error(_)) => Ok(lock),
        Err(TryLockError::WouldBlock) => {
            Err("another window is writing into this world: try it again in a moment".to_owned())
        }
    }
}

// ---- the note ------------------------------------------------------------------------------------

/// What is about to be written into a world's files.
#[derive(Clone, Debug, Default, PartialEq)]
struct Note {
    files: Vec<Noted>,
}

/// A file of it, and its text before and after; `None`, there is no such file.
#[derive(Clone, Debug, PartialEq)]
struct Noted {
    path: PathBuf,
    was: Option<String>,
    now: Option<String>,
}

/// How a file of a note stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stands {
    Before,
    After,
    /// Someone else has written it since.
    Otherwise,
}

/// The text of the file at `path`; `None` when there is none.
fn text(path: &Path) -> Result<Option<String>, String> {
    match std::fs::read(path) {
        Ok(b) => Ok(Some(String::from_utf8_lossy(&b).into_owned())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(format!("{}: {e}", path.display())),
    }
}

impl Note {
    fn of(files: &Files) -> Result<Self, String> {
        let one = |(path, now): (&PathBuf, &Option<String>)| {
            Ok(Noted {
                path: path.clone(),
                was: text(path)?,
                now: now.clone(),
            })
        };
        let files = files.par_iter().map(one).collect::<Result<_, String>>()?;
        Ok(Self { files })
    }

    fn keep(&self, path: &Path) -> Result<(), String> {
        let one = |f: &Noted| {
            serde_json::json!({
                "path": f.path.to_string_lossy(),
                "was": f.was,
                "now": f.now,
            })
        };
        let files: Vec<serde_json::Value> = self.files.iter().map(one).collect();
        let all = serde_json::json!({ "format": 1, "files": files });
        replace(path, all.to_string().as_bytes())
    }

    /// The note in the file at `path`; `None` for one that doesn't read, which nothing was written
    /// after.
    fn read(path: &Path) -> Result<Option<Self>, String> {
        let Some(text) = text(path)? else {
            return Ok(None);
        };
        let one = |f: &serde_json::Value| {
            let text = |k: &str| f.get(k).and_then(|v| v.as_str()).map(str::to_owned);
            Some(Noted {
                path: PathBuf::from(text("path")?),
                was: text("was"),
                now: text("now"),
            })
        };
        let all: Option<serde_json::Value> = serde_json::from_str(&text).ok();
        let files = all.as_ref().and_then(|a| a.get("files")?.as_array());
        let files = files.and_then(|all| all.iter().map(one).collect());
        Ok(files.map(|files| Self { files }))
    }

    fn stands(&self) -> Result<Vec<Stands>, String> {
        let one = |f: &Noted| {
            let now = text(&f.path)?;
            Ok(match () {
                () if now == f.now => Stands::After,
                () if now == f.was => Stands::Before,
                () => Stands::Otherwise,
            })
        };
        self.files.par_iter().map(one).collect()
    }
}

/// What became of a draft that was being written, by the note of it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Ended {
    /// None of it was written, and nothing says that it was to be any more.
    Nothing,
    /// It is in the world's files, all but what it says in these: someone else has written them
    /// since.
    Written(Vec<PathBuf>),
}

/// Ends what the note at `path` says was begun: a draft that was written in part is written to the
/// end. `None` when there is no such note. Where it was written the note stays, as
/// [`View::write`] leaves it.
///
/// # Errors
/// A file that can't be read or written; the note stays then.
pub fn resume(path: &Path) -> Result<Option<Ended>, String> {
    if !path.exists() {
        return Ok(None);
    }
    let note = Note::read(path)?.unwrap_or_default();
    let stands = note.stands()?;
    let all = |s: Stands| {
        let each = note.files.iter().zip(&stands);
        each.filter(move |(_, t)| **t == s).map(|(f, _)| f)
    };
    let begun = stands.contains(&Stands::After);
    if note.files.is_empty() || (!begun && stands.contains(&Stands::Before)) {
        for f in &note.files {
            let _ = std::fs::remove_file(save::beside(&f.path));
        }
        forget(path);
        return Ok(Some(Ended::Nothing));
    }
    let rest: Files = all(Stands::Before)
        .map(|f| (f.path.clone(), f.now.clone()))
        .collect();
    save::write(&rest)?;
    let others = all(Stands::Otherwise).map(|f| f.path.clone()).collect();
    Ok(Some(Ended::Written(others)))
}

/// Takes the note at `path` away: nobody will do again what it says was written.
pub fn forget(path: &Path) {
    let _ = std::fs::remove_file(path);
}

/// Makes `bytes` what the file at `path` holds: all of them, or what was there stays, also when the
/// power goes in the middle.
///
/// # Errors
/// A folder or a file that can't be written.
pub fn replace(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let said = |e: std::io::Error| format!("{}: {e}", path.display());
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(said)?;
    }
    let part = save::beside(path);
    let mut file = File::create(&part).map_err(said)?;
    file.write_all(bytes).map_err(said)?;
    // It takes the other's place only once it is on the disk itself.
    file.sync_all().map_err(said)?;
    drop(file);
    std::fs::rename(&part, path).map_err(said)
}
