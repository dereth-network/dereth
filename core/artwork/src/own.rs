//! A world's own records as its updates bring them, for whoever lays them over a month's files: the
//! host that serves the month, the check of the world, and the editor that shows it.
//!
//! A world that is a list of updates has packs in each, and a pack's `records/` and `art/` are of
//! the month of its update and of every later one. [`PackFiles`] is what a pack holds of them, read
//! from its folder or handed over as bytes; [`Own`] is all of a world's, with the ids its
//! `world.lock` gives them; [`Own::make`] makes the records of a month.
//!
//! What isn't saved yet stands in place of what is: a pack given to [`Own::put`] replaces the pack
//! of its name in that update. In a folder ([`Own::put_folder`]) they are
//! `<folder>/<update>/<pack>/records/*.toml` and `art/`, with the whole `world.lock` in the folder.
//!
//! An id is taken from the band of a world's own records, never from the months' files, so it is no
//! id of any month of the game. What a world borrows from another month ([`crate::borrow`]) has such
//! ids too, and the lockfile says which files it is read from. The one of a detail record follows from its model's: files from
//! before Throne of Destiny reach it so, and one rule for every month keeps two from meeting.

use std::borrow::Cow;
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;

use dereth_dat::ContainerEra;
use dereth_gltf::Resources;
use dereth_pack::borrowed::Borrowed;
use dereth_pack::error::{Error, Loc};
use dereth_pack::lineage::Lineage;
use dereth_pack::provenance::Rows;
use dereth_pack::{Dialect, Lock};
use dereth_primitives::{DataId, EraId};
use sha2::{Digest, Sha256};

use crate::borrow::{self, Borrow, LeftOut, Others};
use crate::dyes::Dyes;
use crate::land::{self, Laid, OwnLand};
use crate::make::{self, Made, Over};
use crate::records::{self, Located, NewRecord, PassedOver, RecordRef, Target};
use crate::symbol::{is_name, Kind};
use dereth_land_edits::rows::LandblockEdits;

/// The name of a world's lockfile, beside its world file.
pub const LOCK: &str = "world.lock";

/// The lockfile's words, for a world that is a list of updates.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Months;

impl Dialect for Months {
    const GAME: &'static str = dereth_pack::DEFAULT_GAME;
    const PRODUCT: &'static str = "Lyceum";
    const BUILD_COMMAND: &'static str = "Lyceum or empyrean-import world number";
    const ITEM_FORMS: &'static str = "record <id>";
    const NAMES_LINEAGE: bool = true;
    const BORROWS: bool = true;
    type Kind = Kind;
    type Era = EraId;

    fn era(name: Option<&str>) -> Result<EraId, String> {
        name.map_or(Ok(EraId::Eor), |n| {
            EraId::parse(n).ok_or_else(|| format!("{n:?} is not an era"))
        })
    }

    fn item(_: &str, _: &[&str]) -> Option<String> {
        None
    }
}

/// The ids of a world's own records.
pub type WorldLock = Lock<Months>;

/// A record of a month's portal file, with its version, by its id.
pub type Below<'a> = &'a dyn Fn(DataId) -> Option<(Vec<u8>, u16)>;

/// The files of a pack its own records are made from: those of its `records/` and its `art/`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PackFiles {
    /// The pack's folder, which errors name its files by. It need not be there.
    dir: PathBuf,
    /// By the path in the pack, with `/` between its parts.
    files: BTreeMap<String, Arc<[u8]>>,
}

/// `path` from `dir` with `/` between its parts, every `.` and `..` followed.
fn within(dir: &Path, path: &Path) -> Option<String> {
    let mut parts: Vec<String> = Vec::new();
    for c in path.strip_prefix(dir).ok()?.components() {
        match c {
            Component::Normal(p) => parts.push(p.to_str()?.to_owned()),
            Component::ParentDir => drop(parts.pop()?),
            Component::CurDir => {}
            _ => return None,
        }
    }
    Some(parts.join("/"))
}

/// So many rows are left out of what a month brings, each of which has the rest made anew, before
/// none of it is made.
const MOST_LEFT_OUT: usize = 200;

impl PackFiles {
    /// The pack in the folder `dir` with `files`, each by its path in it (`records/looks.toml`,
    /// `art/skin.png`).
    #[must_use]
    pub fn new(dir: &Path, files: BTreeMap<String, Arc<[u8]>>) -> Self {
        Self {
            dir: dir.to_path_buf(),
            files,
        }
    }

    /// What the pack in the folder `dir` holds: nothing where the folder isn't there. Its pictures
    /// and scenes are read only when a records file has a row that can name one.
    ///
    /// # Errors
    /// A file that doesn't read, and a records file that isn't one.
    pub fn read(dir: &Path) -> Result<Self, Error> {
        let mut out = Self::new(dir, BTreeMap::new());
        out.gather("records", false)?;
        if out.has_records() {
            out.gather("art", true)?;
        } else {
            out.files.clear();
        }
        Ok(out)
    }

    /// Reads the files of the pack's folder `folder`, and of those in it when `deep`.
    fn gather(&mut self, folder: &str, deep: bool) -> Result<(), Error> {
        let mut todo = vec![self.dir.join(folder)];
        while let Some(dir) = todo.pop() {
            let entries = match std::fs::read_dir(&dir) {
                Ok(entries) => entries,
                Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
                Err(e) => return Err(Error::io(&dir, e)),
            };
            for e in entries {
                let e = e.map_err(|e| Error::io(&dir, e))?;
                let (path, kind) = (e.path(), e.file_type());
                let kind = kind.map_err(|e| Error::io(&path, e))?;
                // A link may lead back to where it is, or to what isn't the pack's.
                if kind.is_symlink() {
                    continue;
                }
                if kind.is_dir() {
                    if deep {
                        todo.push(path);
                    }
                    continue;
                }
                let toml = path.extension().is_some_and(|x| x == "toml");
                let Some(name) = within(&self.dir, &path).filter(|_| deep || toml) else {
                    continue;
                };
                let bytes = std::fs::read(&path).map_err(|e| Error::io(&path, e))?;
                self.files.insert(name, bytes.into());
            }
        }
        Ok(())
    }

