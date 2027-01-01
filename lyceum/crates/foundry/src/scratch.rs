//! The overlay an editor draws, kept in step with an edit session one edit at a time.
//!
//! Two folders take turns. Each edit is written into the folder the drawn store is not reading,
//! and only what the edits since that folder was last written reached goes into it: each reached
//! landblock's terrain and statics records (with the spawns' previews, [`Session::scratch_records`],
//! and the models that stand in for their setups, [`crate::looks`]) and each reached tile of the
//! world's scenery layer ([`Scratch::pend_tiles`]) are put in, but
//! those the folder holds as they are, and one that is the base's again is taken out. Then the
//! store is laid over that
//! folder, and the next edit goes into the other. So the folder a store reads is never written
//! while it reads it, and an edit writes a few records, not the whole overlay.
//!
//! A folder written this way holds what a whole write of the scratch overlay holds, record for
//! record. A folder is written whole the first time, and again whenever the overlay's deletions
//! change, which no edit of the session makes. A folder to be written whole while the other holds
//! a whole write of the same deletions is made a copy of it instead, and then written as any
//! other: the landblocks edited since are put in. A whole write of a large world (a converted
//! land's) takes seconds; a copy does not.
//!
//! Each folder's writer stays open from one of its writes to the next, so its manifest, which
//! names every record of a large world, is read once rather than at every edit.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use dereth_dat::overlay::{container_name, record_hash, OverlayWriter};
use dereth_dat::{decompose, ModernDat};
use dereth_primitives::DataId;

use crate::edit::Session;
use crate::error::Error;

/// What one write did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Written {
    /// The folder written, which the store is laid over next.
    pub dir: PathBuf,
    /// Whether it was written whole.
    pub whole: bool,
    /// Records put in, and records taken out, when it was not; and records it already held as
    /// they are, left as they were.
    pub put: usize,
    pub reverted: usize,
    pub kept: usize,
}

#[derive(Debug)]
struct Folder {
    dir: PathBuf,
    /// Whether the folder holds a whole write yet.
    written: bool,
    /// The landblocks edited since it was last written.
    pending: BTreeSet<u16>,
    /// Its cell container's writer, as its last write left it: kept for its next.
    writer: Option<OverlayWriter>,
    /// The scenery tiles painted since it was last written.
    pending_tiles: BTreeSet<(u16, u16)>,
    /// The portal records changed since it was last written.
    pending_records: BTreeSet<u32>,
    /// The spawns' stand-ins it holds.
    stand_ins: BTreeSet<u32>,
    /// Its portal container's writer, kept as the cell container's is.
    portal_writer: Option<OverlayWriter>,
}

impl Folder {
    /// Forget the folder's writers: its containers are written otherwise.
    fn drop_writers(&mut self) {
        self.writer = None;
        self.portal_writer = None;
    }
}

/// The two folders of an editor's scratch overlay.
#[derive(Debug)]
pub struct Scratch {
    folders: [Folder; 2],
    /// The folder written last: the one the drawn store reads.
    current: usize,
    /// The deletions the folders were written with.
    tombstones: BTreeMap<ModernDat, BTreeSet<(u32, u32)>>,
}

impl Scratch {
    /// The scratch overlay of `session` in `root`, written whole into its first folder.
    ///
    /// # Errors
    /// The writer's errors.
    pub fn create(root: &Path, session: &Session) -> Result<(Self, Written), Error> {
        let folder = |name: &str| Folder {
            dir: root.join(name),
            written: false,
            pending: BTreeSet::new(),
            writer: None,
            pending_tiles: BTreeSet::new(),
            pending_records: BTreeSet::new(),
            stand_ins: BTreeSet::new(),
            portal_writer: None,
        };
        let mut me = Self {
            folders: [folder("overlay-a"), folder("overlay-b")],
            current: 1,
            tombstones: session.compiled().tombstones.clone(),
        };
        let writing = me.begin(session, &BTreeSet::new())?;
        let written = me.finish(writing.run())?;
        // The other folder made a copy now, so that the first edit doesn't write it whole.
        let other = 1 - me.current;
        me.folders[other].drop_writers();
        copy_folder(&me.folders[me.current].dir, &me.folders[other].dir)?;
        me.folders[other].stand_ins = me.folders[me.current].stand_ins.clone();
        me.folders[other].written = true;
        Ok((me, written))
    }

