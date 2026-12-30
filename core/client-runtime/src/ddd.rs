//! The client cache's DDD (dynamic data download) half: receive, validate, and store a dat patch.
//!
//! The writer is `dereth_dat::write::DatWriter`; this is the protocol on top of it.
//! `dereth_client_net::client_session` decodes the five messages and hands them over as
//! [`dereth_client_net::client_session::DddEvent`]; [`crate::app::App`] routes each one here.
//!
//! # The native state machine
//!
//! One switch on the leading opcode dispatches every blob on queue 5
//! (the client-cache queue). The switch covers
//! `0xF7E2 .. 0xF7EB` (ten cases, indexed by `et - 0xF7E2`):
//!
//! | opcode | name | dispatch behavior |
//! |---|---|---|
//! | `0xF7E2` | `DDD_DataMessage` | deserialize; during interrogation track the early resource and compressed size, queue its save, then report data downloaded |
//! | `0xF7E4` | `DDD_ErrorMessage` | Fail the outstanding asynchronous get. **Nothing is written.** |
//! | `0xF7E5` | `DDD_InterrogationMessage` | answer with `0xF7E6` |
//! | `0xF7E7` | `DDD_BeginDDDMessage` | enter patching state, retain missing iterations, report expected bytes minus early saves |
//! | `0xF7EA` | `DDD_OnEndDDD` | finish the patch |
//! | `0xF7EB` | `DDD_EndDDDMessage` | report patching pending — "wait", *not* "end" |
//!
//! `0xF7E3 DDD_RequestDataMessage` is **not** part of this exchange at all. Its only producer is
//! the asynchronous-cache hook for "the disk controller
//! does not have this object" — a run-time cache miss, which is why ACE registers its handler on
//! `SessionState.WorldConnected` and answers only `LandBlock`, `LandBlockInfo` and `EnvCell`.
//! [`dereth_client_net::client_session::Session::request_ddd_data`] is that producer; see `request_message`.
//!
//! # What a patch does to the dat
//!
//! Asynchronous message saving queues a save request. The cache worker builds the disk entry
//! from the request and calls the data writer. The field mapping, checked against retail: the
//! version is shifted left 16 bits into the entry's flag word, the resource id becomes the entry's
//! id, and the iteration becomes the entry's iteration. The worker also passes the save flags and
//! cache payload.
//!
//! The message's compressed flag selects save flags `0xC` when set and `1` otherwise. The writer switches on
//! `flags & 7`, so that is **case 4 (decompress) or case 1 (store as-is)** — never case 2 or 3, the
//! compressing ones. A patched record therefore lands uncompressed, exactly like every one of
//! the 887,455 records already in the retail files.
//!
//! # Where a patch goes: the world's overlay
//!
//! **A deliberate divergence from retail** (client divergence CD-031). Retail saves every record
//! into its own data files. This client never writes the files a player installed: every record,
//! purge and iteration a server sends goes into that world's overlay folder
//! ([`dereth_dat::overlay`]), one container per file, and the world is read through the overlay
//! laid over the locked files. A purge is a tombstone there, not a deletion: a landblock purge
//! hides the whole landblock family, a record purge one record. The iterations the client reports
//! are the locked files' and the overlay's together, so a server's ordinary patch logic carries an
//! overlay's revisions as it would retail's. An overlay is only ever laid over the files it was
//! made against: one made against other files than those in use now is thrown away, and the
//! world patches the files in use afresh.
//!
//! **The overlay extension.** With a server that knows it (Empyrean), the client receives the
//! world's overlay manifest (`0xF7EC`) before the patch: the world's name, the base each file's
//! overlay was made against, and every record's SHA-256 and every deletion. The client refuses an
//! overlay made against another base, a world on its blocklist, and a folder holding another
//! world's overlay, and it refuses any record whose bytes are not the ones the manifest names; a
//! refused world is not played ([`crate::world_overlay`]). A run that keeps a folder for each world
//! at its server answers with the lists of the world the server served last and names it; a world
//! that names itself as another is written in its own folder from then on, and the server asks
//! again, so the answer it patches from is that world's.
//! Without the extension (a stock ACE server) the patch is retail's, into the overlay all the same.
//!
//! # The safety rails that are not native's
//!
//! All deliberate, all reported rather than silent:
//!
//! 1. The locked files are never opened for writing; the patch's only writer is the overlay's.
//!    `DatWriter::open` also refuses any path in a directory declared read-only with
//!    `dereth_dat::protect_install`, which the client and headless binaries declare their data
//!    folders to be.
//! 2. A record's `DataID` must route to the dat file the message names it for — a portal id
//!    offered for the language dat is refused. Native checks nothing: the save is handed the
//!    disk controller the qualified id selects and stores whatever it is given.
//! 3. A compressed flag byte that is neither 0 nor 1 is refused. That one *is* native, in a
//!    roundabout way: archive decoding raises an error for any other value, and the per-frame
//!    update's guard, which saves only while flag bit 2 is clear, then skips the save *and* the
//!    notify.
//! 4. The overlay's own records (`0xFFFF0002` tombstones, `0xFFFF0003` manifest) are never taken
//!    from the wire.
//!
//! # A refused record ends the game
//!
//! Native ends a patch only once every pending record has saved, and never asks for one again, so
//! a record that is not written would leave the patch screen up forever. A record whose save
//! fails as native's does (no file is open for it, its version is 0, the write fails) ends the game
//! with string 207, as native's does. A record this client can't read (a short payload, a
//! compressed flag past 1: native drops the message and waits; or, sent in parts, parts that do not
//! make the record they name), and one native would save but this client refuses (an id that
//! belongs in another file, one of the overlay's own records, a version too large for the entry, a
//! stream that does not inflate, bytes the world's manifest does not name), end it too, in this
//! client's own words (`UNREADABLE_DATA`; client divergences CD-unreadable-update-ends-the-game
//! and CD-refused-update-ends-the-game): the world sends the same bytes every time, and nothing this
//! client cannot trust is written. Nothing is written after the record that ends it. A refused
//! world's records end nothing: its refusal ends the session. See `DddRefusal::ending`.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use dereth_dat::overlay::{OverlayDir, OverlayError, OverlayWriter};
use dereth_dat::write::SaveOutcome;
use dereth_dat::{DatError, DatFile, DatKind, RetailDatStore};
use dereth_primitives::DataId;
use dereth_protocol::admin::{
    DddBeginDdd, DddData, DddDataPart, DddError, DddOverlayManifest, DddRequestData,
    OverlayFileManifest,
};

use crate::world_overlay::Refusal;

/// The `0xFFFF0000` mask used for a type-1 purge, which removes the whole landblock
/// family containing the named record.
pub const LANDBLOCK_MASK: u32 = 0xFFFF_0000;

/// Which of the four containers a message's dat-file type and id pair names: the retail file
/// itself.
pub use dereth_dat::ModernDat as DatTarget;

/// `DDDManager.HiFi_String_As_Int` — the four bytes of `"HiFi"` read as a little-endian int.
pub const HIFI: u32 = u32::from_le_bytes(*b"HiFi");

/// The file a wire `(type, id)` pair names, or `None` for a pair no dat file answers to.
///
/// The pairs are `MasterDBMap`'s and are the same on both sides of the wire: ACE's
/// `GameMessageDDDDataMessage` writes exactly these
/// (ACE's `Source/ACE.Server/Network/GameMessages/Messages/GameMessageDDDDataMessage.cs`),
/// and `DDDHandler.DDD_InterrogationResponse` reads them back the same way: `(0, 1)` is
/// `client_portal.dat`, `(1, 2)` `client_cell_1.dat`, `(1, 3)` `client_local_English.dat` and
/// `("HiFi", 1)` `client_highres.dat`.
#[must_use]
pub fn target_from_wire(dat_file_type: u32, dat_file_id: u32) -> Option<DatTarget> {
    match (dat_file_type, dat_file_id) {
        (0, 1) => Some(DatTarget::Portal),
        (1, 2) => Some(DatTarget::Cell),
        (1, 3) => Some(DatTarget::Local),
        (HIFI, 1) => Some(DatTarget::HighRes),
        _ => None,
    }
}

/// Why a `DDD_DataMessage`, or a record sent in parts, was not written.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum DddRefusal {
    /// The revision's `(dat_file_type, dat_file_id)` names no file this client has open. Native
    /// skips the revision entirely (the begin-request worker accepts only file types below 4).
    UnknownDatFile {
        dat_file_type: u32,
        dat_file_id: u32,
    },
    /// Cache-record deserialization windows exactly `data_size` bytes *including*
    /// the size dword, so the payload that follows must be `data_size - 4` long. Anything else and
    /// reading the payload fails, the archive error latch trips, and the per-frame update drops
    /// the message.
    BadLength { declared: u32, actual: usize },
    /// Object serialization accepts only 0 or 1.
    BadCompressedFlag(u8),
    /// Saving a data record refuses version 0 outright.
    ZeroVersion,
    /// The directory entry's version field is 16 bits; retail carries 1, 2 or 3.
    VersionTooLarge(u32),
    /// A safety rail, not native: the id does not belong in the file the message named.
    WrongDatFile {
        id: u32,
        named: DatTarget,
        belongs: Option<DatKind>,
    },
    /// Disk decompression answered false.
    Decompress(String),
    /// One of the overlay's own records, which no server may send.
    ReservedId(u32),
    /// The record's bytes are not the ones the world's overlay manifest names.
    HashMismatch { id: u32 },
    /// The world's overlay was refused (blocked, made against another base, another world's
    /// folder, or no overlay folder at all), so nothing of this world is written.
    OverlayRefused(String),
    /// The overlay's writer failed: the disk or the browser's storage is full, or the file could
    /// not be written. Native's save fails the same way ([`Self::ending`]).
    Write(String),
    /// The file is in a read-only retail install, which this client never writes
    /// ([`DatError::RetailDatRefused`]).
    RetailInstallKept(String),
    /// Every part of the record `id`, sent in `parts` parts, has come, and together they do not
    /// read as a record ([`DddPatcher::on_data_part`]).
    PartsUnreadable { id: u32, parts: u32, why: String },
    /// Every part of the record `id`, sent in `parts` parts, has come, and together they make the
    /// record `made`, not the one they name.
    PartsMakeAnother { id: u32, parts: u32, made: u32 },
}

/// What the player is told when the world sent a record this client can't read, or one it won't
/// write ([`DddEnding::Unreadable`]).
pub const UNREADABLE_DATA: &str =
    "This world sent data the game can't read. The game will now end.";

/// How a refused record ends the game (`DddRefusal::ending`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DddEnding {
    /// Native's save of the record fails too, and the game ends as native's does, with string 207.
    FailedSave,
    /// The world sent a record this client can't read, or one native would save but this client
    /// won't write: the game ends in this client's own words (`UNREADABLE_DATA`).
    Unreadable,
}

impl DddEnding {
    /// What the player is told as the game ends.
    #[must_use]
    pub fn message(self) -> String {
        match self {
            Self::FailedSave => {
                crate::corestrings::display_string(crate::corestrings::ID_FAILED_TO_SAVE_DATA, &[])
            }
            Self::Unreadable => UNREADABLE_DATA.to_owned(),
        }
    }

    /// The error the run ends with, for the error stream and the crash report: what ended it, and
    /// `why`, the refusal.
    #[must_use]
    pub fn exit_message(self, why: &str) -> String {
        match self {
            Self::FailedSave => format!("a data record could not be saved: {why}"),
            Self::Unreadable => format!("the world sent a data record the game can't read: {why}"),
        }
    }
}

impl DddRefusal {
    /// How the record's refusal ends the game, as it does whenever the record is the world's to
    /// fix: waiting for it would never end. Native's save fails too when no file is open for the
    /// record, its version is 0, or the write fails ([`DddEnding::FailedSave`]). A record native
    /// could not read, and one native would save but this client refuses, end it in this client's
    /// own words ([`DddEnding::Unreadable`]). The world's overlay refused, which ends the session
    /// itself, and a read-only retail install are not the record's doing, and do not.
    #[must_use]
    pub fn ending(&self) -> Option<DddEnding> {
        match self {
            Self::UnknownDatFile { .. } | Self::ZeroVersion | Self::Write(_) => {
                Some(DddEnding::FailedSave)
            }
            // A message native drops unread, or parts that do not make the record they name
            // (client divergence CD-unreadable-update-ends-the-game).
            Self::BadLength { .. }
            | Self::BadCompressedFlag(_)
            | Self::PartsUnreadable { .. }
            | Self::PartsMakeAnother { .. } => Some(DddEnding::Unreadable),
            // A record native would save as it came (client divergence
            // CD-refused-update-ends-the-game).
            Self::VersionTooLarge(_)
            | Self::WrongDatFile { .. }
            | Self::Decompress(_)
            | Self::ReservedId(_)
            | Self::HashMismatch { .. } => Some(DddEnding::Unreadable),
            Self::OverlayRefused(_) | Self::RetailInstallKept(_) => None,
        }
    }
}

impl std::fmt::Display for DddRefusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::UnknownDatFile {
                dat_file_type,
                dat_file_id,
            } => {
                write!(
                    f,
                    "no dat file is open for ({dat_file_type:#X}, {dat_file_id})"
                )
            }
            Self::BadLength { declared, actual } => write!(
                f,
                "the record declares {declared} bytes (payload {}) and carries {actual}",
                declared.saturating_sub(4)
            ),
            Self::BadCompressedFlag(b) => write!(f, "the compressed flag is {b}, not 0 or 1"),
            Self::ZeroVersion => {
                write!(f, "the record has version 0, which the dat writer refuses")
            }
            Self::VersionTooLarge(v) => write!(
                f,
                "version {v} does not fit the directory entry's version field"
            ),
            Self::WrongDatFile { id, named, belongs } => {
                write!(
                    f,
                    "{id:#010X} belongs in {belongs:?}, not in {}",
                    named.file_name()
                )
            }
            Self::ReservedId(id) => write!(f, "{id:#010X} is one of the overlay's own records"),
            Self::HashMismatch { id } => write!(
                f,
                "{id:#010X} is not the record the world's overlay manifest names"
            ),
            Self::OverlayRefused(why) => write!(f, "the world's overlay is refused: {why}"),
            Self::RetailInstallKept(path) => {
                write!(
                    f,
                    "{path} is in a read-only retail install, which is never written"
                )
            }
            Self::Decompress(e) | Self::Write(e) => write!(f, "{e}"),
            Self::PartsUnreadable { id, parts, why } => write!(
                f,
                "record {id:#010X}'s {parts} part(s) do not read as a record ({why})"
            ),
            Self::PartsMakeAnother { id, parts, made } => write!(
                f,
                "record {id:#010X}'s {parts} part(s) make record {made:#010X}"
            ),
        }
    }
}

/// What [`DddPatcher::on_data`] did with one `DDD_DataMessage`.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum DataOutcome {
    /// The record is in the dat. `bytes` is the wire payload length: the compressed size
    /// reported by the data message to the DDD event notification.
    Applied {
        id: DataId,
        target: DatTarget,
        bytes: usize,
        save: SaveOutcome,
    },
    /// The save's never-downgrade rule fired: the stored iteration is newer. Native reports this
    /// as **success**, and so does this.
    RefusedOlderIteration { id: DataId, target: DatTarget },
    /// The server sent the file's iteration list (`0xFFFF0001`) as one of the revision's
    /// downloads. It counts as delivered and its bytes are not written: the list this client
    /// keeps is its own, added to as each revision completes. Native saves the server's copy and
    /// then writes its own list over it when the revision completes; keeping the server's bytes
    /// out means an interrupted patch cannot leave the file claiming iterations it never
    /// received.
    IterationListKept { target: DatTarget },
    /// Nothing was written.
    Refused(DddRefusal),
}

impl DataOutcome {
    /// Did the dat change?
    #[must_use]
    pub fn wrote(&self) -> bool {
        matches!(self, Self::Applied { .. })
    }
}

/// The name misspells "Received" exactly as the original does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DddPhase {
    /// Nothing has happened yet.
    Idle,
    /// `0xF7E5` arrived and `0xF7E6` went back. Records that arrive now are *early saves*.
    InterrogationReceved,
    /// `0xF7E7` arrived; the missing-iterations list is populated.
    Patching,
    /// The client has sent its own `0xF7EA`.
    EndSent,
    /// Patching is over.
    RunTime,
}

/// What the caller must do after handing an event over.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct DddAction {
    /// Send `0xF7EA DDD_OnEndDDD`. Retiring the last pending download does this when
    /// the pending-downloads list empties, and begin-request completion does
    /// it when there was nothing to download in the first place.
    pub send_end: bool,
    /// The record was refused in a way that ends the game (`DddRefusal::ending`,
    /// [`DddPatcher::ending`]): nothing more is to be written.
    pub ends_game: bool,
}

/// One revision the server says this client is missing.
#[derive(Debug, Clone)]
struct Revision {
    target: DatTarget,
    iteration: u32,
    /// How many of `IDsToDownload` have not landed yet.
    outstanding: usize,
    /// Set once the iteration has been added to the file's `0xFFFF0001` set.
    recorded: bool,
    /// This revision's purges could not be performed, so its iteration must **not** be recorded
    /// however many downloads land. The iteration set is what the server reads next login to
    /// decide what to send, so recording an iteration whose purges never happened would tell it a
    /// revision landed that did not, and it would never offer the revision again.
    ///
    /// It is set only when a purge fails -- which in a normal run is every one of them, because
    /// `DatWriter::open` refuses the retail client directory outright.
    blocked: bool,
    /// The ids the revision's own purges named, which the manifest's deletions do not write again.
    purged: Vec<u32>,
    /// Set once the manifest's deletions of this revision are written: at `0xF7E7` when the
    /// manifest came first, else when it comes.
    deletions_taken: bool,
}

/// What the whole exchange did, for the log line and for the caller's invalidation decision.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DddSummary {
    /// Records written.
    pub applied: u32,
    /// Records refused, for any reason.
    pub refused: u32,
    /// Records the server's iteration rule made a no-op.
    pub stale: u32,
    /// Files whose bytes changed. Empty means no invalidation is needed at all.
    pub changed: Vec<DatTarget>,
    /// Downloads the server promised in `0xF7E7` and never sent.
    pub still_pending: usize,
}

impl DddSummary {
    /// Is there anything for a reader to re-read?
    #[must_use]
    pub fn changed_anything(&self) -> bool {
        !self.changed.is_empty()
    }
}

/// Where a world's patch is written: its overlay folder, over the files the world reads.
#[derive(Debug, Clone)]
pub struct OverlayTarget {
    dir: OverlayDir,
    /// Each file the world reads, as it is on disk, and its name: what that file's overlay
    /// container is made against.
    bases: BTreeMap<DatTarget, (DatFile, String)>,
    /// The world the overlay belongs to: the manifest's name for it, else the folder's, else the
    /// name the client knows the server by.
    world_key: String,
    /// The server's folder, which keeps a folder for each world the server serves, and the name
    /// the client knows the server by (the name of a world that names none); `None` when the run
    /// keeps the one folder `dir`.
    each_world: Option<(PathBuf, String)>,
}

impl OverlayTarget {
    /// The overlay folder `dir` over the files `store` reads, for the world `world_key` (the
    /// folder's own world when it already holds an overlay).
    #[must_use]
    pub fn new(dir: OverlayDir, store: &RetailDatStore, world_key: &str) -> Self {
        let world_key = dir.world_key().unwrap_or_else(|| world_key.to_owned());
        let mut me = Self {
            dir,
            bases: BTreeMap::new(),
            world_key,
            each_world: None,
        };
        me.set_bases(store);
        me
    }

    /// This target as one world's folder in the server's folder `root`, which holds a folder for
    /// each world the server serves: `world` is the world this folder is for (its own name for it
    /// when it holds an overlay already), and `address` the name of a world that names none. When
    /// the server names another world, that world's folder takes this one's place.
    #[must_use]
    pub fn for_each_world_in(mut self, root: &Path, address: &str, world: &str) -> Self {
        if self.dir.world_key().is_none() {
            world.clone_into(&mut self.world_key);
        }
        self.each_world = Some((root.to_path_buf(), address.to_owned()));
        self
    }

    /// The overlay folder `dir` over the given base files, for the world `world_key`.
    #[must_use]
    pub fn with_bases(
        dir: OverlayDir,
        bases: impl IntoIterator<Item = (DatTarget, DatFile)>,
        world_key: &str,
    ) -> Self {
        let world_key = dir.world_key().unwrap_or_else(|| world_key.to_owned());
        let bases = bases
            .into_iter()
            .map(|(t, f)| {
                let name = f
                    .path()
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();
                (t, (f.base(), name))
            })
            .collect();
        Self {
            dir,
            bases,
            world_key,
            each_world: None,
        }
    }

    /// Read the base files again from `store` (after it was reopened, or the high-resolution
    /// file was granted).
    pub fn set_bases(&mut self, store: &RetailDatStore) {
        self.bases.clear();
        for t in DatTarget::ALL {
            if let Some(f) = store.target_file(t) {
                let name = f
                    .path()
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();
                self.bases.insert(t, (f.base(), name));
            }
        }
    }

    #[must_use]
    pub fn dir(&self) -> &OverlayDir {
        &self.dir
    }

    #[must_use]
    pub fn world_key(&self) -> &str {
        &self.world_key
    }