    /// Its records files, each with its path and its text.
    fn texts(&self) -> impl Iterator<Item = Result<(PathBuf, &str), Error>> + '_ {
        let toml = |name: &str| {
            let name = name.strip_prefix("records/")?.strip_suffix(".toml")?;
            (!name.contains('/')).then_some(())
        };
        let files = self.files.iter().filter(move |(n, _)| toml(n).is_some());
        files.map(|(name, bytes)| {
            let path = self.dir.join(name);
            match std::str::from_utf8(bytes) {
                Ok(text) => Ok((path, text)),
                Err(e) => Err(Error::io(&path, e)),
            }
        })
    }

    /// Whether a row of its records files makes a record of the client's files, or may.
    fn has_records(&self) -> bool {
        let makes = |(path, text): (PathBuf, &str)| {
            let file = read_file(&path, text)?;
            Ok(!file.rows().is_empty() || !file.borrowed.is_empty())
        };
        let mut files = self.texts();
        // One that doesn't read says so when its records are asked for.
        files.any(|file| file.and_then(makes).unwrap_or(true))
    }

    /// The records the pack, called `name`, makes, in its files' order.
    ///
    /// # Errors
    /// A row that can't be read, or a scene no model can be made of.
    pub fn records(&self, name: &str) -> Result<Vec<Located<NewRecord>>, Error> {
        let mut wrong = Vec::new();
        let parts = self.parts(name, None, &mut wrong);
        match wrong.into_iter().next() {
            Some(e) => Err(e),
            None => Ok(parts.iter().flat_map(|p| p.records.clone()).collect()),
        }
    }

    /// The same by its files, those that don't read left out and said in `wrong`. What the pack
    /// `before` had of a file is taken from it where the file, and all it names, is as it was.
    fn parts(&self, name: &str, before: Option<&Pack>, wrong: &mut Vec<Error>) -> Vec<Arc<Part>> {
        let mut out = Vec::new();
        for file in self.texts() {
            let part = file.and_then(|(path, text)| {
                let was = before.and_then(|b| b.part(&path, self));
                was.map_or_else(|| Part::read(self, name, path, text).map(Arc::new), Ok)
            });
            match part {
                Ok(part) if part.records.is_empty() && part.borrows.is_empty() => {}
                Ok(part) => out.push(part),
                Err(e) => wrong.push(e),
            }
        }
        out
    }
}

impl Resources for PackFiles {
    fn read(&self, path: &Path) -> io::Result<Vec<u8>> {
        let held = within(&self.dir, path).and_then(|name| self.files.get(&name));
        held.map(|b| b.to_vec())
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "the pack has no such file"))
    }

    fn canonicalize(&self, path: &Path) -> io::Result<PathBuf> {
        let name = within(&self.dir, path).ok_or_else(|| {
            io::Error::new(io::ErrorKind::PermissionDenied, "it is outside the pack")
        })?;
        Ok(self.dir.join(name))
    }
}

/// A records file, its rows of the game's tables passed over: those are read elsewhere.
type File = records::RecordsFile<PassedOver>;

fn read_file(path: &Path, text: &str) -> Result<File, Error> {
    let file: File = records::parse_toml(path, text)?;
    if let Some(kit) = file.ac2_kit.first() {
        let at = Loc::at(path, text, kit.span().start);
        let why = "a dungeon kit of Asheron's Call 2 can't be brought by an update";
        return Err(Error::source(&at, why));
    }
    Ok(file)
}

/// What the rows of `file` borrow, for the pack `pack`; `path` and `text` are the file's own.
fn borrows_of(
    file: &File,
    pack: &str,
    (path, text): (&Path, &str),
    rows: &mut Rows,
) -> Result<Vec<Located<Borrow>>, Error> {
    let all = file.borrowed.iter().map(|row| {
        let at = Loc::at(path, text, row.span().start);
        rows.note(&at, row.get_ref().prov.as_ref());
        let item = row.get_ref().read(&at, pack)?;
        Ok(Located { at, item })
    });
    all.collect()
}

/// A pack of an update, and the records it makes.
#[derive(Clone, Debug)]
struct Pack {
    name: String,
    files: PackFiles,
    /// By its files, those without records left out.
    parts: Vec<Arc<Part>>,
}

/// The records of one file of a pack.
#[derive(Debug)]
struct Part {
    file: PathBuf,
    /// The files they were read from: itself, and the scenes it names.
    from: BTreeSet<String>,
    records: Vec<Located<NewRecord>>,
    borrows: Vec<Located<Borrow>>,
}

/// A pack's files, and which of them were read.
struct Noted<'a> {
    files: &'a PackFiles,
    read: RefCell<BTreeSet<String>>,
}

impl Resources for Noted<'_> {
    fn read(&self, path: &Path) -> io::Result<Vec<u8>> {
        self.read.borrow_mut().extend(within(&self.files.dir, path));
        self.files.read(path)
    }

    fn canonicalize(&self, path: &Path) -> io::Result<PathBuf> {
        self.files.canonicalize(path)
    }
}

impl Part {
    /// The records of the file `path`, whose text is `text`, of the pack `name` with `files`.
    fn read(files: &PackFiles, name: &str, path: PathBuf, text: &str) -> Result<Self, Error> {
        let file = read_file(&path, text)?;
        let noted = Noted {
            files,
            read: RefCell::new(within(&files.dir, &path).into_iter().collect()),
        };
        let notes = &mut Rows::default();
        let (folder, its) = ((&*files.dir, &noted as &dyn Resources), (&*path, text));
        let mut rows = records::read(&file.rows(), name, folder, its, notes)?;
        let borrows = borrows_of(&file, name, its, notes)?;
        rows.sort_by_key(|(start, _)| *start);
        Ok(Self {
            file: path,
            from: noted.read.into_inner(),
            records: rows.into_iter().map(|(_, r)| r).collect(),
            borrows,
        })
    }
}

