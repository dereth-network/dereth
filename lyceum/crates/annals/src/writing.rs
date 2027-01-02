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
use std::fs::File;
use std::hash::{DefaultHasher, Hash as _, Hasher as _};
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use dereth_pack::lineage::Lineage;
use dereth_pack::turns;
use rayon::prelude::*;

use crate::brought::{self, digest, Store};
use crate::compile::{list, pack_names, stamp};
use crate::draft::View;
use crate::repository::{whose, Whose, RELEASE};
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
    /// The folders of packs, and the files each brought besides its rows.
    pub brought: Vec<(PathBuf, Vec<String>)>,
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

/// What tells the file at `path` as it is now from another; `None` when there is none.
pub(crate) fn now(path: &Path) -> Option<[u64; 2]> {
    if path.file_name().is_some_and(|n| n == save::LOCK) {
        return std::fs::read_to_string(path).ok().map(|t| numbered(&t));
    }
    std::fs::metadata(path).ok().map(|m| told(&m))
}

/// What tells a lockfile that says `text` from others. The numbers of landblocks' rooms are none of
/// the annals', and the program that edits land gives one whenever it saves a new room.
fn numbered(text: &str) -> [u64; 2] {
    let mut now = DefaultHasher::new();
    match text.parse::<toml::Table>() {
        Ok(mut all) => {
            all.remove(save::CELLS);
            all.to_string().hash(&mut now);
        }
        Err(_) => text.hash(&mut now),
    }
    [now.finish(), 0]
}

impl Stood {
    /// How the files of `lineage` that aren't rows stand.
    pub fn headers(lineage: &Lineage) -> Vec<(PathBuf, Option<[u64; 2]>)> {
        let mut all = vec![lineage.base_file.clone()];
        all.extend(lineage.begun.iter().map(|b| b.at.clone()));
        let own = lineage.begun.as_ref().map_or(&lineage.base_file, |b| &b.at);
        all.push(own.with_file_name(save::LOCK));
        for l in &lineage.layers {
            all.extend(HEADERS.iter().map(|h| l.dir.join(h)));
            for pack in &l.packs {
                all.push(pack.join("pack.toml"));
                all.extend(brought::files(pack).into_iter().map(|f| pack.join(f)));
            }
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
        self.otherwise().is_none()
    }

    /// What told the files `path` that packs bring besides their rows, when the world was read.
    pub(crate) fn file_stood(&self, path: &str) -> Vec<(&Path, [u64; 2])> {
        let all = self.stood.headers.iter();
        all.filter(|(p, _)| p.ends_with(path))
            .filter_map(|(p, now)| Some((p.as_path(), (*now)?)))
            .collect()
    }

    /// What tells the files of rows in the packs `dirs` as they are now from others; `None` when they
    /// can't be listed.
    pub(crate) fn rows(&self, dirs: &[PathBuf]) -> Option<u64> {
        let files = list(dirs).ok()?;
        Some(stamp(&self.schema, &pack_names(dirs), &files))
    }

    /// What tells the world's files as they are now from others, when they aren't those that were
    /// read any more. It looks at every one of them.
    #[must_use]
    pub fn otherwise(&self) -> Option<u64> {
        let rows = |(dirs, was): &(Vec<PathBuf>, u64)| {
            let now = self.rows(dirs);
            (now == Some(*was), now)
        };
        let headers = |(path, was): &(PathBuf, Option<[u64; 2]>)| {
            let now = now(path);
            (now == *was, now)
        };
        let headers: Vec<_> = self.stood.headers.par_iter().map(headers).collect();
        let rows: Vec<_> = self.stood.rows.par_iter().map(rows).collect();
        let brought = |(dir, was): &(PathBuf, Vec<String>)| {
            let now = brought::files(dir);
            (now == *was, now)
        };
        let brought: Vec<_> = self.stood.brought.par_iter().map(brought).collect();
        let same =
            headers.iter().all(|h| h.0) && rows.iter().all(|r| r.0) && brought.iter().all(|b| b.0);
        (!same).then(|| {
            let mut now = DefaultHasher::new();
            (headers, rows, brought).hash(&mut now);
            now.finish()
        })
    }
}

/// Why a draft wasn't written.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Unwritten {
    /// The world's files are others than those that were read: it is to be opened again first.
    Moved,
    /// Nothing of it was.
    Failed(String),
    /// A part of it was and couldn't be taken back: the note stays, by which it is ended
    /// ([`resume`]) before anything else is done in the world.
    Halfway(String),
}

