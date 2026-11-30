//! A world held open for editing: its rows placed, moved, turned, changed, removed and put back,
//! every change a step of text undone and redone, and saved only where the text changed.
//!
//! **What may change.** Edits go into one of the world's packs, its *target* (by default the last
//! pack it loads). A row of the target is changed where it is written. A row of the base database
//! is never written: changing one writes a row of the same key into the target, which replaces it
//! (the editor shows it as authored, and what it was); removing one writes a `[[remove]]` of its
//! item into the target; putting one back takes both away again. A row of another of the world's
//! packs is that pack's, and is left alone.
//!
//! **Where rows go.** People, objects and camps stand in a landblock and are written in its file,
//! `<target>/server/landblocks/XXYY.toml`; places in `<target>/server/places.toml`; a quest of the
//! base changed, and its steps, in `<target>/server/quests/QUEST.toml`. A row moved
//! into another landblock goes to that landblock's file (its key kept where it is free there). A
//! new row's key is the kind's word and a number (`person-1`, `static-2`, `camp-1`, `place-3`),
//! the first that names nothing in the world or its base. Every row the session writes says it
//! was authored.
//!
//! **Steps.** Each change is one step of the history: the text of every file it touched, before
//! and after (`dereth-pack`'s session). Undo puts the text before back and redo the text after;
//! after each, the world is read, checked and merged over its base again, and its rows and
//! problems are the session's view of it.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use auberean_pack::Item as ItemKey;
use dereth_pack::session::{History, Sources, Step, Texts};
use dereth_pack::store::{DiskStore, SourceStore};
use toml_edit::{ArrayOfTables, DocumentMut, InlineTable, Item, Table, Value};
use yalain_world_db::compile::outdoor_cell;
use yalain_world_db::layer::{self, Base};
use yalain_world_db::merge::item_key;
use yalain_world_db::rows::{
    At, Camp, Clearing, Keeper, Located, Object, ObjectKind, Place, Prov, Row, Store, Trigger,
};
use yalain_world_db::{Files, Problem};

use crate::toml as rowtoml;
use crate::world::Opened;

/// Where a row lies.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Layer {
    /// The base database: never written; changed by a row of the same key in the target.
    Base,
    /// The pack the session's edits go into.
    Target,
    /// Another of the world's packs: left alone.
    Other,
}

/// A row of the world as it stands: placed people and objects, camps and places.
#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    /// Its item, as the build's report names it (`object person-1@77B8`).
    pub item: String,
    pub row: Located,
    pub layer: Layer,
    /// The base's row this one replaces, when it replaces one.
    pub was: Option<Located>,
}

impl Entry {
    /// The landblock it stands in (0 for a place, which names its cell).
    #[must_use]
    pub fn landblock(&self) -> u16 {
        match &self.row.row {
            Row::Place(p) => p.cell.map_or(0, |c| (c >> 16) as u16),
            _ => self.row.landblock.unwrap_or(0),
        }
    }

    /// Where it stands in its landblock.
    #[must_use]
    pub fn at(&self) -> At {
        match &self.row.row {
            Row::Object(o) => o.at,
            Row::Camp(c) => c.at,
            Row::Place(p) => p.at,
            Row::Clearing(c) => c.at,
            _ => At {
                x: 0.0,
                y: 0.0,
                z: None,
            },
        }
    }

    /// Its provenance.
    #[must_use]
    pub fn prov(&self) -> Option<&Prov> {
        self.row.row.prov()
    }
}

/// The kinds of row a session places.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NewKind {
    /// A person the server numbers (`[[object]] kind = "npc"`).
    Person,
    /// An object of the world (`[[object]] kind = "static"`).
    Static,
    /// A camp that keeps creatures of one template alive.
    Camp,
    /// A destination.
    Place,
    /// Ground kept free of what the land grows.
    Clearing,
}

impl NewKind {
    /// The word a new row's key starts with.
    #[must_use]
    pub const fn word(self) -> &'static str {
        match self {
            Self::Person => "person",
            Self::Static => "static",
            Self::Camp => "camp",
            Self::Place => "place",
            Self::Clearing => "clearing",
        }
    }

    /// Whether it is made of a template.
    #[must_use]
    pub const fn has_template(self) -> bool {
        !matches!(self, Self::Place | Self::Clearing)
    }
}

/// A clearing's shape.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ClearingShape {
    /// A circle, meters.
    Round { radius: f32 },
    /// A rectangle along its own axes, meters, turned clockwise from north, degrees.
    Rectangle { size: [f32; 2], heading: f32 },
}

/// A row to place: what (a template; unused for a place), where and facing which way.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NewRow {
    pub kind: NewKind,
    pub template: u32,
    pub landblock: u16,
    pub at: [f32; 3],
    /// Degrees clockwise from north.
    pub heading: f32,
}

/// A clearing's radius when one is placed with no shape drawn, meters.
pub const NEW_CLEARING: f32 = 15.0;

/// A camp's numbers when one is placed: a radius, how many it keeps alive, and how long a
/// replacement takes (the median respawn the recordings measured).
pub const NEW_CAMP: (f32, u32, f64) = (5.0, 2, 192.0);

/// A world held open for editing.
pub struct Session {
    dir: PathBuf,
    store: Box<dyn SourceStore>,
    sources: Sources,
    history: History,
    /// The step changes are gathered into, between [`Session::begin_step`] and [`Session::end_step`].
    gathering: Option<Step>,
    files: Files,
    base: Arc<Base>,
    /// The base's rows by item, as indexes into its merged rows.
    base_items: HashMap<String, usize>,
    /// The target pack's folder and name.
    target: String,
    target_name: String,
    world_packs: BTreeSet<String>,
    entries: Vec<Entry>,
    /// The world's `[[pet]]` and `[[pet_limit]]` rows as they stand.
    pets: Vec<Located>,
    /// The world's `[[quest]]` and `[[step]]` rows as they stand.
    quests: Vec<Located>,
    /// The world's `[[keeper]]` and `[[store]]` rows as they stand, and the ids its lockfiles give
    /// its shops.
    shops: Vec<Located>,
    shop_ids: BTreeMap<String, u32>,
    index: HashMap<String, usize>,
    /// Every item a row of the world or its base names, removed or not.
    taken: BTreeSet<String>,
    removed: Vec<(String, Located)>,
    problems: Vec<Problem>,
    warnings: Vec<Problem>,
    revision: u64,
    /// The world's key, and which entries are its clearings.
    key: String,
    clearings: Vec<usize>,
    /// The files changed on disk while the session held a change of its own to them, by path in
    /// the world's folder: neither is written over the other until one is chosen.
    clashes: BTreeSet<String>,
}

/// What a look at the world's files on disk found ([`Session::take_disk_changes`]).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DiskChanges {
    /// The files taken in as the disk has them, by path in the world's folder.
    pub taken: Vec<String>,
    /// The files newly changed on disk and in the session both, kept as the session has them.
    pub clashing: Vec<String>,
    /// Whether undo and redo were let go: they would have put back text the disk had replaced.
    pub history_dropped: bool,
}

impl DiskChanges {
    /// Whether nothing changed.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.taken.is_empty() && self.clashing.is_empty()
    }
}

impl std::fmt::Debug for Session {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Session")
            .field("dir", &self.dir)
            .field("target", &self.target)
            .field("entries", &self.entries.len())
            .field("problems", &self.problems.len())
            .finish_non_exhaustive()
    }
}

fn not_found(item: &str) -> String {
    format!("no row {item} in the world")
}

/// Which cell a copy of a row stands in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CopyCell {
    /// The land cell under it, or the room the row was in.
    Follows,
    /// The land cell under it.
    Land,
    /// This room.
    Room(u32),
}

impl Session {
    /// The world `opened`, its edits going into the pack `target` (its folder or its name; by
    /// default the last pack the world loads), read and written on disk.
    ///
    /// # Errors
    /// The world names no such pack, or names none.
    pub fn open(opened: Opened, target: Option<&str>) -> Result<Self, String> {
        Self::new(
            opened.dir,
            Box::new(DiskStore),
            opened.files,
            opened.base,
            target,
        )
    }

    /// A world whose files are `files` (by path in `dir`), kept in `store`, over `base`.
    ///
    /// # Errors
    /// As [`Session::open`].
    pub fn new(
        dir: PathBuf,
        store: Box<dyn SourceStore>,
        files: Files,
        base: Base,
        target: Option<&str>,
    ) -> Result<Self, String> {
        let (db, _) = layer::read(&base, &files);
        let packs: Vec<(String, String)> = db
            .map(|d| {
                d.packs
                    .iter()
                    .map(|p| (p.folder.clone(), p.name.clone()))
                    .collect()
            })
            .unwrap_or_default();
        let chosen = match target {
            Some(t) => packs.iter().find(|(f, n)| f == t || n == t).cloned(),
            None => packs.last().cloned(),
        };
        let Some((target, target_name)) = chosen else {
            return Err(match target {
                Some(t) => format!("the world loads no pack {t}"),
                None => "the world loads no pack to edit: name one in world.toml's packs".into(),
            });
        };
        let base_items = base
            .merged
            .rows
            .iter()
            .enumerate()
            .filter_map(|(i, l)| item_key(l).map(|k| (k, i)))
            .collect();
        let mut s = Self {
            dir,
            store,
            sources: Sources::default(),
            history: History::default(),
            gathering: None,
            files,
            base: Arc::new(base),
            base_items,
            target,
            target_name,
            world_packs: BTreeSet::new(),
            entries: Vec::new(),
            pets: Vec::new(),
            quests: Vec::new(),
            shops: Vec::new(),
            shop_ids: BTreeMap::new(),
            index: HashMap::new(),
            taken: BTreeSet::new(),
            removed: Vec::new(),
            problems: Vec::new(),
            warnings: Vec::new(),
            revision: 0,
            key: String::new(),
            clearings: Vec::new(),
            clashes: BTreeSet::new(),
        };
        s.refresh();
        Ok(s)
    }

    /// The world's folder.
    #[must_use]
    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// The target pack's folder.
    #[must_use]
    pub fn target(&self) -> &str {
        &self.target
    }

    /// The base the world lies over.
    #[must_use]
    pub fn base(&self) -> &Base {
        &self.base
    }

    /// The world's files as the session holds them, by path in its folder.
    #[must_use]
    pub fn files(&self) -> &Files {
        &self.files
    }

