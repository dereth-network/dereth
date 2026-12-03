//! A world's overlay published again: the next revision of the overlay a server already serves.
//!
//! A server patches a client by revision: it sends the records of each revision the client lacks
//! and makes that revision's deletions. An overlay built afresh puts everything in one revision
//! past its base ([`crate::decompose::revision_over`]), so a client patched to an earlier build
//! holds as many revisions as the new one and is told it is current. [`revise`] numbers the new
//! overlay as the revision after the last one instead:
//!
//! - a record that reads as it did keeps its revision (one the last overlay held is held again,
//!   as it was);
//! - a record that reads otherwise, or is new, goes into the next revision;
//! - a record the last overlay read and the new one does not is deleted in the next revision, as
//!   a deletion of its id alone;
//! - the last overlay's deletions stay, in their revisions, so a client patched to an older
//!   revision still makes them.
//!
//! A client patched to the last overlay is then sent the next revision alone, and a client with
//! none every revision; either reads as the new overlay does. An overlay that carries its world's
//! own iteration list ([`crate::decompose::Iterations::World`]) has no revisions to follow and is
//! refused.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use dereth_primitives::DataId;

use crate::container::DatFile;
use crate::divine::ITERATION_LIST;
use crate::error::DatError;
use crate::locate::ModernDat;
use crate::overlay::{self, Layer, OverlayDir, OverlayError, OverlayWriter};

/// Why an overlay was not revised.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum ReviseError {
    #[error(transparent)]
    Overlay(#[from] OverlayError),
    #[error(transparent)]
    Dat(#[from] DatError),
    /// The overlay numbers its iterations as its world does, not as revisions over its base.
    #[error("{} carries its world's own iterations, not revisions over its base", .0.display())]
    OwnIterations(PathBuf),
    /// The last overlay's iterations are not a part of those the new one is numbered with.
    #[error("{} holds iterations {held:?}, not among the {wanted:?} it is numbered after", .path.display())]
    Numbering {
        path: PathBuf,
        held: Vec<u32>,
        wanted: Vec<u32>,
    },
}

/// What [`revise`] wrote of one file.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Revised {
    /// The revision the changes went into; `None` when the file reads as it did.
    pub revision: Option<u32>,
    /// The overlay's revisions, ascending; empty when no overlay was written (the file is its
    /// base, and was).
    pub revisions: Vec<u32>,
    /// Records written into the new revision.
    pub changed: usize,
    /// Records deleted in it.
    pub deleted: usize,
    /// Records kept in the revisions they had.
    pub kept: usize,
}

/// One record of the overlay being written.
struct Put {
    bytes: Vec<u8>,
    version: u16,
    iteration: u32,
    date: u32,
}

/// The version an entry records; a file from before Throne of Destiny records none, and the
/// writer needs one.
fn version_of(bits: u32) -> u16 {
    u16::try_from(bits >> 16).unwrap_or(1).max(1)
}

/// Record `id` as the overlay `layer` over `base` reads it: the overlay's own, none when one of
/// its deletions covers it, else the base's.
fn view(base: &DatFile, layer: Option<&Layer>, id: DataId) -> Result<Option<Vec<u8>>, DatError> {
    if let Some(l) = layer {
        if l.record(id).is_some() {
            return l.read(id).map(Some);
        }
        if l.hides(id) {
            return Ok(None);
        }
    }
    if base.base_entry(id).is_none() {
        return Ok(None);
    }
    base.read(id).map(Some)
}

