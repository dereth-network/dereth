//! The data files of a month: a base pair, and over it which version the month had of every record
//! it had otherwise, or that it hadn't.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use dereth_artwork::own::{Own, Without};
use dereth_assets::creation_rows::CREATION_TABLE;
use dereth_assets::tables::{CharGen, StarterArea};
use dereth_assets::{Decode as _, LandblockInfo};
use dereth_dat::decompose::WorldRecords as _;
use dereth_dat::folder::{MemoryFile, MemoryFolder};
use dereth_dat::overlay::{
    encode_tombstones, fingerprint, is_reserved, ContainerManifest, Layer, OverlayWriter,
    Tombstone, MANIFEST, TOMBSTONES,
};
use dereth_dat::{DatError, DatFile, DatWriter, RetailDatStore};
use dereth_pack::error::Error;
use dereth_primitives::asset::ContainerEra;
use dereth_primitives::DataId;
use dereth_restore::image::Image;
use dereth_restore::recipe::{compose, Named, Recipe};
use dereth_restore::Capture;

use crate::borrowed::Lender;
use crate::brought::Brought;
use crate::capture::{Had, Kept};
use crate::packed::{self, Reader};
use crate::pair::{File, Files, Known, Pair};
use crate::store::{Records, Spot, Writer, MONTHS};

const MAGIC: [u8; 8] = *b"ly-mont2";
/// Where a record is that the month hadn't.
const GONE: u32 = u32::MAX;

/// What a month had otherwise than its pair: for each record its version, or that it hadn't it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Others(Vec<(u32, Option<Spot>)>);

impl Others {
    /// What it had of `id`, when that is otherwise.
    fn get(&self, id: u32) -> Option<Option<Spot>> {
        let i = self.0.binary_search_by_key(&id, |o| o.0).ok()?;
        Some(self.0[i].1)
    }
}

/// The data files of a month. Any number of threads may read them at once.
pub struct Month {
    pair: Arc<Pair>,
    /// The pair's files, and what the month had otherwise in each.
    files: Files,
    others: Arc<[Others; 3]>,
    /// The versions; there are none to read when the month is its pair.
    records: Option<Arc<Records>>,
    /// What the world brings of its own, over all that.
    brought: Arc<Brought>,
}

impl std::fmt::Debug for Month {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Month")
            .field("pair", &self.pair)
            .field("others", &self.others.each_ref().map(|o| o.0.len()))
            .finish_non_exhaustive()
    }
}

/// The records two months had differently, or only one of them had, in order.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Differ {
    pub portal: Vec<DataId>,
    pub cell: Vec<DataId>,
    pub local: Vec<DataId>,
}

impl Differ {
    /// Whether the two had the same.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.portal.is_empty() && self.cell.is_empty() && self.local.is_empty()
    }
}

impl Month {
    /// The pair as it is.
    ///
    /// # Errors
    /// Files that don't open.
    pub(crate) fn of_pair(pair: &Arc<Pair>) -> Result<Self, String> {
        Self::new(pair, Default::default(), None)
    }

    fn new(
        pair: &Arc<Pair>,
        others: [Others; 3],
        records: Option<Records>,
    ) -> Result<Self, String> {
        Ok(Self {
            files: pair.files()?.clone(),
            pair: Arc::clone(pair),
            others: Arc::new(others),
            records: records.map(Arc::new),
            brought: Arc::default(),
        })
    }

    /// The month kept as `name` in `store`, over its pair; nothing when it isn't.
    ///
    /// # Errors
    /// A pair that doesn't open.
    pub(crate) fn kept(store: &Path, name: &str, pair: &Arc<Pair>) -> Result<Option<Self>, String> {
        let others = || {
            let mut r = Reader::open(&store.join(MONTHS).join(name), MAGIC)?;
            let records = Records::open(store).ok()?;
            let mut one = || {
                let [ids, ats, sizes] = [r.column()?, r.column()?, r.column()?];
                let all = ids.iter().zip(&ats).zip(&sizes);
                let all: Vec<_> = all
                    .map(|((&id, &at), &size)| (id, (at != GONE).then_some(Spot { at, size })))
                    .collect();
                let whole = ids.len() == ats.len() && ids.len() == sizes.len();
                let sound = all.is_sorted_by(|a, b| a.0 < b.0)
                    && all.iter().all(|o| o.1.is_none_or(|s| records.has(s)));
                (whole && sound).then_some(Others(all))
            };
            Some(([one()?, one()?, one()?], records))
        };
        match others() {
            Some((others, records)) => Self::new(pair, others, Some(records)).map(Some),
            None => Ok(None),
        }
    }