    /// The world's rows as they stand, base and packs merged.
    #[must_use]
    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }

    /// The row of `item`.
    #[must_use]
    pub fn entry(&self, item: &str) -> Option<&Entry> {
        self.index.get(item).map(|i| &self.entries[*i])
    }

    /// The base's rows the world takes away, by item.
    #[must_use]
    pub fn removed(&self) -> &[(String, Located)] {
        &self.removed
    }

    /// What is wrong with the world as it stands, by file and line.
    #[must_use]
    pub fn problems(&self) -> &[Problem] {
        &self.problems
    }

    /// What a build would say but not stop for.
    #[must_use]
    pub fn warnings(&self) -> &[Problem] {
        &self.warnings
    }

    /// A number that changes with every change to the world's text.
    #[must_use]
    pub const fn revision(&self) -> u64 {
        self.revision
    }

    /// How many steps undo and redo can take.
    #[must_use]
    pub fn steps(&self) -> (usize, usize) {
        self.history.counts()
    }

    /// Whether a file's text differs from what is saved.
    #[must_use]
    pub fn unsaved(&self) -> bool {
        self.sources.unsaved()
    }

    /// Write every changed file. Answers the files written or removed. A file changed on disk as
    /// well since the session read it is not written over: it is a clash ([`Session::clashes`]),
    /// and the rest are written.
    ///
    /// # Errors
    /// A file that will not write, and why; or the files left unsaved for a clash.
    pub fn save(&mut self) -> Result<Vec<PathBuf>, String> {
        let changed: Vec<PathBuf> = self
            .sources
            .iter()
            .map(|(p, _)| p.to_path_buf())
            .filter(|p| self.sources.differs(p))
            .collect();
        for path in changed {
            let Ok(now) = read_now(&*self.store, &path) else {
                continue;
            };
            let stored = self.sources.stored(&*self.store, &path);
            if now == stored {
                continue;
            }
            if now == self.sources.text(&*self.store, &path) {
                self.sources.set_stored(&path, now);
            } else {
                let rel = self.rel(&path);
                self.clashes.insert(rel);
            }
        }
        let held: BTreeSet<PathBuf> = self.clashes.iter().map(|r| self.dir.join(r)).collect();
        let written = self
            .sources
            .save_where(&*self.store, |p| !held.contains(p))
            .map_err(|(p, e)| format!("{}: {e}", p.display()))?;
        if self.clashes.is_empty() {
            return Ok(written);
        }
        Err(format!(
            "saved {} files, but not {}: changed on disk as well; keep yours or take the disk's",
            written.len(),
            self.clashes.iter().cloned().collect::<Vec<_>>().join(", ")
        ))
    }

    /// The files changed both on disk and in the session, by path in the world's folder: each
    /// keeps the session's text, unsaved, until [`Session::keep_mine`] or [`Session::take_disk`].
    #[must_use]
    pub fn clashes(&self) -> &BTreeSet<String> {
        &self.clashes
    }

    /// Settle a clash for the session's text: the next save writes it over what the disk has.
    ///
    /// # Errors
    /// The file will not read.
    pub fn keep_mine(&mut self, rel: &str) -> Result<(), String> {
        let path = self.dir.join(rel);
        let now = read_now(&*self.store, &path).map_err(|e| format!("{rel}: {e}"))?;
        self.sources.set_stored(&path, now);
        self.clashes.remove(rel);
        Ok(())
    }

    /// Settle a clash for the disk's text: the session's change to the file is let go, and undo
    /// and redo with it when they would put it back.
    ///
    /// # Errors
    /// The file will not read.
    pub fn take_disk(&mut self, rel: &str) -> Result<(), String> {
        let path = self.dir.join(rel);
        let now = read_now(&*self.store, &path).map_err(|e| format!("{rel}: {e}"))?;
        self.sources.put(&*self.store, &path, now.clone());
        self.sources.set_stored(&path, now.clone());
        match now {
            Some(t) => {
                self.files.insert(rel.to_string(), t);
            }
            None => {
                self.files.remove(rel);
            }
        }
        self.clashes.remove(rel);
        if self.history.names(&path) {
            self.history = History::default();
        }
        self.refresh();
        Ok(())
    }

    /// Take the last change back. Answers whether there was one.
    pub fn undo(&mut self) -> bool {
        let Some(step) = self.history.take_undo() else {
            return false;
        };
        self.put_texts(&step.before);
        self.history.undone(step);
        self.refresh();
        true
    }

    /// Make the last change taken back again. Answers whether there was one.
    pub fn redo(&mut self) -> bool {
        let Some(step) = self.history.take_redo() else {
            return false;
        };
        self.put_texts(&step.after);
        self.history.push(step);
        self.refresh();
        true
    }

    fn rel(&self, path: &Path) -> String {
        path.strip_prefix(&self.dir)
            .unwrap_or(path)
            .to_string_lossy()
            .replace('\\', "/")
    }

    fn put_texts(&mut self, texts: &Texts) {
        for (path, text) in texts {
            self.sources.put(&*self.store, path, text.clone());
            let rel = self.rel(path);
            match text {
                Some(t) => {
                    self.files.insert(rel, t.clone());
                }
                None => {
                    self.files.remove(&rel);
                }
            }
        }
    }

    /// Make one change: new text (or no file) for each file named, as one step.
    fn commit(&mut self, changes: Vec<(String, Option<String>)>) {
        let mut step = Step::default();
        for (rel, text) in changes {
            let before = self.files.get(&rel).cloned();
            if before == text {
                continue;
            }
            let path = self.dir.join(&rel);
            let _ = self.sources.text(&*self.store, &path);
            step.before.insert(path.clone(), before);
            step.after.insert(path, text);
        }
        if step.after.is_empty() {
            return;
        }
        self.put_texts(&step.after);
        match &mut self.gathering {
            Some(g) => {
                for (path, text) in step.before {
                    g.before.entry(path).or_insert(text);
                }
                g.after.extend(step.after);
            }
            None => self.history.record(step),
        }
        self.refresh();
    }

    /// Changes from here to [`Session::end_step`] undo as one step.
    pub fn begin_step(&mut self) {
        self.gathering.get_or_insert_with(Step::default);
    }

    /// The changes since [`Session::begin_step`] become one step.
    pub fn end_step(&mut self) {
        if let Some(g) = self.gathering.take() {
            if !g.after.is_empty() {
                self.history.record(g);
            }
        }
    }

    /// Take in the world's files as the disk has them now (`now`, by path in the world's folder,
    /// as [`crate::world::load`] reads them): a file written, added or taken away by hand, or by
    /// another program, while the world is open. A file the session holds a change of its own to
    /// keeps the session's text; when the disk's changed as well, that is a clash, and neither is
    /// written over the other ([`Session::clashes`]). Undo and redo are let go when they would put
    /// back text of a file taken in.
    pub fn take_disk_changes(&mut self, now: &Files) -> DiskChanges {
        let mut found = DiskChanges::default();
        let rels: BTreeSet<String> = self.files.keys().chain(now.keys()).cloned().collect();
        for rel in rels {
            let path = self.dir.join(&rel);
            let disk = now.get(&rel).cloned();
            let held = self.files.get(&rel).cloned();
            if self.sources.differs(&path) {
                if disk == self.sources.stored(&*self.store, &path) {
                    continue;
                }
                if disk == held {
                    // The disk has come to the session's text: nothing is left to save.
                    self.sources.set_stored(&path, disk);
                    self.clashes.remove(&rel);
                } else if self.clashes.insert(rel.clone()) {
                    found.clashing.push(rel);
                }
                continue;
            }
            self.clashes.remove(&rel);
            if disk == held {
                continue;
            }
            self.sources.reread(&path, disk.clone());
            match disk {
                Some(t) => {
                    self.files.insert(rel.clone(), t);
                }
                None => {
                    self.files.remove(&rel);
                }
            }
            if self.history.names(&path) {
                self.history = History::default();
                found.history_dropped = true;
            }
            found.taken.push(rel);
        }
        if !found.taken.is_empty() {
            self.refresh();
        }
        found
    }

    /// Read, check and merge the world again.
    fn refresh(&mut self) {
        self.revision += 1;
        let (db, mut problems) = layer::read(&self.base, &self.files);
        let mut entries = Vec::new();
        let mut warnings = Vec::new();
        let mut taken: BTreeSet<String> = self.base_items.keys().cloned().collect();
        let mut removed = Vec::new();
        let mut keyed = None;
        if let Some(db) = db {
            keyed = Some(db.world.key.clone());
            self.world_packs = db.packs.iter().map(|p| p.name.clone()).collect();
            taken.extend(db.rows().filter_map(item_key));
            if problems.is_empty() {
                problems.extend(layer::check_world(&self.base, &db));
            }
            let merged = match layer::merge_over(&self.base, &db) {
                Ok(m) => Some(m),
                Err(p) => {
                    problems.extend(p);
                    None
                }
            };
            if let Some(m) = &merged {
                self.shop_ids.clone_from(&m.stores);
            }
            let rows: Vec<Located> = match &merged {
                Some(m) => {
                    warnings.clone_from(&m.warnings);
                    m.rows.clone()
                }
                // Unmerged, the base's rows and every pack's, so the world can still be seen.
                None => self
                    .base
                    .merged
                    .rows
                    .iter()
                    .chain(db.rows())
                    .cloned()
                    .collect(),
            };
            let standing: BTreeSet<String> = rows.iter().filter_map(item_key).collect();
            for (item, i) in &self.base_items {
                if !standing.contains(item) {
                    removed.push((item.clone(), self.base.merged.rows[*i].clone()));
                }
            }
            self.quests = rows
                .iter()
                .filter(|l| matches!(l.row, Row::Quest(_) | Row::Step(_)))
                .cloned()
                .collect();
            self.pets = rows
                .iter()
                .filter(|l| matches!(l.row, Row::Pet(_) | Row::PetLimit(_)))
                .cloned()
                .collect();
            self.shops = rows
                .iter()
                .filter(|l| matches!(l.row, Row::Keeper(_) | Row::Store(_)))
                .cloned()
                .collect();
            for l in rows {
                if !matches!(
                    l.row,
                    Row::Object(_) | Row::Camp(_) | Row::Place(_) | Row::Clearing(_)
                ) {
                    continue;
                }
                let Some(item) = item_key(&l) else { continue };
                let layer = if l.pack == self.target_name {
                    Layer::Target
                } else if self.world_packs.contains(&l.pack) {
                    Layer::Other
                } else {
                    Layer::Base
                };
                let was = (layer != Layer::Base)
                    .then(|| self.base_items.get(&item))
                    .flatten()
                    .map(|i| self.base.merged.rows[*i].clone());
                entries.push(Entry {
                    item,
                    row: l,
                    layer,
                    was,
                });
            }
        }
        removed.sort_by(|a, b| a.0.cmp(&b.0));
        problems.sort();
        problems.dedup();
        self.index = entries
            .iter()
            .enumerate()
            .map(|(i, e)| (e.item.clone(), i))
            .collect();
        self.clearings = entries
            .iter()
            .enumerate()
            .filter(|(_, e)| matches!(e.row.row, Row::Clearing(_)))
            .map(|(i, _)| i)
            .collect();
        if let Some(key) = keyed {
            self.key = key;
        }
        self.entries = entries;
        self.taken = taken;
        self.removed = removed;
        self.problems = problems;
        self.warnings = warnings;
    }

    /// The placed row whose table holds line `line` of `file` (by path in the world's folder, or
    /// in the base's): the row a problem there is about. `None` for a line of no placed row's (a
    /// quest's, a step's, a loot row's), or of none at all.
    #[must_use]
    pub fn row_at(&self, file: &str, line: usize) -> Option<&Entry> {
        if line == 0 {
            return None;
        }
        // Each row's table runs from its `[[kind]]` line to the next one's.
        let headers: Vec<usize> = match self.files.get(file) {
            Some(text) => text
                .lines()
                .enumerate()
                .filter(|(_, l)| l.trim_start().starts_with("[["))
                .map(|(i, _)| i + 1)
                .collect(),
            None => self
                .base
                .db
                .rows()
                .filter(|l| l.file == file)
                .map(|l| l.line)
                .collect(),
        };
        let header = headers.into_iter().filter(|h| *h <= line).max()?;
        self.entries
            .iter()
            .find(|e| e.row.file == file && e.row.line == header)
    }

    /// The world's key.
    #[must_use]
    pub fn key(&self) -> &str {
        &self.key
    }

    /// The world's clearings as they stand, each with the landblock it is written in.
    #[must_use]
    pub fn clearings(&self) -> Vec<(&Clearing, u16)> {
        self.clearings
            .iter()
            .filter_map(|i| {
                let e = self.entries.get(*i)?;
                match &e.row.row {
                    Row::Clearing(c) => Some((c, e.row.landblock?)),
                    _ => None,
                }
            })
            .collect()
    }

    /// The file a landblock's rows are written in, in the target.
    fn landblock_file(&self, landblock: u16) -> String {
        format!("{}/server/landblocks/{landblock:04X}.toml", self.target)
    }

    /// The file places are written in, in the target.
    fn places_file(&self) -> String {
        format!("{}/server/places.toml", self.target)
    }

    fn doc(&self, rel: &str) -> Result<DocumentMut, String> {
        match self.files.get(rel) {
            Some(t) => t
                .parse::<DocumentMut>()
                .map_err(|e| format!("{rel}: not TOML: {e}")),
            None => Ok(DocumentMut::new()),
        }
    }

    /// The first key `word-N` naming no item of the world or its base.
    fn free_key(&self, word: &str, item: impl Fn(&str) -> ItemKey) -> String {
        (1..)
            .map(|n| format!("{word}-{n}"))
            .find(|k| !self.taken.contains(&item(k).to_string()))
            .unwrap_or_else(|| word.to_string())
    }

    /// Place a new row. Answers its item.
    ///
    /// # Errors
    /// The target's file for it is not TOML.
    pub fn place(&mut self, new: &NewRow) -> Result<String, String> {
        self.place_in(new, None)
    }

    /// Place a new row in a cell of its landblock named in full (an interior cell, say; a row with
    /// none stands in the land cell under it). Answers its item.
    ///
    /// # Errors
    /// The target's file for it is not TOML.
    pub fn place_in(&mut self, new: &NewRow, cell: Option<u32>) -> Result<String, String> {
        let lb = new.landblock;
        let at = At {
            x: new.at[0],
            y: new.at[1],
            z: Some(new.at[2]),
        };
        let p = Prov::AUTHORED;
        if new.kind == NewKind::Clearing {
            let round = ClearingShape::Round {
                radius: NEW_CLEARING,
            };
            return self.place_clearing(lb, [new.at[0], new.at[1]], round);
        }
        let (kind, file, table, item) = match new.kind {
            NewKind::Person | NewKind::Static => {
                let key = self.free_key(new.kind.word(), |k| ItemKey::Object {
                    key: k.into(),
                    landblock: lb,
                });
                let o = Object {
                    key: key.clone(),
                    kind: if new.kind == NewKind::Person {
                        ObjectKind::Npc
                    } else {
                        ObjectKind::Static
                    },
                    id: None,
                    template: new.template,
                    cell,
                    at,
                    rotation: None,
                    heading: Some(new.heading.rem_euclid(360.0)),
                    scale: None,
                    name: None,
                    name_text: None,
                    to: None,
                    landings: Vec::new(),
                    scene: None,
                    locked: false,
                    lock: None,
                    route: None,
                    route_start: 0,
                    route_backward: false,
                    requires: None,
                    min_level: None,
                    hero: false,
                    kingdom: None,
                    recall: false,
                    summon: false,
                    event: None,
                    prov: p.clone(),
                };
                let item = ItemKey::Object {
                    key: key.clone(),
                    landblock: lb,
                };
                (
                    "object",
                    self.landblock_file(lb),
                    rowtoml::object(&o, None, &p),
                    item,
                )
            }
            NewKind::Camp => {
                let key = self.free_key("camp", |k| ItemKey::Camp {
                    key: k.into(),
                    landblock: lb,
                });
                let (radius, population, regen) = NEW_CAMP;
                // Indoors its creatures appear at its spots: the first is where it is put.
                let spots = cell
                    .filter(|c| c & 0xFFFF >= 0x100)
                    .map(|c| vec![(c, at)])
                    .unwrap_or_default();
                let c = Camp {
                    key: key.clone(),
                    cell,
                    at,
                    radius,
                    spots,
                    population,
                    regen,
                    spawns: vec![(new.template, 1)],
                    profile: None,
                    profile_name: None,
                    parent: None,
                    moves: yalain_content::MovementOverrides::default(),
                    route: None,
                    route_start: 0,
                    route_backward: false,
                    name: None,
                    event: None,
                    prov: p.clone(),
                };
                let item = ItemKey::Camp {
                    key: key.clone(),
                    landblock: lb,
                };
                (
                    "camp",
                    self.landblock_file(lb),
                    rowtoml::camp(&c, None, &p),
                    item,
                )
            }
            NewKind::Place => {
                let key = self.free_key("place", |k| ItemKey::Place { key: k.into() });
                let pl = Place {
                    key: key.clone(),
                    cell: cell.or_else(|| Some(outdoor_cell(lb, at.x, at.y))),
                    at,
                    rotation: None,
                    heading: Some(new.heading.rem_euclid(360.0)),
                    named_by: Vec::new(),
                    destination: None,
                    row: None,
                    holds: None,
                    prov: p.clone(),
                };
                let item = ItemKey::Place { key: key.clone() };
                ("place", self.places_file(), rowtoml::place(&pl, &p), item)
            }
            NewKind::Clearing => unreachable!("placed above"),
        };
        let mut doc = self.doc(&file)?;
        push_row(&mut doc, kind, table);
        self.commit(vec![(file, Some(doc.to_string()))]);
        Ok(item.to_string())
    }

    /// Keep a spot of a landblock free of what the land grows. Answers the new row's item.
    ///
    /// # Errors
    /// The target's file for it is not TOML.
    pub fn place_clearing(
        &mut self,
        landblock: u16,
        at: [f32; 2],
        shape: ClearingShape,
    ) -> Result<String, String> {
        let named = |k: &str| ItemKey::Clearing {
            key: k.into(),
            landblock,
        };
        let key = self.free_key("clearing", named);
        let item = named(&key);
        let (radius, size, heading) = shape_fields(shape);
        let table = rowtoml::clearing(
            &Clearing {
                key,
                at: At {
                    x: at[0],
                    y: at[1],
                    z: None,
                },
                heading,
                radius,
                size,
                prov: Prov::AUTHORED,
            },
            &Prov::AUTHORED,
        );
        let file = self.landblock_file(landblock);
        let mut doc = self.doc(&file)?;
        push_row(&mut doc, "clearing", table);
        self.commit(vec![(file, Some(doc.to_string()))]);
        Ok(item.to_string())
    }

    /// Give a clearing another shape, as one step.
    ///
    /// # Errors
    /// No such row, a row of another pack, or a file that is not TOML.
    pub fn shape_clearing(&mut self, item: &str, shape: ClearingShape) -> Result<String, String> {
        let (radius, size, heading) = shape_fields(shape);
        self.change(item, |t| {
            for field in ["radius", "size", "heading"] {
                t.remove(field);
            }
            if let Some(r) = radius {
                t.insert("radius", Item::Value(rowtoml::number(r)));
            }
            if let Some([x, y]) = size {
                let v = format!("[{}, {}]", rowtoml::number_text(x), rowtoml::number_text(y));
                if let Ok(v) = v.parse::<Value>() {
                    t.insert("size", Item::Value(v));
                }
            }
            if let Some(h) = heading {
                t.insert("heading", Item::Value(rowtoml::number(h)));
            }
        })
    }

    /// The row of `item` as a table to write in the target, with what to change in which files
    /// to put it there: for a row of the target, its own table where it stands; for a row of the
    /// base, an authored copy (its references qualified with the base's pack) in the target.
    fn editable(&self, item: &str) -> Result<(Entry, Table), String> {
        let e = self.entry(item).ok_or_else(|| not_found(item))?.clone();
        let table = match e.layer {
            Layer::Other => {
                return Err(format!(
                    "{item} is pack {}'s; this session edits pack {}",
                    e.row.pack, self.target_name
                ))
            }
            Layer::Target => {
                let doc = self.doc(&e.row.file)?;
                find_row(&doc, e.row.row.kind(), &key_of(&e.row.row))
                    .cloned()
                    .ok_or_else(|| format!("{item}: not found in {}", e.row.file))?
            }
            Layer::Base => {
                // The row as the base has it, where it came from and all: what an edit changes is
                // marked field by field when it is written back.
                let p = e.prov().cloned().unwrap_or(Prov::AUTHORED);
                let pack = &e.row.pack;
                match &e.row.row {
                    Row::Object(o) => rowtoml::object(
                        &yalain_world_db::rows::Object {
                            route: o.route.as_deref().map(|r| rowtoml::qualified(r, pack)),
                            ..o.clone()
                        },
                        o.to.as_deref()
                            .map(|t| rowtoml::qualified(t, pack))
                            .as_deref(),
                        &p,
                    ),
                    Row::Camp(c) => rowtoml::camp(
                        &yalain_world_db::rows::Camp {
                            route: c.route.as_deref().map(|r| rowtoml::qualified(r, pack)),
                            ..c.clone()
                        },
                        c.parent
                            .as_deref()
                            .map(|t| rowtoml::qualified(t, pack))
                            .as_deref(),
                        &p,
                    ),
                    Row::Place(pl) => rowtoml::place(pl, &p),
                    Row::Clearing(c) => rowtoml::clearing(c, &p),
                    _ => return Err(format!("{item}: not a placed row")),
                }
            }
        };
        Ok((e, table))
    }

    /// Write `table` (the row of entry `e`, changed) where it belongs in the target: over its
    /// own table when it is the target's, else as a new table of its landblock's file (or the
    /// places' file).
    fn write_back(&mut self, e: &Entry, mut table: Table) -> Result<(), String> {
        let before = self.editable(&e.item)?.1;
        mark_authored(&before, &mut table);
        let kind = e.row.row.kind();
        let file = match e.layer {
            Layer::Target => e.row.file.clone(),
            _ => match &e.row.row {
                Row::Place(_) => self.places_file(),
                _ => self.landblock_file(e.row.landblock.unwrap_or(0)),
            },
        };
        let mut doc = self.doc(&file)?;
        let key = key_of(&e.row.row);
        if !replace_row(&mut doc, kind, &key, table.clone()) {
            push_row(&mut doc, kind, table);
        }
        self.commit(vec![(file, Some(doc.to_string()))]);
        Ok(())
    }

    /// Change a row's fields with `change`. Answers its item.
    fn change(&mut self, item: &str, change: impl FnOnce(&mut Table)) -> Result<String, String> {
        let (e, mut table) = self.editable(item)?;
        change(&mut table);
        self.write_back(&e, table)?;
        Ok(item.to_string())
    }

    /// Turn a row to face `heading` degrees clockwise from north.
    ///
    /// # Errors
    /// No such row, a row of another pack, or a file that is not TOML.
    pub fn turn(&mut self, item: &str, heading: f32) -> Result<String, String> {
        self.change(item, |t| {
            t.remove("rotation");
            t.insert(
                "heading",
                Item::Value(rowtoml::number(heading.rem_euclid(360.0))),
            );
        })
    }

    /// Give a place this world added another key, and every row of this world that leads to it
    /// the new one, as one step. Answers the place's new item.
    ///
    /// # Errors
    /// No such place, a place of another pack, a key that is not one or is taken.
    pub fn rename_place(&mut self, item: &str, new: &str) -> Result<String, String> {
        let e = self.entry(item).ok_or_else(|| not_found(item))?.clone();
        let Row::Place(p) = &e.row.row else {
            return Err(format!("{item} is not a place"));
        };
        if e.layer != Layer::Target {
            return Err(format!(
                "{item} is not this world's own: only its own can be renamed"
            ));
        }
        if !yalain_world_db::rows::is_symbol(new) {
            return Err(format!("{new}: a key is letters, digits, - and _"));
        }
        let renamed = ItemKey::Place { key: new.into() }.to_string();
        if self.entry(&renamed).is_some() {
            return Err(format!("{new}: there is a place of that key"));
        }
        let old = p.key.clone();
        let leading: Vec<String> = self
            .entries()
            .iter()
            .filter(|l| l.layer == Layer::Target)
            .filter(|l| match &l.row.row {
                Row::Object(o) => o.to.as_deref() == Some(&old),
                _ => false,
            })
            .map(|l| l.item.clone())
            .collect();
        // A quest's steps are no entries of the session's, so they are found among the world's
        // own rows: each by its file and key.
        let steps: Vec<(String, String)> = layer::read(&self.base, &self.files)
            .0
            .map(|db| {
                db.rows()
                    .filter(|l| l.pack == self.target_name)
                    .filter_map(|l| match &l.row {
                        Row::Step(s) if s.to.as_deref() == Some(&old) => {
                            Some((l.file.clone(), s.key.clone()))
                        }
                        _ => None,
                    })
                    .collect()
            })
            .unwrap_or_default();
        self.begin_step();
        let done = self
            .change(item, |t| {
                t.insert("key", Item::Value(Value::from(new)));
            })
            .and_then(|_| {
                leading.iter().try_for_each(|l| {
                    self.change(l, |t| {
                        t.insert("to", Item::Value(Value::from(new)));
                    })
                    .map(|_| ())
                })
            })
            .and_then(|()| {
                steps.iter().try_for_each(|(file, key)| {
                    let mut doc = self.doc(file)?;
                    let step = doc
                        .get_mut("step")
                        .and_then(Item::as_array_of_tables_mut)
                        .and_then(|a| {
                            a.iter_mut()
                                .find(|t| t.get("key").and_then(Item::as_str) == Some(key))
                        })
                        .ok_or_else(|| format!("step {key}: not found in {file}"))?;
                    step.insert("to", Item::Value(Value::from(new)));
                    self.commit(vec![(file.clone(), Some(doc.to_string()))]);
                    Ok(())
                })
            });
        self.end_step();
        done.map(|()| renamed)
    }

    /// Set one field of a row to `value`, written as TOML (`0x47002224`, `5.0`, `"inn"`), or take
    /// it away with an empty `value`. A row's key names it and is not changed here. A change that
    /// leaves the row unread (a value of the wrong type, a needed field taken away) is refused,
    /// with what is wrong, and nothing changes.
    ///
    /// # Errors
    /// No such row, a row of another pack, the key, a field the row's kind lacks, a value that is
    /// not TOML, a change the row would not read after, or a file that is not TOML.
    pub fn set(&mut self, item: &str, field: &str, value: &str) -> Result<String, String> {
        if self
            .pets
            .iter()
            .any(|l| item_key(l).as_deref() == Some(item))
        {
            return self.set_pet(item, field, value);
        }
        if self
            .quests
            .iter()
            .any(|l| item_key(l).as_deref() == Some(item))
        {
            return self.set_quest(item, field, value);
        }
        if field == "key" {
            return Err("a row's key names it: place a new row to have another".into());
        }
        let kind = self
            .entry(item)
            .ok_or_else(|| not_found(item))?
            .row
            .row
            .kind();
        let fields = yalain_world_db::rows::FIELDS
            .iter()
            .find(|(k, _)| *k == kind)
            .map_or(&[][..], |(_, f)| *f);
        if !fields.contains(&field) {
            return Err(format!(
                "{field} is not a field of [[{kind}]]: one of {}",
                fields.join(", ")
            ));
        }
        let steps = self.history.len();
        let result = self.set_unchecked(item, field, value)?;
        if self.entry(&result).is_none() && self.history.len() > steps {
            let file = self
                .problems
                .iter()
                .filter(|p| p.message.starts_with(&format!("{field}:")))
                .map(ToString::to_string)
                .collect::<Vec<_>>()
                .join("\n");
            self.undo();
            self.history.clear_redo();
            return Err(if file.is_empty() {
                format!("{field} = {value} leaves {item} unread")
            } else {
                file
            });
        }
        Ok(result)
    }

    /// Give a camp these spots, the points its creatures appear at indoors: each one's cell and
    /// point in the camp's landblock. None takes the field away.
    ///
    /// # Errors
    /// As [`Session::set`]; a row that is no camp.
    pub fn set_spots(&mut self, item: &str, spots: &[(u32, At)]) -> Result<String, String> {
        let e = self.entry(item).ok_or_else(|| not_found(item))?;
        if !matches!(e.row.row, Row::Camp(_)) {
            return Err(format!("{item} is not a camp"));
        }
        let text = if spots.is_empty() {
            String::new()
        } else {
            rowtoml::spots(spots).to_string()
        };
        self.set(item, "spots", &text)
    }

    /// The world's `[[pet]]` and `[[pet_limit]]` rows as they stand.
    #[must_use]
    pub fn pets(&self) -> &[Located] {
        &self.pets
    }

    /// Set a field of a `[[pet]]` or `[[pet_limit]]`, by its item. The target's row is changed in
    /// the file that holds it; a row of the base is written into the target's `server/pets.toml`,
    /// which replaces it. A row of another of the world's packs is refused, naming the pack, as is
    /// a value that leaves the row unread; nothing changes.
    fn set_pet(&mut self, item: &str, field: &str, value: &str) -> Result<String, String> {
        let row = self
            .pets
            .iter()
            .find(|l| item_key(l).as_deref() == Some(item))
            .cloned()
            .ok_or_else(|| not_found(item))?;
        if self.pet_layer(&row) == Layer::Other {
            return Err(format!(
                "{item} is pack {}'s; this session edits pack {}",
                row.pack, self.target_name
            ));
        }
        let kind = row.row.kind();
        let fields = yalain_world_db::rows::FIELDS
            .iter()
            .find(|(k, _)| *k == kind)
            .map_or(&[][..], |(_, f)| *f);
        if !fields.contains(&field) {
            return Err(format!(
                "{field} is not a field of [[{kind}]]: one of {}",
                fields.join(", ")
            ));
        }
        // The row as it stands, where it came from and all: the field changed is marked a
        // person's when it is written.
        let (id_field, mut table) = match &row.row {
            Row::Pet(r) => ("effect", rowtoml::pet(r, &r.prov)),
            Row::PetLimit(r) => ("skill", rowtoml::pet_limit(r, &r.prov)),
            _ => return Err(not_found(item)),
        };
        let before = table.clone();
        if field == id_field {
            return Err(format!(
                "{id_field} names the row: write a new one to have another"
            ));
        }
        if value.trim().is_empty() {
            table.remove(field);
        } else {
            let v = value
                .trim()
                .parse::<Value>()
                .map_err(|e| format!("{field}: {value:?} is not a TOML value: {e}"))?;
            table.insert(field, Item::Value(v));
        }
        mark_authored(&before, &mut table);
        // The target's own row is changed in the file that holds it.
        let file = match self.layer_of(&row) {
            Layer::Target => row.file.clone(),
            _ => self.pets_file(),
        };
        let mut doc = self.doc(&file)?;
        put_row_where(&mut doc, kind, |t| is_row_of(t, &row.row), table);
        let steps = self.history.len();
        self.commit(vec![(file.clone(), Some(doc.to_string()))]);
        let why: Vec<String> = self
            .problems
            .iter()
            .filter(|p| p.file == file)
            .map(ToString::to_string)
            .collect();
        if !why.is_empty() && self.history.len() > steps {
            self.undo();
            self.history.clear_redo();
            return Err(why.join("\n"));
        }
        Ok(item.to_string())
    }

    /// Where a `[[pet]]` or `[[pet_limit]]` of [`Session::pets`] is written: the target's, another
    /// of the world's packs', or the base's.
    #[must_use]
    pub fn pet_layer(&self, l: &Located) -> Layer {
        self.layer_of(l)
    }

    /// Where a row is written: the target's, another of the world's packs', or the base's.
    fn layer_of(&self, l: &Located) -> Layer {
        if l.pack == self.target_name {
            Layer::Target
        } else if self.world_packs.contains(&l.pack) {
            Layer::Other
        } else {
            Layer::Base
        }
    }

    /// The base's row of a pet's item, when the world's row replaces one, or the base's own row.
    #[must_use]
    pub fn pet_was(&self, item: &str) -> Option<&Located> {
        self.base_items
            .get(item)
            .map(|i| &self.base.merged.rows[*i])
    }

    /// The file the target writes its kinds of pet in.
    fn pets_file(&self) -> String {
        format!("{}/server/pets.toml", self.target)
    }

    /// Add a kind of pet: what pet `effect` (or a contract's template) makes, `template`, as a
    /// person's row of the target. Answers its item.
    ///
    /// # Errors
    /// The world has a pet of that effect, or a file that is not TOML.
    pub fn add_pet(&mut self, effect: u32, template: u32) -> Result<String, String> {
        let item = ItemKey::Pet { effect }.to_string();
        self.add_pet_row(&item, "pet", |t| {
            t.insert("effect", Item::Value(rowtoml::hex(effect)));
            t.insert("template", Item::Value(rowtoml::hex(template)));
        })
    }

    /// Add what a summoning skill allows its user: as many as `most` of pets that share a bit of
    /// `classes`, as a person's row of the target. Answers its item.
    ///
    /// # Errors
    /// The world has a limit of that skill, or a file that is not TOML.
    pub fn add_pet_limit(&mut self, skill: u32, most: u32, classes: u32) -> Result<String, String> {
        let item = ItemKey::PetLimit { skill }.to_string();
        self.add_pet_row(&item, "pet_limit", |t| {
            t.insert("skill", Item::Value(Value::from(i64::from(skill))));
            let mut limit = InlineTable::new();
            limit.insert("most", Value::from(i64::from(most)));
            limit.insert("classes", rowtoml::hex(classes));
            let mut limits = toml_edit::Array::new();
            limits.push(Value::InlineTable(limit));
            t.insert("limits", Item::Value(Value::Array(limits)));
        })
    }

    fn add_pet_row(
        &mut self,
        item: &str,
        kind: &str,
        fill: impl FnOnce(&mut Table),
    ) -> Result<String, String> {
        if self
            .pets
            .iter()
            .any(|l| item_key(l).as_deref() == Some(item))
        {
            return Err(format!("{item}: the world has one already"));
        }
        let mut table = Table::new();
        fill(&mut table);
        table.insert("prov", Item::Value(rowtoml::prov(&Prov::AUTHORED)));
        let file = self.pets_file();
        let mut doc = self.doc(&file)?;
        // A pet the world took away comes back as this row.
        take_remove(&mut doc, item);
        push_row(&mut doc, kind, table);
        let steps = self.history.len();
        self.commit(vec![(file.clone(), Some(doc.to_string()))]);
        let why: Vec<String> = self
            .problems
            .iter()
            .filter(|p| p.file == file)
            .map(ToString::to_string)
            .collect();
        if !why.is_empty() && self.history.len() > steps {
            self.undo();
            self.history.clear_redo();
            return Err(why.join("\n"));
        }
        Ok(item.to_string())
    }

    /// The world's `[[quest]]` and `[[step]]` rows as they stand.
    #[must_use]
    pub fn quests(&self) -> &[Located] {
        &self.quests
    }

    /// Where a `[[quest]]` or `[[step]]` of [`Session::quests`] is written: the target's, another
    /// of the world's packs', or the base's.
    #[must_use]
    pub fn quest_layer(&self, l: &Located) -> Layer {
        self.layer_of(l)
    }

    /// The base's row of a quest's or a step's item, when the world's row replaces one, or the
    /// base's own row.
    #[must_use]
    pub fn quest_was(&self, item: &str) -> Option<&Located> {
        self.base_items
            .get(item)
            .map(|i| &self.base.merged.rows[*i])
    }

    /// Set a field of a `[[quest]]` or `[[step]]`, by its item. The row is changed where the
    /// target writes it; a row of the base is written into the target (in
    /// `server/quests/QUEST.toml`, its references named with the base's pack), which replaces it.
    /// A value that leaves the row unread is refused and nothing changes.
    fn set_quest(&mut self, item: &str, field: &str, value: &str) -> Result<String, String> {
        let row = self
            .quests
            .iter()
            .find(|l| item_key(l).as_deref() == Some(item))
            .cloned()
            .ok_or_else(|| not_found(item))?;
        let layer = self.quest_layer(&row);
        if layer == Layer::Other {
            return Err(format!(
                "{item} is pack {}'s; this session edits pack {}",
                row.pack, self.target_name
            ));
        }
        let kind = row.row.kind();
        let fields = yalain_world_db::rows::FIELDS
            .iter()
            .find(|(k, _)| *k == kind)
            .map_or(&[][..], |(_, f)| *f);
        if !fields.contains(&field) {
            return Err(format!(
                "{field} is not a field of [[{kind}]]: one of {}",
                fields.join(", ")
            ));
        }
        // The row as it stands, where it came from and all: the field changed is marked a
        // person's when it is written.
        let (named, quest, mut table) = match &row.row {
            Row::Quest(q) => (&["id"][..], q.id, rowtoml::quest(q, &q.prov)),
            Row::Step(s) if layer == Layer::Base => (
                &["key", "quest"][..],
                s.quest,
                rowtoml::step(&rowtoml::qualified_step(s, &row.pack), &s.prov),
            ),
            Row::Step(s) => (&["key", "quest"][..], s.quest, rowtoml::step(s, &s.prov)),
            _ => return Err(not_found(item)),
        };
        if named.contains(&field) {
            return Err(format!(
                "{field} names the row: write a new one to have another"
            ));
        }
        let before = table.clone();
        if value.trim().is_empty() {
            table.remove(field);
        } else {
            let v = value
                .trim()
                .parse::<Value>()
                .map_err(|e| format!("{field}: {value:?} is not a TOML value: {e}"))?;
            table.insert(field, Item::Value(v));
        }
        mark_authored(&before, &mut table);
        let file = match layer {
            Layer::Target => row.file.clone(),
            _ => format!("{}/server/quests/{quest:08X}.toml", self.target),
        };
        let mut doc = self.doc(&file)?;
        put_row_where(&mut doc, kind, |t| is_row_of(t, &row.row), table);
        let steps = self.history.len();
        self.commit(vec![(file.clone(), Some(doc.to_string()))]);
        let why: Vec<String> = self
            .problems
            .iter()
            .filter(|p| p.file == file)
            .map(ToString::to_string)
            .collect();
        if !why.is_empty() && self.history.len() > steps {
            self.undo();
            self.history.clear_redo();
            return Err(why.join("\n"));
        }
        Ok(item.to_string())
    }

    /// The `[[keeper]]` row that makes `template` a storekeeper, when there is one.
    #[must_use]
    pub fn keeper(&self, template: u32) -> Option<&Keeper> {
        self.shops.iter().find_map(|l| match &l.row {
            Row::Keeper(k) if k.template == template => Some(k),
            _ => None,
        })
    }

    /// The `[[store]]` of the key, when the world has one.
    #[must_use]
    pub fn store(&self, key: &str) -> Option<&Store> {
        self.shops.iter().find_map(|l| match &l.row {
            Row::Store(s) if s.key == key => Some(s),
            _ => None,
        })
    }

    /// The title of the shop the keeper of `template` opens, when it opens one of the world's own.
    #[must_use]
    pub fn shop_title(&self, template: u32) -> Option<&str> {
        let key = self.keeper(template)?.shop.as_deref()?;
        Some(self.store(key)?.name_text.as_str())
    }

    /// Give the shop the keeper of `template` opens the title `title`, as one step: the shop it
    /// opens has its title changed, and a keeper that opens none gets a shop of its own, a
    /// `[[store]]` of `store` (the store it opens: its row's, else `store` as given) with its id
    /// kept in the world's lockfile. An empty title takes the shop away, and the window shows the
    /// store's own name again. The rows are the target's: a keeper or shop of another pack or the
    /// base is written into the target, which replaces it. Answers the keeper's item.
    ///
    /// # Errors
    /// No `[[keeper]]` of the template, no store to copy, a title too long, or a file that is not
    /// TOML.
    pub fn set_shop_title(
        &mut self,
        template: u32,
        title: &str,
        store: Option<u32>,
    ) -> Result<String, String> {
        let title = title.trim();
        let k = self
            .keeper(template)
            .cloned()
            .ok_or_else(|| format!("template {template:08X} keeps no store"))?;
        let item = ItemKey::Keeper { template }.to_string();
        if title.chars().count() > yalain_world_db::rows::TEXT_LIMIT {
            return Err(format!(
                "a shop's title is at most {} characters",
                yalain_world_db::rows::TEXT_LIMIT
            ));
        }
        let file = format!("{}/server/stores.toml", self.target);
        // Each row is changed where the target writes it, else written into the stores file.
        let mut docs: BTreeMap<String, DocumentMut> = BTreeMap::new();
        let open = |s: &Self, rel: &str, docs: &mut BTreeMap<String, DocumentMut>| {
            if !docs.contains_key(rel) {
                docs.insert(rel.to_owned(), s.doc(rel)?);
            }
            Ok::<(), String>(())
        };
        let mut lock = None;
        let mut keeper = k.clone();
        match (&k.shop, title.is_empty()) {
            (None, true) => return Ok(item),
            (Some(key), true) => {
                keeper.shop = None;
                // The target's own shop goes with its last keeper.
                let named = self.shops.iter().any(|l| {
                    matches!(&l.row, Row::Keeper(o) if o.template != template && o.shop.as_ref() == Some(key))
                });
                let ours = self
                    .shop_row(&ItemKey::Store { key: key.clone() }.to_string())
                    .filter(|l| l.pack == self.target_name)
                    .map(|l| l.file.clone());
                if let (false, Some(rel)) = (named, ours) {
                    open(self, &rel, &mut docs)?;
                    remove_row(docs.get_mut(&rel).expect("opened"), "store", key);
                }
            }
            (Some(key), false) => {
                let s = self
                    .store(key)
                    .cloned()
                    .ok_or_else(|| format!("shop: no [[store]] {key}"))?;
                let l = self.shop_row(&ItemKey::Store { key: key.clone() }.to_string());
                let rel = l
                    .filter(|l| l.pack == self.target_name)
                    .map_or_else(|| file.clone(), |l| l.file.clone());
                open(self, &rel, &mut docs)?;
                let mut table = rowtoml::store(&s, &s.prov);
                let before = table.clone();
                table.insert("name_text", Item::Value(Value::from(title)));
                mark_authored(&before, &mut table);
                let doc = docs.get_mut(&rel).expect("opened");
                if !replace_row(doc, "store", key, table.clone()) {
                    push_row(doc, "store", table);
                }
            }
            (None, false) => {
                let from = k
                    .store
                    .or(store)
                    .ok_or_else(|| format!("template {template:08X} names no store to copy"))?;
                let key = self.free_key("shop", |k| ItemKey::Store { key: k.to_owned() });
                let mut t = Table::new();
                t.insert("key", Item::Value(Value::from(key.as_str())));
                t.insert("from", Item::Value(rowtoml::hex(from)));
                t.insert("name_text", Item::Value(Value::from(title)));
                t.insert("prov", Item::Value(rowtoml::prov(&Prov::AUTHORED)));
                open(self, &file, &mut docs)?;
                let doc = docs.get_mut(&file).expect("opened");
                take_remove(doc, &ItemKey::Store { key: key.clone() }.to_string());
                push_row(doc, "store", t);
                // Its copy's id, kept from now on.
                let mut ids = self.lock()?;
                if ids.get(auberean_pack::Kind::Store, &key).is_none() {
                    let held: BTreeSet<u32> = self.shop_ids.values().copied().collect();
                    let id = yalain_world_db::compile::next_shop_id(&|id| held.contains(&id))
                        .ok_or("no saved state is left for the shop's copy")?;
                    ids.insert(auberean_pack::Kind::Store, &key, id);
                    lock = Some(ids.render());
                }
                keeper.shop = Some(key);
            }
        }
        if keeper != k {
            let l = self.shop_row(&item);
            let rel = l
                .filter(|l| l.pack == self.target_name)
                .map_or_else(|| file.clone(), |l| l.file.clone());
            open(self, &rel, &mut docs)?;
            let before = rowtoml::keeper(&k, &k.prov);
            let mut table = rowtoml::keeper(&keeper, &k.prov);
            mark_authored(&before, &mut table);
            let doc = docs.get_mut(&rel).expect("opened");
            let template = i64::from(template);
            put_row_where(
                doc,
                "keeper",
                |t| t.get("template").and_then(Item::as_integer) == Some(template),
                table,
            );
        }
        let mut changes: Vec<(String, Option<String>)> = docs
            .iter()
            .map(|(rel, doc)| (rel.clone(), text_of(doc)))
            .collect();
        if let Some(text) = lock {
            changes.push(("world.lock".into(), Some(text)));
        }
        let files: BTreeSet<String> = changes.iter().map(|(f, _)| f.clone()).collect();
        let steps = self.history.len();
        self.commit(changes);
        let why: Vec<String> = self
            .problems
            .iter()
            .filter(|p| files.contains(&p.file))
            .map(ToString::to_string)
            .collect();
        if !why.is_empty() && self.history.len() > steps {
            self.undo();
            self.history.clear_redo();
            return Err(why.join("\n"));
        }
        Ok(item)
    }

    /// The world's shops, numbered as a compile numbers them; none when they do not compile (the
    /// world's build says why).
    #[must_use]
    pub fn shops(
        &self,
        install: &dyn yalain_world_db::compile::Install,
    ) -> Vec<yalain_world_db::compile::Shop> {
        let merged = yalain_world_db::merge::Merged {
            rows: self.shops.clone(),
            stores: self.shop_ids.clone(),
            ..Default::default()
        };
        yalain_world_db::compile::shops_of(&merged, install).unwrap_or_default()
    }

    /// A `[[keeper]]` or `[[store]]` row of the world, by its item.
    fn shop_row(&self, item: &str) -> Option<&Located> {
        self.shops
            .iter()
            .find(|l| item_key(l).as_deref() == Some(item))
    }

    /// The world's lockfile, as it stands.
    fn lock(&self) -> Result<dereth_pack::Lock<auberean_pack::Ac2>, String> {
        match self.files.get("world.lock") {
            Some(text) => {
                dereth_pack::Lock::parse(Path::new("world.lock"), text).map_err(|e| e.to_string())
            }
            None => Ok(dereth_pack::Lock::default()),
        }
    }

    /// Take a kind of pet or a skill's limit away: the target's own row is deleted, and the
    /// base's, or the one the target's replaced, is removed by item.
    ///
    /// # Errors
    /// No such row, a row of another pack, or a file that is not TOML.
    pub fn remove_pet(&mut self, item: &str) -> Result<(), String> {
        let row = self
            .pets
            .iter()
            .find(|l| item_key(l).as_deref() == Some(item))
            .cloned()
            .ok_or_else(|| not_found(item))?;
        let layer = self.pet_layer(&row);
        if layer == Layer::Other {
            return Err(format!(
                "{item} is pack {}'s; this session edits pack {}",
                row.pack, self.target_name
            ));
        }
        let file = match layer {
            Layer::Target => row.file.clone(),
            _ => self.pets_file(),
        };
        let mut doc = self.doc(&file)?;
        if layer == Layer::Target {
            remove_listed_row(&mut doc, &row.row);
        }
        if self.base_items.contains_key(item) {
            push_remove(&mut doc, item);
        }
        self.commit(vec![(file, text_of(&doc))]);
        Ok(())
    }

    fn set_unchecked(&mut self, item: &str, field: &str, value: &str) -> Result<String, String> {
        let v = if value.trim().is_empty() {
            None
        } else {
            Some(
                value
                    .trim()
                    .parse::<Value>()
                    .map_err(|e| format!("{field}: {value:?} is not a TOML value: {e}"))?,
            )
        };
        self.change(item, |t| match v {
            Some(v) => {
                t.insert(field, Item::Value(v));
            }
            None => {
                t.remove(field);
            }
        })
    }

    /// Move a row to `at` in `landblock`. Answers its item, which names the new landblock when it
    /// moved into another.
    ///
    /// # Errors
    /// No such row, a row of another pack, or a file that is not TOML.
    pub fn move_to(&mut self, item: &str, landblock: u16, at: [f32; 3]) -> Result<String, String> {
        self.move_into(item, landblock, at, None)
    }

    /// Move a row to `at` in `landblock`, in a cell named in full: indoors and out, or from room to
    /// room. With none, a land cell follows the point and an interior cell is kept. Answers its
    /// item, which names the new landblock when it moved into another.
    ///
    /// # Errors
    /// No such row, a row of another pack, or a file that is not TOML.
    pub fn move_into(
        &mut self,
        item: &str,
        landblock: u16,
        at: [f32; 3],
        cell: Option<u32>,
    ) -> Result<String, String> {
        let (e, mut table) = self.editable(item)?;
        let point = placed_point(&e.row.row, at);
        table.insert("at", Item::Value(rowtoml::point(point)));
        // A camp's spots move with it, as far and the same way.
        if let Row::Camp(c) = &e.row.row {
            let old_cell = c.cell;
            move_spots(
                &mut table,
                [
                    at[0] - c.at.x,
                    at[1] - c.at.y,
                    at[2] - c.at.z.unwrap_or(at[2]),
                ],
                landblock,
                old_cell.zip(cell),
            );
        }
        // A land cell follows the point; an interior cell is kept.
        let outdoor = |t: &Table| {
            t.get("cell")
                .and_then(Item::as_integer)
                .is_none_or(|c| c & 0xFFFF < 0x100)
        };
        let is_place = matches!(e.row.row, Row::Place(_));
        if let Some(cell) = cell {
            table.insert("cell", Item::Value(rowtoml::hex(cell)));
        } else if outdoor(&table) && (is_place || table.contains_key("cell")) {
            table.insert(
                "cell",
                Item::Value(rowtoml::hex(outdoor_cell(landblock, at[0], at[1]))),
            );
        }
        let from = e.row.landblock.unwrap_or(0);
        if is_place || landblock == from {
            self.write_back(&e, table)?;
            return Ok(item.to_string());
        }
        // Into another landblock: out of the old one's file, into the new one's.
        let kind = e.row.row.kind();
        let mut key = key_of(&e.row.row);
        let named = |k: &str| match kind {
            "camp" => ItemKey::Camp {
                key: k.into(),
                landblock,
            },
            "clearing" => ItemKey::Clearing {
                key: k.into(),
                landblock,
            },
            _ => ItemKey::Object {
                key: k.into(),
                landblock,
            },
        };
        if self.taken.contains(&named(&key).to_string()) {
            key = self.free_key(word_of(&e.row.row), named);
            table.insert("key", Item::Value(Value::from(key.as_str())));
        }
        let old = self.landblock_file(from);
        let new = self.landblock_file(landblock);
        let mut old_doc = self.doc(&old)?;
        if e.layer == Layer::Target {
            remove_row(&mut old_doc, kind, &key_of(&e.row.row));
        }
        // What the base has there stays away.
        if e.layer == Layer::Base || e.was.is_some() {
            push_remove(&mut old_doc, item);
        }
        let before = self.editable(item)?.1;
        mark_authored(&before, &mut table);
        let mut new_doc = self.doc(&new)?;
        push_row(&mut new_doc, kind, table);
        // What names it by its key and landblock names it as it is now, in this world's own rows.
        let mut docs = BTreeMap::from([(old, old_doc), (new, new_doc)]);
        let renamed =
            |r: &str| moved_reference(r, &e.row.pack, &key_of(&e.row.row), from, &key, landblock);
        for (file, row_kind, row_key, field) in self.references(kind) {
            if !docs.contains_key(&file) {
                docs.insert(file.clone(), self.doc(&file)?);
            }
            if let Some(doc) = docs.get_mut(&file) {
                rename_reference(doc, row_kind, &row_key, field, &renamed);
            }
        }
        self.commit(docs.into_iter().map(|(f, d)| (f, text_of(&d))).collect());
        Ok(named(&key).to_string())
    }

    /// This world's own rows that may name a row of `kind` by its key: each one's file, kind, key,
    /// and the field (in a step's trigger, `camp`) that does.
    fn references(&self, kind: &str) -> Vec<(String, &'static str, String, &'static str)> {
        let Some(db) = layer::read(&self.base, &self.files).0 else {
            return Vec::new();
        };
        db.rows()
            .filter(|l| l.pack == self.target_name)
            .filter_map(|l| {
                let file = l.file.clone();
                match (&l.row, kind) {
                    (Row::Step(s), "camp") if matches!(s.trigger, Trigger::KillIn(..)) => {
                        Some((file, "step", s.key.clone(), "trigger.camp"))
                    }
                    (Row::DeathTreasure(d), "camp") if d.camp.is_some() => {
                        Some((file, "death_treasure", d.key.clone(), "camp"))
                    }
                    (Row::Talk(t), "object") if t.object.is_some() => {
                        Some((file, "talk", t.key.clone(), "object"))
                    }
                    _ => None,
                }
            })
            .collect()
    }

    /// Copy a row to `at` in `landblock`, with a key of its own and all else as it is. Answers the
    /// copy's item. The copy is always a new row of the target, whichever pack the row is from; an
    /// object's world-wide id stays with the row it was given to.
    ///
    /// # Errors
    /// No such row, or a file that is not TOML.
    pub fn duplicate(
        &mut self,
        item: &str,
        landblock: u16,
        at: [f32; 3],
    ) -> Result<String, String> {
        self.copy_row(item, landblock, at, CopyCell::Follows)
    }

    /// Copy a row to `at` in `landblock`, among the rooms in `room`'s, or out of any room when
    /// there is none. Otherwise as [`Self::duplicate`].
    ///
    /// # Errors
    /// No such row, or a file that is not TOML.
    pub fn copy_to(
        &mut self,
        item: &str,
        landblock: u16,
        at: [f32; 3],
        room: Option<u32>,
    ) -> Result<String, String> {
        let cell = room.map_or(CopyCell::Land, CopyCell::Room);
        self.copy_row(item, landblock, at, cell)
    }

    fn copy_row(
        &mut self,
        item: &str,
        landblock: u16,
        at: [f32; 3],
        cell: CopyCell,
    ) -> Result<String, String> {
        let e = self.entry(item).ok_or_else(|| not_found(item))?.clone();
        // Another pack's row is read, and only copied.
        let mut table = if e.layer == Layer::Other {
            let doc = self.doc(&e.row.file)?;
            find_row(&doc, e.row.row.kind(), &key_of(&e.row.row))
                .cloned()
                .ok_or_else(|| format!("{item}: not found in {}", e.row.file))?
        } else {
            self.editable(item)?.1
        };
        let word = word_of(&e.row.row);
        let (key, new) = match e.row.row {
            Row::Camp(_) => {
                let named = |k: &str| ItemKey::Camp {
                    key: k.into(),
                    landblock,
                };
                let key = self.free_key(word, named);
                let i = named(&key);
                (key, i)
            }
            Row::Place(_) => {
                let named = |k: &str| ItemKey::Place { key: k.into() };
                let key = self.free_key(word, named);
                let i = named(&key);
                (key, i)
            }
            Row::Clearing(_) => {
                let named = |k: &str| ItemKey::Clearing {
                    key: k.into(),
                    landblock,
                };
                let key = self.free_key(word, named);
                let i = named(&key);
                (key, i)
            }
            _ => {
                let named = |k: &str| ItemKey::Object {
                    key: k.into(),
                    landblock,
                };
                let key = self.free_key(word, named);
                let i = named(&key);
                (key, i)
            }
        };
        table.insert("key", Item::Value(Value::from(key.as_str())));
        table.remove("id");
        table.insert(
            "at",
            Item::Value(rowtoml::point(placed_point(&e.row.row, at))),
        );
        // A land cell follows the point; an interior cell is kept unless the copy goes elsewhere.
        let interior = table
            .get("cell")
            .and_then(Item::as_integer)
            .is_some_and(|c| c & 0xFFFF >= 0x100);
        let is_place = matches!(e.row.row, Row::Place(_));
        if let CopyCell::Room(room) = cell {
            table.insert("cell", Item::Value(rowtoml::hex(room)));
        } else if (cell == CopyCell::Land || !interior) && (is_place || table.contains_key("cell"))
        {
            table.insert(
                "cell",
                Item::Value(rowtoml::hex(outdoor_cell(landblock, at[0], at[1]))),
            );
        }
        let file = if is_place {
            self.places_file()
        } else {
            self.landblock_file(landblock)
        };
        let mut doc = self.doc(&file)?;
        push_row(&mut doc, e.row.row.kind(), table);
        self.commit(vec![(file, Some(doc.to_string()))]);
        Ok(new.to_string())
    }

    /// Take a row away: the target's own is deleted, the base's is removed by item.
    ///
    /// # Errors
    /// No such row, a row of another pack, or a file that is not TOML.
    pub fn delete(&mut self, item: &str) -> Result<(), String> {
        let e = self.entry(item).ok_or_else(|| not_found(item))?.clone();
        if e.layer == Layer::Other {
            return Err(format!(
                "{item} is pack {}'s; this session edits pack {}",
                e.row.pack, self.target_name
            ));
        }
        let file = match (&e.layer, &e.row.row) {
            (Layer::Target, _) => e.row.file.clone(),
            (_, Row::Place(_)) => self.places_file(),
            _ => self.landblock_file(e.row.landblock.unwrap_or(0)),
        };
        let mut doc = self.doc(&file)?;
        if e.layer == Layer::Target {
            remove_row(&mut doc, e.row.row.kind(), &key_of(&e.row.row));
        }
        if e.layer == Layer::Base || e.was.is_some() {
            push_remove(&mut doc, item);
        }
        self.commit(vec![(file, text_of(&doc))]);
        Ok(())
    }

    /// Put a base row back as the base has it: the target's row of its item and its removals
    /// go. A placed row's item, a kind of pet's, a quest's or a step's.
    ///
    /// # Errors
    /// The base has no such row, or a file that is not TOML.
    pub fn put_back(&mut self, item: &str) -> Result<(), String> {
        if !self.base_items.contains_key(item) {
            return Err(format!("the base has no row {item} to put back"));
        }
        let prefix = format!("{}/", self.target);
        let parsed = ItemKey::parse(&item.split_whitespace().collect::<Vec<_>>());
        // The target's own row of a kind of pet, a quest or a step, by its file.
        let listed = self
            .pets
            .iter()
            .chain(&self.quests)
            .find(|l| item_key(l).as_deref() == Some(item) && self.layer_of(l) == Layer::Target)
            .map(|l| (l.file.clone(), l.row.clone()));
        let (kind, key) = match &parsed {
            Some(ItemKey::Object { key, .. }) => ("object", key.clone()),
            Some(ItemKey::Camp { key, .. }) => ("camp", key.clone()),
            Some(ItemKey::Place { key }) => ("place", key.clone()),
            Some(ItemKey::Clearing { key, .. }) => ("clearing", key.clone()),
            Some(ItemKey::Pet { .. }) => ("pet", String::new()),
            Some(ItemKey::PetLimit { .. }) => ("pet_limit", String::new()),
            Some(ItemKey::Quest { .. }) => ("quest", String::new()),
            Some(ItemKey::Step { .. }) => ("step", String::new()),
            _ => {
                return Err(format!(
                    "{item}: not a placed row, a kind of pet, a quest or a step"
                ))
            }
        };
        let own = match &listed {
            Some((file, _)) => Some(file.clone()),
            None => self
                .entry(item)
                .filter(|e| e.layer == Layer::Target)
                .map(|e| e.row.file.clone()),
        };
        let mut changes = Vec::new();
        let files: Vec<String> = self
            .files
            .keys()
            .filter(|f| f.starts_with(&prefix) && f.ends_with(".toml") && !f.ends_with("pack.toml"))
            .cloned()
            .collect();
        for f in files {
            let mut doc = self.doc(&f)?;
            let mut changed = take_remove(&mut doc, item);
            if own.as_deref() == Some(f.as_str()) {
                changed |= match &listed {
                    Some((_, row)) => remove_listed_row(&mut doc, row),
                    None => remove_row(&mut doc, kind, &key),
                };
            }
            if changed {
                changes.push((f, text_of(&doc)));
            }
        }
        self.commit(changes);
        Ok(())
    }
}