/// Every id the overlays may read otherwise than `base`: the records they hold, the ids they delete
/// alone, and the base's records their family deletions cover.
fn touched(base: &DatFile, layers: &[&Layer]) -> BTreeSet<u32> {
    let mut ids = BTreeSet::new();
    for l in layers {
        ids.extend(l.records().map(|(id, _)| id.raw()));
        ids.extend(l.tombstones().iter().filter(|t| t.mask == 0).map(|t| t.id));
    }
    if layers
        .iter()
        .any(|l| l.tombstones().iter().any(|t| t.mask != 0))
    {
        for (id, _) in base.base_entries() {
            if layers.iter().any(|l| l.hides(id)) {
                ids.insert(id.raw());
            }
        }
    }
    ids.retain(|id| {
        let id = DataId(*id);
        id != ITERATION_LIST && !overlay::is_reserved(id)
    });
    ids
}

/// Write at `path` the overlay over `base` that reads as `fresh` does, numbered as the revision
/// after `last`, the world's last overlay over the same base (as the module says). `None` for
/// `last` is a world never published, whose overlay is one revision past the base; `None` for
/// `fresh` is a world that now changes nothing in this file. `base_name` is the base file's name
/// as the manifest records it. A file that is its base, and was, gets no overlay; any other gets
/// one, with every revision it has had, even when nothing in it changed.
///
/// # Errors
/// [`ReviseError::OwnIterations`] for an overlay carrying its world's own iterations, and the
/// reader's and the writer's errors.
pub fn revise(
    base: &DatFile,
    last: Option<&Layer>,
    fresh: Option<&Layer>,
    path: &Path,
    base_name: &str,
    world_key: &str,
) -> Result<Revised, ReviseError> {
    revise_at(base, last, fresh, path, base_name, world_key, None)
}

/// [`revise`], numbered with the iterations `numbered` gives (an overlay's generation's,
/// [`crate::generations::iterations`]) in place of the revision after the last: the overlay holds
/// those iterations, a record that reads as it did keeps the one it had, and one that changed, is
/// new or is deleted goes into the last of them. So a client holding any earlier generation is
/// sent what changed since, and nothing else.
///
/// # Errors
/// As [`revise`], and [`ReviseError::Numbering`] for a last overlay whose iterations are not
/// among `numbered`'s.
#[allow(clippy::too_many_lines)]
pub fn revise_at(
    base: &DatFile,
    last: Option<&Layer>,
    fresh: Option<&Layer>,
    path: &Path,
    base_name: &str,
    world_key: &str,
    numbered: Option<&[u32]>,
) -> Result<Revised, ReviseError> {
    let base = base.base();
    for l in [last, fresh].into_iter().flatten() {
        if l.manifest().exact_iterations {
            return Err(ReviseError::OwnIterations(l.path().to_path_buf()));
        }
    }
    let mut revisions: Vec<u32> = last
        .map(|l| l.own_iterations().to_vec())
        .unwrap_or_default();
    let first = crate::decompose::revision_over(&base);
    let mut next = revisions.last().map_or(first, |r| (r + 1).max(first));
    if let Some(list) = numbered.filter(|l| !l.is_empty()) {
        if let Some(l) = last.filter(|_| !revisions.iter().all(|r| list.contains(r))) {
            return Err(ReviseError::Numbering {
                path: l.path().to_path_buf(),
                held: revisions,
                wanted: list.to_vec(),
            });
        }
        next = *list.last().expect("not empty");
    }
    let mut tombstones: BTreeMap<(u32, u32), u32> = last
        .map(|l| {
            l.tombstones()
                .iter()
                .map(|t| ((t.id, t.mask), t.iteration))
                .collect()
        })
        .unwrap_or_default();
    let mut puts: BTreeMap<u32, Put> = BTreeMap::new();
    let mut out = Revised::default();
    let layers: Vec<&Layer> = [last, fresh].into_iter().flatten().collect();
    for raw in touched(&base, &layers) {
        let id = DataId(raw);
        let was = view(&base, last, id)?;
        let now = view(&base, fresh, id)?;
        if was == now {
            // As it was: the last overlay's record of it, in its revision, or its deletion.
            if let (Some(e), Some(bytes)) = (last.and_then(|l| l.record(id)), was) {
                puts.insert(
                    raw,
                    Put {
                        bytes,
                        version: version_of(e.bits),
                        iteration: e.iteration,
                        date: e.date,
                    },
                );
                out.kept += 1;
            }
            continue;
        }
        match now {
            Some(bytes) => {
                let (version, date) = fresh
                    .and_then(|l| l.record(id))
                    .or_else(|| base.base_entry(id))
                    .map_or((1, 0), |e| (version_of(e.bits), e.date));
                puts.insert(
                    raw,
                    Put {
                        bytes,
                        version,
                        iteration: next,
                        date,
                    },
                );
                // A deletion of this id alone no longer stands; the record is read over any other.
                tombstones.remove(&(raw, 0));
                out.changed += 1;
            }
            None => {
                tombstones.insert((raw, 0), next);
                out.deleted += 1;
            }
        }
    }
    if out.changed + out.deleted > 0 {
        if !revisions.contains(&next) {
            revisions.push(next);
        }
        out.revision = Some(next);
    }
    if let Some(list) = numbered.filter(|l| !l.is_empty() && (last.is_some() || fresh.is_some())) {
        // Every iteration of the generation, unbroken, whatever changed.
        revisions = list.to_vec();
    }
    if path.is_file() {
        std::fs::remove_file(path).map_err(DatError::from)?;
    }
    if revisions.is_empty() {
        return Ok(out);
    }
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(DatError::from)?;
    }
    let mut w = OverlayWriter::open_or_create(path, &base, base_name, world_key, 0)?;
    // The deletions first: a family deletion takes the overlay's own records of the family with it,
    // and those it keeps are put over it.
    for ((raw, mask), iteration) in &tombstones {
        w.tombstone(DataId(*raw), *mask, *iteration)?;
    }
    for (raw, p) in &puts {
        w.put(DataId(*raw), &p.bytes, p.version, p.iteration, p.date)?;
    }
    for r in &revisions {
        w.add_iteration(*r, 0)?;
    }
    w.flush(0)?;
    out.revisions = revisions;
    Ok(out)
}