    /// The base file `target` names, as it is on disk.
    #[must_use]
    pub fn base(&self, target: DatTarget) -> Option<&DatFile> {
        self.bases.get(&target).map(|(f, _)| f)
    }
}

/// The client cache's DDD state, its writers, and the bookkeeping the protocol needs.
///
/// One per client. Holds an overlay writer per file it has actually had to write to, opened
/// lazily — so a session with no patch never opens a container for writing at all, and the common
/// case costs nothing.
#[derive(Debug)]
pub struct DddPatcher {
    target: Option<OverlayTarget>,
    /// The lands this computer built ([`crate::config::Config::dat_overlays`]), in order: a world
    /// on one of them starts its folder from the first that is that land.
    dat_overlays: Vec<PathBuf>,
    /// Which side is behind, when the server's world is a land this computer has another of: said
    /// after the server's refusal.
    land_hint: Option<String>,
    /// Why this world's overlay is refused, when it is: nothing is written and the patch ends at
    /// once. The log's words, then the player's.
    overlay_refused: Option<String>,
    overlay_refusal: Option<Refusal>,
    /// The record hashes the world's overlay manifest names, by file and id.
    expected: BTreeMap<(DatTarget, u32), [u8; 32]>,
    /// The single-record deletions the manifest names, by file and revision.
    manifest_tombstones: BTreeMap<(DatTarget, u32), Vec<(u32, u32)>>,
    /// The world keys whose overlays the player refuses.
    blocklist: BTreeSet<String>,
    /// The overlay containers this patcher made, which a refusal takes away again: they hold only
    /// what this session wrote.
    created: BTreeSet<DatTarget>,
    /// The records written before the manifest arrived (they may come ahead of it), checked
    /// against it when it does.
    unchecked: Vec<(DatTarget, u32)>,
    /// Whether the manifest has arrived.
    manifest_seen: bool,
    /// The world has named itself without its files since the server's question: its manifest is
    /// still to come with the patch.
    manifest_due: bool,
    /// The parts of a manifest sent in parts that have arrived, by index, until all of them have.
    manifest_parts: BTreeMap<u32, DddOverlayManifest>,
    /// The parts of each record sent in parts that have arrived, by the record's file and id,
    /// until all of its parts have.
    record_parts: BTreeMap<(u32, u32, u32), RecordParts>,
    /// Nothing is pending, and the `0xF7EA` waits for the manifest: one that is due, or the rest
    /// of one sent in parts.
    end_held: bool,
    /// When, by the caller's clock, the `0xF7EA` was first seen waiting since the last part came
    /// in ([`Self::end_if_parts_stall`]).
    end_held_since: Option<std::time::Duration>,
    /// When, by the caller's clock, the last part of the manifest to come in was first seen here
    /// ([`Self::parts_quiet_for`]).
    parts_quiet_since: Option<std::time::Duration>,
    /// The manifest comes in parts: at least one has come in, whether or not all have.
    parts_came: bool,
    /// The files a manifest that came after the patch's end wrote deletions to, for the caller to
    /// read again.
    late_changed: BTreeSet<DatTarget>,
    /// The world whose iteration lists the last answer to the server's question carried, when it
    /// named one.
    answered: Option<String>,
    /// The folder changed to the world's own when the world named itself, for the caller to lay
    /// over the files.
    switched: bool,
    /// The world named itself as another than the one the answer carried, and the server is to
    /// ask again.
    asked_again: bool,
    /// The files whose overlay carries the world's own iteration list, by the manifest: their
    /// records are the world's whatever iteration the base has of them.
    exact: BTreeSet<DatTarget>,
    /// Of those, the files whose manifest lists only what is new since the iterations the client
    /// said it holds: what it does not name is kept.
    additions: BTreeSet<DatTarget>,
    phase: DddPhase,
    writers: BTreeMap<DatTarget, OverlayWriter>,
    /// The missing iterations.
    revisions: Vec<Revision>,
    /// The pending downloads, keyed the way the wire keys it: the id, per file. Native's key is the
    /// whole `QualifiedDataID`, but the id serializer shows the type is **derived locally**
    /// and never sent, so the id is the whole of the wire key.
    pending: BTreeMap<(DatTarget, u32), usize>,
    /// The early saves — records that arrived between the interrogation and `0xF7E7`.
    early: Vec<(DatTarget, u32)>,
    /// The early-save byte count, which the begin handler subtracts from the byte count it shows
    /// the player.
    early_bytes: u64,
    /// The run-time gets this client has a `0xF7E3` outstanding
    /// for, keyed by `QualifiedDataID` exactly as native's hash is.
    gets: BTreeSet<(u32, u32)>,
    /// Records that arrived as the answer to one of those gets, for the caller's re-seed.
    resupplied: Vec<DataId>,
    /// Gets a `0xF7E4` failed, for the caller to forget so the next miss can ask again.
    failed: Vec<DataId>,
    changed: BTreeSet<DatTarget>,
    applied: u32,
    refused: u32,
    /// How the first record whose refusal ends the game ends it, and why it was refused
    /// (`DddRefusal::ending`).
    ending: Option<(DddEnding, String)>,
    stale: u32,
    notices: Vec<String>,
}

/// A `0xF7E2 DDD_DataMessage` made ready to apply off the frame loop ([`decode`]): the record as it
/// came, its payload inflated when it came compressed, and the payload's hash. A record that does
/// not decode carries neither, and is refused when it is applied, as it would have been.
#[derive(Debug)]
pub struct Decoded {
    pub record: Box<DddData>,
    pub inflated: Option<Vec<u8>>,
    pub hash: Option<[u8; 32]>,
}

impl std::ops::Deref for Decoded {
    type Target = DddData;

    fn deref(&self) -> &DddData {
        &self.record
    }
}

impl Decoded {
    /// The bytes it holds: the record's as they came, and its inflated payload.
    #[must_use]
    pub fn held(&self) -> usize {
        self.record.data.len() + self.inflated.as_ref().map_or(0, Vec::len)
    }
}

/// What [`decode`] did ahead of the patcher, which it takes in place of doing it again.
#[derive(Debug, Default)]
struct Ready {
    inflated: Option<Vec<u8>>,
    hash: Option<[u8; 32]>,
}

/// Decode `record` for the patcher, where it is cheap to wait (the patch stream's own thread):
/// inflate a compressed one and hash its payload. One whose compressed flag or length the patcher
/// would refuse, or whose stream does not inflate, is left for the patcher to refuse.
#[must_use]
pub fn decode(record: Box<DddData>) -> Decoded {
    let sound = u64::from(record.data_size) == record.data.len() as u64 + 4;
    let (inflated, hash) = match record.compressed {
        1 if sound => match dereth_dat::inflate::decompress_ddd_record(&record.data) {
            Ok(p) => {
                let h = dereth_dat::overlay::record_hash(&p);
                (Some(p), Some(h))
            }
            Err(_) => (None, None),
        },
        0 if sound => (None, Some(dereth_dat::overlay::record_hash(&record.data))),
        _ => (None, None),
    };
    Decoded {
        record,
        inflated,
        hash,
    }
}

/// The most parts a manifest sent in parts may have: far past any world's (a part carries
/// about 95,000 records), and a bound on what a server can make the client hold.
pub const MOST_MANIFEST_PARTS: u32 = 4096;

/// The most parts a record sent in parts may have: far past any world's record (the largest
/// known, New Dereth's region, is 59 MB, eight parts of 8 MiB), and with [`MOST_RECORD_BYTES`]
/// a bound on what a server can make the client hold.
pub const MOST_RECORD_PARTS: u32 = 256;
/// The most bytes one record's parts may hold together; see [`MOST_RECORD_PARTS`].
pub const MOST_RECORD_BYTES: usize = 1 << 30;

/// The parts of one record sent in parts that have come: how many it has, each part's bytes by its
/// index, and their bytes together.
#[derive(Debug, Default)]
struct RecordParts {
    count: u32,
    parts: BTreeMap<u32, Vec<u8>>,
    bytes: usize,
}

/// The manifest `parts` make, taken in index order: the first part's world and byte count, and
/// each file's records, deletions and revisions from every part that names it, in order.
fn join_manifest(parts: BTreeMap<u32, DddOverlayManifest>) -> DddOverlayManifest {
    let mut joined = DddOverlayManifest::default();
    for (index, part) in parts {
        if index == 0 {
            joined.world_key = part.world_key;
            joined.total_bytes = part.total_bytes;
        }
        for f in part.files {
            match joined
                .files
                .iter_mut()
                .find(|j| (j.dat_file_type, j.dat_file_id) == (f.dat_file_type, f.dat_file_id))
            {
                Some(j) => {
                    j.revisions.extend(f.revisions);
                    j.records.extend(f.records);
                    j.tombstones.extend(f.tombstones);
                }
                None => joined.files.push(f),
            }
        }
    }
    joined
}

/// Whether a file's part of a manifest lists only what is new since the iterations the client said
/// it holds, as a relay to a server that patches that way sends it, rather than all the world's
/// overlay holds. Such a list starts past the base's own iterations; one that starts at them is the
/// whole list. A manifest that names its base's records is always whole.
fn lists_additions(f: &OverlayFileManifest, base: &DatFile) -> bool {
    if !f.exact_iterations || f.base_records.is_some() {
        return false;
    }
    let own = dereth_dat::overlay::base_iterations(base);
    let count = u32::try_from(own.len()).unwrap_or(u32::MAX);
    f.base_iterations != count && own.iter().max() != Some(&f.base_iterations)
}

impl DddPatcher {
    /// A patcher writing into `target`, the world's overlay; with none, every record is refused.
    #[must_use]
    pub fn new(target: Option<OverlayTarget>) -> Self {
        Self {
            target,
            overlay_refused: None,
            overlay_refusal: None,
            expected: BTreeMap::new(),
            manifest_tombstones: BTreeMap::new(),
            blocklist: BTreeSet::new(),
            dat_overlays: Vec::new(),
            land_hint: None,
            created: BTreeSet::new(),
            unchecked: Vec::new(),
            manifest_seen: false,
            manifest_due: false,
            manifest_parts: BTreeMap::new(),
            record_parts: BTreeMap::new(),
            end_held: false,
            end_held_since: None,
            parts_quiet_since: None,
            parts_came: false,
            late_changed: BTreeSet::new(),
            answered: None,
            switched: false,
            asked_again: false,
            exact: BTreeSet::new(),
            additions: BTreeSet::new(),
            phase: DddPhase::Idle,
            writers: BTreeMap::new(),
            revisions: Vec::new(),
            pending: BTreeMap::new(),
            early: Vec::new(),
            early_bytes: 0,
            gets: BTreeSet::new(),
            resupplied: Vec::new(),
            failed: Vec::new(),
            changed: BTreeSet::new(),
            applied: 0,
            refused: 0,
            ending: None,
            stale: 0,
            notices: Vec::new(),
        }
    }

    /// The overlay folder patches go to, when there is one.
    #[must_use]
    pub fn dir(&self) -> Option<&Path> {
        self.target.as_ref().map(|t| t.dir.path())
    }

    /// Where patches go.
    #[must_use]
    pub fn target(&self) -> Option<&OverlayTarget> {
        self.target.as_ref()
    }

    /// Read the base files again from `store`.
    pub fn set_bases(&mut self, store: &RetailDatStore) {
        if let Some(t) = &mut self.target {
            t.set_bases(store);
        }
    }

    /// The world keys whose overlays are refused.
    pub fn set_blocklist(&mut self, keys: impl IntoIterator<Item = String>) {
        self.blocklist = keys.into_iter().collect();
        if let Some(t) = &self.target {
            if self.blocklist.contains(&t.world_key) {
                let world = t.world_key.clone();
                self.refuse(
                    Refusal::Blocked {
                        world: world.clone(),
                    },
                    format!("the world {world:?} is on the overlay blocklist"),
                );
            }
        }
    }

    /// Whether this run keeps the world's overlay: it has a folder to write the world's patches
    /// into. A run with none refuses every patch.
    #[must_use]
    pub fn keeps_overlay(&self) -> bool {
        self.target.is_some()
    }

    /// Why this world's overlay is refused, when it is.
    #[must_use]
    pub fn refused(&self) -> Option<&str> {
        self.overlay_refused.as_deref()
    }

    /// How the game ends on the first record whose refusal ends it, and why that record was
    /// refused, once one has been (`DddRefusal::ending`).
    #[must_use]
    pub fn ending(&self) -> Option<(DddEnding, &str)> {
        self.ending.as_ref().map(|(e, why)| (*e, why.as_str()))
    }

    /// Why this world's overlay is refused, as the player is told it.
    #[must_use]
    pub fn refusal(&self) -> Option<&Refusal> {
        self.overlay_refusal.as_ref()
    }

    /// The lands this computer built, in order, which a world on one of them starts from: the
    /// first whose land is that world.
    pub fn set_dat_overlays(&mut self, lands: Vec<PathBuf>) {
        self.dat_overlays = lands;
    }

    /// Which side is to update, when the server's world is a land this computer built another
    /// of: what a refusal to join is followed by.
    #[must_use]
    pub fn land_hint(&self) -> Option<&str> {
        self.land_hint.as_deref()
    }

    /// Refuse this world's overlay for `refusal`, which the caller found: nothing more of it is
    /// written.
    pub fn refuse_for(&mut self, refusal: Refusal) {
        let why = refusal.message();
        self.refuse(refusal, why);
    }

    /// Note the world whose iteration lists the answer to the server's question carried (`None`
    /// when it named none): the world the server is to name, or else ask again.
    pub fn answered_for(&mut self, world: Option<&str>) {
        self.answered = world.map(str::to_owned);
    }

    /// Whether the world named itself as another than the folder's and its own folder took that
    /// one's place since this was last asked: the files are to be read through it now.
    pub fn take_switched(&mut self) -> bool {
        std::mem::take(&mut self.switched)
    }

    /// The server has named a different world and needs that world's iteration lists.
    pub(crate) fn waiting_for_interrogation(&self) -> bool {
        self.asked_again
    }

    /// The file a patch target names, as this client holds it (`portal.dat` beside an older
    /// world, `client_portal.dat` beside a later one).
    fn name_of(&self, target: DatTarget) -> String {
        self.target
            .as_ref()
            .and_then(|t| t.bases.get(&target))
            .map_or_else(|| target.file_name().to_owned(), |(_, n)| n.clone())
    }

    fn refuse(&mut self, refusal: Refusal, why: String) {
        if self.overlay_refused.is_none() {
            tracing::warn!(
                "DDD the world's overlay is refused and nothing of it is written: {why}"
            );
            self.notices
                .push(format!("the world's overlay is refused: {why}"));
            self.overlay_refused = Some(why);
            self.overlay_refusal = Some(refusal);
            self.writers.clear();
            // What this session made of the overlay goes with it.
            if let Some(t) = &self.target {
                for c in std::mem::take(&mut self.created) {
                    let _ = t.dir.remove(c);
                }
            }
        }
    }

    /// `0xF7EC`, whole or one part of a manifest sent in parts: a whole one is taken at once
    /// ([`Self::on_manifest`]); a part is held until every part has come, in whatever order, and
    /// the manifest they make is taken then. A part that names an index past its count, or a
    /// count past [`MOST_MANIFEST_PARTS`], is noted and dropped; one of another count than the
    /// parts held starts a manifest of its own.
    ///
    /// The patch's `0xF7EA` waits while a manifest is due or its parts are partly in; the caller
    /// sends it when the answer says so.
    pub fn on_manifest_part(&mut self, m: &DddOverlayManifest) -> DddAction {
        self.take_manifest_part(m);
        let mut action = DddAction::default();
        if self.end_held && !self.awaits_manifest() {
            self.end_held = false;
            self.phase = DddPhase::EndSent;
            action.send_end = true;
        }
        action
    }

    /// Whether a manifest is due, or partly in.
    fn awaits_manifest(&self) -> bool {
        self.manifest_due || !self.manifest_parts.is_empty()
    }

    /// Whether nothing is pending and the patch's `0xF7EA` waits for the manifest: one that is
    /// due, or the rest of one sent in parts.
    #[must_use]
    pub fn end_held(&self) -> bool {
        self.end_held
    }

    /// The patch's `0xF7EA`, when it has waited `wait` by the caller's clock (`now`) for the
    /// manifest or the rest of its parts with none coming in: the parts held are dropped, and the
    /// patch ends with its records as they came, without the checks and deletions the manifest
    /// names, as a stream declined for want of it does. Each part that comes in starts the wait
    /// again; until the end is first seen waiting here, it has not begun.
    pub fn end_if_parts_stall(
        &mut self,
        now: std::time::Duration,
        wait: std::time::Duration,
    ) -> DddAction {
        if !self.end_held {
            self.end_held_since = None;
            return DddAction::default();
        }
        let since = *self.end_held_since.get_or_insert(now);
        let waited = now.saturating_sub(since);
        if waited < wait {
            return DddAction::default();
        }
        let count = self
            .manifest_parts
            .values()
            .next()
            .and_then(|p| p.part)
            .map_or(0, |p| p.count);
        let came = if count == 0 {
            "nothing of the manifest came".to_owned()
        } else {
            format!(
                "{} of the manifest's {count} part(s) came, and no more",
                self.manifest_parts.len()
            )
        };
        let line = format!(
            "0xF7EC {came} in {:.0} s: the patch ends without the checks and deletions the \
             manifest names",
            waited.as_secs_f64()
        );
        tracing::warn!("DDD {line}");
        self.notices.push(line);
        self.manifest_parts.clear();
        self.manifest_due = false;
        self.end_held = false;
        self.end_held_since = None;
        self.phase = DddPhase::EndSent;
        DddAction {
            send_end: true,
            ..DddAction::default()
        }
    }

    /// How long, by the caller's clock at `now`, no part of a manifest sent in parts has come in,
    /// as far as the calls have seen, the last part's coming included; `None` while none has.
    pub fn parts_quiet_for(&mut self, now: std::time::Duration) -> Option<std::time::Duration> {
        if !self.parts_came {
            return None;
        }
        let since = *self.parts_quiet_since.get_or_insert(now);
        Some(now.saturating_sub(since))
    }

    fn take_manifest_part(&mut self, m: &DddOverlayManifest) {
        let Some(part) = m.part else {
            self.manifest_parts.clear();
            self.parts_came = false;
            self.on_manifest(m);
            return;
        };
        if part.index >= part.count || part.count > MOST_MANIFEST_PARTS {
            self.note(format!(
                "0xF7EC names itself part {} of {}, which is no part of a manifest: dropped",
                part.index, part.count
            ));
            return;
        }
        let held = self
            .manifest_parts
            .values()
            .next()
            .and_then(|p| p.part)
            .map(|p| p.count);
        if held.is_some_and(|c| c != part.count) {
            self.manifest_parts.clear();
        }
        self.manifest_parts.insert(part.index, m.clone());
        // A part came in: the `0xF7EA`, and a stream's records, wait afresh for the rest.
        self.end_held_since = None;
        self.parts_quiet_since = None;
        self.parts_came = true;
        if u32::try_from(self.manifest_parts.len()).is_ok_and(|n| n == part.count) {
            let joined = join_manifest(std::mem::take(&mut self.manifest_parts));
            self.on_manifest(&joined);
        }
    }

    /// `0xF7F3`, one part of a record too long for one `0xF7E2`: held until every part of its
    /// record has come, in whatever order, and then the record they make, read as the `0xF7E2` body
    /// they are joined in index order, for the caller to take as it takes a `0xF7E2`
    /// ([`Self::on_data`]). A part naming an index past its count, or a count past
    /// [`MOST_RECORD_PARTS`], is noted and dropped; one of another count than the parts held of its
    /// record starts that record afresh; parts past [`MOST_RECORD_BYTES`], or that do not read as
    /// that record whole, are noted and dropped with the rest of their record's. Those that do not
    /// read as that record end the game ([`DddRefusal::PartsUnreadable`],
    /// [`DddRefusal::PartsMakeAnother`], [`Self::ending`]).
    pub fn on_data_part(&mut self, p: &DddDataPart) -> Option<DddData> {
        let key = (p.dat_file_type, p.dat_file_id, p.resource_id);
        if p.index >= p.count || p.count > MOST_RECORD_PARTS {
            self.note(format!(
                "0xF7F3 names itself part {} of {} of record {:#010X}, which is no part of a \
                 record: dropped",
                p.index, p.count, p.resource_id
            ));
            return None;
        }
        let held = self.record_parts.entry(key).or_default();
        if held.count != p.count {
            *held = RecordParts {
                count: p.count,
                ..RecordParts::default()
            };
        }
        if let Some(old) = held.parts.insert(p.index, p.bytes.clone()) {
            held.bytes -= old.len();
        }
        held.bytes += p.bytes.len();
        if held.bytes > MOST_RECORD_BYTES {
            self.record_parts.remove(&key);
            self.note(format!(
                "0xF7F3 record {:#010X}'s parts pass {MOST_RECORD_BYTES} bytes: dropped",
                p.resource_id
            ));
            return None;
        }
        if u32::try_from(held.parts.len()).is_ok_and(|n| n < p.count) {
            return None;
        }
        let parts = self.record_parts.remove(&key).unwrap_or_default();
        let mut body = Vec::with_capacity(parts.bytes);
        for bytes in parts.parts.into_values() {
            body.extend_from_slice(&bytes);
        }
        let refusal = match dereth_protocol::read_body::<DddData>(&body) {
            Ok(m) if (m.dat_file_type, m.dat_file_id, m.resource_id) == key => return Some(m),
            Ok(m) => DddRefusal::PartsMakeAnother {
                id: p.resource_id,
                parts: p.count,
                made: m.resource_id,
            },
            Err(e) => DddRefusal::PartsUnreadable {
                id: p.resource_id,
                parts: p.count,
                why: e.to_string(),
            },
        };
        // The world sends the same parts again, so the record never comes.
        self.note(format!("0xF7F3 {refusal}: dropped"));
        self.take_ending(&refusal);
        None
    }