/// What the store has at `path` now: `None` for no file.
fn read_now(store: &dyn SourceStore, path: &Path) -> std::io::Result<Option<String>> {
    match store.read_to_string(path) {
        Ok(t) => Ok(Some(t)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

/// A reference to a row (`key`, `key@XXYY`, `pack:key[@XXYY]`) as it is to name the row of `pack`
/// moved from `old` in landblock `from` to `new` in landblock `to`; `None` when it names another
/// row, or still names this one as it is (no landblock, and the key kept).
fn moved_reference(
    r: &str,
    pack: &str,
    old: &str,
    from: u16,
    new: &str,
    to: u16,
) -> Option<String> {
    let (prefix, rest) = match r.split_once(':') {
        Some((p, rest)) => (Some(p), rest),
        None => (None, r),
    };
    if prefix.is_some_and(|p| p != pack) {
        return None;
    }
    let (key, lb) = match rest.split_once('@') {
        Some((k, l)) => (k, Some(u16::from_str_radix(l, 16).ok()?)),
        None => (rest, None),
    };
    if key != old || lb.is_some_and(|l| l != from) || (lb.is_none() && new == old) {
        return None;
    }
    let prefix = prefix.map(|p| format!("{p}:")).unwrap_or_default();
    Some(format!("{prefix}{new}@{to:04X}"))
}

/// Rewrite the reference in `field` (`trigger.camp` for a step's) of the `[[kind]]` row whose key is
/// `key`, as `renamed` has it.
fn rename_reference(
    doc: &mut DocumentMut,
    kind: &str,
    key: &str,
    field: &str,
    renamed: &dyn Fn(&str) -> Option<String>,
) {
    let Some(row) = doc
        .get_mut(kind)
        .and_then(Item::as_array_of_tables_mut)
        .and_then(|a| {
            a.iter_mut()
                .find(|t| t.get("key").and_then(Item::as_str) == Some(key))
        })
    else {
        return;
    };
    match field.split_once('.') {
        Some((table, inner)) => {
            let Some(t) = row.get_mut(table).and_then(Item::as_inline_table_mut) else {
                return;
            };
            if let Some(new) = t.get(inner).and_then(Value::as_str).and_then(renamed) {
                t.insert(inner, Value::from(new));
            }
        }
        None => {
            if let Some(new) = row.get(field).and_then(Item::as_str).and_then(renamed) {
                row.insert(field, Item::Value(Value::from(new)));
            }
        }
    }
}

/// Mark each field `after` changes from `before` as a person's, in its `prov.fields`, when the row
/// came from anywhere else: the rest of the row keeps where it came from, its evidence and how
/// sure that is.
fn mark_authored(before: &Table, after: &mut Table) {
    let authored = |t: &Table| {
        t.get("prov")
            .and_then(Item::as_inline_table)
            .and_then(|p| p.get("from"))
            .and_then(Value::as_str)
            .is_none_or(|f| f == "authored")
    };
    if authored(after) {
        return;
    }
    let text = |t: &Table, k: &str| t.get(k).map(|v| v.to_string().trim().to_owned());
    let changed: Vec<String> = after
        .iter()
        .map(|(k, _)| k.to_owned())
        .filter(|k| k != "prov" && k != "key" && text(before, k) != text(after, k))
        .collect();
    if changed.is_empty() {
        return;
    }
    let Some(prov) = after.get_mut("prov").and_then(Item::as_inline_table_mut) else {
        return;
    };
    if !matches!(prov.get("fields"), Some(Value::InlineTable(_))) {
        prov.insert("fields", Value::InlineTable(InlineTable::new()));
    }
    if let Some(Value::InlineTable(fields)) = prov.get_mut("fields") {
        for k in changed {
            let mut by = InlineTable::new();
            by.insert("from", Value::from("authored"));
            fields.insert(&k, Value::InlineTable(by));
        }
    }
}

/// Move a camp's spots by `by`, in `landblock`: a land cell follows its spot's point, and a room's
/// cell follows the camp's when it moves from one room (`rooms.0`) to another (`rooms.1`).
fn move_spots(table: &mut Table, by: [f32; 3], landblock: u16, rooms: Option<(u32, u32)>) {
    let Some(spots) = table.get_mut("spots").and_then(Item::as_array_mut) else {
        return;
    };
    // A spot's coordinate is a row's f32, written as a TOML number.
    #[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)]
    let number = |v: &Value| {
        v.as_float()
            .or_else(|| v.as_integer().map(|i| i as f64))
            .map(|f| f as f32)
    };
    for spot in spots.iter_mut() {
        let Some(spot) = spot.as_inline_table_mut() else {
            continue;
        };
        let Some(at) = spot.get("at").and_then(Value::as_array) else {
            continue;
        };
        let (Some(x), Some(y)) = (at.get(0).and_then(number), at.get(1).and_then(number)) else {
            continue;
        };
        let moved = At {
            x: x + by[0],
            y: y + by[1],
            z: at.get(2).and_then(number).map(|z| z + by[2]),
        };
        spot.insert("at", rowtoml::point(moved));
        let cell = spot
            .get("cell")
            .and_then(Value::as_integer)
            .and_then(|c| u32::try_from(c).ok());
        let cell = match (cell, rooms) {
            (Some(c), _) if c & 0xFFFF < 0x100 => Some(outdoor_cell(landblock, moved.x, moved.y)),
            (Some(c), Some((from, to))) if c == from => Some(to),
            _ => None,
        };
        if let Some(cell) = cell {
            spot.insert("cell", rowtoml::hex(cell));
        }
    }
}

/// The key a placed row is written with.
fn key_of(row: &Row) -> String {
    match row {
        Row::Object(o) => o.key.clone(),
        Row::Camp(c) => c.key.clone(),
        Row::Place(p) => p.key.clone(),
        Row::Clearing(c) => c.key.clone(),
        _ => String::new(),
    }
}

/// A clearing shape's fields: its radius, its size and its heading.
fn shape_fields(shape: ClearingShape) -> (Option<f32>, Option<[f32; 2]>, Option<f32>) {
    match shape {
        ClearingShape::Round { radius } => (Some(radius), None, None),
        ClearingShape::Rectangle { size, heading } => {
            (None, Some(size), Some(heading.rem_euclid(360.0)))
        }
    }
}

/// A point a row is put at: a clearing lies on the ground, whatever the height.
const fn placed_point(row: &Row, at: [f32; 3]) -> At {
    At {
        x: at[0],
        y: at[1],
        z: match row {
            Row::Clearing(_) => None,
            _ => Some(at[2]),
        },
    }
}

/// The word new keys of a row's kind start with.
fn word_of(row: &Row) -> &'static str {
    match row {
        Row::Object(o) if o.kind == ObjectKind::Npc => "person",
        Row::Object(_) => "static",
        Row::Camp(_) => "camp",
        Row::Clearing(_) => "clearing",
        _ => "place",
    }
}

/// A file's text, or no file when nothing is left in it.
fn text_of(doc: &DocumentMut) -> Option<String> {
    if doc.as_table().is_empty() {
        None
    } else {
        Some(doc.to_string())
    }
}

/// The `[[kind]]` table whose key is `key`.
fn find_row<'d>(doc: &'d DocumentMut, kind: &str, key: &str) -> Option<&'d Table> {
    doc.get(kind)?
        .as_array_of_tables()?
        .iter()
        .find(|t| t.get("key").and_then(Item::as_str) == Some(key))
}