impl Pack {
    fn records(&self) -> impl Iterator<Item = &Located<NewRecord>> {
        self.parts.iter().flat_map(|p| &p.records)
    }

    fn borrows(&self) -> impl Iterator<Item = &Located<Borrow>> {
        self.parts.iter().flat_map(|p| &p.borrows)
    }

    /// What it has of the file `path`, when the pack `now` has the same in all it was read from.
    fn part(&self, path: &Path, now: &PackFiles) -> Option<Arc<Part>> {
        let part = self.parts.iter().find(|p| p.file == path)?;
        let as_it_was = |name: &String| self.files.files.get(name) == now.files.get(name);
        (self.files.dir == now.dir && part.from.iter().all(as_it_was)).then(|| Arc::clone(part))
    }
}

/// One update of a world, with its packs that make records.
#[derive(Clone, Debug)]
struct Update {
    id: String,
    packs: Vec<Arc<Pack>>,
}

impl Update {
    /// What its packs borrow, but for the rows `left_out`.
    fn borrows<'a>(&'a self, left_out: &'a [Loc]) -> impl Iterator<Item = &'a Located<Borrow>> {
        let all = self.packs.iter().flat_map(|p| p.borrows());
        all.filter(|b| !left_out.contains(&b.at))
    }

    /// The new records of its packs, with where each is described; `defined` are those of the
    /// updates before.
    ///
    /// # Errors
    /// Two that make the same record.
    fn defines(
        &self,
        defined: &BTreeMap<(Kind, String), Loc>,
        left_out: &[Loc],
    ) -> Result<BTreeMap<(Kind, String), Loc>, Error> {
        let mut new = BTreeMap::new();
        let mut replaced: BTreeMap<u32, &Loc> = BTreeMap::new();
        for b in self.borrows(left_out) {
            for (kind, sym) in b.item.names() {
                let key = (kind, sym.to_owned());
                let was = defined.get(&key).cloned();
                if let Some(first) = was.or_else(|| new.insert(key, b.at.clone())) {
                    let why = format!("{kind} {sym} is made at {first} already");
                    return Err(Error::source(&b.at, why));
                }
            }
        }
        let rows = self.packs.iter().flat_map(|p| p.records());
        for r in rows.filter(|r| !left_out.contains(&r.at)) {
            let twice = |what: String, first: &Loc| {
                Error::source(&r.at, format!("{what} is made at {first} already"))
            };
            if let Target::Replace(id) = r.item.target() {
                if let Some(first) = replaced.insert(id.raw(), &r.at) {
                    return Err(twice(format!("{:#010X}", id.raw()), first));
                }
            }
            for (kind, sym) in r.item.brings() {
                let key = (kind, sym.to_owned());
                let was = defined.get(&key).cloned();
                if let Some(first) = was.or_else(|| new.insert(key, r.at.clone())) {
                    return Err(twice(format!("{kind} {sym}"), &first));
                }
            }
        }
        Ok(new)
    }
}

/// An update of a world, as [`Own::read`] is told of it: its id and its packs' folders, in the order
/// they load.
#[derive(Clone, Copy, Debug)]
pub struct UpdateAt<'a> {
    pub id: &'a str,
    pub packs: &'a [PathBuf],
}

/// All the records a world brings of its own.
#[derive(Clone, Debug, Default)]
pub struct Own {
    updates: Vec<Update>,
    land: OwnLand,
    /// The ids they have.
    pub lock: WorldLock,
}

/// The files of several packs: a path is read from the pack whose folder it is in.
struct Several<'a>(&'a [Arc<Pack>]);

impl Several<'_> {
    fn of(&self, path: &Path) -> io::Result<&PackFiles> {
        let mut held = self.0.iter().map(|p| &p.files);
        held.find(|f| path.starts_with(&f.dir))
            .ok_or_else(|| io::Error::from(io::ErrorKind::NotFound))
    }
}

impl Resources for Several<'_> {
    fn read(&self, path: &Path) -> io::Result<Vec<u8>> {
        self.of(path)?.read(path)
    }

    fn canonicalize(&self, path: &Path) -> io::Result<PathBuf> {
        self.of(path)?.canonicalize(path)
    }
}

/// Where the lockfile says `b` is.
///
/// # Errors
/// That it says nothing of it, or where something the row said before is.
pub fn pinned<'a, D: Dialect>(
    lock: &'a Lock<D>,
    b: &Located<Borrow>,
) -> Result<&'a Borrowed, Error> {
    let at = lock.borrowed(&b.item.symbol);
    at.filter(|p| b.item.is_at(p)).ok_or_else(|| {
        let why = format!("{LOCK} doesn't say yet which files {} is in", b.item.symbol);
        Error::source(&b.at, why)
    })
}

/// Something a world borrows, and what of it the month can't have.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Without {
    /// Its row.
    pub at: Loc,
    pub symbol: String,
    pub left_out: LeftOut,
}

/// The ids of new records.
enum Ids<'a> {
    /// Those a lockfile has. What has none is refused.
    Given(&'a WorldLock),
    /// The same, and what has none gets one.
    Numbering(&'a mut WorldLock),
}

impl Ids<'_> {
    fn lock(&self) -> &WorldLock {
        match self {
            Self::Given(lock) => lock,
            Self::Numbering(lock) => lock,
        }
    }

    /// Sees to it that each of `new` has an id.
    fn see(&mut self, new: &BTreeMap<(Kind, String), Loc>) -> Result<(), Error> {
        match self {
            Self::Given(lock) => {
                let mut without = new.iter();
                let without = without.find(|((kind, sym), _)| lock.get(*kind, sym).is_none());
                let Some(((kind, sym), at)) = without else {
                    return Ok(());
                };
                Err(Error::source(
                    at,
                    format!("{kind} {sym} has no id in {LOCK}"),
                ))
            }
            Self::Numbering(lock) => {
                number(lock, new.keys().map(|(kind, sym)| (*kind, sym.as_str())))
            }
        }
    }
}