    /// `0xF7EC`, the world's overlay manifest: check it names this client's bases and a world it
    /// takes, and keep its record hashes and deletions for the patch that follows.
    pub fn on_manifest(&mut self, m: &DddOverlayManifest) {
        // A world that keeps no overlay names none, and names no file.
        let keeps_none = m.world_key.is_empty() && m.files.is_empty();
        if let Some((root, address)) = self.target.as_ref().and_then(|t| t.each_world.clone()) {
            // The server serves this world now: the next run starts on its folder.
            let world = if keeps_none {
                address
            } else {
                m.world_key.clone()
            };
            if let Err(e) = crate::world_overlay::remember_world(&root, &world) {
                tracing::warn!(
                    "DDD {} could not note the world {world:?}: {e}",
                    root.display()
                );
            }
        }
        if !keeps_none && self.blocklist.contains(&m.world_key) {
            self.refuse(
                Refusal::Blocked {
                    world: m.world_key.clone(),
                },
                format!("the world {:?} is on the overlay blocklist", m.world_key),
            );
            return;
        }
        // One that names the world and no file of it says which world the patch to come is of; the
        // manifest itself is still to come.
        let name_alone = !keeps_none && m.files.is_empty();
        if !name_alone {
            self.manifest_seen = true;
            self.manifest_due = false;
        }
        if self.target.is_none() {
            if keeps_none {
                return;
            }
            self.refuse(
                Refusal::NoFolder,
                "there is no overlay folder for this world".into(),
            );
            return;
        }
        if self.target.as_ref().is_some_and(|t| t.each_world.is_some()) {
            if let Err((refusal, why)) = self.follow_world(m, keeps_none) {
                self.refuse(refusal, why);
                return;
            }
        }
        let Some(target) = &mut self.target else {
            return;
        };
        if keeps_none {
            // A world that keeps none is played from a folder holding none: the run's own folder
            // holding another world's overlay is refused.
            if target.each_world.is_none() {
                if let Some(found) = target.dir.world_key() {
                    let why = format!(
                        "{} holds the overlay of the world {found:?}, and this world keeps none",
                        target.dir.path().display()
                    );
                    let refusal = Refusal::OtherWorld {
                        folder: target.dir.path().to_path_buf(),
                        held: found,
                    };
                    self.refuse(refusal, why);
                }
            }
            return;
        }
        if let Some(found) = target.dir.world_key() {
            // Records may arrive ahead of the manifest. The containers they went into carry the
            // name the client knew the world by; when this session made every one of them, the
            // world's own name is theirs.
            let ours = found == target.world_key
                && target
                    .dir
                    .containers()
                    .iter()
                    .all(|p| self.created.iter().any(|c| target.dir.container(*c) == *p));
            if found != m.world_key && ours {
                // A manifest that comes after the patch's end finds them closed: they are opened
                // again to take it.
                let date = entry_date(crate::platform::clock::system_unix_time());
                for c in &self.created {
                    if self.writers.contains_key(c) {
                        continue;
                    }
                    let Some((base, name)) = target.bases.get(c) else {
                        continue;
                    };
                    match target.dir.writer(*c, base, name, &target.world_key, date) {
                        Ok(w) => {
                            self.writers.insert(*c, w);
                        }
                        Err(e) => tracing::warn!(
                            "DDD {} could not take the world's name: {e}",
                            target.dir.container(*c).display()
                        ),
                    }
                }
                for w in self.writers.values_mut() {
                    w.set_world_key(&m.world_key);
                }
            } else if found != m.world_key {
                let why = format!(
                    "{} holds the overlay of the world {found:?}, and this world is {:?}",
                    target.dir.path().display(),
                    m.world_key
                );
                let refusal = Refusal::OtherWorld {
                    folder: target.dir.path().to_path_buf(),
                    held: found,
                };
                self.refuse(refusal, why);
                return;
            }
        }
        target.world_key.clone_from(&m.world_key);
        if name_alone {
            self.manifest_due = !self.manifest_seen;
            return;
        }
        let mut mismatch = None;
        // A manifest names every deletion of the world: one sent again names the same ones, which
        // are not taken twice.
        self.manifest_tombstones.clear();
        for f in &m.files {
            let Some(t) = target_from_wire(f.dat_file_type, f.dat_file_id) else {
                continue;
            };
            let Some((base, name)) = target.bases.get(&t) else {
                continue;
            };
            // The same layout is the same file; another is the base when the world names the base's
            // records and this file holds them.
            let records = f.base_records.as_ref();
            if !dereth_dat::overlay::is_named_base(base, &f.base_fingerprint, records) {
                let (want, have) =
                    dereth_dat::overlay::mismatch_names(base, &f.base_fingerprint, records);
                mismatch = Some(format!(
                    "the world's {name} overlay was made against {} {want}, and this client holds {name} {have}",
                    f.base_name,
                ));
                break;
            }
            if f.exact_iterations {
                self.exact.insert(t);
            }
            if lists_additions(f, base) {
                self.additions.insert(t);
            } else {
                self.additions.remove(&t);
            }
            for r in &f.records {
                self.expected.insert((t, r.id), r.sha256);
            }
            for x in &f.tombstones {
                self.manifest_tombstones
                    .entry((t, x.iteration))
                    .or_default()
                    .push((x.id, x.mask));
            }
        }
        if let Some(why) = mismatch {
            self.refuse(Refusal::OtherFiles, why);
            return;
        }
        // The records that came ahead of the manifest are held to it now.
        let forged = self.unchecked.iter().find(|(t, id)| {
            let want = self.expected.get(&(*t, *id));
            let have = self.writers.get(t).and_then(|w| w.hash_of(DataId(*id)));
            want.is_some_and(|w| have != Some(*w))
        });
        if let Some((t, id)) = forged.copied() {
            let why = format!(
                "{id:#010X} of {} is not the record the world's overlay manifest names",
                self.name_of(t)
            );
            self.refuse(Refusal::BadRecord, why);
            return;
        }
        self.unchecked.clear();
        self.forget_dropped(m);
        self.note(format!(
            "0xF7EC the world {:?} names {} file(s), {} record(s) and {} deletion(s)",
            m.world_key,
            m.files.len(),
            self.expected.len(),
            self.manifest_tombstones
                .values()
                .map(Vec::len)
                .sum::<usize>()
        ));
        // A manifest overtaken by its `0xF7E7` writes the deletions it names of the patch's
        // revisions now.
        self.take_late_deletions();
    }

    /// For a run keeping a folder for each world at its server: the world `m` names (the server's
    /// own name for one that keeps no overlay) is written in its own folder from now on. A folder
    /// holding only what this session wrote, ahead of the world's name, goes with it; records of
    /// the world written into another world's folder refuse it, as does its own folder holding
    /// another world's overlay.
    fn follow_world(
        &mut self,
        m: &DddOverlayManifest,
        keeps_none: bool,
    ) -> Result<(), (Refusal, String)> {
        let Some(target) = self.target.as_mut() else {
            return Ok(());
        };
        let Some((root, address)) = target.each_world.clone() else {
            return Ok(());
        };
        let world = if keeps_none {
            address
        } else {
            m.world_key.clone()
        };
        let other_world = |folder: &Path, held: String| {
            let why = format!(
                "{} holds the overlay of the world {held:?}, and this world is {world:?}",
                folder.display()
            );
            (
                Refusal::OtherWorld {
                    folder: folder.to_path_buf(),
                    held,
                },
                why,
            )
        };
        if target.world_key == world {
            if let Some(held) = target.dir.world_key().filter(|h| *h != world) {
                return Err(other_world(target.dir.path(), held));
            }
            // The run started on the world's own folder, and it holds nothing: the land built
            // here starts it now, as it would have when the world first named itself (a start
            // that failed, or a folder emptied since), and the files are read through it.
            if target.dir.containers().is_empty() && self.created.is_empty() {
                let path = target.dir.path().to_path_buf();
                match start_from_land(&self.dat_overlays, &world, &path) {
                    Some(true) => {
                        target.dir = crate::world_overlay::open_folder(&path).map_err(|e| {
                            (
                                Refusal::from_error(&e),
                                format!("{} cannot hold the world's overlay: {e}", path.display()),
                            )
                        })?;
                        self.switched = true;
                    }
                    Some(false) => {}
                    None => self.land_hint = land_hint(&self.dat_overlays, &world),
                }
            }
            return Ok(());
        }
        let to = crate::world_overlay::world_folder(&root, &world);
        // A world on a land this computer built starts from it, when its folder holds nothing yet
        // and this session wrote nothing ahead of the world's name.
        let wrote_ahead = !target.dir.containers().is_empty()
            && target
                .dir
                .containers()
                .iter()
                .all(|p| self.created.iter().any(|c| target.dir.container(*c) == *p));
        let empty = crate::world_overlay::open_folder(&to).is_ok_and(|d| d.containers().is_empty());
        if empty && !wrote_ahead && start_from_land(&self.dat_overlays, &world, &to).is_none() {
            self.land_hint = land_hint(&self.dat_overlays, &world);
        }
        let next = crate::world_overlay::open_folder(&to).map_err(|e| {
            (
                Refusal::from_error(&e),
                format!("{} cannot hold the world's overlay: {e}", to.display()),
            )
        })?;
        if let Some(held) = next.world_key().filter(|h| *h != world) {
            return Err(other_world(&to, held));
        }
        // When the server asks again, the next folder can be over a different set of files.
        // The application checks its bases after selecting that set, before answering again.
        let ask_again = self.answered.as_deref().is_some_and(|a| a != world);
        if !ask_again {
            crate::world_overlay::discard_other_bases(&next, |t| {
                target.bases.get(&t).map(|(f, _)| f)
            });
        }
        let made_here = target.dir.containers();
        let ours = !made_here.is_empty()
            && made_here
                .iter()
                .all(|p| self.created.iter().any(|c| target.dir.container(*c) == *p));
        if ours {
            // Records that came ahead of the world's name were written in the folder the run
            // started on, which held nothing before: they are this world's, and go to its folder.
            if !next.containers().is_empty() {
                return Err((
                    Refusal::WorldChanged,
                    format!(
                        "this session wrote the world {world:?} into {} and {} holds it already",
                        target.dir.path().display(),
                        to.display()
                    ),
                ));
            }
            for w in self.writers.values_mut() {
                w.set_world_key(&world);
            }
            // Each writer writes what it holds as it closes.
            self.writers.clear();
            let moved = std::fs::create_dir_all(&to).and_then(|()| {
                made_here.iter().try_for_each(|from| {
                    let name = from.file_name().unwrap_or_default();
                    std::fs::rename(from, to.join(name))
                })
            });
            if let Err(e) = moved {
                return Err((
                    Refusal::Unreadable,
                    format!(
                        "the world's overlay could not be moved to {}: {e}",
                        to.display()
                    ),
                ));
            }
        } else if !self.writers.is_empty() {
            // The world's records went into another world's folder.
            return Err((
                Refusal::WorldChanged,
                format!(
                    "records of the world {world:?} were written into {}, another world's folder",
                    target.dir.path().display()
                ),
            ));
        }
        tracing::info!(
            "DDD the world {world:?} is kept in {} from now on",
            next.path().display()
        );
        for gone in crate::world_overlay::prune_lands(&root, next.path(), &world) {
            tracing::info!(
                "DDD an older land of the world kept in {} is let go",
                gone.display()
            );
        }
        target.dir = next;
        target.world_key.clone_from(&world);
        self.switched = true;
        // The answer carried another world's lists: a server that knows the world it answered for
        // asks again, and one that does not has patched this world as that one.
        if ask_again {
            self.asked_again = true;
        }
        // The containers that moved are written on, and held to the manifest, where they are now.
        if ours {
            for t in self.created.clone() {
                if let Err(e) = self.writer(t) {
                    return Err((
                        Refusal::Unreadable,
                        format!("the world's overlay could not be opened again: {e}"),
                    ));
                }
            }
        }
        Ok(())
    }

    #[must_use]
    pub fn phase(&self) -> DddPhase {
        self.phase
    }

    /// Whether the world's manifest (`0xF7EC`) has been taken this exchange.
    #[must_use]
    pub fn manifest_seen(&self) -> bool {
        self.manifest_seen
    }

    /// Downloads promised and not yet delivered.
    #[must_use]
    pub fn pending(&self) -> usize {
        self.pending.len()
    }

    /// The downloads still pending, as `(dat_file_type, dat_file_id, id)`: what a declined patch
    /// stream asks the server to send as `0xF7E2`s (CD-bulk-patch).
    #[must_use]
    pub fn pending_wire(&self) -> Vec<(u32, u32, u32)> {
        self.pending
            .keys()
            .map(|&(target, id)| {
                let (t, f) = match target {
                    DatTarget::Portal => (0, 1),
                    DatTarget::Cell => (1, 2),
                    DatTarget::Local => (1, 3),
                    DatTarget::HighRes => (HIFI, 1),
                };
                (t, f, id)
            })
            .collect()
    }

    #[must_use]
    pub fn applied(&self) -> u32 {
        self.applied
    }

    /// Every refusal, in arrival order, as the line a log wants. Never cleared: a session that
    /// refused a patch should still be able to say so at the end of it.
    #[must_use]
    pub fn notices(&self) -> &[String] {
        &self.notices
    }

    /// `0xF7E5` was answered. Records that arrive from here to `0xF7E7` are early saves.
    pub fn on_interrogation(&mut self) {
        self.phase = DddPhase::InterrogationReceved;
        self.asked_again = false;
        // Each exchange's manifest is its own, and so are its revisions and its records' parts.
        self.manifest_seen = false;
        self.manifest_due = false;
        self.manifest_parts.clear();
        self.parts_came = false;
        self.record_parts.clear();
        self.manifest_tombstones.clear();
        self.end_held = false;
        self.end_held_since = None;
        self.revisions.clear();
    }

    /// Answer whether this `QualifiedDataID` needs a `0xF7E3` sent
    /// for it, and remember that one was.
    ///
    /// `false` means a get is already outstanding for it, which is what
    /// finding a hit in the asynchronous cache's pending-get table means:
    /// the new caller attaches to the existing request and no second
    /// message goes out.
    pub fn request_once(&mut self, resource_type: u32, id: DataId) -> bool {
        self.gets.insert((resource_type, id.raw()))
    }

    /// The run-time gets still outstanding.
    #[must_use]
    pub fn outstanding_gets(&self) -> usize {
        self.gets.len()
    }

    /// Records that arrived as the answer to a run-time get since the last drain, for the caller
    /// to hand to whatever cached the miss.
    #[must_use]
    pub fn take_resupplied(&mut self) -> Vec<DataId> {
        std::mem::take(&mut self.resupplied)
    }

    /// Run-time gets a `0xF7E4` failed since the last drain.
    ///
    /// Asynchronous-get failure takes the request out of the pending-gets list, but
    /// that on its own only lets a *new* get be issued -- something still has to ask. Here the
    /// asker is a cache that remembers the miss, so the caller has to tell it to forget:
    /// [`dereth_world_data::land_source::DatLandSource::forget_blocks`].
    #[must_use]
    pub fn take_failed_gets(&mut self) -> Vec<DataId> {
        std::mem::take(&mut self.failed)
    }

    /// The cache's begin and request-finished handlers use this state.
    ///
    /// Returns the byte count the UI should show — expected bytes minus early-save bytes, the
    /// subtraction the begin handler performs — together with whether the client owes a `0xF7EA`
    /// already, which it does whenever there is nothing left to wait for.
    pub fn on_begin(&mut self, m: &DddBeginDdd) -> (u64, DddAction) {
        if self.asked_again {
            // The server patches the world as the one the answer carried the lists of.
            self.refuse(
                Refusal::WorldChanged,
                "the server named another world than the answer's and patched it as that one"
                    .into(),
            );
        }
        self.phase = DddPhase::Patching;
        self.revisions.clear();
        self.pending.clear();
        if self.overlay_refused.is_some() {
            // Nothing of a refused world is written, so nothing is waited for either: the patch
            // ends now and the world is played over the locked files alone.
            self.phase = DddPhase::EndSent;
            return (
                0,
                DddAction {
                    send_end: true,
                    ..DddAction::default()
                },
            );
        }

        for rev in &m.revisions {
            let Some(target) = target_from_wire(rev.dat_file_type, rev.dat_file_id) else {
                // The begin-request worker accepts only file types below 4: a revision for a file
                // this client has not opened is skipped whole.
                self.note(format!(
                    "0xF7E7 names ({:#X}, {}), which is no dat file this client has open",
                    rev.dat_file_type, rev.dat_file_id
                ));
                continue;
            };
            // The begin-request worker performs the revision's purges *before*
            // the revision can finish; its completion handler then updates the
            // iteration bookkeeping.
            let blocked = !self.purge(target, rev.iteration, &rev.ids_to_purge);
            let index = self.revisions.len();
            self.revisions.push(Revision {
                target,
                iteration: rev.iteration,
                outstanding: rev.ids_to_download.len(),
                recorded: false,
                blocked,
                purged: rev.ids_to_purge.clone(),
                deletions_taken: false,
            });
            // The deletions only the manifest can say (a single interior cell), in the revision
            // that made them, when the manifest has come.
            self.take_manifest_deletions(index);
            for id in &rev.ids_to_download {
                self.pending.insert((target, *id), index);
            }
        }

        // The end of the begin-DDD request: anything already saved during the interrogation
        // window is not pending.
        for key in self.early.clone() {
            self.retire(key);
        }
        // The same function's head: a revision with an empty download list is complete the moment
        // it arrives, so its iteration goes into the file's set now.
        for i in 0..self.revisions.len() {
            if self.revisions[i].outstanding == 0 {
                self.record_iteration(i);
            }
        }

        tracing::info!(
            "DDD 0xF7E7 {} revision(s), {} download(s) pending, {} byte(s) expected",
            self.revisions.len(),
            self.pending.len(),
            m.data_expected
        );
        let expected = u64::from(m.data_expected).saturating_sub(self.early_bytes);
        (
            expected,
            DddAction {
                send_end: self.pending.is_empty() && self.end_now(),
                ..DddAction::default()
            },
        )
    }

    /// `0xF7E2 DDD_DataMessage`: validate the record and put it in the dat.
    pub fn on_data(&mut self, m: &DddData) -> (DataOutcome, DddAction) {
        self.on_data_with(m, Ready::default())
    }

    /// [`Self::on_data`] of a record [`decode`]d ahead of time, off the frame loop: its inflated
    /// payload and its hash are taken as they are.
    pub fn on_decoded(&mut self, d: Decoded) -> (DataOutcome, DddAction) {
        let Decoded {
            record,
            inflated,
            hash,
        } = d;
        self.on_data_with(&record, Ready { inflated, hash })
    }

    fn on_data_with(&mut self, m: &DddData, ready: Ready) -> (DataOutcome, DddAction) {
        let outcome = self.apply(m, ready);
        let mut action = DddAction::default();
        match &outcome {
            DataOutcome::Applied {
                id, target, bytes, ..
            } => {
                self.applied += 1;
                self.changed.insert(*target);
                if !self.manifest_seen {
                    self.unchecked.push((*target, id.raw()));
                }
                // Save completion retires the request the record answers.
                // A record that answered a *run-time* get (`0xF7E3`) also has to reach whatever
                // cached the miss, which is what `take_resupplied` is for.
                if self.retire_get(*id) {
                    self.resupplied.push(*id);
                }
                if self.phase == DddPhase::InterrogationReceved {
                    self.early.push((*target, id.raw()));
                    self.early_bytes += *bytes as u64;
                }
                let key = (*target, id.raw());
                if self.retire(key)
                    && self.pending.is_empty()
                    && self.phase == DddPhase::Patching
                    && self.end_now()
                {
                    self.phase = DddPhase::EndSent;
                    action.send_end = true;
                }
            }
            DataOutcome::RefusedOlderIteration { id, target } => {
                self.stale += 1;
                let key = (*target, id.raw());
                if self.retire(key)
                    && self.pending.is_empty()
                    && self.phase == DddPhase::Patching
                    && self.end_now()
                {
                    self.phase = DddPhase::EndSent;
                    action.send_end = true;
                }
            }
            DataOutcome::IterationListKept { target } => {
                let key = (*target, dereth_dat::ITERATION_LIST.raw());
                if self.retire(key)
                    && self.pending.is_empty()
                    && self.phase == DddPhase::Patching
                    && self.end_now()
                {
                    self.phase = DddPhase::EndSent;
                    action.send_end = true;
                }
            }
            DataOutcome::Refused(r) => {
                self.refused += 1;
                self.note(format!("0xF7E2 refused: {r}"));
                action.ends_game = self.take_ending(r);
            }
        }
        (outcome, action)
    }