/// Put `table` in place of the `[[kind]]` table whose key is `key`, keeping its place and the
/// lines before it. Answers whether there was one.
fn replace_row(doc: &mut DocumentMut, kind: &str, key: &str, mut table: Table) -> bool {
    let Some(aot) = doc.get_mut(kind).and_then(Item::as_array_of_tables_mut) else {
        return false;
    };
    for t in aot.iter_mut() {
        if t.get("key").and_then(Item::as_str) == Some(key) {
            table.decor_mut().clone_from(t.decor());
            if let Some(p) = t.position() {
                table.set_position(Some(p));
            }
            *t = table;
            return true;
        }
    }
    false
}

/// Take the `[[kind]]` table whose key is `key` out. Answers whether there was one.
fn remove_row(doc: &mut DocumentMut, kind: &str, key: &str) -> bool {
    let Some(aot) = doc.get_mut(kind).and_then(Item::as_array_of_tables_mut) else {
        return false;
    };
    let Some(i) = aot
        .iter()
        .position(|t| t.get("key").and_then(Item::as_str) == Some(key))
    else {
        return false;
    };
    aot.remove(i);
    if aot.is_empty() {
        doc.remove(kind);
    }
    true
}

/// Whether `t` is the table of `row`, a `[[pet]]`, `[[pet_limit]]`, `[[quest]]` or `[[step]]`: the
/// one of its effect, skill, id, or quest and key.
fn is_row_of(t: &Table, row: &Row) -> bool {
    let is = |field: &str, id: u32| {
        t.get(field)
            .and_then(Item::as_integer)
            .is_some_and(|v| v == i64::from(id))
    };
    match row {
        Row::Pet(r) => is("effect", r.effect),
        Row::PetLimit(r) => is("skill", r.skill),
        Row::Quest(r) => is("id", r.id),
        Row::Step(r) => {
            is("quest", r.quest) && t.get("key").and_then(Item::as_str) == Some(r.key.as_str())
        }
        _ => false,
    }
}