/// Give each of `new` that `lock` hasn't got an id in it, in the band of a world's own records.
///
/// # Errors
/// A band that is full.
pub fn number<'s>(
    lock: &mut WorldLock,
    new: impl IntoIterator<Item = (Kind, &'s str)>,
) -> Result<(), Error> {
    // In the order of the kinds: a detail record's id follows from its model's.
    let new: BTreeSet<(Kind, &str)> = new.into_iter().collect();
    for (kind, sym) in new {
        if lock.get(kind, sym).is_some() {
            continue;
        }
        let first = kind.own_span().map_or(1, |(first, _)| first);
        let id = make::number(lock, kind, sym, ContainerEra::Classic, first - 1, &|_| {
            false
        })?;
        lock.insert(kind, sym, id);
    }
    Ok(())
}

/// The symbols `rows`, of a pack as [`PackFiles::records`] reads them, need ids for, given to
/// [`number`]: every one but the palettes a set in another color makes, which [`Own::number`] knows.
pub fn symbols(rows: &[Located<NewRecord>]) -> impl Iterator<Item = (Kind, &str)> {
    rows.iter().flat_map(|r| r.item.brings())
}

/// The folder the world file `world` is in.
fn folder_of(world: &Path) -> &Path {
    match world.parent() {
        Some(p) if !p.as_os_str().is_empty() => p,
        _ => Path::new("."),
    }
}

/// Whether a folder is the one the world file `world` is in.
pub(crate) fn is_of(world: &Path) -> impl Fn(&Path) -> bool + '_ {
    let folder = folder_of(world);
    move |a: &Path| {
        let whole = |p: &Path| p.canonicalize().ok();
        a == folder || whole(a).is_some_and(|a| Some(a) == whole(folder))
    }
}

impl Own {
    /// What the updates of the world whose file is `world`, and whose layers are `lineage`, bring:
    /// those of a world it begins in aren't its own. The last are the files that don't read.
    #[must_use]
    pub fn of_world(lineage: &Lineage, world: &Path) -> (Self, Vec<Error>) {
        let same = is_of(world);
        let updates = lineage.layers.iter().map(|l| UpdateAt {
            id: &l.id,
            packs: if same(&l.world) { &l.packs } else { &[] },
        });
        let (land, mut wrong) = OwnLand::of_world(lineage, world);
        let (own, more) = Self::with_land(land, updates, &folder_of(world).join(LOCK));
        wrong.extend(more);
        (own, wrong)
    }