    /// Have both folders written whole when next written: the session gained records no edit of a
    /// landblock reaches (an AC2 kit made, [`Session::add_ac2_kits`]).
    pub fn invalidate(&mut self) {
        for f in &mut self.folders {
            f.written = false;
            f.drop_writers();
        }
    }

    /// Have the scenery tiles `tiles` written with the landblocks of the next update: an edit
    /// that painted them ([`crate::edit::Touched::tiles`]).
    pub fn pend_tiles(&mut self, tiles: &BTreeSet<(u16, u16)>) {
        for f in &mut self.folders {
            f.pending_tiles.extend(tiles.iter().copied());
        }
    }

    /// Have the portal records `ids` written with the next update: an edit that changed them
    /// ([`crate::edit::Touched::clothing`]).
    pub fn pend_records(&mut self, ids: &BTreeSet<u32>) {
        for f in &mut self.folders {
            f.pending_records.extend(ids);
        }
    }

    /// The folder the store is to read: the one written last.
    #[must_use]
    pub fn dir(&self) -> &Path {
        &self.folders[self.current].dir
    }

    /// Bring the other folder up to `session` after an edit that reached the landblocks
    /// `touched`, and make it the one to read.
    ///
    /// # Errors
    /// The writer's errors.
    pub fn update(&mut self, session: &Session, touched: &BTreeSet<u16>) -> Result<Written, Error> {
        let writing = self.begin(session, touched)?;
        self.finish(writing.run())
    }

    /// [`Self::update`] in two halves, so that the records are written on another thread: what
    /// to write, taken from `session` now, and its writing ([`Writing::run`]), which
    /// [`Self::finish`] takes once done. The folder the store reads is not written meanwhile; the
    /// next update begins after this one has finished.
    ///
    /// # Errors
    /// The writer's errors.
    pub fn begin(&mut self, session: &Session, touched: &BTreeSet<u16>) -> Result<Writing, Error> {
        for f in &mut self.folders {
            f.pending.extend(touched.iter().copied());
        }
        let which = 1 - self.current;
        let tombstones = &session.compiled().tombstones;
        if !self.folders[which].written
            && self.folders[self.current].written
            && *tombstones == self.tombstones
        {
            // The folder the store reads holds a whole write: the other starts as its copy, and
            // takes the landblocks edited since it was written (all of them: it never was).
            self.folders[which].drop_writers();
            copy_folder(&self.folders[self.current].dir, &self.folders[which].dir)?;
            self.folders[which].stand_ins = self.folders[self.current].stand_ins.clone();
            self.folders[which].written = true;
        }
        let whole = !self.folders[which].written || *tombstones != self.tombstones;
        let dir = self.folders[which].dir.clone();
        let pending = std::mem::take(&mut self.folders[which].pending);
        let pending_tiles = std::mem::take(&mut self.folders[which].pending_tiles);
        let pending_records = std::mem::take(&mut self.folders[which].pending_records);
        let mut written = Written {
            dir: dir.clone(),
            whole,
            put: 0,
            reverted: 0,
            kept: 0,
        };
        if whole {
            // Rare (a folder's first write): written whole now.
            self.folders[which].drop_writers();
            self.folders[which].pending_tiles.clear();
            self.folders[which].stand_ins = session.write_scratch(&dir)?;
            self.folders[which].written = true;
            self.tombstones.clone_from(tombstones);
            return Ok(Writing {
                which,
                work: Work::Done(written),
            });
        }
        if pending.is_empty() && pending_tiles.is_empty() && pending_records.is_empty() {
            return Ok(Writing {
                which,
                work: Work::Done(written),
            });
        }
        let mut records = session.scratch_records_in(Some(&pending));
        let cells = records.remove(&ModernDat::Cell).unwrap_or_default();
        // The stand-ins the folder lacks, and those it holds that no spawn is drawn as now.
        let stand_ins = records.remove(&ModernDat::Portal).unwrap_or_default();
        let held = &mut self.folders[which].stand_ins;
        let mut portal_puts: Vec<(u32, Option<crate::compile::Staged>)> = held
            .iter()
            .filter(|id| !stand_ins.contains_key(id))
            .map(|id| (*id, None))
            .collect();
        portal_puts.extend(
            stand_ins
                .iter()
                .filter(|(id, _)| !held.contains(id))
                .map(|(id, s)| (*id, Some(s.clone()))),
        );
        *held = stand_ins.into_keys().collect();
        let base = session.base();
        let Some(file) = base.file(ModernDat::Cell) else {
            return Err(Error::Dat("the files have no cell file".into()));
        };
        let revision = decompose::revision_over(file);
        let path = dir.join(container_name(ModernDat::Cell));
        let w = match self.folders[which].writer.take() {
            Some(w) => w,
            None => OverlayWriter::open_or_create(
                &path,
                file,
                ModernDat::Cell.file_name(),
                &session.world().key,
                0,
            )?,
        };
        let portal =
            if pending_tiles.is_empty() && pending_records.is_empty() && portal_puts.is_empty() {
                None
            } else {
                let Some(file) = base.file(ModernDat::Portal) else {
                    return Err(Error::Dat("the files have no portal file".into()));
                };
                let portal = session.compiled().records.get(&ModernDat::Portal);
                let mut records = portal_puts;
                records.extend(
                    pending_tiles
                        .iter()
                        .filter_map(|t| {
                            dereth_scenery::layer::tile_record(u32::from(t.0), u32::from(t.1))
                        })
                        .chain(pending_records)
                        .map(|id| (id, portal.and_then(|r| r.get(&id)).cloned())),
                );
                let path = dir.join(container_name(ModernDat::Portal));
                let w = match self.folders[which].portal_writer.take() {
                    Some(w) => w,
                    None => OverlayWriter::open_or_create(
                        &path,
                        file,
                        ModernDat::Portal.file_name(),
                        &session.world().key,
                        0,
                    )?,
                };
                Some(PortalPuts {
                    w,
                    path,
                    records,
                    revision: decompose::revision_over(file),
                })
            };
        written.dir = dir;
        Ok(Writing {
            which,
            work: Work::Puts(Box::new(Puts {
                w,
                path,
                pending,
                cells,
                revision,
                written,
                portal,
            })),
        })
    }