impl std::fmt::Display for Unwritten {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Moved => {
                "the world files have changed since you opened them. Reopen the world, then check \
                 your changes again."
            }
            Self::Failed(why) | Self::Halfway(why) => why,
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
    /// An official release, a world that has changed since it was read, a draft that says nothing
    /// new, or a file that can't be written.
    pub fn write(&self, note: &Path) -> Result<Files, Unwritten> {
        self.write_with(note, None)
    }

    /// [`View::write`], of a draft that may name pictures and models: their bytes are in the
    /// `store`, and those it takes out of the world are kept there. Of the files it wrote, these say
    /// nothing.
    ///
    /// # Errors
    /// As [`View::write`], or bytes that aren't there.
    pub fn write_with(&self, note: &Path, store: Option<&Store>) -> Result<Files, Unwritten> {
        if whose(&self.annals.world) == Whose::Release {
            return Err(RELEASE.to_owned().into());
        }
        let root = self.annals.root();
        let _alone = alone(root)?;
        if !self.annals.is_as_read() {
            return Err(Unwritten::Moved);
        }
        let mut files = self.files()?;
        let mut noted = Note::of(&files, root)?;
        noted.files.retain(|f| f.was != f.now);
        noted.art = self.placed(store)?;
        let new = noted.art.iter().filter(|a| a.now.is_some());
        let new: Files = new
            .map(|a| (root.join(&a.path), Some(String::new())))
            .collect();
        for dir in save::makes(&new) {
            let dir = dir.strip_prefix(root).unwrap_or(&dir).to_owned();
            if !noted.makes.contains(&dir) {
                noted.makes.push(dir);
            }
        }
        // A folder comes before those in it.
        noted.makes.sort();
        noted.store = store.map(|s| s.path("")).filter(|_| !noted.art.is_empty());
        let changed: BTreeSet<PathBuf> = noted.files.iter().map(|f| root.join(&f.path)).collect();
        files.retain(|path, _| changed.contains(path));
        if files.is_empty() && noted.art.is_empty() {
            let why = "the world already has everything in these changes";
            return Err(why.to_owned().into());
        }
        noted.keep(note)?;
        noted.write(note, root)?;
        let art = noted.art.iter();
        files.extend(art.map(|a| (root.join(&a.path), a.now.as_ref().map(|_| String::new()))));
        Ok(files)
    }
}

impl View<'_> {
    /// The pictures and models the draft changes, as they are and are to be, the bytes of each new
    /// one looked at.
    fn placed(&self, store: Option<&Store>) -> Result<Vec<Placed>, String> {
        let root = self.annals.root();
        let mut out = Vec::new();
        for (path, now) in self.art() {
            let was = there(&path)?;
            if was == now {
                continue;
            }
            let store = store.ok_or("there's no folder to keep the pictures in")?;
            if let Some(now) = &now {
                store.read(now)?;
            }
            let path = path.strip_prefix(root).unwrap_or(&path).to_owned();
            out.push(Placed { path, was, now });
        }
        Ok(out)
    }
}

/// What the bytes of the file at `path` are told by; `None` when there is none.
fn there(path: &Path) -> Result<Option<String>, String> {
    match std::fs::read(path) {
        Ok(b) => Ok(Some(digest(&b))),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(format!("{}: {e}", path.display())),
    }
}

/// Holds the world in the folder `root` for one program to write in, until it is let go of.
///
/// # Errors
/// Another program writes in it.
pub fn alone(root: &Path) -> Result<File, String> {
    let busy = "another window is saving to this world. Try again in a moment.";
    turns::hold(root)?.ok_or_else(|| busy.to_owned())
}

// ---- the note ------------------------------------------------------------------------------------