    /// What a world's `updates`, in order, bring, with the ids the lockfile `lock` has: none where
    /// it isn't there.
    ///
    /// # Errors
    /// A file that doesn't read, and a row that can't be read.
    pub fn read<'u>(
        updates: impl IntoIterator<Item = UpdateAt<'u>>,
        lock: &Path,
    ) -> Result<Self, Error> {
        let (own, wrong) = Self::what_reads(updates, lock);
        wrong.into_iter().next().map_or(Ok(own), Err)
    }

    /// [`Self::read`], a file that doesn't read left out and said.
    pub fn what_reads<'u>(
        updates: impl IntoIterator<Item = UpdateAt<'u>>,
        lock: &Path,
    ) -> (Self, Vec<Error>) {
        Self::with_land(OwnLand::default(), updates, lock)
    }

    fn with_land<'u>(
        land: OwnLand,
        updates: impl IntoIterator<Item = UpdateAt<'u>>,
        lock: &Path,
    ) -> (Self, Vec<Error>) {
        let mut wrong = Vec::new();
        let mut out = Self {
            land,
            ..Self::default()
        };
        for u in updates {
            let mut packs = Vec::new();
            for dir in u.packs {
                let files = match PackFiles::read(dir) {
                    Ok(files) => files,
                    Err(e) => {
                        wrong.push(e);
                        continue;
                    }
                };
                let name = dir.file_name().unwrap_or_default().to_string_lossy();
                let parts = files.parts(&name, None, &mut wrong);
                if !parts.is_empty() {
                    let name = name.into_owned();
                    packs.push(Arc::new(Pack { name, files, parts }));
                }
            }
            let id = u.id.to_owned();
            out.updates.push(Update { id, packs });
        }
        if out.last().is_some() {
            match WorldLock::read(lock) {
                Ok(lock) => out.lock = lock,
                Err(e) => wrong.push(e),
            }
        }
        (out, wrong)
    }

    /// Have `files` in place of the pack `pack` of the update `update`, or last in it when it has no
    /// such pack that makes records. Nothing is changed when that fails.
    ///
    /// # Errors
    /// An update the world doesn't have, a pack that can't be called so, and a row that can't be
    /// read.
    pub fn put(&mut self, update: &str, pack: &str, files: PackFiles) -> Result<(), Error> {
        let mut new = self.clone();
        let wrong = new.put_what_reads(update, pack, files);
        match wrong.into_iter().next() {
            Some(e) => Err(e),
            None => {
                *self = new;
                Ok(())
            }
        }
    }

    /// [`Self::put`], a file that doesn't read left out and said. What the pack before it had of a
    /// file that is as it was isn't read again.
    pub fn put_what_reads(&mut self, update: &str, pack: &str, files: PackFiles) -> Vec<Error> {
        if !is_name(pack) {
            return vec![Error::Refused(format!("{pack:?} is no name of a pack"))];
        }
        let Some(update) = self.updates.iter_mut().find(|u| u.id == update) else {
            let why = format!("the world has no update {update}");
            return vec![Error::Refused(why)];
        };
        let at = update.packs.iter().position(|p| p.name == pack);
        let mut wrong = Vec::new();
        let before = at.map(|at| &*update.packs[at]);
        let parts = files.parts(pack, before, &mut wrong);
        let name = pack.to_owned();
        let new = (!parts.is_empty()).then(|| Arc::new(Pack { name, files, parts }));
        match (at, new) {
            (Some(at), None) => drop(update.packs.remove(at)),
            (Some(at), Some(new)) => update.packs[at] = new,
            (None, None) => {}
            (None, Some(new)) => update.packs.push(new),
        }
        wrong
    }

    /// [`Self::put_what_reads`] with only `files` another way in the pack `pack`, whose folder is
    /// `dir`, and the rest of it as it was.
    pub fn put_over(
        &mut self,
        update: &str,
        (pack, dir): (&str, &Path),
        files: BTreeMap<String, Arc<[u8]>>,
    ) -> Vec<Error> {
        let of = self.updates.iter().find(|u| u.id == update);
        let of = of.and_then(|u| u.packs.iter().find(|p| p.name == pack));
        let mut all = of.map_or_else(|| PackFiles::new(dir, BTreeMap::new()), |p| p.files.clone());
        all.files.extend(files);
        self.put_what_reads(update, pack, all)
    }

    /// [`Self::put`] every pack of the folder `folder`, laid out as the module says, and take its
    /// lockfile when it has one.
    ///
    /// # Errors
    /// As [`Self::put`], and a folder that doesn't read.
    pub fn put_folder(&mut self, folder: &Path) -> Result<(), Error> {
        for update in folders(folder)? {
            for pack in folders(&update)? {
                let name = |p: &Path| {
                    p.file_name()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .into_owned()
                };
                let (update, called) = (name(&update), name(&pack));
                self.put(&update, &called, PackFiles::read(&pack)?)?;
                // The land of a pack stays as it was unless this has it too.
                if pack.join(land::EDITS).is_dir() {
                    self.land.put(&update, &called, &pack)?;
                }
            }
        }
        let lock = folder.join(LOCK);
        if lock.is_file() {
            self.lock = WorldLock::read(&lock)?;
        }
        Ok(())
    }

    /// The updates up to `update`, itself among them: all of them where the world has no such one.
    fn through(&self, update: &str) -> &[Update] {
        let at = self.updates.iter().position(|u| u.id == update);
        &self.updates[..at.map_or(self.updates.len(), |at| at + 1)]
    }

    /// The new records that have an id, by it, each with the place of the first update that has it.
    /// The palettes a set in another color makes aren't known before it is made.
    #[must_use]
    pub fn numbered(&self) -> BTreeMap<u32, usize> {
        let mut out = BTreeMap::new();
        for (at, u) in self.updates.iter().enumerate() {
            let parts = u.packs.iter().flat_map(|p| &p.parts);
            for (kind, sym) in parts.flat_map(|p| symbols(&p.records)) {
                if let Some(id) = self.lock.get(kind, sym) {
                    out.entry(id).or_insert(at);
                }
            }
            for (kind, sym) in self.borrowed_symbols(u) {
                if let Some(id) = self.lock.get(kind, &sym) {
                    out.entry(id).or_insert(at);
                }
            }
        }
        out
    }

    /// The symbols of what the update `u` borrows, as far as the lockfile says where that is.
    fn borrowed_symbols(&self, u: &Update) -> BTreeSet<(Kind, String)> {
        let at = |b: &Located<Borrow>| {
            Some(borrow::symbols(&b.item.symbol, pinned(&self.lock, b).ok()?))
        };
        u.borrows(&[]).filter_map(at).flatten().collect()
    }

    /// What the updates up to `update` borrow, with its row, and where the lockfile says it is:
    /// nothing where it doesn't say, or the row has changed since. What has nothing is to be looked
    /// up ([`borrow::pin`]) and put in [`Self::lock`] before anything is numbered or made.
    pub fn borrows(
        &self,
        update: &str,
    ) -> impl Iterator<Item = (&Located<Borrow>, Option<&Borrowed>)> + '_ {
        let all = self.through(update).iter().flat_map(|u| u.borrows(&[]));
        all.map(|b| (b, pinned(&self.lock, b).ok()))
    }

    /// The ids of everything that could be brought for what the updates up to `update` borrow.
    #[must_use]
    pub fn borrowed_ids(&self, update: &str) -> BTreeSet<u32> {
        let all = self.through(update).iter();
        let all = all.flat_map(|u| self.borrowed_symbols(u));
        all.filter_map(|(kind, sym)| self.lock.get(kind, &sym))
            .collect()
    }

    /// The updates it was read for, in order, those that bring nothing too.
    pub fn updates(&self) -> impl Iterator<Item = &str> {
        self.updates.iter().map(|u| u.id.as_str())
    }

    /// The records of all its packs, as the files describe them, in the updates' order.
    pub fn records(&self) -> impl Iterator<Item = &Located<NewRecord>> {
        let packs = self.updates.iter().flat_map(|u| &u.packs);
        packs.flat_map(|p| &p.parts).flat_map(|f| &f.records)
    }

    /// The last update with records or land of its own.
    #[must_use]
    pub fn last(&self) -> Option<&str> {
        let land = self.land.last();
        let with = |u: &&Update| !u.packs.is_empty() || land == Some(&u.id);
        self.updates.iter().rfind(with).map(|u| u.id.as_str())
    }

    /// That every new record up to `update` has an id, and that no two packs of one update make the
    /// same record: what can be said without the month's files. The palettes a set in another color
    /// makes aren't known without them.
    ///
    /// # Errors
    /// What isn't so.
    pub fn check(&self, update: &str) -> Result<(), Error> {
        let mut defined = BTreeMap::new();
        for u in self.through(update) {
            let mut new = u.defines(&defined, &[])?;
            new.extend(carried(u, &self.lock, &[])?);
            Ids::Given(&self.lock).see(&new)?;
            defined.extend(new);
        }
        self.land.check(update, &self.lock)
    }

    /// Whether the month of `update` has no records of the world's own, and the land its files
    /// have.
    #[must_use]
    pub fn is_empty(&self, update: &str) -> bool {
        !self.has_land(update) && self.through(update).iter().all(|u| u.packs.is_empty())
    }

    /// Whether the world changes the land of the month of `update`, in that update or one before.
    #[must_use]
    pub fn has_land(&self, update: &str) -> bool {
        !self.land.is_empty(update)
    }

    /// What `update` itself says of each landblock, by its packs in their order: none of what those
    /// before it do.
    pub fn lands(&self, update: &str) -> impl Iterator<Item = (u16, &LandblockEdits)> {
        self.land.lands(update)
    }

    /// Have `land` ([`OwnLand::of_world`]) in place of the land it has. The ids of its cells are in [`Self::lock`], which
    /// this leaves as it is.
    pub fn set_land(&mut self, land: OwnLand) {
        self.land = land;
    }

    /// The land the world brings to the month of `update`, as records of the month's files, which
    /// `files` are, with what [`Self::what_makes`] makes of them laid over. A row nothing can be
    /// made of is left out and said.
    #[must_use]
    pub fn what_lands(
        &self,
        update: &str,
        files: &dyn dereth_land_edits::land::Below,
    ) -> (Vec<Laid>, Vec<Error>) {
        self.land.what_makes(update, &self.lock, files)
    }

    /// Give every cell up to `update` that has no id one, and what spawns in its buildings, over
    /// the files [`Self::what_lands`] is told of.
    ///
    /// # Errors
    /// A row nothing can be made of.
    pub fn number_land(
        &mut self,
        update: &str,
        files: &dyn dereth_land_edits::land::Below,
    ) -> Result<(), Error> {
        self.land.number(update, &mut self.lock, files)
    }

    /// Whether [`Self::number_land`] has something up to `update` to number.
    #[must_use]
    pub fn land_needs_ids(&self, update: &str) -> bool {
        self.land.needs_ids(update, &self.lock)
    }

    /// A name for the records of the month of `update`, over any files: another when a row, a
    /// picture, a scene or an id is; nothing where there are none.
    #[must_use]
    pub fn digest(&self, update: &str) -> Option<String> {
        if self.is_empty(update) {
            return None;
        }
        let mut hash = Sha256::new();
        let mut line = |parts: [&[u8]; 3]| {
            for part in parts {
                hash.update((part.len() as u64).to_le_bytes());
                hash.update(part);
            }
        };
        line([b"a world's own records 1", b"", b""]);
        for u in self.through(update) {
            for p in &u.packs {
                line([b"pack", u.id.as_bytes(), p.name.as_bytes()]);
                for (name, bytes) in &p.files.files {
                    line([b"file", name.as_bytes(), bytes]);
                }
            }
        }
        for ([update, pack, name], bytes) in self.land.files(update) {
            line([b"land", update.as_bytes(), pack.as_bytes()]);
            line([b"file", name.as_bytes(), bytes]);
        }
        line([b"ids", self.lock.render().as_bytes(), b""]);
        let hex = |b: &u8| format!("{b:02x}");
        Some(hash.finalize().iter().map(hex).collect())
    }

    /// The records of the month of `update`, over the month's files: `below` is a record of those,
    /// in the layout of `era`, and `others` one of another month's, for what the world borrows. A
    /// later update's stands in place of an earlier one's.
    ///
    /// # Errors
    /// A new record without an id, a row that names a record neither the files nor an update has, a
    /// picture that can't be read, two packs of one update that make the same record, and a record
    /// the era's files can't hold.
    pub fn make(
        &self,
        update: &str,
        era: EraId,
        below: Below<'_>,
        others: Others<'_>,
    ) -> Result<Vec<Made>, Error> {
        let from = (era, below, others);
        let (made, _) = self.build(update, from, &mut Ids::Given(&self.lock), &[])?;
        Ok(made)
    }

    /// [`Self::make`] as far as it goes, which is none of it with very many that are wrong: a row
    /// nothing can be made of is left out and said, with those that name what it makes left out
    /// too. The last is what the month can't have of what the world borrows.
    #[must_use]
    pub fn what_makes(
        &self,
        update: &str,
        era: EraId,
        below: Below<'_>,
        others: Others<'_>,
    ) -> (Vec<Made>, Vec<Error>, Vec<Without>) {
        let rows = || {
            let updates = self.through(update).iter();
            updates.flat_map(|u| &u.packs).flat_map(|p| p.records())
        };
        let (mut left_out, mut wrong): (Vec<Loc>, Vec<Error>) = (Vec::new(), Vec::new());
        loop {
            let ids = &mut Ids::Given(&self.lock);
            let e = match self.build(update, (era, below, others), ids, &left_out) {
                Ok((made, without)) => return (made, wrong, without),
                Err(e) => e,
            };
            let borrows = || self.through(update).iter().flat_map(|u| u.borrows(&[]));
            if let Error::Source { at, .. } = &e {
                let more = left_out.len() < MOST_LEFT_OUT && !left_out.contains(at);
                if more && borrows().any(|b| b.at == *at) {
                    left_out.push(at.clone());
                    wrong.push(e);
                    continue;
                }
            }
            let its: Vec<_> = match &e {
                Error::Source { at, .. } if !left_out.contains(at) => {
                    rows().filter(|r| r.at == *at).collect()
                }
                _ => Vec::new(),
            };
            let Some(first) = its.first().filter(|_| left_out.len() < MOST_LEFT_OUT) else {
                wrong.push(e);
                return (Vec::new(), wrong, Vec::new());
            };
            // What names a record that was left out isn't wrong itself.
            let gone = |kind: Kind, named: &RecordRef| {
                let borrowed = borrows().filter(|b| left_out.contains(&b.at));
                let mut borrowed = borrowed.flat_map(|b| b.item.names());
                if borrowed.any(|(k, sym)| match named {
                    RecordRef::Symbol(named) => k == kind && sym == named,
                    RecordRef::Id(id) => k == kind && self.lock.get(k, sym) == Some(id.raw()),
                }) {
                    return true;
                }
                let mut out = rows().filter(|r| left_out.contains(&r.at) && r.item.kind() == kind);
                out.any(|r| match (r.item.target(), named) {
                    (Target::New(sym), RecordRef::Symbol(named)) => sym == named,
                    (Target::New(sym), RecordRef::Id(id)) => {
                        self.lock.get(kind, sym) == Some(id.raw())
                    }
                    (Target::Replace(_), _) => false,
                })
            };
            let by_another = its.iter().any(|r| {
                let mut names = r.item.references().into_iter();
                let like = r.item.like().map(RecordRef::Id);
                names.any(|(kind, named)| gone(kind, named))
                    || like.is_some_and(|like| gone(r.item.kind(), &like))
            });
            if !by_another {
                wrong.push(e);
            }
            left_out.push(first.at.clone());
        }
    }

    /// Give every new record up to `update` that has none an id, over the files [`Self::make`] is
    /// told of.
    ///
    /// # Errors
    /// As [`Self::make`], and a band that is full.
    pub fn number(
        &mut self,
        update: &str,
        era: EraId,
        below: Below<'_>,
        others: Others<'_>,
    ) -> Result<(), Error> {
        let mut lock = self.lock.clone();
        let ids = &mut Ids::Numbering(&mut lock);
        self.build(update, (era, below, others), ids, &[])?;
        self.lock = lock;
        Ok(())
    }

    /// Whether a new record up to `update` makes others whose number only the month's files say: a
    /// palette set in another color.
    #[must_use]
    pub fn needs_files(&self, update: &str) -> bool {
        let mut rows = self.through(update).iter().flat_map(|u| &u.packs);
        rows.any(|p| {
            p.records()
                .any(|r| matches!(&r.item, NewRecord::PaletteSet(_)) && r.item.like().is_some())
        })
    }

    /// [`Self::number`] for a world that [`Self::needs_files`] doesn't hold for. What is borrowed
    /// and wasn't looked up yet gets no ids: [`Self::check`] says so.
    ///
    /// # Errors
    /// A band that is full.
    pub fn number_plain(&mut self) -> Result<(), Error> {
        let mut all = BTreeSet::new();
        for u in &self.updates {
            all.extend(self.borrowed_symbols(u));
        }
        let rows = self.updates.iter().flat_map(|u| &u.packs);
        let new = rows.flat_map(|p| p.parts.iter().flat_map(|part| symbols(&part.records)));
        let all = all.iter().map(|(kind, sym)| (*kind, sym.as_str()));
        number(&mut self.lock, new.chain(all))
    }

    fn build(
        &self,
        update: &str,
        from: (EraId, Below<'_>, Others<'_>),
        ids: &mut Ids<'_>,
        left_out: &[Loc],
    ) -> Result<(Vec<Made>, Vec<Without>), Error> {
        let mut without = Vec::new();
        let mut done: BTreeMap<u32, Made> = BTreeMap::new();
        let mut defined: BTreeMap<(Kind, String), Loc> = BTreeMap::new();
        let (era, below, _) = from;
        let mut dyes = Dyes::default();
        for u in self.through(update) {
            let mut new = u.defines(&defined, left_out)?;
            new.extend(carried(u, ids.lock(), left_out)?);
            ids.see(&new)?;
            defined.extend(new);
            without.extend(borrow_for((u, left_out), from, ids.lock(), &mut done)?);
            let ids = (&mut *ids, &mut dyes);
            self.build_update((u, left_out), era, below, ids, &mut defined, &mut done)?;
        }
        // What a later update dresses in an earlier one's picture has a say in how it is painted.
        let rows = self.through(update).iter().flat_map(|u| &u.packs);
        let rows = rows.flat_map(|p| p.records());
        let colored = dyes.finish(
            rows.filter(|r| !left_out.contains(&r.at)),
            &Over {
                era,
                record: &|id| over(&done, below, id),
                files: &Several(&[]),
                defined: &|kind, sym| defined.contains_key(&(kind, sym.to_owned())),
                id: &|kind, sym| ids.lock().get(kind, sym),
            },
        )?;
        done.extend(colored.into_iter().map(|m| (m.id.raw(), m)));
        Ok((done.into_values().collect(), without))
    }

    /// The records of the update `u`, but for the rows `left_out`, over those `done` before, added to
    /// them. Its pictures that dyes color go into `dyes`.
    fn build_update(
        &self,
        (u, left_out): (&Update, &[Loc]),
        era: EraId,
        below: Below<'_>,
        (ids, dyes): (&mut Ids<'_>, &mut Dyes),
        defined: &mut BTreeMap<(Kind, String), Loc>,
        done: &mut BTreeMap<u32, Made>,
    ) -> Result<(), Error> {
        let rows = u.packs.iter().flat_map(|p| p.records());
        let mut left: Vec<_> = rows.filter(|r| !left_out.contains(&r.at)).collect();
        while !left.is_empty() {
            // One like another of this update is made after it.
            let waits: BTreeSet<u32> = (left.iter())
                .filter(|r| r.item.is_clothing())
                .filter_map(|r| match r.item.target() {
                    Target::New(sym) => ids.lock().get(r.item.kind(), sym),
                    Target::Replace(_) => None,
                })
                .collect();
            let (later, now): (Vec<&Located<NewRecord>>, Vec<&Located<NewRecord>>) = left
                .into_iter()
                .partition(|r| (r.item.like()).is_some_and(|like| waits.contains(&like.raw())));
            if now.is_empty() {
                let r = later[0];
                let why = "it is like itself, by way of the one it is like";
                return Err(Error::source(&r.at, why));
            }
            let made = {
                let record = |id: DataId| over(done, below, id);
                let mut dyed = BTreeMap::new();
                for (sym, at) in make::dyed(now.iter().copied(), era, &record)? {
                    dyed.insert((Kind::Palette, sym), at);
                }
                ids.see(&dyed)?;
                defined.extend(dyed);
                let lock = ids.lock();
                let now: Vec<_> = (now.into_iter())
                    .map(|r| {
                        of_month(
                            r,
                            era,
                            &|id| is_there(Kind::Setup, id, lock, &record, defined),
                            &record,
                        )
                    })
                    .collect();
                for r in &now {
                    there(r, lock, &record, defined)?;
                }
                make::make(
                    now.iter().map(Cow::as_ref),
                    &Over {
                        era,
                        record: &record,
                        files: &Several(&u.packs),
                        defined: &|kind, sym| defined.contains_key(&(kind, sym.to_owned())),
                        id: &|kind, sym| lock.get(kind, sym),
                    },
                    dyes,
                )?
            };
            done.extend(made.into_iter().map(|m| (m.id.raw(), m)));
            left = later;
        }
        Ok(())
    }
}