    /// Take a write [`Self::begin`] began, done: its folder is the one to read now.
    ///
    /// # Errors
    /// The write's own.
    pub fn finish(&mut self, done: Result<Done, Error>) -> Result<Written, Error> {
        let Done {
            which,
            written,
            writer,
            portal_writer,
        } = done?;
        self.current = which;
        self.folders[which].writer = writer;
        self.folders[which].portal_writer = portal_writer;
        Ok(written)
    }
}

/// Folder `to` made a copy of folder `from`'s files: each copied over, and those `from` lacks
/// taken away.
fn copy_folder(from: &Path, to: &Path) -> Result<(), Error> {
    let files = |dir: &Path| -> Result<Vec<PathBuf>, Error> {
        let mut out = Vec::new();
        for e in std::fs::read_dir(dir).map_err(|e| Error::io(dir, e))? {
            let path = e.map_err(|e| Error::io(dir, e))?.path();
            if path.is_file() {
                out.push(path);
            }
        }
        Ok(out)
    };
    std::fs::create_dir_all(to).map_err(|e| Error::io(to, e))?;
    let copied = files(from)?;
    for stale in files(to)? {
        if !copied.iter().any(|c| c.file_name() == stale.file_name()) {
            std::fs::remove_file(&stale).map_err(|e| Error::io(&stale, e))?;
        }
    }
    for path in copied {
        let dest = to.join(path.file_name().unwrap_or_default());
        std::fs::copy(&path, &dest).map_err(|e| Error::io(&dest, e))?;
    }
    Ok(())
}