/// [`revise`] for each file of `bases` (each base file with the file it is): the overlay folder
/// `fresh` written into `out` as the revision after the folder `last`. Each overlay must belong to
/// the world `world_key` and lie over its base. A file's base name is the one its overlays record,
/// else the file's own name.
///
/// # Errors
/// As [`revise`], and an overlay of another world or made against other files
/// ([`OverlayError::OtherWorld`], [`OverlayError::BaseMismatch`]).
pub fn revise_folder(
    bases: &[(ModernDat, DatFile)],
    last: Option<&OverlayDir>,
    fresh: &OverlayDir,
    out: &OverlayDir,
    world_key: &str,
) -> Result<Vec<(ModernDat, Revised)>, ReviseError> {
    revise_folder_at(bases, last, fresh, out, world_key, None)
}

/// [`revise_folder`], each file numbered as generation `generation` of its overlay's content
/// ([`revise_at`] with [`crate::generations::iterations`] over the file's own): a client is sent
/// only the records that changed since the generation it holds.
///
/// # Errors
/// As [`revise_folder`], and [`ReviseError::Numbering`].
pub fn revise_folder_at(
    bases: &[(ModernDat, DatFile)],
    last: Option<&OverlayDir>,
    fresh: &OverlayDir,
    out: &OverlayDir,
    world_key: &str,
    generation: Option<u32>,
) -> Result<Vec<(ModernDat, Revised)>, ReviseError> {
    let mut done = Vec::new();
    for (t, base) in bases {
        let last = match last {
            Some(dir) => dir.layer_over(*t, base, Some(world_key))?,
            None => None,
        };
        let fresh = fresh.layer_over(*t, base, Some(world_key))?;
        let base_name = fresh.as_ref().or(last.as_ref()).map_or_else(
            || t.file_name().to_owned(),
            |l| l.manifest().base_name.clone(),
        );
        let numbered = generation.map(|g| {
            crate::generations::iterations(crate::decompose::revision_over(&base.base()), g)
        });
        let revised = revise_at(
            base,
            last.as_ref(),
            fresh.as_ref(),
            &out.container(*t),
            &base_name,
            world_key,
            numbered.as_deref(),
        )?;
        done.push((*t, revised));
    }
    Ok(done)
}