/// The symbols of all that may be brought with what the update `u` borrows, each with its row.
fn carried(
    u: &Update,
    lock: &WorldLock,
    left_out: &[Loc],
) -> Result<BTreeMap<(Kind, String), Loc>, Error> {
    let mut out = BTreeMap::new();
    for b in u.borrows(left_out) {
        let all = borrow::symbols(&b.item.symbol, pinned(lock, b)?);
        out.extend(all.into_iter().map(|sym| (sym, b.at.clone())));
    }
    Ok(out)
}

/// The records the update `u` borrows, but for the rows `left_out`, added to those `done` before;
/// what the month can't have of them is said.
fn borrow_for(
    (u, left_out): (&Update, &[Loc]),
    (era, below, others): (EraId, Below<'_>, Others<'_>),
    lock: &WorldLock,
    done: &mut BTreeMap<u32, Made>,
) -> Result<Vec<Without>, Error> {
    let mut without = Vec::new();
    for b in u.borrows(left_out) {
        let (made, left) = {
            let record = |id: DataId| over(done, below, id).map(|(bytes, _)| bytes);
            let to = borrow::Target {
                era,
                below: &record,
            };
            let id = |kind: Kind, sym: &str| lock.get(kind, sym);
            borrow::make(&b.item.symbol, pinned(lock, b)?, to, others, &id)
                .map_err(|why| Error::source(&b.at, why))?
        };
        done.extend(made.into_iter().map(|m| (m.id.raw(), m)));
        without.extend(left.into_iter().map(|left_out| Without {
            at: b.at.clone(),
            symbol: b.item.symbol.clone(),
            left_out,
        }));
    }
    Ok(without)
}