/// Take a `[[pet]]`, `[[pet_limit]]`, `[[quest]]` or `[[step]]` table out, the one of `row`
/// ([`is_row_of`]). Answers whether there was one.
fn remove_listed_row(doc: &mut DocumentMut, row: &Row) -> bool {
    let kind = row.kind();
    let Some(aot) = doc.get_mut(kind).and_then(Item::as_array_of_tables_mut) else {
        return false;
    };
    let Some(i) = aot.iter().position(|t| is_row_of(t, row)) else {
        return false;
    };
    aot.remove(i);
    if aot.is_empty() {
        doc.remove(kind);
    }
    true
}

/// Add `table` as the last `[[kind]]` table.
fn push_row(doc: &mut DocumentMut, kind: &str, mut table: Table) {
    if !doc.as_table().is_empty() {
        table.decor_mut().set_prefix("\n");
    }
    match doc.get_mut(kind).and_then(Item::as_array_of_tables_mut) {
        Some(aot) => aot.push(table),
        None => {
            let mut aot = ArrayOfTables::new();
            aot.push(table);
            doc.insert(kind, Item::ArrayOfTables(aot));
        }
    }
}

/// Put `table` in place of the `[[kind]]` row `is` finds, keeping its place and the lines before
/// it, else add it.
fn put_row_where(doc: &mut DocumentMut, kind: &str, is: impl Fn(&Table) -> bool, mut table: Table) {
    let there = doc
        .get_mut(kind)
        .and_then(Item::as_array_of_tables_mut)
        .and_then(|a| a.iter_mut().find(|t| is(t)));
    match there {
        Some(t) => {
            table.decor_mut().clone_from(t.decor());
            if let Some(p) = t.position() {
                table.set_position(Some(p));
            }
            *t = table;
        }
        None => push_row(doc, kind, table),
    }
}