/// One record laid over an overlay folder ([`lay_over_folder`]): the file it belongs to, its id
/// and its bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Laid {
    pub target: ModernDat,
    pub id: DataId,
    pub payload: Vec<u8>,
}

/// The file in a folder [`lay_over_folder`] wrote naming the overlay it was laid over: each of its
/// containers' layout ([`overlay::fingerprint`]), a line each.
pub const LAID_OVER: &str = ".laid-over";

/// What [`LAID_OVER`] says of the overlay folder `over`: each container's name and layout.
fn laid_over_text(over: &OverlayDir) -> Result<String, ReviseError> {
    let mut text = String::new();
    for t in ModernDat::ALL.into_iter().filter(|t| over.holds(*t)) {
        let file = over.open(t)?;
        text.push_str(overlay::container_name(t));
        text.push(' ');
        for b in overlay::fingerprint(&file) {
            let _ = write!(text, "{b:02x}");
        }
        text.push('\n');
    }
    Ok(text)
}

/// The file in a folder [`lay_over_folder`] wrote naming what it laid: each laid record by its
/// container, id and hash, and each of the other files it copied beside the overlay by its name and
/// hash, a line each.
pub const LAID_RECORDS: &str = ".laid-records";

/// What [`LAID_RECORDS`] says of `records` laid over the folder `over`.
fn laid_records_text(over: &Path, records: &[Laid]) -> Result<String, ReviseError> {
    let hex = |h: [u8; 32]| {
        h.iter().fold(String::new(), |mut s, b| {
            let _ = write!(s, "{b:02x}");
            s
        })
    };
    let mut lines: BTreeMap<String, String> = BTreeMap::new();
    for r in records {
        let container = overlay::container_name(r.target);
        lines.insert(
            format!("{container} {:08X}", r.id.raw()),
            hex(overlay::record_hash(&r.payload)),
        );
    }
    let containers: Vec<&str> = ModernDat::ALL
        .iter()
        .map(|t| overlay::container_name(*t))
        .collect();
    for e in std::fs::read_dir(over).map_err(DatError::from)? {
        let e = e.map_err(DatError::from)?;
        let n = e.file_name().to_string_lossy().into_owned();
        if e.path().is_file() && !containers.contains(&n.as_str()) {
            let bytes = std::fs::read(e.path()).map_err(DatError::from)?;
            lines.insert(format!("file {n}"), hex(overlay::record_hash(&bytes)));
        }
    }
    Ok(lines.iter().fold(String::new(), |mut s, (k, v)| {
        let _ = writeln!(s, "{k} {v}");
        s
    }))
}

/// The records a [`LAID_RECORDS`] text names, by container and id, with their hashes.
fn laid_records_of(text: &str) -> BTreeMap<(String, u32), String> {
    text.lines()
        .filter_map(|l| {
            let mut w = l.split(' ');
            let (container, id, hash) = (w.next()?, w.next()?, w.next()?);
            let id = u32::from_str_radix(id, 16).ok()?;
            (container != "file").then(|| ((container.to_owned(), id), hash.to_owned()))
        })
        .collect()
}