    pub(crate) fn pair(&self) -> &Arc<Pair> {
        &self.pair
    }

    /// The month with what the world brings to it over its files.
    pub(crate) fn with(&self, brought: Arc<Brought>) -> Self {
        Self {
            pair: Arc::clone(&self.pair),
            files: self.files.clone(),
            others: Arc::clone(&self.others),
            records: self.records.clone(),
            brought,
        }
    }

    /// The month with what `own` brings to the month of `update` over its files, in place of what the
    /// world brings; and what of it can't be made. `lender` reads what it borrows.
    #[must_use]
    pub fn bringing(&self, own: &Own, update: &str, lender: &Lender) -> (Self, Vec<Error>) {
        let lent = (lender, BTreeSet::new());
        let mut brought = Brought::of(own, update, &self.with(Arc::default()), lent);
        let wrong = std::mem::take(&mut brought.wrong);
        (self.with(Arc::new(brought)), wrong)
    }

    /// What the month can't have of what the world borrows from others.
    #[must_use]
    pub fn without(&self) -> &[Without] {
        &self.brought.without
    }

    /// The month with `bytes` as the record `id` of its portal file.
    #[must_use]
    pub fn with_record(&self, id: DataId, bytes: &[u8]) -> Self {
        let mut records = self.brought.records.clone();
        records.insert(id.raw(), bytes.into());
        self.with(Arc::new(Brought {
            records,
            cell: self.brought.cell.clone(),
            ..Brought::default()
        }))
    }

    /// The world's own record `id` of `file`.
    fn own(&self, file: File, id: DataId) -> Option<&Arc<[u8]>> {
        self.brought.of_file(file)?.get(&id.raw())
    }

    /// The record `id` of `file`; nothing when the month hadn't it, or it doesn't read.
    #[must_use]
    pub fn read(&self, file: File, id: DataId) -> Option<Vec<u8>> {
        if let Some(own) = self.own(file, id) {
            return Some(own.to_vec());
        }
        match self.others[file as usize].get(id.raw()) {
            Some(spot) => self.records.as_ref()?.read(spot?).ok(),
            None if is_reserved(id) => None,
            None => self.files[file as usize].as_ref()?.read(id).ok(),
        }
    }

    /// The record `id` of `file` as the month's pair has it, whatever the month had.
    pub(crate) fn of_the_pair(&self, file: File, id: DataId) -> Option<Vec<u8>> {
        self.files[file as usize].as_ref()?.read(id).ok()
    }

    /// Whether the month had the record `id` of `file`.
    #[must_use]
    pub fn has(&self, file: File, id: DataId) -> bool {
        if self.own(file, id).is_some() {
            return true;
        }
        match self.others[file as usize].get(id.raw()) {
            Some(spot) => spot.is_some(),
            None if is_reserved(id) => false,
            None => {
                let file = self.files[file as usize].as_ref();
                file.is_some_and(|f| f.contains(id))
            }
        }
    }

    /// The layout its records are in.
    #[must_use]
    pub fn era(&self) -> ContainerEra {
        self.pair.era
    }