/// Add a `[[remove]]` of `item`.
fn push_remove(doc: &mut DocumentMut, item: &str) {
    let mut t = Table::new();
    let mut items = toml_edit::Array::new();
    items.push(item);
    t.insert("items", Item::Value(Value::Array(items)));
    t.insert("prov", Item::Value(rowtoml::prov(&Prov::AUTHORED)));
    push_row(doc, "remove", t);
}

/// Take `item` out of every `[[remove]]`, dropping a removal left with nothing. Answers whether
/// any named it.
fn take_remove(doc: &mut DocumentMut, item: &str) -> bool {
    let Some(aot) = doc.get_mut("remove").and_then(Item::as_array_of_tables_mut) else {
        return false;
    };
    let mut changed = false;
    let mut empty = Vec::new();
    for (i, t) in aot.iter_mut().enumerate() {
        if t.get("item").and_then(Item::as_str) == Some(item) {
            t.remove("item");
            changed = true;
        }
        if let Some(a) = t.get_mut("items").and_then(Item::as_array_mut) {
            let before = a.len();
            a.retain(|v| v.as_str() != Some(item));
            changed |= a.len() != before;
            if a.is_empty() {
                t.remove("items");
            }
        }
        if !t.contains_key("items") && !t.contains_key("item") {
            empty.push(i);
        }
    }
    for i in empty.into_iter().rev() {
        aot.remove(i);
    }
    if aot.is_empty() {
        doc.remove("remove");
    }
    changed
}