/// The overlay folder `over` with `records` laid over it, written into `out` as the revision after
/// the one served from `out` before (when `out` holds this world's overlay laid over this very
/// `over`, as its [`LAID_OVER`] says), else after `over` itself: what `over` holds keeps its
/// iterations, and a record that reads otherwise than it did, or is new, goes into the next
/// revision, so a client that holds `over`, or the last layer served from `out`, is sent that
/// alone. An `over` built again since (a land rebuilt under the same number) is numbered after
/// itself, never after the layer laid over the land before it, so a client holding the land as it
/// is now is sent the laid records alone. The folder's other files are copied beside the overlay.
/// Each of `bases` is a base file with the file it is.
///
/// `out` laid over this `over` before, with the very records and files it would lay now (its
/// [`LAID_RECORDS`]), is left as it is: nothing is written. Laid over it with other records, only
/// the records that changed, or that are laid no more (read again as `over` reads them), are
/// written over the last served layer, in its next revision. Over another `over`, or with none
/// laid before (a reload's new folder), the records go over a copy of `over`, in the revision after
/// its own, as revising a fresh copy of it with them laid would write them. The whole overlay is
/// revised only over a layer this `over` served before that names none of the records it laid.
///
/// # Errors
/// A folder that is no overlay, a record of a file `bases` doesn't hold, the writer's and
/// [`revise_folder`]'s errors, and a folder that won't copy or replace.
#[allow(clippy::too_many_lines)]
pub fn lay_over_folder(
    bases: &[(ModernDat, DatFile)],
    over: &Path,
    records: &[Laid],
    out: &Path,
) -> Result<Vec<(ModernDat, Revised)>, ReviseError> {
    let io = |p: &Path, e: &std::io::Error| {
        ReviseError::Dat(DatError::Io(std::io::Error::new(
            e.kind(),
            format!("{}: {e}", p.display()),
        )))
    };
    let key = OverlayDir::new(over)?
        .world_key()
        .ok_or_else(|| OverlayError::NotOverlay(over.to_path_buf()))?;
    let name = out
        .file_name()
        .map_or_else(|| "overlay".into(), |n| n.to_string_lossy().into_owned());
    let fresh = out.with_file_name(format!(".{name}-fresh"));
    let next = out.with_file_name(format!(".{name}-next"));
    let containers: Vec<&str> = ModernDat::ALL
        .iter()
        .map(|t| overlay::container_name(*t))
        .collect();
    // The files of `from`: its containers, its other files, or both.
    let copy_files = |from: &Path, to: &Path, containers_too: bool, others: bool| {
        for e in std::fs::read_dir(from).map_err(|e| io(from, &e))? {
            let e = e.map_err(|e| io(from, &e))?;
            let n = e.file_name().to_string_lossy().into_owned();
            let container = containers.contains(&n.as_str());
            if !e.path().is_file() || (container && !containers_too) || (!container && !others) {
                continue;
            }
            std::fs::copy(e.path(), to.join(&n)).map_err(|err| io(&e.path(), &err))?;
        }
        Ok::<(), ReviseError>(())
    };
    let fresh_folder = |d: &Path| -> Result<(), ReviseError> {
        if d.exists() {
            std::fs::remove_dir_all(d).map_err(|e| io(d, &e))?;
        }
        std::fs::create_dir_all(d).map_err(|e| io(d, &e))
    };
    let laid_over = laid_over_text(&OverlayDir::new(over)?)?;
    let laid = laid_records_text(over, records)?;
    let served = out.is_dir()
        && OverlayDir::new(out)
            .ok()
            .and_then(|d| d.world_key())
            .is_some_and(|k| k == key)
        && std::fs::read_to_string(out.join(LAID_OVER)).is_ok_and(|t| t == laid_over);
    let held = served
        .then(|| std::fs::read_to_string(out.join(LAID_RECORDS)).ok())
        .flatten();
    if held.as_deref() == Some(laid.as_str()) {
        return Ok(Vec::new());
    }
    let result = (|| -> Result<Vec<(ModernDat, Revised)>, ReviseError> {
        let revised = match held {
            // Laid over this `over` before: the records that changed, over the last served layer.
            Some(held) => {
                fresh_folder(&next)?;
                copy_files(out, &next, true, false)?;
                lay_changes(bases, over, &next, records, &laid_records_of(&held), &key)?
            }
            // Laid over another `over`, or none before: the records over a copy of `over`, in
            // the revision after its own, as revising a fresh copy of it with them laid writes it.
            None if !served => {
                fresh_folder(&next)?;
                copy_files(over, &next, true, false)?;
                lay_changes(bases, over, &next, records, &BTreeMap::new(), &key)?
            }
            // Laid over this `over` by a server that kept no record of what it laid: the whole
            // overlay revised after the layer it served.
            None => {
                fresh_folder(&fresh)?;
                copy_files(over, &fresh, true, true)?;
                let fresh_dir = OverlayDir::new(&fresh)?;
                // Each file's records written at once, in one iteration after its own: a
                // container's manifest names every record it holds, so it is read and written
                // once a file.
                for target in ModernDat::ALL {
                    let mine: Vec<&Laid> = records.iter().filter(|r| r.target == target).collect();
                    if mine.is_empty() {
                        continue;
                    }
                    let base = base_of(bases, target)?;
                    let layer = fresh_dir.layer_over(target, base, Some(&key))?;
                    let base_name = layer.as_ref().map_or_else(
                        || target.file_name().to_owned(),
                        |l| l.manifest().base_name.clone(),
                    );
                    let iteration = layer
                        .as_ref()
                        .and_then(|l| l.iterations().last().copied())
                        .map_or_else(|| crate::decompose::revision_over(base), |i| i + 1);
                    let versions: Vec<u16> = mine
                        .iter()
                        .map(|r| laid_version(layer.as_ref(), base, r.id))
                        .collect();
                    drop(layer);
                    let mut w = fresh_dir.writer(target, base, &base_name, &key, 0)?;
                    for (r, version) in mine.iter().zip(versions) {
                        w.put(r.id, &r.payload, version, iteration, 0)?;
                    }
                    w.add_iteration(iteration, 0)?;
                    w.flush(0)?;
                }
                // Numbered after the last layer served from `out`, else after the folder it lies
                // over.
                let revise = |last: &Path| {
                    fresh_folder(&next)?;
                    revise_folder(
                        bases,
                        Some(&OverlayDir::new(last)?),
                        &OverlayDir::new(&fresh)?,
                        &OverlayDir::new(&next)?,
                        &key,
                    )
                };
                match revise(out) {
                    Ok(r) => r,
                    Err(_) => revise(over)?,
                }
            }
        };
        copy_files(over, &next, false, true)?;
        for (marker, text) in [(LAID_OVER, &laid_over), (LAID_RECORDS, &laid)] {
            let path = next.join(marker);
            std::fs::write(&path, text).map_err(|e| io(&path, &e))?;
        }
        if out.exists() {
            std::fs::remove_dir_all(out).map_err(|e| io(out, &e))?;
        }
        std::fs::rename(&next, out).map_err(|e| io(out, &e))?;
        Ok(revised)
    })();
    for d in [&fresh, &next] {
        let _ = std::fs::remove_dir_all(d);
    }
    result
}