/// What is about to be written into a world's files.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Note {
    files: Vec<Noted>,
    /// The pictures and models, whose bytes are in the folder `store`.
    art: Vec<Placed>,
    store: Option<PathBuf>,
    /// The folders that are made for them, each before those in it, and those that go when nothing
    /// is left in them. A pack may well be a folder with nothing in it: only what was made goes.
    makes: Vec<PathBuf>,
    drops: Vec<PathBuf>,
}

/// A file of it, and its text before and after; `None`, there is no such file.
#[derive(Clone, Debug, PartialEq)]
struct Noted {
    /// Where it is in the world's folder, which may be another by the time this is read.
    path: PathBuf,
    was: Option<String>,
    now: Option<String>,
}

/// A picture or a model of it, and what its bytes are told by before and after.
#[derive(Clone, Debug, PartialEq)]
struct Placed {
    path: PathBuf,
    was: Option<String>,
    now: Option<String>,
}

/// How a file of a note stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stands {
    /// Nothing was written there yet, or it isn't there at all.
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

impl Placed {
    fn back(self) -> Self {
        Self {
            path: self.path,
            was: self.now,
            now: self.was,
        }
    }

    fn told(&self) -> serde_json::Value {
        let path = self.path.to_string_lossy();
        serde_json::json!({ "path": path, "was": self.was, "now": self.now })
    }

    fn read(v: &serde_json::Value) -> Option<Self> {
        let text = |k: &str| v.get(k).and_then(|v| v.as_str()).map(str::to_owned);
        Some(Self {
            path: text("path")?.into(),
            was: text("was"),
            now: text("now"),
        })
    }
}

impl Note {
    /// What `files` of the world in the folder `root` say now, and are to say.
    fn of(files: &Files, root: &Path) -> Result<Self, String> {
        let within = |path: &Path| path.strip_prefix(root).unwrap_or(path).to_owned();
        let one = |(path, now): (&PathBuf, &Option<String>)| {
            Ok(Noted {
                path: within(path),
                was: text(path)?,
                now: now.clone(),
            })
        };
        let makes = save::makes(files).iter().map(|d| within(d)).collect();
        let files = files.par_iter().map(one).collect::<Result<_, String>>()?;
        Ok(Self {
            files,
            makes,
            ..Self::default()
        })
    }

    /// The same, taken back.
    pub(crate) fn back(self) -> Self {
        let one = |f: Noted| Noted {
            path: f.path,
            was: f.now,
            now: f.was,
        };
        Self {
            files: self.files.into_iter().map(one).collect(),
            art: self.art.into_iter().map(Placed::back).collect(),
            store: self.store,
            makes: self.drops,
            drops: self.makes,
        }
    }

    pub(crate) fn keep(&self, path: &Path) -> Result<(), String> {
        let one = |f: &Noted| {
            serde_json::json!({
                "path": f.path.to_string_lossy(),
                "was": f.was,
                "now": f.now,
            })
        };
        let files: Vec<serde_json::Value> = self.files.iter().map(one).collect();
        let paths = |all: &[PathBuf]| -> Vec<String> {
            let words = all.iter().map(|p| p.to_string_lossy().into_owned());
            words.collect()
        };
        let all = serde_json::json!({
            "format": 1,
            "files": files,
            "art": self.art.iter().map(Placed::told).collect::<Vec<_>>(),
            "store": self.store.as_ref().map(|s| s.to_string_lossy()),
            "makes": paths(&self.makes),
            "drops": paths(&self.drops),
        });
        replace(path, all.to_string().as_bytes())
    }

    /// The note in the file at `path`; `None` for one that doesn't read, which nothing was written
    /// after.
    pub(crate) fn read(path: &Path) -> Result<Option<Self>, String> {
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
        let paths = |k: &str| {
            let all = all.as_ref().and_then(|a| a.get(k)?.as_array());
            let all = all.map_or(&[][..], Vec::as_slice).iter();
            all.filter_map(|p| p.as_str()).map(PathBuf::from).collect()
        };
        let files = all.as_ref().and_then(|a| a.get("files")?.as_array());
        let files = files.and_then(|all| all.iter().map(one).collect());
        let art = all.as_ref().and_then(|a| a.get("art")?.as_array());
        let art = art.map_or(&[][..], Vec::as_slice).iter();
        let store = all.as_ref().and_then(|a| a.get("store")?.as_str());
        Ok(files.map(|files| Self {
            files,
            art: art.filter_map(Placed::read).collect(),
            store: store.map(PathBuf::from),
            makes: paths("makes"),
            drops: paths("drops"),
        }))
    }