    /// Every record the month had of `file`, in order.
    pub fn all(&self, file: File) -> impl Iterator<Item = DataId> + '_ {
        self.sizes(file).map(|(id, _)| id)
    }

    /// The same, with how many bytes each has: what tells records of one sort from each other
    /// before any is read.
    pub fn sizes(&self, file: File) -> impl Iterator<Item = (DataId, u32)> + '_ {
        let own = self.brought.of_file(file).into_iter().flatten();
        // LINT-OK: a record is far smaller than 4 GB.
        #[allow(clippy::cast_possible_truncation)]
        let mut own = own.map(|(id, b)| (DataId(*id), b.len() as u32)).peekable();
        let mut game = self.sizes_of_the_game(file).peekable();
        std::iter::from_fn(move || {
            let (Some(o), Some(g)) = (own.peek(), game.peek()) else {
                return own.next().or_else(|| game.next());
            };
            if g.0 < o.0 {
                return game.next();
            }
            if g.0 == o.0 {
                game.next();
            }
            own.next()
        })
    }

    /// [`Self::sizes`] without what the world brings.
    fn sizes_of_the_game(&self, file: File) -> impl Iterator<Item = (DataId, u32)> + '_ {
        let others = &self.others[file as usize].0;
        let had = others.iter().filter_map(|o| Some((o.0, o.1?.size)));
        let pairs = self.files[file as usize].iter();
        let pairs = pairs.flat_map(|f| f.iter_entries().map(|(id, e)| (id, e.size)));
        let pairs = pairs.filter(|(id, _)| !is_reserved(*id));
        let pairs = pairs.map(|(id, size)| (id.raw(), size));
        let (mut had, mut pairs) = (had.peekable(), pairs.peekable());
        let mut at = 0;
        std::iter::from_fn(move || loop {
            let next = match (had.peek(), pairs.peek()) {
                (Some(h), Some(p)) => h.0.min(p.0),
                (Some(h), None) => h.0,
                (None, Some(p)) => p.0,
                (None, None) => return None,
            };
            let own = had.next_if(|h| h.0 == next);
            let pairs = pairs.next_if(|p| p.0 == next);
            while others.get(at).is_some_and(|o| o.0 < next) {
                at += 1;
            }
            let gone = others.get(at).is_some_and(|o| o.0 == next && o.1.is_none());
            let theirs = pairs.filter(|_| !gone);
            if let Some((_, size)) = own.or(theirs) {
                return Some((DataId(next), size));
            }
        })
    }

    /// What `self` and `other` had differently; nothing when they are of different pairs, which
    /// share next to no record.
    #[must_use]
    pub fn differs(&self, other: &Self) -> Option<Differ> {
        if !Arc::ptr_eq(&self.pair, &other.pair) {
            return None;
        }
        let [portal, cell, local] = File::ALL.map(|file| {
            let file = file as usize;
            let [mut a, mut b] = [self, other].map(|m| m.others[file].0.iter().peekable());
            let mut out = Vec::new();
            loop {
                let ids = (a.peek().map(|o| o.0), b.peek().map(|o| o.0));
                let id = match ids {
                    (Some(a), Some(b)) => a.min(b),
                    (Some(id), None) | (None, Some(id)) => id,
                    (None, None) => return out,
                };
                let one = a.next_if(|o| o.0 == id).map(|o| o.1);
                let two = b.next_if(|o| o.0 == id).map(|o| o.1);
                if one != two {
                    out.push(DataId(id));
                }
            }
        });
        // What the world brings to either is read: no list says it.
        let with_own = |file: File, all: Vec<DataId>| {
            let own = [self, other].map(|m| m.brought.of_file(file).into_iter().flatten());
            let own: BTreeSet<DataId> = own.into_iter().flatten().map(|o| DataId(*o.0)).collect();
            if own.is_empty() {
                return all;
            }
            let mut all: BTreeSet<DataId> = all.into_iter().collect();
            for id in own {
                if self.read(file, id) == other.read(file, id) {
                    all.remove(&id);
                } else {
                    all.insert(id);
                }
            }
            all.into_iter().collect()
        };
        let (portal, cell) = (with_own(File::Portal, portal), with_own(File::Cell, cell));
        Some(Differ {
            portal,
            cell,
            local,
        })
    }

    /// The month's models, pictures and tables as the client's own code reads data files, with the
    /// pair's land and words: what the world changes of the land isn't in it. What the month had otherwise is read for it at once and kept in
    /// memory, some megabytes: it takes a moment, so it is for a thread that nobody waits for.
    ///
    /// # Errors
    /// A record that doesn't read, in words.
    pub fn store(&self) -> Result<RetailDatStore, String> {
        let file = |file: File| self.files[file as usize].as_ref().map(|f| f.base());
        let none = || "the month's files are missing".to_owned();
        let portal = file(File::Portal).ok_or_else(none)?;
        let cell = file(File::Cell).ok_or_else(none)?;
        let portal = self.over(&portal)?;
        match file(File::Local) {
            Some(local) => Ok(RetailDatStore::open_with(portal, cell, local, None)),
            None => RetailDatStore::open_classic_with(portal, cell).map_err(|e| e.to_string()),
        }
    }

    /// The pair's portal file `base` with what the month had otherwise laid over it.
    fn over(&self, base: &DatFile) -> Result<DatFile, String> {
        const BLOCK: u32 = 0x400;
        let others = &self.others[File::Portal as usize].0;
        let own = &self.brought.records;
        if others.is_empty() && own.is_empty() {
            return Ok(base.base());
        }
        let words = |e: DatError| e.to_string();
        let (path, kept) = (PathBuf::from("a month's portal"), MemoryFile::default());
        let header = base.header();
        let (set, subset) = (header.data_set, header.data_subset);
        let room = 0x400 + BLOCK * 64;
        let storage = Box::new(kept.clone());
        let mut w = DatWriter::create_in(path.clone(), storage, BLOCK, set, subset, room);
        let w = w.as_mut().map_err(|e| e.to_string())?;
        let mut gone = Vec::new();
        for (id, bytes) in own {
            w.save(DataId(*id), bytes, 1, 0, 0).map_err(words)?;
        }
        for (id, spot) in others.iter().filter(|o| !own.contains_key(&o.0)) {
            let Some(spot) = spot else {
                let (id, mask, iteration) = (*id, 0, 0);
                gone.push(Tombstone {
                    id,
                    mask,
                    iteration,
                });
                continue;
            };
            let records = self.records.as_ref().ok_or("a record is missing")?;
            let bytes = records.read(*spot);
            let bytes = bytes.map_err(|e| format!("{}: {e}", DataId(*id)))?;
            w.save(DataId(*id), &bytes, 1, 0, 0).map_err(words)?;
        }
        let manifest = ContainerManifest {
            base_fingerprint: fingerprint(base),
            ..ContainerManifest::default()
        };
        w.save(TOMBSTONES, &encode_tombstones(&gone), 1, 0, 0)
            .map_err(words)?;
        w.save(MANIFEST, &manifest.encode(), 1, 0, 0)
            .map_err(words)?;
        let file = DatFile::from_storage(path, Box::new(kept)).map_err(words)?;
        let layer = Layer::over(base, file, None).map_err(|e| e.to_string())?;
        Ok(base.layered(Arc::new(layer)))
    }

    /// Whether the month had anything of `file` otherwise than its pair.
    pub(crate) fn is_otherwise(&self, file: File) -> bool {
        !self.others[file as usize].0.is_empty()
    }

    /// What the month had otherwise in `file` than its pair, as the bytes of an overlay over that
    /// file that says it is of the world `key`, with the records `also` and without what else the
    /// world brings.
    ///
    /// # Errors
    /// A record that doesn't read, in words.
    pub(crate) fn overlay(
        &self,
        file: File,
        key: &str,
        also: &BTreeMap<u32, Arc<[u8]>>,
    ) -> Result<Vec<u8>, String> {
        let base = self.pair.file(file)?.base();
        let called = base.path().file_name().unwrap_or_default();
        let (called, name) = (called.to_string_lossy(), "overlay.dat");
        // In memory first: a file is written in very many small pieces.
        let folder = MemoryFolder::new(Path::new("a month"));
        let w = OverlayWriter::open_or_create_in(&folder, name, &base, &called, key, 0);
        let mut w = w.map_err(|e| e.to_string())?;
        for (id, spot) in &self.others[file as usize].0 {
            let id = DataId(*id);
            let words = |e: DatError| format!("{id}: {e}");
            let Some(spot) = spot else {
                w.tombstone(id, 0, 0).map_err(words)?;
                continue;
            };
            let records = self.records.as_ref().ok_or("a record is missing")?;
            let bytes = records.read(*spot).map_err(|e| format!("{id}: {e}"))?;
            w.put(id, &bytes, 1, 0, 0).map_err(words)?;
        }
        for (id, bytes) in also {
            let id = DataId(*id);
            let put = w.put(id, bytes, 1, 0, 0);
            put.map_err(|e| format!("{id}: {e}"))?;
        }
        w.flush(0).map_err(|e| e.to_string())?;
        drop(w);
        let file = folder.file(name).ok_or("the overlay is missing")?;
        Ok(file.bytes())
    }

    /// Where the files have characters start: each area by its name, with its spots.
    #[must_use]
    pub fn starts(&self) -> Option<Vec<StarterArea>> {
        let id = DataId(CREATION_TABLE);
        let table = self.read(File::Portal, id)?;
        let table = CharGen::decode_payload_in(self.era(), id, &table).ok()?;
        Some(table.starter_areas)
    }

    /// How many rooms the landblock `block` says it has, and how many of them the month hasn't.
    #[must_use]
    pub fn rooms(&self, block: u16) -> (u32, u32) {
        let block = u32::from(block) << 16;
        let id = DataId(block | 0xFFFE);
        let info = self.read(File::Cell, id);
        let info = info.and_then(|b| LandblockInfo::decode_payload_in(self.era(), id, &b).ok());
        let says = info.map_or(0, |i| i.num_cells.min(0xFFFE - 0x100));
        let lacks = (0..says).filter(|n| !self.has(File::Cell, DataId(block | (0x100 + n))));
        // LINT-OK: fewer than 65,536 rooms.
        #[allow(clippy::cast_possible_truncation)]
        let lacks = lacks.count() as u32;
        (says, lacks)
    }
}