/// The base file of `target` among `bases`.
fn base_of(bases: &[(ModernDat, DatFile)], target: ModernDat) -> Result<&DatFile, ReviseError> {
    bases
        .iter()
        .find(|(t, _)| *t == target)
        .map(|(_, f)| f)
        .ok_or_else(|| OverlayError::NotOverlay(PathBuf::from(target.file_name())).into())
}

/// The version a laid record `id` is written with: the one the overlay `layer` holds it at, else
/// the base's.
fn laid_version(layer: Option<&Layer>, base: &DatFile, id: DataId) -> u16 {
    layer
        .and_then(|l| l.record(id).copied())
        .or_else(|| base.base().entry(id).copied())
        .map_or(1, |e| u16::try_from(e.bits & 0xFFFF).unwrap_or(1).max(1))
}

/// The laid records of `records` that differ from the ones laid before (`held`, by container and
/// id with their hashes), and those laid before and no more, read again as `over` reads them,
/// written over the last served layer in `next` in its next revision: what [`revise_folder`] would
/// write of a fresh copy of `over` with `records` laid over it, without reading the rest.
fn lay_changes(
    bases: &[(ModernDat, DatFile)],
    over: &Path,
    next: &Path,
    records: &[Laid],
    held: &BTreeMap<(String, u32), String>,
    key: &str,
) -> Result<Vec<(ModernDat, Revised)>, ReviseError> {
    let hex = |h: [u8; 32]| {
        h.iter().fold(String::new(), |mut s, b| {
            let _ = write!(s, "{b:02x}");
            s
        })
    };
    let over_dir = OverlayDir::new(over)?;
    let next_dir = OverlayDir::new(next)?;
    let mut done = Vec::new();
    for target in ModernDat::ALL {
        let container = overlay::container_name(target);
        let now: BTreeMap<u32, &Laid> = records
            .iter()
            .filter(|r| r.target == target)
            .map(|r| (r.id.raw(), r))
            .collect();
        let changed: Vec<&Laid> = now
            .values()
            .copied()
            .filter(|r| {
                held.get(&(container.to_owned(), r.id.raw()))
                    != Some(&hex(overlay::record_hash(&r.payload)))
            })
            .collect();
        let gone: Vec<u32> = held
            .keys()
            .filter(|(c, id)| c == container && !now.contains_key(id))
            .map(|(_, id)| *id)
            .collect();
        if changed.is_empty() && gone.is_empty() {
            continue;
        }
        let base = base_of(bases, target)?;
        let plain = base.base();
        let land = over_dir.layer_over(target, base, Some(key))?;
        let last = next_dir.layer_over(target, base, Some(key))?;
        let base_name = last.as_ref().or(land.as_ref()).map_or_else(
            || target.file_name().to_owned(),
            |l| l.manifest().base_name.clone(),
        );
        let first = crate::decompose::revision_over(&plain);
        let iteration = last
            .as_ref()
            .and_then(|l| l.own_iterations().last().copied())
            .map_or(first, |r| (r + 1).max(first));
        let mut puts = Vec::new();
        let mut deletions = Vec::new();
        for r in &changed {
            // What the layer written over reads as it is already stays in its revision.
            if view(&plain, last.as_ref(), r.id)?.as_deref() == Some(r.payload.as_slice()) {
                continue;
            }
            puts.push((
                r.id,
                r.payload.clone(),
                laid_version(land.as_ref(), base, r.id),
            ));
        }
        // Laid no more: as the land reads it, its own or the base's, else gone.
        for raw in &gone {
            let id = DataId(*raw);
            let now = view(&plain, land.as_ref(), id)?;
            if view(&plain, last.as_ref(), id)? == now {
                continue;
            }
            match now {
                Some(bytes) => {
                    let version = land
                        .as_ref()
                        .and_then(|l| l.record(id))
                        .or_else(|| plain.base_entry(id))
                        .map_or(1, |e| version_of(e.bits));
                    puts.push((id, bytes, version));
                }
                None => deletions.push(id),
            }
        }
        drop((land, last));
        if puts.is_empty() && deletions.is_empty() {
            continue;
        }
        let mut w = next_dir.writer(target, base, &base_name, key, 0)?;
        for id in &deletions {
            w.tombstone(*id, 0, iteration)?;
        }
        for (id, bytes, version) in &puts {
            w.put(*id, bytes, *version, iteration, 0)?;
        }
        w.add_iteration(iteration, 0)?;
        let revisions = w.iterations()?;
        w.flush(0)?;
        done.push((
            target,
            Revised {
                revision: Some(iteration),
                revisions,
                changed: puts.len(),
                deleted: deletions.len(),
                kept: 0,
            },
        ));
    }
    Ok(done)
}