    /// `0xF7E4 DDD_ErrorMessage`: the cache's per-frame update reports the asynchronous get as
    /// failed — the outstanding get fails and **no byte is
    /// written**. The pending download stays pending, which is why a server that answers every
    /// request with `0xF7E4` leaves the client on the patch screen.
    pub fn on_error(&mut self, e: &DddError) {
        // Asynchronous-get failure takes the request out of the pending-gets list,
        // which is what lets the client ask again for the same id later. Without this a server
        // that answered one `0xF7E3` with `0xF7E4` would be asked once and never again for the
        // rest of the session.
        if self.gets.remove(&(e.resource_type, e.resource_id)) {
            self.failed.push(DataId(e.resource_id));
        }
        self.note(format!(
            "0xF7E4 for type {:#X} id {:#010X}: error {} -- the get fails and nothing is written",
            e.resource_type, e.resource_id, e.error
        ));
    }

    /// Finish the patch: drop the missing iterations, pending downloads and
    /// early saves, move to [`DddPhase::RunTime`], and tell the caller what changed so it can
    /// invalidate.
    ///
    /// The `0xF7EA` reply native sends from here is `dereth_client_net::client_session`'s
    /// (`dispatch::database::dispatch`'s `send_end`, gated on the interrogation-received flag exactly
    /// as retail's end-of-DDD handler gates it); this half only closes the books.
    pub fn on_end(&mut self) -> DddSummary {
        let date = entry_date(crate::platform::clock::system_unix_time());
        let writing = web_time::Instant::now();
        let mut failed = Vec::new();
        for w in self.writers.values_mut() {
            if let Err(e) = w.flush(date) {
                failed.push(format!("{}: {e}", w.path().display()));
            }
        }
        if !self.writers.is_empty() {
            tracing::info!(
                "DDD the overlay's deletions and manifests are written: {} file(s) in {:.1} s",
                self.writers.len(),
                writing.elapsed().as_secs_f64()
            );
        }
        for line in failed {
            self.note(format!("the overlay could not be written: {line}"));
        }
        let summary = DddSummary {
            applied: self.applied,
            refused: self.refused,
            stale: self.stale,
            changed: self.changed.iter().copied().collect(),
            still_pending: self.pending.len(),
        };
        // A manifest that has not come yet still writes its deletions of these revisions, until
        // the server asks again.
        self.revisions.retain(|r| !r.deletions_taken);
        self.pending.clear();
        self.early.clear();
        self.early_bytes = 0;
        // Close every writer. The reader reopens the file in `App::invalidate_after_ddd`, and a
        // writer still holding the handle is the kind of thing that works on this platform and
        // not on the next one.
        self.writers.clear();
        // With the files closed, a manifest still to come has nothing left to hold them to.
        self.unchecked.clear();
        self.expected.clear();
        self.manifest_tombstones.clear();
        self.manifest_due = false;
        self.end_held = false;
        self.end_held_since = None;
        self.phase = DddPhase::RunTime;
        summary
    }

    /// The files a manifest that came after the patch's end wrote deletions to since this was
    /// last asked, for the caller to read again as it does at the patch's end.
    #[must_use]
    pub fn take_late_changes(&mut self) -> Vec<DatTarget> {
        std::mem::take(&mut self.late_changed).into_iter().collect()
    }

    // -----------------------------------------------------------------------------------------
    // Internals.
    // -----------------------------------------------------------------------------------------

    /// The validate-then-write core, with no bookkeeping, so the bookkeeping above reads as one
    /// thing and this reads as the other.
    fn apply(&mut self, m: &DddData, ready: Ready) -> DataOutcome {
        let Some(target) = target_from_wire(m.dat_file_type, m.dat_file_id) else {
            return DataOutcome::Refused(DddRefusal::UnknownDatFile {
                dat_file_type: m.dat_file_type,
                dat_file_id: m.dat_file_id,
            });
        };
        if m.compressed > 1 {
            return DataOutcome::Refused(DddRefusal::BadCompressedFlag(m.compressed));
        }
        if u64::from(m.data_size) != m.data.len() as u64 + 4 {
            return DataOutcome::Refused(DddRefusal::BadLength {
                declared: m.data_size,
                actual: m.data.len(),
            });
        }
        if m.version == 0 {
            return DataOutcome::Refused(DddRefusal::ZeroVersion);
        }
        let Ok(version) = u16::try_from(m.version) else {
            return DataOutcome::Refused(DddRefusal::VersionTooLarge(m.version));
        };
        let id = DataId(m.resource_id);
        if id == dereth_dat::ITERATION_LIST && target != DatTarget::Cell {
            return DataOutcome::IterationListKept { target };
        }
        if dereth_dat::overlay::is_reserved(id) {
            return DataOutcome::Refused(DddRefusal::ReservedId(id.raw()));
        }
        if let Some(why) = &self.overlay_refused {
            return DataOutcome::Refused(DddRefusal::OverlayRefused(why.clone()));
        }
        // A cell id is keyed by its landblock, and a landblock's number can fall in a portal
        // type's range (`0x2562xxxx` is a landblock and also a portal id map's range): for the
        // cell file the id's shape decides.
        let belongs = if target == DatTarget::Cell {
            dereth_dat::classify_cell_id(id).map(|t| t.dat())
        } else {
            let era = self
                .target
                .as_ref()
                .and_then(|t| t.base(target))
                .map_or(dereth_dat::ContainerEra::Modern, DatFile::era);
            id_home(era, id)
        };
        if belongs != Some(target.kind()) {
            return DataOutcome::Refused(DddRefusal::WrongDatFile {
                id: id.raw(),
                named: target,
                belongs,
            });
        }
        let payload = match (m.compressed, ready.inflated) {
            (1, Some(p)) => p,
            (1, None) => match dereth_dat::inflate::decompress_ddd_record(&m.data) {
                Ok(p) => p,
                Err(e) => return DataOutcome::Refused(DddRefusal::Decompress(e.to_string())),
            },
            _ => m.data.clone(),
        };
        // Hashed once: for the world's expected hash, and for the overlay's manifest.
        let hash = ready
            .hash
            .unwrap_or_else(|| dereth_dat::overlay::record_hash(&payload));

        if let Some(want) = self.expected.get(&(target, id.raw())) {
            if hash != *want {
                return DataOutcome::Refused(DddRefusal::HashMismatch { id: id.raw() });
            }
        }

        let bytes = m.data.len();
        let iteration = m.iteration;
        let date = entry_date(crate::platform::clock::system_unix_time());
        let run_time = self.phase == DddPhase::RunTime;
        let exact = self.exact.contains(&target);
        let Some(base) = self.target.as_ref().and_then(|t| t.base(target)).cloned() else {
            return DataOutcome::Refused(DddRefusal::OverlayRefused(
                "there is no overlay folder for this world".into(),
            ));
        };
        match self.writer(target) {
            Err(e) => self.write_refused(e),
            Ok(w) => match if exact {
                // The world numbers its iterations its own way: its record is its own.
                w.put_hashed(id, &payload, hash, version, iteration, date)
            } else {
                w.save_hashed(&base, id, &payload, hash, version, iteration, date)
            }
            .and_then(|s| {
                // A run-time answer has no end of patch behind it to write the manifest.
                if run_time {
                    w.flush(date)?;
                }
                Ok(s)
            }) {
                Ok(SaveOutcome::RefusedOlderIteration) => {
                    DataOutcome::RefusedOlderIteration { id, target }
                }
                Ok(save) => DataOutcome::Applied {
                    id,
                    target,
                    bytes,
                    save,
                },
                Err(e) => self.write_refused(e),
            },
        }
    }

    /// Keep how `r` ends the game, when it does and no record has ended it yet ([`Self::ending`]).
    /// A refused world's records are written nowhere whatever they hold, and end nothing: its
    /// refusal ends the session, with its own reason. Whether `r` ends the game.
    fn take_ending(&mut self, r: &DddRefusal) -> bool {
        let Some(ending) = r.ending().filter(|_| self.overlay_refused.is_none()) else {
            return false;
        };
        self.ending.get_or_insert_with(|| (ending, r.to_string()));
        true
    }

    /// What a failed write is: the world's overlay refused as it was opened (another world's
    /// folder, a blocked world), a read-only retail install, or the write itself failing.
    fn write_refused(&self, e: DatError) -> DataOutcome {
        DataOutcome::Refused(match (&self.overlay_refused, e) {
            (Some(why), _) => DddRefusal::OverlayRefused(why.clone()),
            (None, DatError::RetailDatRefused(path)) => {
                DddRefusal::RetailInstallKept(path.display().to_string())
            }
            (None, e) => DddRefusal::Write(e.to_string()),
        })
    }

    /// Whether the patch's `0xF7EA` goes now that nothing is pending: not while the manifest is
    /// due, or partly in, since its checks and the deletions it names are part of the patch. It
    /// goes when the manifest is in ([`Self::on_manifest_part`]).
    fn end_now(&mut self) -> bool {
        self.end_held = self.awaits_manifest();
        !self.end_held
    }

    /// Write the deletions the manifest names in the revision at `index` that the revision's own
    /// purges did not, once, if the manifest has come. Those it could not write keep the
    /// revision's iteration from being recorded, as its purges' do.
    fn take_manifest_deletions(&mut self, index: usize) {
        if !self.manifest_seen {
            return;
        }
        let Some(rev) = self.revisions.get_mut(index) else {
            return;
        };
        if rev.deletions_taken {
            return;
        }
        rev.deletions_taken = true;
        let (target, iteration) = (rev.target, rev.iteration);
        let Some(mut more) = self.manifest_tombstones.remove(&(target, iteration)) else {
            return;
        };
        // Those the revision's purges already wrote are not written twice.
        let mask = if target == DatTarget::Cell {
            LANDBLOCK_MASK
        } else {
            0
        };
        let purged = &rev.purged;
        more.retain(|(id, m)| {
            *m != mask
                || !purged.iter().any(|p| {
                    if mask == 0 {
                        p == id
                    } else {
                        p & mask == id & mask
                    }
                })
        });
        if self.tombstone_all(target, iteration, &more) {
            if self.phase == DddPhase::RunTime && !more.is_empty() {
                self.late_changed.insert(target);
            }
        } else if let Some(rev) = self.revisions.get_mut(index) {
            rev.blocked = true;
            if rev.recorded {
                self.note(format!(
                    "iteration {iteration} of {} was recorded before the manifest named its \
                     deletions, and they were not all written",
                    self.name_of(target)
                ));
            }
        }
    }

    /// The manifest's deletions of the revisions whose `0xF7E7` came before it, written now: while
    /// the patch's records come in, or after its end, when the files are closed again for the
    /// caller to read.
    fn take_late_deletions(&mut self) {
        if self.overlay_refused.is_some() {
            return;
        }
        let ended = self.phase == DddPhase::RunTime && !self.revisions.is_empty();
        for index in 0..self.revisions.len() {
            self.take_manifest_deletions(index);
        }
        if ended {
            self.revisions.clear();
            let date = entry_date(crate::platform::clock::system_unix_time());
            let mut failed = Vec::new();
            for w in self.writers.values_mut() {
                if let Err(e) = w.flush(date) {
                    failed.push(format!("{}: {e}", w.path().display()));
                }
            }
            for line in failed {
                self.note(format!("the overlay could not be written: {line}"));
            }
            self.writers.clear();
        }
    }

    /// The cache worker's `IDsToPurge` loop.
    ///
    /// For each id: a type of 1 (the cell dat) deletes by mask `(id, 0xFFFF0000)` through the
    /// file's disk controller; any other type purges the single record.
    ///
    /// The type is not on the wire. The receiver derives it, and for the
    /// **cell** dat it sets the type to 1 unconditionally, bypassing type inference.
    /// So every id in a cell revision takes the mask arm and the
    /// whole `0xXXXX0000` landblock family goes; a portal id divines to 6 and a language id to
    /// 0x25 (the same function's fallbacks), so those use the single-record purge,
    /// which deletes `(id, 0)` -- one record, no mask.
    ///
    /// Answers whether every purge in the revision was performed. A revision whose purges could
    /// not be performed must not record its iteration: the set at `0xFFFF0001` is what the server
    /// reads next login, and claiming a revision landed when its deletions did not means the
    /// server never offers it again.
    fn purge(&mut self, target: DatTarget, iteration: u32, ids: &[u32]) -> bool {
        let mask = if target == DatTarget::Cell {
            LANDBLOCK_MASK
        } else {
            0
        };
        let pairs: Vec<(u32, u32)> = ids.iter().map(|id| (*id, mask)).collect();
        self.tombstone_all(target, iteration, &pairs)
    }

    /// Write each `(id, mask)` deletion into the overlay as a tombstone of revision `iteration`.
    /// Answers whether every one was written.
    fn tombstone_all(&mut self, target: DatTarget, iteration: u32, ids: &[(u32, u32)]) -> bool {
        if ids.is_empty() {
            return true;
        }
        let mut removed = 0usize;
        let mut failure: Option<String> = self.overlay_refused.clone();
        match self.writer(target) {
            Err(e) => failure = Some(e.to_string()),
            Ok(_) if failure.is_some() => {}
            Ok(w) => {
                for (id, mask) in ids {
                    match w.tombstone(DataId(*id), *mask, iteration) {
                        Ok(n) => removed += n,
                        // Native ignores the result and carries on through the list; so does this,
                        // but the first failure is what blocks the iteration.
                        Err(e) => {
                            if failure.is_none() {
                                failure = Some(e.to_string());
                            }
                        }
                    }
                }
                // The deletions are on disk before the revision's downloads land, as the retail
                // purge is.
                let date = entry_date(crate::platform::clock::system_unix_time());
                if let Err(e) = w.flush(date) {
                    failure.get_or_insert(e.to_string());
                }
            }
        }
        if failure.is_none() {
            // A tombstone changes what the world reads even where the overlay held nothing.
            self.changed.insert(target);
        }
        match failure {
            None => {
                self.note(format!(
                    "0xF7E7 iteration {iteration}: {} deletion(s) of {} written to the overlay \
                     ({removed} of its own record(s) went)",
                    ids.len(),
                    self.name_of(target)
                ));
                true
            }
            Some(e) => {
                self.note(format!(
                    "0xF7E7 iteration {iteration}: the purge of {} id(s) from {} failed ({e}); \
                     {removed} record(s) went, and the iteration is not recorded",
                    ids.len(),
                    self.name_of(target)
                ));
                false
            }
        }
    }

    /// A newer overlay of the world holds only what its manifest `m` names: each record the
    /// client kept from an older one, in a file the manifest names, that it no longer names is
    /// taken out of the client's copy, so the base's record (where there is one) is read again;
    /// and each deletion it no longer makes is lifted, so the base's records it hid are read
    /// again. A file whose list is only what is new ([`lists_additions`]) keeps everything.
    fn forget_dropped(&mut self, m: &DddOverlayManifest) {
        let mut dropped = 0usize;
        let mut lifted = 0usize;
        for file in &m.files {
            let Some(t) = target_from_wire(file.dat_file_type, file.dat_file_id)
                .filter(|t| !self.additions.contains(t))
            else {
                continue;
            };
            if !self.target.as_ref().is_some_and(|d| d.dir.holds(t)) {
                continue;
            }
            let deletions: BTreeSet<_> = file.tombstones.iter().map(|x| (x.id, x.mask)).collect();
            // The deletions of a revision this patch has begun were written by its own purges.
            let this_patch: BTreeSet<u32> = self
                .revisions
                .iter()
                .filter(|r| r.target == t)
                .map(|r| r.iteration)
                .collect();
            let held: Vec<DataId> = match self.writer(t) {
                Ok(w) => w.record_ids().collect(),
                Err(_) => continue,
            };
            let stale: Vec<DataId> = held
                .into_iter()
                .filter(|id| !self.expected.contains_key(&(t, id.raw())))
                .collect();
            let Ok(w) = self.writer(t) else {
                continue;
            };
            let removed = w.retain_tombstones(|x| {
                this_patch.contains(&x.iteration) || deletions.contains(&(x.id, x.mask))
            });
            if stale.is_empty() && removed == 0 {
                continue;
            }
            lifted += removed;
            let date = entry_date(crate::platform::clock::system_unix_time());
            let mut failed = None;
            for id in &stale {
                if let Err(e) = w.forget(*id) {
                    failed = Some(e);
                    break;
                }
                dropped += 1;
            }
            if let Err(e) = w.flush(date) {
                failed.get_or_insert(e);
            }
            // What the world reads changed: the file is reopened at the patch's end.
            self.changed.insert(t);
            if let Some(e) = failed {
                tracing::warn!(
                    "DDD {}: the records the world's overlay no longer holds were not all taken out: {e}",
                    self.name_of(t)
                );
            }
        }
        if dropped > 0 || lifted > 0 {
            self.note(format!(
                "the world's overlay no longer holds {dropped} record(s) and {lifted} deletion(s) this client kept; they are taken out"
            ));
        }
    }

    /// Open the file's overlay writer, once.
    fn writer(&mut self, target: DatTarget) -> Result<&mut OverlayWriter, DatError> {
        if !self.writers.contains_key(&target) {
            let t = self.target.as_ref().ok_or(DatError::NotFound(DataId(0)))?;
            let (base, name) = t.bases.get(&target).ok_or(DatError::NotFound(DataId(0)))?;
            let date = entry_date(crate::platform::clock::system_unix_time());
            let fresh = !t.dir.holds(target);
            let w = match t.dir.writer(target, base, name, &t.world_key, date) {
                Ok(w) => w,
                Err(OverlayError::Dat(e)) => return Err(e),
                Err(e) => {
                    let why = e.to_string();
                    self.refuse(Refusal::from_error(&e), why.clone());
                    return Err(DatError::Io(std::io::Error::other(why)));
                }
            };
            let mut w = w;
            if fresh {
                self.created.insert(target);
            }
            // A world with its own iteration list starts from the base's: the iterations of the
            // records the client already holds.
            if self.exact.contains(&target) && !w.manifest().exact_iterations {
                let have = w.iterations()?;
                let mut all = dereth_dat::overlay::base_iterations(base);
                all.extend(have);
                w.set_exact_iterations(&all, date)?;
                w.flush(date)?;
            }
            self.writers.insert(target, w);
        }
        Ok(self
            .writers
            .get_mut(&target)
            .unwrap_or_else(|| unreachable!("just inserted")))
    }

    /// Retire a run-time get this record answers, whatever `QualifiedDataID::Type` it was asked
    /// for under -- the wire's `0xF7E2` carries a `resource_type` of its own and the client's
    /// pending-gets key is the pair, so matching on the id alone is what makes the answer to
    /// "landblock `0xAABBFFFF`" retire the request for it.
    fn retire_get(&mut self, id: DataId) -> bool {
        let before = self.gets.len();
        self.gets.retain(|(_, i)| *i != id.raw());
        self.gets.len() != before
    }

    /// Pending-download removal: drop the key, and when that empties its revision, add
    /// the revision's iteration to the file's `0xFFFF0001` set
    /// (add, sort, then save the mostly-consecutive integer set's iteration list).
    ///
    /// Answers whether the key was pending at all.
    fn retire(&mut self, key: (DatTarget, u32)) -> bool {
        let Some(index) = self.pending.remove(&key) else {
            return false;
        };
        if let Some(rev) = self.revisions.get_mut(index) {
            rev.outstanding = rev.outstanding.saturating_sub(1);
            if rev.outstanding == 0 {
                self.record_iteration(index);
            }
        }
        true
    }

    /// Once every revision of a file that lists its world's own iterations is in, and its list was
    /// the whole one, the client's copy holds all the world sent, and says so: the lists of what
    /// is new that follow only add to it.
    fn note_whole(&mut self, target: DatTarget) {
        let listed =
            self.manifest_seen && self.exact.contains(&target) && !self.additions.contains(&target);
        let all_in = self
            .revisions
            .iter()
            .all(|r| r.target != target || r.recorded);
        if listed && all_in {
            if let Ok(w) = self.writer(target) {
                w.set_whole();
            }
        }
    }

    /// Save the iteration list for one completed revision.
    fn record_iteration(&mut self, index: usize) {
        let Some(rev) = self.revisions.get(index) else {
            return;
        };
        if rev.recorded || rev.blocked {
            return;
        }
        let (target, iteration) = (rev.target, rev.iteration);
        let outcome = self.writer(target).and_then(|w| {
            w.add_iteration(
                iteration,
                entry_date(crate::platform::clock::system_unix_time()),
            )
        });
        match outcome {
            Ok(()) => {
                if let Some(rev) = self.revisions.get_mut(index) {
                    rev.recorded = true;
                }
                self.changed.insert(target);
                self.note_whole(target);
            }
            Err(e) => self.note(format!(
                "iteration {iteration} could not be recorded in {}: {e}",
                self.name_of(target)
            )),
        }
    }

    fn note(&mut self, line: String) {
        tracing::info!("DDD {line}");
        self.notices.push(line);
    }
}

/// Which container a `DataID` lives in, for the routing rail.
///
/// Resource-type classification uses a range table over the portal and language id spaces; the cell dat
/// is keyed by landblock instead, so an id that is not a portal or local type falls through to
/// `classify_cell_id`. That is the same two-step `RetailDatStore::resolve` takes, minus the
/// membership check — a patch is allowed to *add* an id the file does not have yet. Files from before
/// Throne of Destiny (`era`) hold a few ids outside the later ranges.
#[must_use]
fn id_home(era: dereth_dat::ContainerEra, id: DataId) -> Option<DatKind> {
    if let Some(t) = dereth_dat::divine_type_in(era, id) {
        let kind = t.dat();
        if kind != DatKind::None {
            return Some(kind);
        }
    }
    dereth_dat::classify_cell_id(id).map(|t| t.dat())
}