/// A container's writer after a write, to keep for the next; a container left holding nothing of
/// the world's is one a whole write would not make, and goes.
fn kept(w: OverlayWriter, path: &Path) -> Result<Option<OverlayWriter>, Error> {
    if w.manifest().hashes.is_empty() && w.tombstones().is_empty() {
        drop(w);
        std::fs::remove_file(path).map_err(|e| Error::io(path, e))?;
        Ok(None)
    } else {
        Ok(Some(w))
    }
}

/// A write [`Writing::run`] did, for [`Scratch::finish`]: its folder, what it wrote, and the
/// folder's writer, kept for its next write.
#[derive(Debug)]
pub struct Done {
    which: usize,
    written: Written,
    writer: Option<OverlayWriter>,
    portal_writer: Option<OverlayWriter>,
}

/// A write of a scratch folder [`Scratch::begin`] began.
#[must_use]
pub struct Writing {
    which: usize,
    work: Work,
}

impl std::fmt::Debug for Writing {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Writing")
            .field("which", &self.which)
            .finish_non_exhaustive()
    }
}

enum Work {
    Done(Written),
    Puts(Box<Puts>),
}

struct Puts {
    w: OverlayWriter,
    path: PathBuf,
    pending: BTreeSet<u16>,
    cells: BTreeMap<u32, crate::compile::Staged>,
    revision: u32,
    written: Written,
    portal: Option<PortalPuts>,
}

/// What a write puts in its folder's portal container: each scenery tile's record as the session
/// compiles it, or none (the base's again), each record changed likewise, and each stand-in, or none for one no longer drawn.
struct PortalPuts {
    w: OverlayWriter,
    path: PathBuf,
    records: Vec<(u32, Option<crate::compile::Staged>)>,
    revision: u32,
}

impl Writing {
    /// Write the records, on whatever thread calls it; what [`Scratch::finish`] takes.
    ///
    /// # Errors
    /// The writer's errors.
    pub fn run(self) -> Result<Done, Error> {
        let which = self.which;
        let p = match self.work {
            Work::Done(written) => {
                return Ok(Done {
                    which,
                    written,
                    writer: None,
                    portal_writer: None,
                })
            }
            Work::Puts(p) => *p,
        };
        let Puts {
            mut w,
            path,
            pending,
            cells,
            revision,
            mut written,
            portal,
        } = p;
        for lb in &pending {
            // The landblock's two records, its cells the overlay holds, and those it has now.
            let first = u32::from(*lb) << 16;
            let mut ids: BTreeSet<u32> = [first | 0xFFFF, first | 0xFFFE].into();
            ids.extend(
                w.manifest()
                    .hashes
                    .keys()
                    .filter(|id| *id >> 16 == u32::from(*lb)),
            );
            ids.extend(cells.range(first..=first | 0xFFFF).map(|(id, _)| *id));
            for id in ids {
                match cells.get(&id) {
                    // A record the folder holds as it is now: a dungeon's thousands of rooms are
                    // not written again for the one that changed.
                    Some(s) if w.manifest().hashes.get(&id) == Some(&record_hash(&s.bytes)) => {
                        written.kept += 1;
                    }
                    Some(s) => {
                        w.put(DataId(id), &s.bytes, s.version, revision, 0)?;
                        written.put += 1;
                    }
                    None => {
                        if w.revert(DataId(id))? {
                            written.reverted += 1;
                        }
                    }
                }
            }
        }
        w.add_iteration(revision, 0)?;
        w.flush(0)?;
        let writer = kept(w, &path)?;
        let portal_writer = match portal {
            None => None,
            Some(PortalPuts {
                mut w,
                path,
                records,
                revision,
            }) => {
                for (id, s) in records {
                    match s {
                        Some(s) if w.manifest().hashes.get(&id) == Some(&record_hash(&s.bytes)) => {
                            written.kept += 1;
                        }
                        Some(s) => {
                            w.put(DataId(id), &s.bytes, s.version, revision, 0)?;
                            written.put += 1;
                        }
                        None => {
                            if w.revert(DataId(id))? {
                                written.reverted += 1;
                            }
                        }
                    }
                }
                w.add_iteration(revision, 0)?;
                w.flush(0)?;
                kept(w, &path)?
            }
        };
        Ok(Done {
            which,
            written,
            writer,
            portal_writer,
        })
    }
}