/// The record `id`, `done` already or of the month's files.
fn over(done: &BTreeMap<u32, Made>, below: Below<'_>, id: DataId) -> Option<(Vec<u8>, u16)> {
    match done.get(&id.raw()) {
        Some(m) => Some((m.bytes.clone(), m.version)),
        None => below(id),
    }
}

/// `r` as the files of `era` can have it: a clothing without the bodies they don't hold yet.
fn of_month<'r>(
    r: &'r Located<NewRecord>,
    era: EraId,
    is_there: &dyn Fn(DataId) -> bool,
    record: Below<'_>,
) -> Cow<'r, Located<NewRecord>> {
    let NewRecord::Clothing(c) = &r.item else {
        return Cow::Borrowed(r);
    };
    match c.of_month(era, &|id| record(id).map(|(bytes, _)| bytes), is_there) {
        Some(c) => Cow::Owned(Located {
            at: r.at.clone(),
            item: NewRecord::Clothing(Box::new(c)),
        }),
        None => Cow::Borrowed(r),
    }
}

/// Whether the record `id` is there: in the files or an earlier update, or new in this one.
fn is_there(
    kind: Kind,
    id: DataId,
    lock: &WorldLock,
    record: Below<'_>,
    defined: &BTreeMap<(Kind, String), Loc>,
) -> bool {
    let mut new = lock.of(kind).filter(|(_, own)| *own == id.raw());
    id.raw() == 0
        || record(id).is_some()
        || new.any(|(sym, _)| defined.contains_key(&(kind, sym.to_owned())))
}

/// Whether every record that `r` names by its id is there ([`is_there`]), but for the bodies of a
/// clothing: the table it starts as may dress one that no file holds, which making it looks at.
fn there(
    r: &Located<NewRecord>,
    lock: &WorldLock,
    record: Below<'_>,
    defined: &BTreeMap<(Kind, String), Loc>,
) -> Result<(), Error> {
    for (kind, named) in r.item.references() {
        let RecordRef::Id(id) = named else { continue };
        if r.item.is_clothing() && kind == Kind::Setup {
            continue;
        }
        if !is_there(kind, *id, lock, record, defined) {
            let why = format!("{:#010X} is not in the files", id.raw());
            return Err(Error::source(&r.at, why));
        }
    }
    Ok(())
}

/// The folders in `dir`, by their names in order.
fn folders(dir: &Path) -> Result<Vec<PathBuf>, Error> {
    let mut out = Vec::new();
    for e in std::fs::read_dir(dir).map_err(|e| Error::io(dir, e))? {
        let path = e.map_err(|e| Error::io(dir, e))?.path();
        if path.is_dir() {
            out.push(path);
        }
    }
    out.sort();
    Ok(out)
}