/// The client's one `0xF7E3` producer constructs the request from its resource type and id,
/// then delivers it through queue 5. Serialization writes the opcode and the two dwords of the
/// `QualifiedDataID`, type first — sixteen bytes on the wire with the blob's own framing, eight in
/// the body. It carries **no** iteration and no dat-file id: the server works both out from the
/// type (`DDDHandler.DDD_RequestDataMessage` switches on `qdid_type`).
#[must_use]
pub fn request_message(resource_type: u32, resource_id: DataId) -> DddRequestData {
    DddRequestData {
        resource_type,
        resource_id: resource_id.raw(),
    }
}

/// **The production caller for `0xF7E3`.**
///
/// Asynchronous cache lookup follows this order:
///
/// ```text
///   already decoded in memory?             done
///   may load from disk and it is on disk?  queue the worker read
///   may request from the network?          ask other sources -> 0xF7E3
/// ```
///
/// [`dereth_world_data::land_source::DatLandSource::take_missing`] is the "neither" arm: a record the store
/// does not carry, found while a landblock was being built. The two conditions this adds are
/// native's own:
///
/// * **A connection must exist.** The network lookup opens with
///   the packet-controller singleton and returns `false` when it is null -- the get fails outright,
///   nothing is queued for later. The caller's `Option<Session>` is that check.
/// * **One request per `QualifiedDataID`.** The pending-request table is a
///   table from `QualifiedDataID` to pending asynchronous request; a second get for an outstanding id
///   attaches to the existing request rather than issuing another `0xF7E3`
///   through the table's lookup arm. [`DddPatcher::request_once`] is that hash,
///   and it is retired by the answering `0xF7E2` or by a `0xF7E4` --
///   the asynchronous-get failure path, which is what makes a retry possible at all.
///
/// ACE's side agrees: `DDD_RequestDataMessage` is registered on `SessionState.WorldConnected` and
/// answers only `LandBlock`, `LandBlockInfo` and `EnvCell`, and a `LandBlock` request also gets
/// the `0xFFFE` `LandBlockInfo` sent with it.
///
/// Returns how many requests went out.
pub fn drain_cache_misses<T: dereth_primitives::Transport>(
    land: &dereth_world_data::land_source::DatLandSource,
    patcher: &mut DddPatcher,
    session: &mut dereth_client_net::client_session::Session<T>,
) -> usize {
    let mut sent = 0usize;
    for (resource_type, id) in land.take_missing() {
        if patcher.request_once(resource_type, id) {
            session.request_ddd_data(resource_type, id.raw());
            sent += 1;
        }
    }
    sent
}

/// DAT entries store whole Unix seconds in a wrapping unsigned 32-bit field.
fn entry_date(time: Option<std::time::Duration>) -> u32 {
    #[allow(clippy::cast_possible_truncation)]
    // LINT-OK: the stored field deliberately keeps the low 32 bits of Unix seconds.
    time.map_or(0, |duration| duration.as_secs() as u32)
}

/// Start the folder `to` of the world `world` from the land this computer built of it, the first
/// of `lands` that is that world: whether it did; `None` when none of them is.
fn start_from_land(lands: &[PathBuf], world: &str, to: &Path) -> Option<bool> {
    let land = crate::world_overlay::local_land(lands, world)?;
    Some(match crate::world_overlay::seed_from_land(land, to) {
        Ok(n) => {
            tracing::info!(
                "DDD the world {world:?} starts from the land built here, {} ({n} file(s))",
                land.display()
            );
            true
        }
        Err(e) => {
            tracing::warn!(
                "DDD the land built here, {}, could not start {}: {e}",
                land.display(),
                to.display()
            );
            false
        }
    })
}