    /// Writes what it says into the world in the folder `root`; it is in the file `note` already,
    /// and stays there when that is done.
    pub(crate) fn write(&self, note: &Path, root: &Path) -> Result<(), Unwritten> {
        let files = self.files.iter();
        let files: Files = files.map(|f| (root.join(&f.path), f.now.clone())).collect();
        // What the rows name is there before them, and what they named goes after.
        let written = self.place(root).and_then(|()| save::write(&files));
        let Err(why) = written else {
            self.clear(root).map_err(Unwritten::Halfway)?;
            self.drop_folders(root);
            return Ok(());
        };
        let art = self.unplace(root);
        // Every file was put back, unless that failed too: then the note is still needed.
        let is_back = |f: &Noted| text(&root.join(&f.path)).is_ok_and(|t| t == f.was);
        if art.is_ok() && self.files.par_iter().all(is_back) {
            forget(note);
            return Err(Unwritten::Failed(why));
        }
        Err(Unwritten::Halfway(why))
    }

    /// Puts the pictures and models that are new where they belong; what stood there is kept.
    fn place(&self, root: &Path) -> Result<(), String> {
        self.turn_art(root, |a| a.now.is_some().then_some((&a.was, &a.now)))
    }

    /// Takes away the pictures and models there are none of any more, once their bytes are kept.
    fn clear(&self, root: &Path) -> Result<(), String> {
        self.turn_art(root, |a| a.now.is_none().then_some((&a.was, &a.now)))
    }

    /// Undoes [`Note::place`].
    fn unplace(&self, root: &Path) -> Result<(), String> {
        self.turn_art(root, |a| a.now.is_some().then_some((&a.now, &a.was)))
    }

    /// Makes of each picture and model that is as the first of what `how` says the second. One that
    /// is neither is somebody else's by now, and stays.
    fn turn_art(
        &self,
        root: &Path,
        how: impl Fn(&Placed) -> Option<(&Option<String>, &Option<String>)>,
    ) -> Result<(), String> {
        let Some(store) = self.store.clone().map(Store::at) else {
            return Ok(());
        };
        for a in &self.art {
            let Some((from, to)) = how(a) else {
                continue;
            };
            let path = root.join(&a.path);
            let at = |e: std::io::Error| format!("{}: {e}", path.display());
            let stands = there(&path)?;
            if stands == *to || (stands.is_some() && stands != *from) {
                continue;
            }
            if stands.is_some() {
                store.keep(&std::fs::read(&path).map_err(at)?)?;
            }
            match to {
                Some(to) => replace(&path, &store.read(to)?)?,
                None => std::fs::remove_file(&path).map_err(at)?,
            }
        }
        Ok(())
    }

    /// The pictures and models that aren't as it left them.
    fn moved(&self, root: &Path) -> Result<Vec<PathBuf>, String> {
        let mut out = Vec::new();
        for a in &self.art {
            if there(&root.join(&a.path))? != a.now {
                out.push(a.path.clone());
            }
        }
        Ok(out)
    }

    fn drop_folders(&self, root: &Path) {
        for dir in self.drops.iter().rev() {
            // One that has something in it stays.
            let _ = std::fs::remove_dir(root.join(dir));
        }
    }

    fn stands(&self, root: &Path) -> Result<Vec<Stands>, String> {
        let one = |f: &Noted| {
            let there = text(&root.join(&f.path))?;
            Ok(match () {
                () if there == f.now => Stands::After,
                () if there == f.was || there.is_none() => Stands::Before,
                () => Stands::Otherwise,
            })
        };
        self.files.par_iter().map(one).collect()
    }