/// Puts a month together by its `recipe` over its pair's files, as `pair` finds each, from what was
/// kept of its captures, `had`, and the image files at hand, `images`, by their SHA-256; and keeps
/// it as `name` in the folder of the store that `kept` adds to.
///
/// # Errors
/// A step of the recipe that doesn't run, and a disk that takes no more, in words.
pub(crate) fn make<'a>(
    name: &str,
    recipe: &Recipe,
    pair: impl Fn(File) -> Option<&'a Known>,
    mut had: HashMap<String, Had>,
    images: &HashMap<String, PathBuf>,
    kept: &mut Writer,
    store: &Path,
) -> Result<(), String> {
    let words = |e: std::io::Error| e.to_string();
    let mut others = <[Vec<(u32, Option<Spot>)>; 3]>::default();
    let records = kept.records().map_err(words)?;
    let image = |image: &Image| images.get(&image.sha256).cloned();
    let mut named = Named::default();
    for (called, steps) in &recipe.files {
        let file = File::named(called).ok_or_else(|| format!("there's no {called} file"))?;
        let pair = pair(file).ok_or_else(|| format!("the base {called} file is missing"))?;
        let mut opened = HashMap::new();
        for id in steps.steps.iter().flat_map(|s| s.captures()) {
            let Some(had) = had.remove(id) else { continue };
            if had.file != file {
                return Err(format!("{id} isn't a {called} file"));
            }
            let kept = Kept {
                had,
                pair,
                writer: kept,
                records: &records,
            };
            opened.insert(id.to_owned(), kept);
        }
        let base = pair.file.base();
        let capture = |id: &str| opened.get(id).map(|k| k as &dyn Capture);
        let month = compose(called, steps, &base, &capture, &image, &mut named);
        let (month, _) = month.map_err(|e| e.to_string())?;
        // What no capture has: a record the steps made themselves.
        let (mut all, mut made) = (Vec::new(), Vec::new());
        // Some recipes name a file's list of iterations as if it were a record.
        for (id, hash) in month.decided().filter(|(id, _)| !is_reserved(*id)) {
            let Some(hash) = hash else {
                if base.base_entry(id).is_some() {
                    all.push((id.raw(), None));
                }
                continue;
            };
            if pair.hash(id) == Some(hash) {
                continue;
            }
            match kept.place(&hash) {
                Some(spot) => all.push((id.raw(), Some(spot))),
                None => made.push((id, hash, month.read(id).map_err(|e| format!("{id}: {e}"))?)),
            }
        }
        drop(month);
        drop(opened);
        for (id, hash, bytes) in made {
            all.push((id.raw(), Some(kept.keep(hash, &bytes).map_err(words)?)));
        }
        all.sort_unstable_by_key(|o| o.0);
        others[file as usize] = all;
    }
    kept.finish().map_err(words)?;
    let mut w = packed::Writer::new();
    for all in &others {
        w.column(all.iter().map(|o| o.0));
        w.column(all.iter().map(|o| o.1.map_or(GONE, |s| s.at)));
        w.column(all.iter().map(|o| o.1.map_or(0, |s| s.size)));
    }
    std::fs::create_dir_all(store.join(MONTHS)).map_err(words)?;
    let bytes = w.finish(MAGIC).map_err(words)?;
    packed::put(&store.join(MONTHS).join(name), &bytes).map_err(words)
}