/// Which side is behind, in the player's words, when a server's world is the land `world` and this
/// computer built another land of the same world among `lands`: a later converter's land (the
/// thousands of a land's number) is a newer Dereth's, and a later recipe a newer world's; a land
/// of the same number holding other content was built by another build of Dereth, and which is
/// newer can't be told. `None` when no land of that world was built here.
#[must_use]
pub fn land_hint(lands: &[PathBuf], world: &str) -> Option<String> {
    let (key, theirs) = dereth_dat::overlay::split_land(world)?;
    let ours = lands
        .iter()
        .filter_map(|d| dereth_pack::land::BuiltLand::read(d).ok().flatten())
        .filter_map(|l| {
            let (k, n) = dereth_dat::overlay::split_land(&l.world)?;
            (k == key).then_some(n)
        })
        .max()?;
    let rev = |n: u32| n / dereth_pack::land::RECIPES;
    Some(
        if rev(theirs) > rev(ours) {
            "This server's land was built by a newer Dereth than yours: update Dereth."
        } else if rev(theirs) < rev(ours) {
            "This server's land was built by an older Dereth than yours: its host needs to update."
        } else if theirs > ours {
            "This server's world is newer than the copy on this computer: update the world in the Library and build its data set again."
        } else if theirs == ours {
            "This server's land was built by another build of Dereth than yours: one of you needs to update."
        } else {
            "This server's world is older than the copy on this computer: its host needs to update."
        }
        .to_owned(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Behaviour: none (timestamp conversion preserves the stored unsigned seconds field).
    #[test]
    fn entry_dates_use_whole_seconds_with_zero_fallback_and_wrap() {
        use std::time::Duration;
        assert_eq!(entry_date(None), 0);
        assert_eq!(entry_date(Some(Duration::ZERO)), 0);
        assert_eq!(entry_date(Some(Duration::new(123, 999_999_999))), 123);
        assert_eq!(
            entry_date(Some(Duration::from_secs(u64::from(u32::MAX)))),
            u32::MAX
        );
        assert_eq!(
            entry_date(Some(Duration::from_secs(u64::from(u32::MAX) + 2))),
            1
        );
    }

    /// Behaviour: none (a patch record decoded off the frame loop)
    /// A compressed record decoded ahead of time, inflated and hashed off the frame loop, is
    /// written as the record applied as it came is: the same bytes, and the same hash in the
    /// overlay's manifest. One that does not inflate is decoded to nothing and refused as before.
    #[test]
    fn a_record_decoded_off_the_frame_loop_is_written_as_one_applied_as_it_came() {
        // `struct.pack("<I", 96) + zlib.compress(bytes(range(48)) * 2, 9)`.
        const DATA: [u8; 63] = [
            0x60, 0x00, 0x00, 0x00, 0x78, 0xDA, 0x63, 0x60, 0x64, 0x62, 0x66, 0x61, 0x65, 0x63,
            0xE7, 0xE0, 0xE4, 0xE2, 0xE6, 0xE1, 0xE5, 0xE3, 0x17, 0x10, 0x14, 0x12, 0x16, 0x11,
            0x15, 0x13, 0x97, 0x90, 0x94, 0x92, 0x96, 0x91, 0x95, 0x93, 0x57, 0x50, 0x54, 0x52,
            0x56, 0x51, 0x55, 0x53, 0xD7, 0xD0, 0xD4, 0xD2, 0xD6, 0xD1, 0xD5, 0xD3, 0x67, 0x20,
            0x51, 0x3D, 0x00, 0x63, 0xDF, 0x08, 0xD1,
        ];
        let plain: Vec<u8> = (0..48u8).chain(0..48u8).collect();
        let record = |id: u32, data: Vec<u8>| DddData {
            dat_file_type: 1,
            dat_file_id: 3,
            resource_type: 0x21,
            resource_id: id,
            iteration: 2,
            compressed: 1,
            version: 1,
            data_size: u32::try_from(data.len() + 4).unwrap(),
            data,
        };
        let (a, b, bad) = (
            DataId(0x2100_0001),
            DataId(0x2100_0002),
            DataId(0x2100_0003),
        );
        let decoded = decode(Box::new(record(b.raw(), DATA.to_vec())));
        assert_eq!(decoded.inflated.as_deref(), Some(plain.as_slice()));
        assert_eq!(decoded.hash, Some(dereth_dat::overlay::record_hash(&plain)));
        let mut corrupt = DATA.to_vec();
        corrupt[30] ^= 0x55;
        let undecoded = decode(Box::new(record(bad.raw(), corrupt)));
        assert_eq!((undecoded.inflated.as_ref(), undecoded.hash), (None, None));

        let scratch =
            dereth_dat::testing::ScratchDir::new("ddd-decoded").expect("scratch directory");
        let dir = scratch.path().to_path_buf();
        let base_path = DatTarget::Local.in_dir(&dir.join("base"));
        std::fs::create_dir_all(dir.join("base")).expect("base folder");
        {
            let mut writer =
                dereth_dat::write::DatWriter::create(&base_path, 0x400, 1, 3, 64 * 1024)
                    .expect("create");
            writer
                .save(
                    dereth_dat::ITERATION_LIST,
                    &dereth_dat::iteration::encode(&[1]),
                    1,
                    0,
                    1,
                )
                .expect("seed iterations");
        }
        let base = DatFile::open(&base_path).expect("the base");
        let overlay = OverlayDir::new(&dir.join("overlay")).expect("an overlay folder");
        let mut patcher = DddPatcher::new(Some(OverlayTarget::with_bases(
            overlay.clone(),
            [(DatTarget::Local, base)],
            "a world",
        )));
        patcher.on_interrogation();
        patcher.on_begin(&DddBeginDdd {
            data_expected: 3,
            revisions: vec![dereth_protocol::admin::PatchRevision {
                dat_file_type: 1,
                dat_file_id: 3,
                iteration: 2,
                ids_to_download: vec![a.raw(), b.raw(), bad.raw()],
                ids_to_purge: Vec::new(),
            }],
        });
        let (as_came, _) = patcher.on_data(&record(a.raw(), DATA.to_vec()));
        let (ahead, _) = patcher.on_decoded(decoded);
        let (refused, _) = patcher.on_decoded(undecoded);
        assert!(
            matches!(as_came, DataOutcome::Applied { .. }),
            "{as_came:?}"
        );
        assert!(matches!(ahead, DataOutcome::Applied { .. }), "{ahead:?}");
        assert!(
            matches!(refused, DataOutcome::Refused(DddRefusal::Decompress(_))),
            "{refused:?}"
        );
        let w = patcher.writers.get(&DatTarget::Local).expect("the writer");
        assert_eq!(w.hash_of(a), w.hash_of(b));
        assert_eq!(w.hash_of(b), Some(dereth_dat::overlay::record_hash(&plain)));
        patcher.on_end();
        let reader = DatFile::open(&overlay.container(DatTarget::Local)).expect("the overlay");
        assert_eq!(reader.read(a).unwrap(), plain);
        assert_eq!(reader.read(b).unwrap(), plain);
    }

    /// The record the world's manifest names in [`language_patch`]'s patch, and its bytes.
    const NAMED: u32 = 0x2100_0010;
    const NAMED_BODY: [u8; 40] = [7; 40];

    /// The record `id` of the language file at iteration 2 and `version`, carrying `data`
    /// uncompressed.
    fn language_record(id: u32, version: u32, data: Vec<u8>) -> DddData {
        DddData {
            dat_file_type: 1,
            dat_file_id: 3,
            resource_type: 0x21,
            resource_id: id,
            iteration: 2,
            compressed: 0,
            version,
            data_size: u32::try_from(data.len() + 4).unwrap(),
            data,
        }
    }

    /// A patch into a fresh overlay in `dir`, over a language file of its own: its interrogation
    /// answered, the world's manifest in hand naming [`NAMED`] as [`NAMED_BODY`], and the patch
    /// begun with `pending` to download. The overlay folder it writes comes with it.
    fn language_patch(dir: &Path, pending: &[u32]) -> (DddPatcher, OverlayDir) {
        let base = language_file(&dir.join("base"), [], 1);
        let overlay = OverlayDir::new(&dir.join("overlay")).expect("an overlay folder");
        let mut patcher = DddPatcher::new(Some(OverlayTarget::with_bases(
            overlay.clone(),
            [(DatTarget::Local, base.clone())],
            "a world",
        )));
        patcher.on_interrogation();
        patcher.on_manifest(&DddOverlayManifest {
            world_key: "a world".into(),
            total_bytes: 0,
            files: vec![dereth_protocol::admin::OverlayFileManifest {
                dat_file_type: 1,
                dat_file_id: 3,
                base_name: "client_local_English.dat".into(),
                base_fingerprint: dereth_dat::overlay::fingerprint(&base),
                base_records: None,
                base_iterations: 1,
                exact_iterations: false,
                revisions: vec![2],
                records: vec![dereth_protocol::admin::OverlayRecord {
                    id: NAMED,
                    iteration: 2,
                    size: 40,
                    sha256: dereth_dat::overlay::record_hash(&NAMED_BODY),
                }],
                tombstones: Vec::new(),
            }],
            part: None,
        });
        assert_eq!(patcher.refused(), None, "{:?}", patcher.notices());
        let (_, action) = patcher.on_begin(&DddBeginDdd {
            data_expected: 0,
            revisions: vec![dereth_protocol::admin::PatchRevision {
                dat_file_type: 1,
                dat_file_id: 3,
                iteration: 2,
                ids_to_download: pending.to_vec(),
                ids_to_purge: Vec::new(),
            }],
        });
        assert!(!action.send_end, "the patch waits for its records");
        (patcher, overlay)
    }

    /// One case of [`assert_each_ends`]: its name, the record, and whether a refusal is the one
    /// the record is to meet.
    type EndingCase<'a> = (&'a str, DddData, fn(&DddRefusal) -> bool);

    /// Each of `cases`, a record the patch is to download, applied in a patch of its own under
    /// `scratch`: refused as its case says, and ending the game as `ending` says, with the refusal
    /// kept as the reason.
    fn assert_each_ends(scratch: &Path, ending: DddEnding, cases: Vec<EndingCase<'_>>) {
        for (name, m, refused_as) in cases {
            let (mut patcher, _) = language_patch(&scratch.join(name), &[m.resource_id]);
            let (outcome, action) = patcher.on_data(&m);
            let DataOutcome::Refused(r) = &outcome else {
                panic!("{name}: {outcome:?}")
            };
            assert!(refused_as(r), "{name}: {r:?}");
            assert!(action.ends_game, "{name}: {r}");
            assert!(!action.send_end, "{name}");
            assert_eq!(
                patcher.ending(),
                Some((ending, r.to_string().as_str())),
                "{name}"
            );
        }
    }

    /// Behaviour: net.dat-patch.a-record-that-cannot-be-saved-ends-the-game
    /// A record whose save fails as native's would (no file open for it, version 0, the write
    /// failing) ends the game as native's does, with string 207, and the first one's reason is kept
    /// for the game's end. A refusal that is not the record's doing (the world's overlay refused, a
    /// read-only retail install) ends nothing.
    #[test]
    fn a_record_whose_save_fails_as_natives_would_ends_the_game_with_string_207() {
        let scratch =
            dereth_dat::testing::ScratchDir::new("ddd-failed-save").expect("scratch directory");
        let mut unknown = language_record(0x2100_0004, 1, vec![7; 40]);
        unknown.dat_file_type = 9;
        assert_each_ends(
            scratch.path(),
            DddEnding::FailedSave,
            vec![
                ("unknown", unknown, |r| {
                    matches!(r, DddRefusal::UnknownDatFile { .. })
                }),
                (
                    "version",
                    language_record(0x2100_0005, 0, vec![7; 40]),
                    |r| matches!(r, DddRefusal::ZeroVersion),
                ),
            ],
        );
        assert_eq!(
            DddEnding::FailedSave.message(),
            "Failed to save data. Out of disk space? The game will now end."
        );

        // The write fails: a folder stands where the overlay's file goes.
        let (mut patcher, overlay) =
            language_patch(&scratch.path().join("write"), &[0x2100_0006, 0x2100_0007]);
        std::fs::create_dir_all(overlay.container(DatTarget::Local)).expect("a folder in the way");
        let (outcome, action) = patcher.on_data(&language_record(0x2100_0006, 1, vec![7; 40]));
        assert!(
            matches!(outcome, DataOutcome::Refused(DddRefusal::Write(_))),
            "{outcome:?}"
        );
        assert!(action.ends_game);
        let first = patcher.ending().map(|(e, why)| (e, why.to_owned()));
        assert_eq!(first.as_ref().map(|(e, _)| *e), Some(DddEnding::FailedSave));
        // Only the first is kept.
        let _ = patcher.on_data(&language_record(0x2100_0007, 1, vec![7; 2]));
        assert_eq!(patcher.ending().map(|(e, why)| (e, why.to_owned())), first);

        for kept in [
            DddRefusal::RetailInstallKept("an install".into()),
            DddRefusal::OverlayRefused("blocked".into()),
        ] {
            assert_eq!(kept.ending(), None, "{kept}");
        }
    }

    /// `body` cut into `count` parts of the record [`NAMED`], in index order.
    fn named_parts(body: &[u8], count: u32) -> Vec<DddDataPart> {
        let size = body.len().div_ceil(count as usize);
        (0u32..)
            .zip(body.chunks(size))
            .map(|(index, bytes)| DddDataPart {
                dat_file_type: 1,
                dat_file_id: 3,
                resource_id: NAMED,
                index,
                count,
                bytes: bytes.to_vec(),
            })
            .collect()
    }

    /// Behaviour: net.dat-patch.a-record-the-client-cannot-read-ends-the-game
    /// A record native could not read (a payload shorter or longer than it says, a compressed flag
    /// other than 0 or 1), which native drops and waits forever on, ends the game in this
    /// client's own words; so do the parts of a record sent in parts that, every one come, make
    /// another record or none. A refused world's records end nothing: its refusal ends the session.
    #[test]
    fn a_record_the_client_cannot_read_ends_the_game_in_its_own_words() {
        let scratch =
            dereth_dat::testing::ScratchDir::new("ddd-unreadable").expect("scratch directory");
        let mut short = language_record(NAMED, 1, NAMED_BODY.to_vec());
        short.data_size += 1;
        let mut long = language_record(NAMED, 1, NAMED_BODY.to_vec());
        long.data_size -= 1;
        let mut flag = language_record(NAMED, 1, NAMED_BODY.to_vec());
        flag.compressed = 2;
        assert_each_ends(
            scratch.path(),
            DddEnding::Unreadable,
            vec![
                ("short", short, |r| {
                    matches!(r, DddRefusal::BadLength { .. })
                }),
                ("long", long, |r| matches!(r, DddRefusal::BadLength { .. })),
                ("flag", flag.clone(), |r| {
                    matches!(r, DddRefusal::BadCompressedFlag(2))
                }),
            ],
        );
        assert_eq!(
            DddEnding::Unreadable.message(),
            "This world sent data the game can't read. The game will now end."
        );

        // Parts that, every one come, make another record, or none.
        let another =
            dereth_protocol::write_body(&language_record(NAMED + 1, 1, NAMED_BODY.to_vec()))
                .expect("a body");
        for (name, body, refusal) in [
            (
                "parts-another",
                another.clone(),
                "record 0x21000010's 2 part(s) make record 0x21000011",
            ),
            (
                "parts-unreadable",
                vec![1, 2, 3, 4, 5],
                "record 0x21000010's 2 part(s) do not read as a record",
            ),
        ] {
            let (mut patcher, _) = language_patch(&scratch.path().join(name), &[NAMED]);
            let parts = named_parts(&body, 2);
            assert_eq!(patcher.on_data_part(&parts[1]), None, "{name}");
            assert_eq!(patcher.ending(), None, "{name}: not every part has come");
            assert_eq!(patcher.on_data_part(&parts[0]), None, "{name}");
            let (ending, why) = patcher.ending().expect(name);
            assert_eq!(ending, DddEnding::Unreadable, "{name}: {why}");
            assert!(why.starts_with(refusal), "{name}: {why}");
        }

        // A refused world.
        let (mut patcher, _) = language_patch(&scratch.path().join("refused"), &[NAMED]);
        patcher.refuse_for(Refusal::Blocked {
            world: "a world".into(),
        });
        let (outcome, action) = patcher.on_data(&flag);
        assert!(
            matches!(
                outcome,
                DataOutcome::Refused(DddRefusal::BadCompressedFlag(2))
            ),
            "{outcome:?}"
        );
        assert!(!action.ends_game);
        for part in named_parts(&another, 2) {
            assert_eq!(patcher.on_data_part(&part), None);
        }
        assert_eq!(patcher.ending(), None);
    }

    /// Behaviour: net.dat-patch.a-record-the-client-will-not-write-ends-the-game
    /// A record native would save but this client will not write (a stream that does not inflate,
    /// a compressed record under the floor, an id that belongs in another file, one of the
    /// overlay's own records, a version too large for the entry, bytes the world's manifest does
    /// not name) ends the game in this client's own words. The record the manifest names, as it
    /// names it, is written and completes the patch, and ends nothing.
    #[test]
    fn a_record_the_client_will_not_write_ends_the_game_in_its_own_words() {
        let scratch =
            dereth_dat::testing::ScratchDir::new("ddd-not-written").expect("scratch directory");
        let compressed = |data: Vec<u8>| DddData {
            compressed: 1,
            ..language_record(NAMED, 1, data)
        };
        // An inflated length, then twenty bytes that are no zlib stream.
        let mut corrupt = vec![0x60, 0, 0, 0, 0x78, 0xDA];
        corrupt.extend([0xFF; 20]);
        assert_each_ends(
            scratch.path(),
            DddEnding::Unreadable,
            vec![
                ("inflate", compressed(corrupt), |r| {
                    matches!(r, DddRefusal::Decompress(_))
                }),
                ("floor", compressed(vec![0x60, 0, 0, 0, 1, 2]), |r| {
                    matches!(r, DddRefusal::Decompress(_))
                }),
                (
                    "file",
                    language_record(0x0600_0001, 1, NAMED_BODY.to_vec()),
                    |r| matches!(r, DddRefusal::WrongDatFile { .. }),
                ),
                (
                    "reserved",
                    language_record(
                        dereth_dat::overlay::TOMBSTONES.raw(),
                        1,
                        NAMED_BODY.to_vec(),
                    ),
                    |r| matches!(r, DddRefusal::ReservedId(_)),
                ),
                (
                    "version",
                    language_record(NAMED, 70_000, NAMED_BODY.to_vec()),
                    |r| matches!(r, DddRefusal::VersionTooLarge(70_000)),
                ),
                ("manifest", language_record(NAMED, 1, vec![8; 40]), |r| {
                    matches!(r, DddRefusal::HashMismatch { id: NAMED })
                }),
            ],
        );

        let (mut patcher, _) = language_patch(&scratch.path().join("named"), &[NAMED]);
        let (outcome, action) = patcher.on_data(&language_record(NAMED, 1, NAMED_BODY.to_vec()));
        assert!(outcome.wrote(), "{outcome:?}");
        assert!(action.send_end, "the patch's one download is in");
        assert!(!action.ends_game);
        assert_eq!(patcher.ending(), None);
    }

    /// Behaviour: net.dat-patch.a-record-sent-in-parts-is-joined-in-any-order
    /// A record too long for one message, sent in parts, is taken only once every part has come,
    /// in whatever order, and is then the record it was cut from, written into the overlay as one
    /// that came whole. A part naming an index past its count is dropped, and parts that make
    /// another record than the one they name are dropped with it.
    #[test]
    fn a_record_sent_in_parts_is_taken_whole_once_every_part_has_come_in_any_order() {
        let data: Vec<u8> = (0..1000u32).map(|i| (i * 7 % 251) as u8).collect();
        let a = DataId(0x2100_0001);
        let record = DddData {
            dat_file_type: 1,
            dat_file_id: 3,
            resource_type: 0x21,
            resource_id: a.raw(),
            iteration: 2,
            compressed: 0,
            version: 1,
            data_size: u32::try_from(data.len() + 4).unwrap(),
            data: data.clone(),
        };
        let body = dereth_protocol::write_body(&record).expect("a body");
        let parts: Vec<DddDataPart> = (0u32..)
            .zip(body.chunks(400))
            .map(|(index, bytes)| DddDataPart {
                dat_file_type: 1,
                dat_file_id: 3,
                resource_id: a.raw(),
                index,
                count: 3,
                bytes: bytes.to_vec(),
            })
            .collect();
        assert_eq!(parts.len(), 3);

        let scratch =
            dereth_dat::testing::ScratchDir::new("ddd-record-parts").expect("scratch directory");
        let dir = scratch.path().to_path_buf();
        let base = language_file(&dir.join("base"), [], 1);
        let overlay = OverlayDir::new(&dir.join("overlay")).expect("an overlay folder");
        let mut patcher = DddPatcher::new(Some(OverlayTarget::with_bases(
            overlay.clone(),
            [(DatTarget::Local, base)],
            "a world",
        )));
        patcher.on_interrogation();
        patcher.on_begin(&DddBeginDdd {
            data_expected: u32::try_from(body.len()).unwrap(),
            revisions: vec![dereth_protocol::admin::PatchRevision {
                dat_file_type: 1,
                dat_file_id: 3,
                iteration: 2,
                ids_to_download: vec![a.raw()],
                ids_to_purge: Vec::new(),
            }],
        });
        // No part past its count, and nothing taken until the last of them.
        let mut stray = parts[0].clone();
        stray.index = 3;
        assert_eq!(patcher.on_data_part(&stray), None);
        assert_eq!(patcher.on_data_part(&parts[2]), None);
        assert_eq!(patcher.on_data_part(&parts[0]), None);
        let joined = patcher
            .on_data_part(&parts[1])
            .expect("the record, once whole");
        assert_eq!(joined, record);
        let (outcome, action) = patcher.on_data(&joined);
        assert!(
            matches!(outcome, DataOutcome::Applied { .. }),
            "{outcome:?}"
        );
        assert!(action.send_end, "the patch's one record is in");
        patcher.on_end();
        let reader = DatFile::open(&overlay.container(DatTarget::Local)).expect("the overlay");
        assert_eq!(reader.read(a).unwrap(), data);

        // Parts that name one record and make another are dropped.
        let mut other = record.clone();
        other.resource_id = 0x2100_0002;
        let body = dereth_protocol::write_body(&other).expect("a body");
        let liar = DddDataPart {
            dat_file_type: 1,
            dat_file_id: 3,
            resource_id: a.raw(),
            index: 0,
            count: 1,
            bytes: body,
        };
        assert_eq!(patcher.on_data_part(&liar), None);
        assert!(
            patcher
                .notices()
                .iter()
                .any(|n| n.contains("make record 0x21000002")),
            "{:?}",
            patcher.notices()
        );
    }

    /// Behaviour: none (completed patch writes stamp both records and revision metadata at the host boundary).
    #[test]
    fn patch_records_and_completed_revisions_receive_wall_clock_dates() {
        let scratch =
            dereth_dat::testing::ScratchDir::new("ddd-entry-dates").expect("scratch directory");
        let dir = scratch.path().to_path_buf();
        let base_path = DatTarget::Local.in_dir(&dir.join("base"));
        std::fs::create_dir_all(dir.join("base")).expect("base folder");
        {
            let mut writer =
                dereth_dat::write::DatWriter::create(&base_path, 0x400, 1, 3, 64 * 1024)
                    .expect("create");
            writer
                .save(
                    dereth_dat::ITERATION_LIST,
                    &dereth_dat::iteration::encode(&[1]),
                    1,
                    0,
                    1,
                )
                .expect("seed iterations");
        }
        let base = DatFile::open(&base_path).expect("the base");
        let overlay = OverlayDir::new(&dir.join("overlay")).expect("an overlay folder");
        let id = DataId(0x2100_0001);
        let mut patcher = DddPatcher::new(Some(OverlayTarget::with_bases(
            overlay.clone(),
            [(DatTarget::Local, base.clone())],
            "a world",
        )));
        patcher.on_interrogation();
        let (_, action) = patcher.on_begin(&DddBeginDdd {
            data_expected: 4,
            revisions: vec![dereth_protocol::admin::PatchRevision {
                dat_file_type: 1,
                dat_file_id: 3,
                iteration: 2,
                ids_to_download: vec![id.raw()],
                ids_to_purge: Vec::new(),
            }],
        });
        assert!(!action.send_end);
        let before = entry_date(crate::platform::clock::system_unix_time());
        assert!(before > 1, "the host clock differs from the seeded date");
        let (outcome, action) = patcher.on_data(&DddData {
            dat_file_type: 1,
            dat_file_id: 3,
            resource_type: 0x21,
            resource_id: id.raw(),
            iteration: 2,
            compressed: 0,
            version: 1,
            data_size: 8,
            data: vec![1, 2, 3, 4],
        });
        let after = entry_date(crate::platform::clock::system_unix_time());
        assert!(
            matches!(outcome, DataOutcome::Applied { .. }),
            "{outcome:?}"
        );
        assert!(action.send_end, "the revision completed");
        patcher.on_end();
        let reader = DatFile::open(&overlay.container(DatTarget::Local)).expect("the overlay");
        for record in [id, dereth_dat::ITERATION_LIST] {
            let date = reader.entry(record).expect("written entry").date;
            assert!(
                (before..=after).contains(&date),
                "{record:?}: {date} outside {before}..={after}"
            );
        }
        assert_eq!(reader.iteration_list().expect("iterations"), [2]);
        // Read over its base, the file's iterations are the base's and the overlay's.
        let layer = dereth_dat::overlay::Layer::over(&base, reader, Some("a world"))
            .expect("the overlay over its base");
        assert_eq!(
            base.layered(std::sync::Arc::new(layer))
                .iteration_list()
                .unwrap(),
            [1, 2]
        );
        assert!(
            DatFile::open(&base_path).unwrap().entry(id).is_none(),
            "the base is untouched"
        );
        drop(base);
        drop(patcher);
        drop(scratch);
    }

    /// Behaviour: none (a world's download of a record only older files hold: the second set of regions)
    #[test]
    fn a_region_of_the_older_files_second_set_is_taken_over_those_files_only() {
        let id = DataId(0x130F_0000);
        let take = |name: &str, base: Vec<u8>| {
            let scratch = dereth_dat::testing::ScratchDir::new(name).expect("scratch directory");
            let path = scratch.path().join("a-file");
            std::fs::write(&path, base).expect("the base");
            let base = DatFile::open(&path).expect("the base");
            let overlay =
                OverlayDir::new(&scratch.path().join("overlay")).expect("an overlay folder");
            let mut patcher = DddPatcher::new(Some(OverlayTarget::with_bases(
                overlay,
                [(DatTarget::Portal, base)],
                "a world",
            )));
            patcher.on_interrogation();
            patcher.on_begin(&DddBeginDdd {
                data_expected: 4,
                revisions: vec![dereth_protocol::admin::PatchRevision {
                    dat_file_type: 0,
                    dat_file_id: 1,
                    iteration: 106,
                    ids_to_download: vec![id.raw()],
                    ids_to_purge: Vec::new(),
                }],
            });
            let (outcome, _) = patcher.on_data(&DddData {
                dat_file_type: 0,
                dat_file_id: 1,
                resource_type: 0x13,
                resource_id: id.raw(),
                iteration: 106,
                compressed: 0,
                version: 1,
                data_size: 8,
                data: vec![1, 2, 3, 4],
            });
            outcome
        };
        let classic = dereth_dat::testing::classic_container(0x100, 105, &[(0x0100_0000, vec![7])]);
        let outcome = take("ddd-classic-region", classic);
        assert!(
            matches!(outcome, DataOutcome::Applied { .. }),
            "{outcome:?}"
        );
        let scratch = dereth_dat::testing::ScratchDir::new("ddd-modern-base").expect("scratch");
        let modern_path = scratch.path().join("a-modern-file");
        dereth_dat::write::DatWriter::create(&modern_path, 0x400, 1, 2, 64 * 1024).expect("create");
        let modern = std::fs::read(&modern_path).expect("the file");
        let outcome = take("ddd-modern-region", modern);
        assert!(
            matches!(
                outcome,
                DataOutcome::Refused(DddRefusal::WrongDatFile { .. })
            ),
            "{outcome:?}"
        );
    }

    /// A language file in `dir` holding the iteration list and the records `ids`, written in the
    /// order given and stamped `date`.
    fn language_file(
        dir: &std::path::Path,
        ids: impl IntoIterator<Item = u32>,
        date: u32,
    ) -> DatFile {
        std::fs::create_dir_all(dir).expect("folder");
        let path = DatTarget::Local.in_dir(dir);
        {
            let mut w = dereth_dat::write::DatWriter::create(&path, 0x400, 1, 3, 64 * 1024)
                .expect("create");
            for id in ids {
                w.save(DataId(id), &id.to_le_bytes(), 1, 1, date)
                    .expect("a record");
            }
            w.save(
                dereth_dat::ITERATION_LIST,
                &dereth_dat::iteration::encode(&[1]),
                1,
                0,
                date,
            )
            .expect("seed iterations");
        }
        DatFile::open(&path).expect("the file")
    }

    /// Behaviour: none (the overlay extension's base check: a base is known by its records).
    /// Behaviour: none (a world's overlay changing between two sessions)
    /// A client that kept two records of an older overlay of the world, given the manifest of a
    /// newer one that holds only one of them, takes the other out of its copy, so the base's own
    /// record is read again, and the file is reopened at the patch's end.
    #[test]
    fn a_record_a_newer_overlay_no_longer_holds_is_taken_out_of_the_clients_copy() {
        let scratch =
            dereth_dat::testing::ScratchDir::new("ddd-overlay-drops").expect("scratch directory");
        let dir = scratch.path().to_path_buf();
        let base = language_file(&dir.join("base"), [0x2100_0001, 0x2100_0002], 1);
        let overlay = OverlayDir::new(&dir.join("overlay")).expect("an overlay folder");
        let (kept, dropped) = (DataId(0x2100_0002), DataId(0x2100_0003));
        let kept_hash = {
            let mut w = overlay
                .writer(
                    DatTarget::Local,
                    &base,
                    "client_local_English.dat",
                    "a world",
                    1,
                )
                .expect("the older overlay");
            for id in [kept, dropped] {
                w.save(&base, id, b"older", 1, 2, 1).expect("a record");
            }
            w.add_iteration(2, 1).expect("its revision");
            w.flush(1).expect("flushed");
            w.hash_of(kept).expect("the kept record's hash")
        };
        let newer = DddOverlayManifest {
            world_key: "a world".into(),
            total_bytes: 0,
            files: vec![dereth_protocol::admin::OverlayFileManifest {
                dat_file_type: 1,
                dat_file_id: 3,
                base_name: "client_local_English.dat".into(),
                base_fingerprint: dereth_dat::overlay::fingerprint(&base),
                base_records: None,
                base_iterations: 1,
                exact_iterations: false,
                revisions: vec![2],
                records: vec![dereth_protocol::admin::OverlayRecord {
                    id: kept.raw(),
                    iteration: 2,
                    size: 5,
                    sha256: kept_hash,
                }],
                tombstones: Vec::new(),
            }],
            part: None,
        };
        let mut patcher = DddPatcher::new(Some(OverlayTarget::with_bases(
            overlay.clone(),
            [(DatTarget::Local, base.clone())],
            "a world",
        )));
        patcher.on_manifest(&newer);
        assert_eq!(patcher.refused(), None);
        assert!(
            patcher.changed.contains(&DatTarget::Local),
            "the file is reopened"
        );
        drop(patcher);
        let w = overlay
            .writer(
                DatTarget::Local,
                &base,
                "client_local_English.dat",
                "a world",
                1,
            )
            .expect("the overlay");
        let held: Vec<DataId> = w.record_ids().collect();
        assert_eq!(
            held,
            [kept],
            "the dropped record is gone, the kept one stays"
        );
        drop(w);
        let layered = base.layered(std::sync::Arc::new(
            overlay
                .layer_over(DatTarget::Local, &base, Some("a world"))
                .expect("the layer opens")
                .expect("a layer"),
        ));
        assert_eq!(
            layered.read(DataId(0x2100_0003)).ok(),
            None,
            "the base never held 0x21000003, and the overlay no longer does"
        );
        assert_eq!(
            layered.read(kept).expect("the kept record"),
            b"older",
            "the newer overlay's record stays"
        );
        drop(scratch);
    }

    /// One login to a world behind a relay whose server sends only what is new since iteration
    /// `held`: `records` (each its id's bytes), reaching `iteration`. The records promised come only
    /// when `whole`; a download cut short brings none.
    fn relay_push(
        overlay: &OverlayDir,
        base: &DatFile,
        held: u32,
        iteration: u32,
        records: &[u32],
        whole: bool,
    ) {
        let hash = |id: u32| dereth_dat::overlay::record_hash(&id.to_le_bytes());
        let mut p = DddPatcher::new(Some(OverlayTarget::with_bases(
            overlay.clone(),
            [(DatTarget::Local, base.clone())],
            "a world",
        )));
        p.on_interrogation();
        p.on_manifest(&DddOverlayManifest {
            world_key: "a world".into(),
            total_bytes: 4,
            files: vec![OverlayFileManifest {
                dat_file_type: 1,
                dat_file_id: 3,
                base_name: "client_local_English.dat".into(),
                base_fingerprint: dereth_dat::overlay::fingerprint(base),
                base_records: None,
                base_iterations: held,
                exact_iterations: true,
                revisions: vec![iteration],
                records: records
                    .iter()
                    .map(|&id| dereth_protocol::admin::OverlayRecord {
                        id,
                        iteration,
                        size: 4,
                        sha256: hash(id),
                    })
                    .collect(),
                tombstones: Vec::new(),
            }],
            part: None,
        });
        assert_eq!(p.refused(), None, "{:?}", p.notices());
        p.on_begin(&DddBeginDdd {
            data_expected: 4,
            revisions: vec![dereth_protocol::admin::PatchRevision {
                dat_file_type: 1,
                dat_file_id: 3,
                iteration,
                ids_to_download: records.to_vec(),
                ids_to_purge: Vec::new(),
            }],
        });
        for &id in records.iter().filter(|_| whole) {
            let (outcome, _) = p.on_data(&DddData {
                dat_file_type: 1,
                dat_file_id: 3,
                resource_type: 0,
                resource_id: id,
                iteration,
                compressed: 0,
                version: 1,
                data_size: 8,
                data: id.to_le_bytes().to_vec(),
            });
            assert!(outcome.wrote(), "{outcome:?}");
        }
        p.on_end();
    }

    /// What the overlay holds, its newest iteration, and whether it says it is whole.
    fn kept_copy(overlay: &OverlayDir, base: &DatFile) -> (Vec<u32>, u32, bool) {
        let layer = overlay
            .layer_over(DatTarget::Local, base, Some("a world"))
            .expect("the layer opens")
            .expect("a layer");
        let ids = layer.records().map(|(id, _)| id.raw()).collect();
        let newest = *layer.own_iterations().iter().max().expect("an iteration");
        (ids, newest, layer.manifest().whole)
    }

    /// Behaviour: none (a relayed world that sends only what is new)
    /// A world that sends only what is new since the client's iterations adds to what the client
    /// kept: a later push drops nothing of an earlier one, and the copy stays whole.
    #[test]
    fn a_push_of_only_what_is_new_keeps_what_the_client_holds() {
        const OLD: [u32; 2] = [0x2100_0002, 0x2100_0010];
        const NEW: u32 = 0x2100_0011;
        let scratch = dereth_dat::testing::ScratchDir::new("ddd-relay-adds").expect("scratch");
        let base = language_file(&scratch.path().join("base"), [0x2100_0001, OLD[0]], 1);
        let overlay = OverlayDir::new(&scratch.path().join("overlay")).expect("a folder");
        // The file's own iteration is 1: the first push starts there, and is everything.
        relay_push(&overlay, &base, 1, 10_007, &OLD, true);
        assert_eq!(kept_copy(&overlay, &base), (OLD.to_vec(), 10_007, true));
        relay_push(&overlay, &base, 10_007, 10_018, &[NEW], true);
        assert_eq!(
            kept_copy(&overlay, &base),
            (vec![OLD[0], OLD[1], NEW], 10_018, true)
        );
        // A push that brings nothing new but its number, and one cut short, drop nothing either.
        relay_push(&overlay, &base, 10_018, 10_019, &[], true);
        relay_push(&overlay, &base, 10_019, 10_020, &[0x2100_0012], false);
        assert_eq!(
            kept_copy(&overlay, &base),
            (vec![OLD[0], OLD[1], NEW], 10_019, true)
        );
        drop(scratch);
    }

    /// Behaviour: none (a relayed world that sends only what is new)
    /// A copy an earlier client left short, answered for as the file alone, is sent everything: the
    /// list starts at the file's own iteration, so it is the whole one, and what it does not name
    /// goes. The copy says it is whole once all of it is in, and not when the download is cut short.
    #[test]
    fn a_push_from_the_files_own_iteration_is_the_whole_list_and_the_copy_says_so_once_it_is_in() {
        const STALE: u32 = 0x2100_0020;
        const WORLD: [u32; 2] = [0x2100_0002, 0x2100_0010];
        let scratch = dereth_dat::testing::ScratchDir::new("ddd-relay-whole").expect("scratch");
        let base = language_file(&scratch.path().join("base"), [0x2100_0001, WORLD[0]], 1);
        let overlay = OverlayDir::new(&scratch.path().join("overlay")).expect("a folder");
        {
            let mut w = overlay
                .writer(
                    DatTarget::Local,
                    &base,
                    "client_local_English.dat",
                    "a world",
                    1,
                )
                .expect("an earlier client's copy");
            w.set_exact_iterations(&[1, 10_007, 10_018], 1)
                .expect("numbered as the world does");
            w.put(DataId(STALE), b"old", 1, 10_018, 1)
                .expect("a record");
        }
        relay_push(&overlay, &base, 10_018, 10_018, &[], true);
        assert_eq!(
            kept_copy(&overlay, &base),
            (vec![STALE], 10_018, false),
            "nothing said it is whole"
        );
        relay_push(&overlay, &base, 1, 10_018, &WORLD, false);
        assert!(!kept_copy(&overlay, &base).2, "cut short: asked for again");
        relay_push(&overlay, &base, 1, 10_018, &WORLD, true);
        assert_eq!(kept_copy(&overlay, &base), (WORLD.to_vec(), 10_018, true));
        drop(scratch);
    }

    /// Behaviour: none (a world's overlay changing between two sessions)
    /// A base record an older overlay of the world deleted reads again once the manifest of a
    /// newer one no longer makes that deletion.
    #[test]
    fn a_deletion_a_newer_overlay_no_longer_makes_is_lifted() {
        let scratch = dereth_dat::testing::ScratchDir::new("ddd-overlay-undelete")
            .expect("scratch directory");
        let dir = scratch.path().to_path_buf();
        let base = language_file(&dir.join("base"), [0x2100_0001, 0x2100_0002], 1);
        let overlay = OverlayDir::new(&dir.join("overlay")).expect("an overlay folder");
        let hidden = DataId(0x2100_0001);
        let still_hidden = DataId(0x2100_0002);
        {
            let mut w = overlay
                .writer(
                    DatTarget::Local,
                    &base,
                    "client_local_English.dat",
                    "a world",
                    1,
                )
                .expect("the older overlay");
            w.tombstone(hidden, 0, 2).expect("deleted");
            w.tombstone(still_hidden, 0, 2).expect("second deletion");
            w.add_iteration(2, 1).expect("its revision");
            w.flush(1).expect("flushed");
        }
        let read = |overlay: &OverlayDir| {
            base.layered(std::sync::Arc::new(
                overlay
                    .layer_over(DatTarget::Local, &base, Some("a world"))
                    .expect("the layer opens")
                    .expect("a layer"),
            ))
            .read(hidden)
            .ok()
        };
        assert_eq!(read(&overlay), None, "the older overlay hides it");
        let newer = DddOverlayManifest {
            world_key: "a world".into(),
            total_bytes: 0,
            files: vec![dereth_protocol::admin::OverlayFileManifest {
                dat_file_type: 1,
                dat_file_id: 3,
                base_name: "client_local_English.dat".into(),
                base_fingerprint: dereth_dat::overlay::fingerprint(&base),
                base_records: None,
                base_iterations: 1,
                exact_iterations: false,
                revisions: vec![2],
                records: Vec::new(),
                tombstones: vec![dereth_protocol::admin::OverlayTombstone {
                    id: still_hidden.raw(),
                    mask: 0,
                    iteration: 2,
                }],
            }],
            part: None,
        };
        let mut patcher = DddPatcher::new(Some(OverlayTarget::with_bases(
            overlay.clone(),
            [(DatTarget::Local, base.clone())],
            "a world",
        )));
        patcher.on_manifest(&newer);
        assert_eq!(patcher.refused(), None);
        assert!(
            patcher.changed.contains(&DatTarget::Local),
            "the file is reopened"
        );
        drop(patcher);
        assert_eq!(
            read(&overlay).as_deref(),
            Some(&0x2100_0001u32.to_le_bytes()[..]),
            "the base's record reads again"
        );
        let current = overlay
            .layer_over(DatTarget::Local, &base, Some("a world"))
            .unwrap()
            .unwrap();
        assert_eq!(current.tombstones().len(), 1);
        assert!(current.hides(still_hidden));
        drop(current);
        drop(scratch);
    }

    #[test]
    fn a_manifest_naming_the_bases_records_is_taken_over_a_file_laid_out_otherwise() {
        let scratch =
            dereth_dat::testing::ScratchDir::new("ddd-base-records").expect("scratch directory");
        let dir = scratch.path().to_path_buf();
        // The world's overlay was made over a file holding these records in the other order.
        let made = language_file(&dir.join("made"), [0x2100_0001, 0x2100_0002], 1);
        let base = language_file(&dir.join("base"), [0x2100_0002, 0x2100_0001], 9);
        assert_ne!(
            dereth_dat::overlay::fingerprint(&made),
            dereth_dat::overlay::fingerprint(&base)
        );
        let manifest = |records: Option<[u8; 32]>| DddOverlayManifest {
            world_key: "a world".into(),
            total_bytes: 0,
            files: vec![dereth_protocol::admin::OverlayFileManifest {
                dat_file_type: 1,
                dat_file_id: 3,
                base_name: "client_local_English.dat".into(),
                base_fingerprint: dereth_dat::overlay::fingerprint(&made),
                base_records: records,
                base_iterations: 1,
                exact_iterations: false,
                revisions: vec![2],
                records: Vec::new(),
                tombstones: Vec::new(),
            }],
            part: None,
        };
        let patcher = |tag: &str| {
            let overlay = OverlayDir::new(&dir.join(tag)).expect("an overlay folder");
            DddPatcher::new(Some(OverlayTarget::with_bases(
                overlay,
                [(DatTarget::Local, base.clone())],
                "a world",
            )))
        };
        let same = dereth_dat::overlay::records_digest(&made).expect("the records");

        let mut taken = patcher("taken");
        taken.on_manifest(&manifest(Some(same)));
        assert_eq!(taken.refused(), None, "the same records are the same base");

        let mut other = patcher("other");
        other.on_manifest(&manifest(Some([0xCD; 32])));
        assert!(
            other.refused().is_some_and(|r| r.contains("records")),
            "{:?}",
            other.refused()
        );

        // A manifest that names no records names its base by its layout alone.
        let mut layout = patcher("layout");
        layout.on_manifest(&manifest(None));
        assert!(layout.refused().is_some_and(|r| r.contains("made against")));
        drop(scratch);
    }

    /// An overlay of `world` in folder `dir` over `base`, holding `record` as `body`.
    fn land_overlay(dir: &Path, base: &DatFile, world: &str, record: u32, body: &[u8]) {
        let folder = OverlayDir::new(dir).expect("a folder");
        let mut w = dereth_dat::overlay::OverlayWriter::open_or_create(
            &folder.container(DatTarget::Local),
            base,
            "client_local_English.dat",
            world,
            0,
        )
        .expect("an overlay");
        w.put(DataId(record), body, 1, 2, 0).expect("the record");
        w.add_iteration(2, 0).expect("its iteration");
        w.flush(0).expect("written");
    }

    /// Behaviour: none (tooling: a world on a land this computer built starts from it)
    /// A server's world on a land this computer built (`<key> land <n>`) starts its folder from
    /// that land, not from another land handed over ahead of it, so what the land holds is not
    /// sent again; the world's older lands kept at that server are let go past the one before it.
    #[test]
    fn a_land_world_starts_from_the_land_built_here_and_its_older_lands_are_let_go() {
        const ADDRESS: &str = "127.0.0.1:9000";
        const RECORD: u32 = 0x2100_0003;
        let scratch = dereth_dat::testing::ScratchDir::new("ddd-local-land").expect("scratch");
        let base = language_file(&scratch.path().join("base"), [0x2100_0001, 0x2100_0002], 1);
        let body = vec![5u8; 24];
        let world = dereth_dat::overlay::land_world("World", 1001);
        let built = scratch.path().join("library/newdereth/overlay");
        land_overlay(&built, &base, &world, RECORD, &body);
        let says = dereth_pack::land::BuiltLand {
            format: 1,
            revision: 1,
            recipe: "aa".into(),
            recipe_generation: 1,
            land: 1001,
            world: world.clone(),
            content: "bb".into(),
        };
        std::fs::write(built.join(dereth_pack::land::BUILT), says.text()).expect("land.toml");
        // Another land built here, handed over ahead of it, which this world does not start from.
        let other_world = dereth_dat::overlay::land_world("World", 1000);
        let other = scratch.path().join("library/other/overlay");
        land_overlay(&other, &base, &other_world, RECORD, &[9u8; 24]);
        let other_says = dereth_pack::land::BuiltLand {
            land: 1000,
            world: other_world,
            ..says.clone()
        };
        std::fs::write(other.join(dereth_pack::land::BUILT), other_says.text()).expect("land.toml");
        let root = scratch.path().join("server");
        // Two older lands of the world, and another world, already kept at this server.
        for (n, name) in [
            dereth_dat::overlay::land_world("World", 998),
            dereth_dat::overlay::land_world("World", 999),
            "Elsewhere land 5".to_owned(),
        ]
        .into_iter()
        .enumerate()
        {
            let folder = crate::world_overlay::world_folder(&root, &name);
            land_overlay(&folder, &base, &name, RECORD, &body);
            // Each written before the next.
            let at = std::time::UNIX_EPOCH
                + std::time::Duration::from_secs(1_000 + u64::try_from(n).unwrap());
            for e in std::fs::read_dir(&folder).unwrap() {
                let f = std::fs::File::options()
                    .write(true)
                    .open(e.unwrap().path())
                    .unwrap();
                f.set_modified(at).unwrap();
            }
        }
        let start = crate::world_overlay::world_folder(&root, ADDRESS);
        let mut p = DddPatcher::new(Some(
            OverlayTarget::with_bases(
                OverlayDir::new(&start).expect("a folder"),
                [(DatTarget::Local, base.clone())],
                ADDRESS,
            )
            .for_each_world_in(&root, ADDRESS, ADDRESS),
        ));
        p.set_dat_overlays(vec![other, built.clone()]);
        p.on_interrogation();
        p.answered_for(None);
        p.on_manifest(&DddOverlayManifest {
            world_key: world.clone(),
            total_bytes: 0,
            files: vec![dereth_protocol::admin::OverlayFileManifest {
                dat_file_type: 1,
                dat_file_id: 3,
                base_name: "client_local_English.dat".into(),
                base_fingerprint: dereth_dat::overlay::fingerprint(&base),
                base_records: None,
                base_iterations: 1,
                exact_iterations: false,
                revisions: vec![2],
                records: vec![dereth_protocol::admin::OverlayRecord {
                    id: RECORD,
                    iteration: 2,
                    size: 24,
                    sha256: dereth_dat::overlay::record_hash(&body),
                }],
                tombstones: Vec::new(),
            }],
            part: None,
        });
        assert_eq!(p.refused(), None, "{:?}", p.notices());
        assert!(p.take_switched());
        let own = crate::world_overlay::world_folder(&root, &world);
        assert_eq!(p.dir(), Some(own.as_path()));
        let layer = OverlayDir::new(&own)
            .unwrap()
            .layer_over(DatTarget::Local, &base, Some(&world))
            .expect("the land built here")
            .expect("a container");
        assert_eq!(layer.read(DataId(RECORD)).unwrap(), body);
        assert_eq!(p.land_hint(), None);
        let kept = |name: &str| crate::world_overlay::world_folder(&root, name).is_dir();
        assert!(
            kept(&dereth_dat::overlay::land_world("World", 999)),
            "the land before"
        );
        assert!(
            !kept(&dereth_dat::overlay::land_world("World", 998)),
            "an older land goes"
        );
        assert!(kept("Elsewhere land 5"), "another world's lands stay");
        drop(p);
        drop(scratch);
    }

    /// Behaviour: none (tooling: a world on a land this computer built starts from it)
    /// A run that starts on the folder of the land's world, noted as the one its server served
    /// last, finds it empty (a start from the land that failed, or a folder emptied since): the
    /// world naming itself starts that folder from the land built here, and the files are read
    /// through it, so the land is not sent again.
    #[test]
    fn an_empty_folder_of_the_land_world_played_last_starts_from_the_land_built_here() {
        const ADDRESS: &str = "127.0.0.1:9000";
        const RECORD: u32 = 0x2100_0003;
        let scratch = dereth_dat::testing::ScratchDir::new("ddd-land-again").expect("scratch");
        let base = language_file(&scratch.path().join("base"), [0x2100_0001, 0x2100_0002], 1);
        let body = vec![5u8; 24];
        let world = dereth_dat::overlay::land_world("World", 1001);
        let built = scratch.path().join("library/newdereth/overlay");
        land_overlay(&built, &base, &world, RECORD, &body);
        let says = dereth_pack::land::BuiltLand {
            format: 1,
            revision: 1,
            recipe: "aa".into(),
            recipe_generation: 1,
            land: 1001,
            world: world.clone(),
            content: "bb".into(),
        };
        std::fs::write(built.join(dereth_pack::land::BUILT), says.text()).expect("land.toml");
        let root = scratch.path().join("server");
        crate::world_overlay::remember_world(&root, &world).expect("noted");
        let own = crate::world_overlay::world_folder(&root, &world);
        let mut p = DddPatcher::new(Some(
            OverlayTarget::with_bases(
                OverlayDir::new(&own).expect("a folder"),
                [(DatTarget::Local, base.clone())],
                &world,
            )
            .for_each_world_in(&root, ADDRESS, &world),
        ));
        p.set_dat_overlays(vec![built]);
        p.on_interrogation();
        p.answered_for(None);
        p.on_manifest(&DddOverlayManifest {
            world_key: world.clone(),
            total_bytes: 0,
            files: Vec::new(),
            part: None,
        });
        assert_eq!(p.refused(), None, "{:?}", p.notices());
        assert!(p.take_switched(), "the files are read through the land now");
        assert_eq!(p.dir(), Some(own.as_path()));
        let layer = OverlayDir::new(&own)
            .unwrap()
            .layer_over(DatTarget::Local, &base, Some(&world))
            .expect("the land built here")
            .expect("a container");
        assert_eq!(layer.read(DataId(RECORD)).unwrap(), body);
        // Asked again, the folder holds the land: it is not started again.
        p.on_interrogation();
        p.answered_for(Some(&world));
        p.on_manifest(&DddOverlayManifest {
            world_key: world.clone(),
            total_bytes: 0,
            files: Vec::new(),
            part: None,
        });
        assert!(!p.take_switched());
        drop(p);
        drop(scratch);
    }

    /// Behaviour: net.dat-patch.each-world-a-server-serves-keeps-its-own-folder
    /// A world the client already keeps, reached at an address it has not played it at: named ahead
    /// of the patch's start, with its manifest to come behind it, the start's deletions go into the
    /// folder the client keeps for that world. The name alone is not taken for the manifest.
    #[test]
    fn a_world_named_ahead_of_the_patchs_start_is_patched_in_the_folder_kept_for_it() {
        const ADDRESS: &str = "127.0.0.1:9000";
        let scratch = dereth_dat::testing::ScratchDir::new("ddd-named").expect("scratch");
        let (gone, kept) = (0x2100_0001, 0x2100_0002);
        let base = language_file(&scratch.path().join("base"), [gone, kept], 1);
        let root = scratch.path().join("server");
        let own = crate::world_overlay::world_folder(&root, "World");
        land_overlay(&own, &base, "World", 0x2100_0003, &[5; 24]);
        let start = crate::world_overlay::world_folder(&root, ADDRESS);
        let mut p = DddPatcher::new(Some(
            OverlayTarget::with_bases(
                OverlayDir::new(&start).expect("a folder"),
                [(DatTarget::Local, base.clone())],
                ADDRESS,
            )
            .for_each_world_in(&root, ADDRESS, ADDRESS),
        ));
        p.on_interrogation();
        p.answered_for(None);
        let name = DddOverlayManifest {
            world_key: "World".into(),
            ..DddOverlayManifest::default()
        };
        p.on_manifest_part(&name);
        assert!(!p.manifest_seen(), "the manifest is still to come");
        assert!(p.take_switched());
        assert_eq!(p.dir(), Some(own.as_path()));
        p.on_begin(&DddBeginDdd {
            data_expected: 0,
            revisions: vec![dereth_protocol::admin::PatchRevision {
                dat_file_type: 1,
                dat_file_id: 3,
                iteration: 3,
                ids_to_download: Vec::new(),
                ids_to_purge: vec![gone],
            }],
        });
        p.on_manifest_part(&DddOverlayManifest {
            files: vec![dereth_protocol::admin::OverlayFileManifest {
                dat_file_type: 1,
                dat_file_id: 3,
                base_name: "client_local_English.dat".into(),
                base_fingerprint: dereth_dat::overlay::fingerprint(&base),
                base_records: None,
                base_iterations: 1,
                exact_iterations: false,
                revisions: vec![3],
                records: Vec::new(),
                tombstones: vec![dereth_protocol::admin::OverlayTombstone {
                    id: gone,
                    mask: 0,
                    iteration: 3,
                }],
            }],
            ..name
        });
        p.on_end();
        assert_eq!(p.refused(), None, "{:?}", p.notices());
        assert!(p.manifest_seen());
        let layer = OverlayDir::new(&own)
            .unwrap()
            .layer_over(DatTarget::Local, &base, Some("World"))
            .expect("the world's overlay")
            .expect("a container");
        assert!(layer.read(DataId(gone)).is_err(), "deleted there");
        assert!(
            !start.is_dir() || OverlayDir::new(&start).unwrap().containers().is_empty(),
            "nothing is written under the address"
        );
    }

    /// Behaviour: none (tooling: which side a player is told to update)
    #[test]
    fn a_server_on_another_land_of_a_world_built_here_says_which_side_is_behind() {
        let scratch = dereth_dat::testing::ScratchDir::new("ddd-land-hint").expect("scratch");
        let built = scratch.path().join("land");
        std::fs::create_dir_all(&built).unwrap();
        let says = dereth_pack::land::BuiltLand {
            format: 1,
            revision: 2,
            recipe: "aa".into(),
            recipe_generation: 3,
            land: 2003,
            world: dereth_dat::overlay::land_world("World", 2003),
            content: "bb".into(),
        };
        std::fs::write(built.join(dereth_pack::land::BUILT), says.text()).unwrap();
        let hint = |n: u32| {
            land_hint(
                std::slice::from_ref(&built),
                &dereth_dat::overlay::land_world("World", n),
            )
        };
        assert!(hint(3001).unwrap().contains("update Dereth"));
        assert!(hint(1003).unwrap().contains("host needs to update"));
        assert!(hint(2004)
            .unwrap()
            .contains("update the world in the Library"));
        assert!(hint(2002).unwrap().contains("host needs to update"));
        // The same land's number holding other content: built by another build of Dereth.
        let rebuilt = land_hint(
            std::slice::from_ref(&built),
            &dereth_dat::overlay::land_content_world("World", 2003, &[7; 32]),
        );
        assert!(rebuilt.unwrap().contains("another build of Dereth"));
        assert_eq!(
            land_hint(std::slice::from_ref(&built), "Another land 2003"),
            None
        );
        assert_eq!(land_hint(std::slice::from_ref(&built), "World"), None);
    }

    /// Behaviour: none (a world kept in a folder of its own: records that come ahead of its name)
    /// Records that come ahead of the world's name, written in the folder the run started on, go
    /// with the world into its own folder when it names itself, and are held to its manifest
    /// there: the one it names is kept, another refuses the world and goes.
    #[test]
    fn records_ahead_of_the_worlds_name_go_into_its_own_folder_and_are_held_to_its_manifest() {
        const ADDRESS: &str = "127.0.0.1:9000";
        const RECORD: u32 = 0x2100_0003;
        let scratch =
            dereth_dat::testing::ScratchDir::new("ddd-each-world").expect("scratch directory");
        let base = language_file(&scratch.path().join("base"), [0x2100_0001, 0x2100_0002], 1);
        let body = vec![7u8; 24];
        let turn = |tag: &str, sent: &[u8]| {
            let root = scratch.path().join(tag);
            let start = crate::world_overlay::world_folder(&root, ADDRESS);
            let mut p = DddPatcher::new(Some(
                OverlayTarget::with_bases(
                    OverlayDir::new(&start).expect("a folder"),
                    [(DatTarget::Local, base.clone())],
                    ADDRESS,
                )
                .for_each_world_in(&root, ADDRESS, ADDRESS),
            ));
            p.on_interrogation();
            p.answered_for(None);
            let data = DddData {
                dat_file_type: 1,
                dat_file_id: 3,
                resource_type: 0x21,
                resource_id: RECORD,
                iteration: 2,
                compressed: 0,
                version: 1,
                data_size: u32::try_from(sent.len() + 4).unwrap(),
                data: sent.to_vec(),
            };
            assert!(p.on_data(&data).0.wrote(), "ahead of the name");
            p.on_manifest(&DddOverlayManifest {
                world_key: "World".into(),
                total_bytes: 0,
                files: vec![dereth_protocol::admin::OverlayFileManifest {
                    dat_file_type: 1,
                    dat_file_id: 3,
                    base_name: "client_local_English.dat".into(),
                    base_fingerprint: dereth_dat::overlay::fingerprint(&base),
                    base_records: None,
                    base_iterations: 1,
                    exact_iterations: false,
                    revisions: vec![2],
                    records: vec![dereth_protocol::admin::OverlayRecord {
                        id: RECORD,
                        iteration: 2,
                        size: 24,
                        sha256: dereth_dat::overlay::record_hash(&body),
                    }],
                    tombstones: Vec::new(),
                }],
                part: None,
            });
            (p, root, start)
        };

        let (mut p, root, start) = turn("named", &body);
        assert_eq!(p.refused(), None, "{:?}", p.notices());
        assert!(p.take_switched());
        let own = crate::world_overlay::world_folder(&root, "World");
        assert_eq!(p.dir(), Some(own.as_path()));
        assert!(
            OverlayDir::new(&start).unwrap().containers().is_empty(),
            "nothing is left where the run started"
        );
        let (_, action) = p.on_begin(&DddBeginDdd {
            data_expected: 24,
            revisions: vec![dereth_protocol::admin::PatchRevision {
                dat_file_type: 1,
                dat_file_id: 3,
                iteration: 2,
                ids_to_download: vec![RECORD],
                ids_to_purge: Vec::new(),
            }],
        });
        assert!(
            action.send_end,
            "the record ahead of the name retired its download"
        );
        p.on_end();
        let dir = OverlayDir::new(&own).unwrap();
        assert_eq!(dir.world_key().as_deref(), Some("World"));
        let layer = dir
            .layer_over(DatTarget::Local, &base, Some("World"))
            .expect("the world's own")
            .expect("a container");
        assert_eq!(layer.read(DataId(RECORD)).unwrap(), body);

        let (p, root, _) = turn("forged", &[9u8; 24]);
        assert!(
            p.refused().is_some_and(|r| r.contains("not the record")),
            "{:?}",
            p.refused()
        );
        assert!(
            OverlayDir::new(&crate::world_overlay::world_folder(&root, "World"))
                .unwrap()
                .containers()
                .is_empty(),
            "the session's container goes with the refusal"
        );
        drop(p);
        drop(scratch);
    }

    /// Behaviour: net.dat-patch.a-manifest-sent-in-parts-is-joined-in-any-order
    /// A manifest sent in parts is taken only once every part has come, in whatever order they
    /// came, and is then the manifest it was cut from: the same records held to their hashes and
    /// the same deletions. A part naming an index past its count is dropped.
    #[test]
    fn a_manifest_sent_in_parts_is_taken_once_every_part_has_come_in_any_order() {
        use dereth_protocol::admin::{
            ManifestPart, OverlayFileManifest, OverlayRecord, OverlayTombstone,
        };
        let scratch =
            dereth_dat::testing::ScratchDir::new("ddd-manifest-parts").expect("scratch directory");
        let dir = scratch.path().to_path_buf();
        let base = language_file(&dir.join("base"), [0x2100_0001, 0x2100_0002], 1);
        let record = |i: u32| OverlayRecord {
            id: 0x2100_0010 + i,
            iteration: 2,
            size: 4,
            sha256: [u8::try_from(i).unwrap(); 32],
        };
        let tombstone = |i: u32| OverlayTombstone {
            id: 0x2100_0020 + i,
            mask: 0,
            iteration: 2,
        };
        let file =
            |revisions: Vec<u32>, records: Vec<OverlayRecord>, tombstones| OverlayFileManifest {
                dat_file_type: 1,
                dat_file_id: 3,
                base_name: "client_local_English.dat".into(),
                base_fingerprint: dereth_dat::overlay::fingerprint(&base),
                base_records: None,
                base_iterations: 1,
                exact_iterations: false,
                revisions,
                records,
                tombstones,
            };
        let manifest = |files, part| DddOverlayManifest {
            world_key: "a world".into(),
            total_bytes: 77,
            files,
            part,
        };
        let whole = manifest(
            vec![file(
                vec![2],
                (0..5).map(record).collect(),
                (0..2).map(tombstone).collect(),
            )],
            None,
        );
        // The parts as a server cuts them: the file named again where its records run on, its
        // revisions only in the first, its deletions after its records.
        let of = |index| Some(ManifestPart { index, count: 3 });
        let parts = [
            manifest(
                vec![file(vec![2], (0..2).map(record).collect(), Vec::new())],
                of(0),
            ),
            manifest(
                vec![file(Vec::new(), (2..5).map(record).collect(), Vec::new())],
                of(1),
            ),
            manifest(
                vec![file(
                    Vec::new(),
                    Vec::new(),
                    (0..2).map(tombstone).collect(),
                )],
                of(2),
            ),
        ];
        let patcher = |tag: &str| {
            let overlay = OverlayDir::new(&dir.join(tag)).expect("an overlay folder");
            DddPatcher::new(Some(OverlayTarget::with_bases(
                overlay,
                [(DatTarget::Local, base.clone())],
                "a world",
            )))
        };
        let mut from_whole = patcher("whole");
        from_whole.on_manifest_part(&whole);
        assert!(from_whole.manifest_seen());
        assert_eq!(from_whole.expected.len(), 5);

        for (tag, order) in [
            ("in-order", [0, 1, 2]),
            ("backwards", [2, 1, 0]),
            ("mixed", [1, 2, 0]),
        ] {
            let mut p = patcher(tag);
            // A part past its count is no part of this manifest.
            let mut stray = parts[0].clone();
            stray.part = Some(ManifestPart { index: 3, count: 3 });
            p.on_manifest_part(&stray);
            for (n, i) in order.into_iter().enumerate() {
                assert!(!p.manifest_seen(), "{tag}: not before every part, {n} in");
                p.on_manifest_part(&parts[i]);
            }
            assert!(p.manifest_seen(), "{tag}: every part is in");
            assert_eq!(p.refused(), None, "{tag}");
            assert_eq!(p.expected, from_whole.expected, "{tag}: the same records");
            assert_eq!(
                p.manifest_tombstones, from_whole.manifest_tombstones,
                "{tag}: the same deletions"
            );
            assert_eq!(p.exact, from_whole.exact, "{tag}");
        }
        drop(scratch);
    }

    /// Behaviour: net.dat-patch.a-manifests-deletions-are-written-once-whichever-comes-first
    /// The deletions a manifest names are written once whether it comes before the patch's
    /// `0xF7E7`, after it, in parts on either side of it, twice before or after it, or after the
    /// patch's end: the records they name read no more, one the revision's own purge deleted is
    /// not deleted again, and the revision is recorded. A manifest sent twice names its deletions
    /// once. The `0xF7EA` of a patch with nothing to download waits for the rest of a manifest
    /// sent in parts; a manifest after the end names the file to read again.
    #[test]
    fn a_manifests_deletions_are_written_once_whichever_comes_first() {
        use dereth_protocol::admin::{
            ManifestPart, OverlayFileManifest, OverlayTombstone, PatchRevision,
        };
        let scratch =
            dereth_dat::testing::ScratchDir::new("ddd-late-deletions").expect("scratch directory");
        let dir = scratch.path().to_path_buf();
        // Two records only the manifest deletes, one the revision purges as well, one that stays.
        let (only, also, purged, kept) = (0x2100_0001, 0x2100_0002, 0x2100_0003, 0x2100_0004);
        let base = language_file(&dir.join("base"), [only, also, purged, kept], 1);
        let file = |revisions: Vec<u32>, gone: &[u32]| OverlayFileManifest {
            dat_file_type: 1,
            dat_file_id: 3,
            base_name: "client_local_English.dat".into(),
            base_fingerprint: dereth_dat::overlay::fingerprint(&base),
            base_records: None,
            base_iterations: 1,
            exact_iterations: false,
            revisions,
            records: Vec::new(),
            tombstones: gone
                .iter()
                .map(|id| OverlayTombstone {
                    id: *id,
                    mask: 0,
                    iteration: 2,
                })
                .collect(),
        };
        let manifest = |files, part| DddOverlayManifest {
            world_key: "a world".into(),
            total_bytes: 0,
            files,
            part,
        };
        let whole = manifest(vec![file(vec![2], &[only, also, purged])], None);
        let of = |index| Some(ManifestPart { index, count: 2 });
        let parts = [
            manifest(vec![file(vec![2], &[only])], of(0)),
            manifest(vec![file(Vec::new(), &[also, purged])], of(1)),
        ];
        // Nothing to download: the revision only deletes.
        let begin = DddBeginDdd {
            data_expected: 0,
            revisions: vec![PatchRevision {
                dat_file_type: 1,
                dat_file_id: 3,
                iteration: 2,
                ids_to_download: Vec::new(),
                ids_to_purge: vec![purged],
            }],
        };
        let written = |p: &DddPatcher| -> usize {
            p.notices()
                .iter()
                .filter_map(|n| n.strip_prefix("0xF7E7 iteration 2: "))
                .filter_map(|n| n.split(' ').next()?.parse::<usize>().ok())
                .sum()
        };
        for tag in [
            "before",
            "after",
            "in-parts",
            "twice",
            "twice-before",
            "after-the-end",
        ] {
            let overlay = OverlayDir::new(&dir.join(tag)).expect("an overlay folder");
            let mut p = DddPatcher::new(Some(OverlayTarget::with_bases(
                overlay.clone(),
                [(DatTarget::Local, base.clone())],
                "a world",
            )));
            p.on_interrogation();
            let mut late = Vec::new();
            match tag {
                "before" => {
                    p.on_manifest_part(&whole);
                    assert!(p.on_begin(&begin).1.send_end, "{tag}");
                }
                "after" => {
                    assert!(p.on_begin(&begin).1.send_end, "{tag}");
                    assert!(!p.on_manifest_part(&whole).send_end, "{tag}: sent already");
                }
                "in-parts" => {
                    p.on_manifest_part(&parts[1]);
                    assert!(
                        !p.on_begin(&begin).1.send_end,
                        "{tag}: the 0xF7EA waits for the manifest's last part"
                    );
                    assert!(p.on_manifest_part(&parts[0]).send_end, "{tag}: then goes");
                }
                "twice" => {
                    assert!(p.on_begin(&begin).1.send_end, "{tag}");
                    p.on_manifest_part(&whole);
                    p.on_manifest_part(&whole);
                }
                "twice-before" => {
                    p.on_manifest_part(&whole);
                    p.on_manifest_part(&whole);
                    assert!(
                        p.notices()
                            .last()
                            .is_some_and(|n| n.ends_with("3 deletion(s)")),
                        "{tag}: named once: {:?}",
                        p.notices()
                    );
                    assert!(p.on_begin(&begin).1.send_end, "{tag}");
                }
                _ => {
                    assert!(p.on_begin(&begin).1.send_end, "{tag}");
                    p.on_end();
                    p.on_manifest_part(&whole);
                    late = p.take_late_changes();
                }
            }
            if tag != "after-the-end" {
                p.on_end();
            }
            assert_eq!(p.refused(), None, "{tag}");
            assert_eq!(
                written(&p),
                3,
                "{tag}: the purge and the manifest's two others, each once: {:?}",
                p.notices()
            );
            let ended_late = if tag == "after-the-end" {
                vec![DatTarget::Local]
            } else {
                Vec::new()
            };
            assert_eq!(late, ended_late, "{tag}: the file to read again");
            drop(p);
            let layered = base.layered(std::sync::Arc::new(
                overlay
                    .layer_over(DatTarget::Local, &base, Some("a world"))
                    .expect("the layer opens")
                    .expect("a layer"),
            ));
            for id in [only, also, purged] {
                assert_eq!(
                    layered.read(DataId(id)).ok(),
                    None,
                    "{tag}: {id:#010X} is deleted"
                );
            }
            assert_eq!(
                layered.read(DataId(kept)).expect("the kept record"),
                kept.to_le_bytes(),
                "{tag}"
            );
            let mut w = overlay
                .writer(
                    DatTarget::Local,
                    &base,
                    "client_local_English.dat",
                    "a world",
                    1,
                )
                .expect("the overlay");
            assert_eq!(w.tombstones().len(), 3, "{tag}: {:?}", w.tombstones());
            assert!(
                w.iterations().expect("its revisions").contains(&2),
                "{tag}: the revision is recorded"
            );
        }
        drop(scratch);
    }

    /// Behaviour: net.dat-patch.a-patch-waits-a-minute-at-most-for-a-manifests-missing-parts
    /// A world that named itself without its files has its manifest still to come with the patch:
    /// the `0xF7EA` waits for it though every record is in and no part of it has come, and goes
    /// with the last part, the records held to it. One that never comes ends the patch after a
    /// minute; coming later still, it is taken, not refused for the records of a patch that has
    /// ended. Nothing waits for a world that asked again after its name, nor for one with nothing
    /// to patch.
    #[test]
    fn a_patch_waits_for_the_manifest_of_a_world_that_named_itself_ahead_of_it() {
        use dereth_protocol::admin::{ManifestPart, OverlayFileManifest, PatchRevision};
        use std::time::Duration;
        const MINUTE: Duration = Duration::from_secs(60);
        let scratch =
            dereth_dat::testing::ScratchDir::new("ddd-due-manifest").expect("scratch directory");
        let (old, new) = (0x2100_0001, 0x2100_0002);
        let base = language_file(&scratch.path().join("base"), [old], 1);
        let data = vec![7u8; 24];
        let manifest = |sha256| DddOverlayManifest {
            world_key: "a world".into(),
            files: vec![OverlayFileManifest {
                dat_file_type: 1,
                dat_file_id: 3,
                base_name: "client_local_English.dat".into(),
                base_fingerprint: dereth_dat::overlay::fingerprint(&base),
                base_records: None,
                base_iterations: 1,
                exact_iterations: false,
                revisions: vec![2],
                records: vec![dereth_protocol::admin::OverlayRecord {
                    id: new,
                    iteration: 2,
                    size: 24,
                    sha256,
                }],
                tombstones: Vec::new(),
            }],
            ..DddOverlayManifest::default()
        };
        let whole = manifest(dereth_dat::overlay::record_hash(&data));
        let name = DddOverlayManifest {
            files: Vec::new(),
            ..whole.clone()
        };
        let part = |m: &DddOverlayManifest, index| DddOverlayManifest {
            files: if index == 0 {
                m.files.clone()
            } else {
                Vec::new()
            },
            part: Some(ManifestPart { index, count: 2 }),
            ..m.clone()
        };
        let begin = |ids: &[u32]| DddBeginDdd {
            data_expected: 0,
            revisions: vec![PatchRevision {
                dat_file_type: 1,
                dat_file_id: 3,
                iteration: 2,
                ids_to_download: ids.to_vec(),
                ids_to_purge: Vec::new(),
            }],
        };
        let mut record = language_record(new, 1, data.clone());
        record.iteration = 2;
        let patcher = |tag: &str| {
            let overlay = OverlayDir::new(&scratch.path().join(tag)).expect("an overlay folder");
            let mut p = DddPatcher::new(Some(OverlayTarget::with_bases(
                overlay,
                [(DatTarget::Local, base.clone())],
                "a world",
            )));
            p.on_interrogation();
            p
        };
        // Named, patched, and every record in ahead of the manifest.
        let waiting = |tag: &str| {
            let mut p = patcher(tag);
            assert!(!p.on_manifest_part(&name).send_end, "{tag}");
            assert!(
                !p.end_held(),
                "{tag}: nothing waits before the patch starts"
            );
            assert!(!p.on_begin(&begin(&[new])).1.send_end, "{tag}");
            assert!(!p.on_data(&record).1.send_end, "{tag}: the 0xF7EA waits");
            assert!(p.end_held(), "{tag}");
            assert_eq!(p.pending(), 0, "{tag}");
            p
        };

        let mut p = waiting("in-parts");
        assert!(!p.on_manifest_part(&part(&whole, 1)).send_end, "one of two");
        assert!(p.on_manifest_part(&part(&whole, 0)).send_end, "both are in");
        assert!(p.manifest_seen());
        assert_eq!(p.on_end().applied, 1);
        assert_eq!(p.refused(), None, "{:?}", p.notices());

        let mut p = waiting("another-record");
        p.on_manifest_part(&manifest([9; 32]));
        assert_eq!(p.refusal(), Some(&Refusal::BadRecord), "it is held to it");

        let mut p = waiting("never");
        let at = Duration::from_secs;
        assert!(!p.end_if_parts_stall(at(5), MINUTE).send_end);
        assert!(!p.end_if_parts_stall(at(64), MINUTE).send_end);
        assert!(p.end_if_parts_stall(at(65), MINUTE).send_end, "a minute");
        assert!(!p.end_if_parts_stall(at(200), MINUTE).send_end, "once");
        p.on_end();
        assert!(!p.on_manifest_part(&whole).send_end, "late");
        assert!(p.manifest_seen());
        assert_eq!(p.refused(), None, "{:?}", p.notices());

        // The world asks again after its name, and then sends its patch with no manifest.
        let mut p = patcher("asked-again");
        p.on_manifest_part(&name);
        p.on_interrogation();
        assert!(!p.on_begin(&begin(&[new])).1.send_end);
        assert!(p.on_data(&record).1.send_end, "nothing is waited for");
        assert!(!p.end_held());

        // It has nothing to patch: its own `0xF7EA` is the end.
        let mut p = patcher("nothing-to-patch");
        p.on_manifest_part(&name);
        assert!(!p.end_held());
        p.on_end();
        assert!(!p.end_held());
        assert_eq!(p.phase(), DddPhase::RunTime);
        assert!(!p.end_if_parts_stall(at(100), MINUTE).send_end);
        assert_eq!(p.refused(), None, "{:?}", p.notices());
    }

    /// Behaviour: net.dat-patch.a-patch-waits-a-minute-at-most-for-a-manifests-missing-parts
    /// A patch whose `0xF7EA` waits for the rest of a manifest sent in parts waits a minute by the
    /// caller's clock from the last part that came; each part that comes starts the minute again.
    /// Then the parts held are dropped, the `0xF7EA` goes once, a part that comes later sends no
    /// second one, and the patch ends without the manifest's deletions, its revision recorded.
    #[test]
    fn a_patch_waits_a_minute_at_most_for_the_rest_of_a_manifest_sent_in_parts() {
        use dereth_protocol::admin::{
            ManifestPart, OverlayFileManifest, OverlayTombstone, PatchRevision,
        };
        use std::time::Duration;
        const MINUTE: Duration = Duration::from_secs(60);
        let ms = Duration::from_millis;
        let scratch =
            dereth_dat::testing::ScratchDir::new("ddd-stalled-parts").expect("scratch directory");
        let dir = scratch.path().to_path_buf();
        let (gone, kept) = (0x2100_0001, 0x2100_0002);
        let base = language_file(&dir.join("base"), [gone, kept], 1);
        let part =
            |index, revisions: Vec<u32>, tombstones: Vec<OverlayTombstone>| DddOverlayManifest {
                world_key: "a world".into(),
                total_bytes: 0,
                files: vec![OverlayFileManifest {
                    dat_file_type: 1,
                    dat_file_id: 3,
                    base_name: "client_local_English.dat".into(),
                    base_fingerprint: dereth_dat::overlay::fingerprint(&base),
                    base_records: None,
                    base_iterations: 1,
                    exact_iterations: false,
                    revisions,
                    records: Vec::new(),
                    tombstones,
                }],
                part: Some(ManifestPart { index, count: 3 }),
            };
        let parts = [
            part(0, vec![2], Vec::new()),
            part(1, Vec::new(), Vec::new()),
            part(
                2,
                Vec::new(),
                vec![OverlayTombstone {
                    id: gone,
                    mask: 0,
                    iteration: 2,
                }],
            ),
        ];
        // Nothing to download: the patch waits only for the manifest.
        let begin = DddBeginDdd {
            data_expected: 0,
            revisions: vec![PatchRevision {
                dat_file_type: 1,
                dat_file_id: 3,
                iteration: 2,
                ids_to_download: Vec::new(),
                ids_to_purge: Vec::new(),
            }],
        };
        let overlay = OverlayDir::new(&dir.join("overlay")).expect("an overlay folder");
        let mut p = DddPatcher::new(Some(OverlayTarget::with_bases(
            overlay.clone(),
            [(DatTarget::Local, base.clone())],
            "a world",
        )));
        p.on_interrogation();
        p.on_manifest_part(&parts[0]);
        assert!(!p.end_held(), "nothing waits before the patch starts");
        assert!(!p.end_if_parts_stall(ms(0), MINUTE).send_end);
        assert!(!p.on_begin(&begin).1.send_end, "the 0xF7EA waits");
        assert!(p.end_held());
        // The minute starts when the end is first seen waiting, and again when a part comes in.
        for at in [10_000, 40_000, 69_999] {
            assert!(!p.end_if_parts_stall(ms(at), MINUTE).send_end, "{at} ms");
        }
        assert!(!p.on_manifest_part(&parts[1]).send_end, "two of three");
        for at in [69_999, 100_000, 129_998] {
            assert!(!p.end_if_parts_stall(ms(at), MINUTE).send_end, "{at} ms");
        }
        assert_eq!(p.phase(), DddPhase::Patching);
        assert!(
            p.end_if_parts_stall(ms(129_999), MINUTE).send_end,
            "a minute since the last part"
        );
        assert_eq!(p.phase(), DddPhase::EndSent);
        assert!(!p.end_held());
        assert!(
            p.notices()
                .iter()
                .any(|n| n.starts_with("0xF7EC 2 of the manifest's 3 part(s) came")),
            "{:?}",
            p.notices()
        );
        assert!(!p.end_if_parts_stall(ms(200_000), MINUTE).send_end, "once");
        // The last part, late, is no manifest of its own and sends nothing.
        assert!(!p.on_manifest_part(&parts[2]).send_end);
        assert!(!p.manifest_seen());
        p.on_end();
        assert_eq!(p.refused(), None);
        drop(p);
        let mut w = overlay
            .writer(
                DatTarget::Local,
                &base,
                "client_local_English.dat",
                "a world",
                1,
            )
            .expect("the overlay");
        assert!(w.tombstones().is_empty(), "the manifest's deletion is lost");
        assert!(
            w.iterations().expect("its revisions").contains(&2),
            "the revision is recorded"
        );
        drop(scratch);
    }

    #[test]
    fn the_four_dat_file_pairs_are_the_ones_ace_writes() {
        // GameMessageDDDDataMessage.cs's switch, transcribed.
        assert_eq!(target_from_wire(0, 1), Some(DatTarget::Portal));
        assert_eq!(target_from_wire(1, 2), Some(DatTarget::Cell));
        assert_eq!(target_from_wire(1, 3), Some(DatTarget::Local));
        assert_eq!(target_from_wire(HIFI, 1), Some(DatTarget::HighRes));
        assert_eq!(target_from_wire(1, 1), None);
        // "HiFi" little-endian. ACE computes it the same way and never writes the literal.
        assert_eq!(HIFI, 0x6946_6948);
    }

    #[test]
    fn the_request_message_is_the_qualified_data_id_and_nothing_else() {
        let m = request_message(1, DataId(0x0100_0134));
        assert_eq!(
            m,
            DddRequestData {
                resource_type: 1,
                resource_id: 0x0100_0134
            }
        );
    }
}