    /// The files of the world in the folder `root` that aren't as it left them.
    pub(crate) fn others(&self, root: &Path) -> Result<Vec<PathBuf>, String> {
        let stands = self.stands(root)?;
        let each = self.files.iter().zip(stands);
        let others = each.filter(|(_, s)| *s != Stands::After);
        let mut out: Vec<PathBuf> = others.map(|(f, _)| f.path.clone()).collect();
        out.extend(self.moved(root)?);
        Ok(out)
    }
}

/// What became of a draft that was being written, by the note of it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Ended {
    /// None of it is in the world's files, and nothing says that it was to be any more.
    Nothing,
    /// It is in the world's files, all but what it says in these: someone else has written them
    /// since.
    Written(Vec<PathBuf>),
}

/// Ends what the note at `path` says was begun in the world in the folder `root`, wherever that was
/// then: a draft that was written in part is written to the end. `None` when there is no such note.
/// Where it was written the note stays, as [`View::write`] leaves it.
///
/// # Errors
/// A world that isn't there, or a file that can't be read or written; the note stays then.
pub fn resume(path: &Path, root: &Path) -> Result<Option<Ended>, String> {
    if !path.exists() {
        return Ok(None);
    }
    if !root.is_dir() {
        return Err(format!("{} isn't there", root.display()));
    }
    let _alone = alone(root)?;
    let note = Note::read(path)?.unwrap_or_default();
    let stands = note.stands(root)?;
    let all = |s: Stands| {
        let each = note.files.iter().zip(&stands);
        each.filter(move |(_, t)| **t == s).map(|(f, _)| f)
    };
    // Only a file that is as the draft left it says that any of it was written.
    // One that is of pictures alone is ended: they are placed one by one.
    let pictures = note.files.is_empty() && !note.art.is_empty();
    if !stands.contains(&Stands::After) && !pictures {
        note.unplace(root)?;
        for f in &note.files {
            let _ = std::fs::remove_file(save::beside(&root.join(&f.path)));
        }
        forget(path);
        return Ok(Some(Ended::Nothing));
    }
    let rest: Files = all(Stands::Before)
        .map(|f| (root.join(&f.path), f.now.clone()))
        .collect();
    note.place(root)?;
    save::write(&rest)?;
    note.clear(root)?;
    note.drop_folders(root);
    let others = all(Stands::Otherwise).map(|f| root.join(&f.path));
    let art = note.moved(root)?.into_iter().map(|p| root.join(p));
    let others = others.chain(art).collect();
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
    let written = on_disk(&part, bytes).and_then(|()| std::fs::rename(&part, path));
    written.map_err(|e| {
        let _ = std::fs::remove_file(&part);
        said(e)
    })
}

/// Makes `bytes` the new file at `path`, on the disk itself: one that takes another's place before
/// it is there is empty when the power goes.
pub(crate) fn on_disk(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let mut file = File::create(path)?;
    file.write_all(bytes)?;
    file.sync_all()
}

#[cfg(test)]
mod tests {
    //! Behaviour: none (tooling: what is known of a draft that couldn't be written)
    use super::*;

    /// A draft that is still in some of the world's files says so and leaves its note, by which it
    /// is ended; one that is in none of them leaves nothing.
    #[test]
    fn a_draft_that_cant_be_taken_back_whole_stays_noted() {
        let dir = std::env::temp_dir().join(format!("lyceum-halfway-{}", std::process::id()));
        // A folder is where the new text of one of them is to be first.
        std::fs::create_dir_all(dir.join("b.part")).unwrap();
        let file = |path: &str, was: Option<&str>| Noted {
            path: path.into(),
            was: was.map(str::to_owned),
            now: Some("new".to_owned()),
        };
        let path = dir.join("it.writing");
        for (was, halfway) in [("old", false), ("older", true)] {
            std::fs::write(dir.join("a"), "old").unwrap();
            let note = Note {
                files: vec![file("a", Some(was)), file("b", None)],
                ..Note::default()
            };
            note.keep(&path).unwrap();
            let why = note.write(&path, &dir).unwrap_err();
            let left = (matches!(why, Unwritten::Halfway(_)), path.exists());
            assert_eq!(left, (halfway, halfway), "{was}: {why:?}");
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
