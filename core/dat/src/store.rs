//! The four retail files behind one lookup, in the client's own order.
//!
//! The cache classifies the request's type as portal, cell, or local to pick slot 0, 2, or 1. For a
//! portal type it asks the high-res controller **first** when that file is open and holds the id.
//!
//! `client_highres.dat` is a *disjoint partition* of the portal id space, not an override: its
//! 2,294 `0x06` ids and the portal dat's 20,684 have zero collisions. The ordering is implemented
//! because the client has it; an override-resolution mechanism would never be exercised.
//! The high-resolution store is searched only after the portal store.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, OnceLock, RwLock};

use dereth_primitives::{AssetError, AssetSource, DataId, DataType};

use crate::container::{
    ContainerEra, DatFile, CELL_DATFILE, HIRES_SUBSET, LOCAL_DATFILE, PORTAL_DATFILE,
};
use crate::divine::{classify_cell_id, divine_type, DatKind, DbType};
use crate::error::DatError;
use crate::locate::{ClassicDat, ModernDat};

mod id_table;
pub(crate) mod shared;

/// The four retail files behind one lookup.
///
/// **A handle, not the files.** Each container is an [`Arc<DatFile>`] out of the process-wide
/// table in [`shared`], so opening the same directory a second time is three `stat`s and three
/// refcount bumps rather than three directory walks. The `dat` test tiers open a store per
/// test — about forty times in one `dereth-testkit` batch, once per `App` elsewhere — and an
/// unshared open re-walks 887,455 B-tree entries across 1.4 GB: a measured tier run read 73 GB
/// without the sharing.
///
/// **Why sharing is safe.** A `DatFile` is opened read-only ([`std::fs::File::open`]) and every
/// read takes `&self` and is a positional read that names its own offset, so no reader can move
/// another's cursor and no `Mutex<File>` is needed to make `seek`+`read` atomic. The crate's
/// *only* writer,
/// [`crate::write::DatWriter`], refuses every path in a read-only install
/// ([`crate::protect_install`]) in its `refuse_owner_dat` guard, so a protected install cannot be
/// written in-process at all. The
/// things that are **not** shared are the per-store ones: the high-res grant below and
/// `client_dir`. That is deliberate — the grant is a *policy* decision a caller makes
/// (`dereth-assets`' retail-data gate grants itself one; a client without the DDD bit does not),
/// and sharing it would leak one test's grant into the next test in the same binary.
#[derive(Clone, Debug)]
pub struct RetailDatStore {
    portal: Arc<DatFile>,
    cell: Arc<DatFile>,
    local: Arc<DatFile>,
    /// `client_highres.dat`, open only once [`Self::grant_highres`] has been called -- the
    /// client's own high-res load, which the server-interrogation handler
    /// calls only when bit `0x4` of the DDD interrogation's product id is set. A `OnceLock`
    /// because the grant is monotone (retail never closes the file) and the store is shared
    /// behind an `Arc`. Per *handle*, not per file: see the type's note.
    highres: OnceLock<Arc<DatFile>>,
    /// Optional format-specific presentation portals and the last attached companion cell.
    companions: DatCompanions,
    /// Where [`Self::grant_highres`] looks for the file; `None` for a store built from files.
    client_dir: Option<PathBuf>,
    /// The world's overlay folder, once [`Self::with_overlay`] has laid it over the world files:
    /// the high-resolution file takes its overlay from here when it is granted.
    overlay: Option<(crate::overlay::OverlayDir, Option<String>)>,
    /// Which of a picture's two levels it is read at: the texture detail now, and the levels of
    /// the pictures a detail change found drawn. Shared by the store's clones.
    pictures: PictureLevels,
}

/// The texture detail a picture's level is picked at ([`RetailDatStore::set_picture_detail`]),
/// and the levels kept at the level they were drawn at
/// ([`RetailDatStore::keep_picture_levels`]).
#[derive(Clone, Debug, Default)]
struct PictureLevels {
    /// The detail plus one; zero while none is set.
    detail: Arc<AtomicU32>,
    // ORDER-OK: looked up by id only.
    kept: Arc<RwLock<HashSet<DataId>>>,
}

/// Presentation records kept beside the world's files. Portal slots are independent; attaching
/// another set replaces the one companion cell, including when that set has no usable cell.
#[derive(Clone, Debug, Default)]
struct DatCompanions {
    /// Missing-record fallback for a Classic world and explicit Modern presentation views.
    modern_portal: Option<Arc<DatFile>>,
    /// Explicit Classic presentation views only; ordinary world reads never consult it.
    classic_portal: Option<Arc<DatFile>>,
    /// The last attached set's optional cell file, used only by interior views.
    cell: Option<Arc<DatFile>>,
    /// In the interface's own view of a world with an overlay ([`RetailDatStore::interface_files`])
    /// alone: the portal file beneath that overlay, for the pictures, the id tables' entries and the
    /// options' properties the overlay takes away.
    beneath_overlay: Option<Arc<DatFile>>,
}

impl RetailDatStore {
    /// The files [`Self::open_dir`] cannot do without.
    ///
    /// `client_highres.dat` is deliberately **not** here: `open_dir` treats it as optional because
    /// the client only opens it when bit `0x4` of the DDD interrogation's product id is set,
    /// so requiring it would fail a machine this store works perfectly on. The tier-1 gates
    /// (`xtask`'s `RETAIL_DATS`) list all four for a different and equally good reason -- a partial
    /// install makes the retail-data check answer false to every tier-1 gate -- and the two lists
    /// differing is a fact worth knowing rather than a bug. `dereth-dat`'s own
    /// `core/dat/tests/dat/container/aaa_preflight.rs` asserts the stricter four and says so at the site.
    pub const REQUIRED_DATS: [&'static str; 3] = [
        ModernDat::Portal.file_name(),
        ModernDat::Cell.file_name(),
        ModernDat::Local.file_name(),
    ];

    /// Open the three required files from one directory. `client_highres.dat` is **not** opened
    /// here even when present: the client opens it only when bit `0x4` of the DDD
    /// interrogation's product id is set, and ACE sends `0x1` unless its `allow_highres_dat`
    /// property (default false) is on. [`Self::grant_highres`] is that call. Opening the file
    /// whenever it exists would resolve every two-level `SurfaceTexture` to art retail never shows
    /// on ACE.
    ///
    /// The three files come from [`shared::open`], so the second open of a
    /// directory this process has already opened costs three `stat`s instead of three directory
    /// walks. The returned store is still a value of its own -- nothing about the high-res grant
    /// or `client_dir` is shared -- and `shared::open` re-walks whenever the file's length or
    /// mtime has moved, which is what keeps `App::invalidate_after_ddd`'s reopen honest.
    pub fn open_dir(client_dir: &Path) -> Result<Self, DatError> {
        let open = |dat: ModernDat| -> Result<Arc<DatFile>, DatError> {
            let path = dat.in_dir(client_dir);
            let file = shared::open(&path)?;
            if file.era() != ContainerEra::Modern {
                return Err(DatError::UnexpectedContainerEra {
                    path,
                    found: file.era(),
                    expected: ContainerEra::Modern,
                });
            }
            Ok(file)
        };
        let portal = open(ModernDat::Portal)?;
        let cell = open(ModernDat::Cell)?;
        let local = open(ModernDat::Local)?;
        Ok(Self {
            portal,
            cell,
            local,
            highres: OnceLock::new(),
            companions: DatCompanions::default(),
            client_dir: Some(client_dir.to_path_buf()),
            overlay: None,
            pictures: PictureLevels::default(),
        })
    }

    /// Open a dat set from before Throne of Destiny: `portal.dat` and `cell.dat` from one directory,
    /// each checked to be in the older container layout. There is no language file: the records
    /// that later moved there (strings, interface layouts) are in the portal file, so language-type
    /// reads go to it. There is no high-resolution file either, and [`Self::grant_highres`] finds
    /// none.
    ///
    /// # Errors
    ///
    /// A file is missing, does not open, or is in the later layout.
    pub fn open_classic_dir(dir: &Path) -> Result<Self, DatError> {
        let open = |dat: ClassicDat| shared::open(&dat.in_dir(dir));
        let mut store = Self::classic_of(open(ClassicDat::Portal)?, open(ClassicDat::Cell)?)?;
        store.client_dir = Some(dir.to_path_buf());
        Ok(store)
    }

    /// [`Self::open_classic_dir`] over the two files already open (`portal.dat`, `cell.dat`),
    /// wherever they were read from.
    ///
    /// # Errors
    ///
    /// A file is in the later layout.
    pub fn open_classic_with(portal: DatFile, cell: DatFile) -> Result<Self, DatError> {
        Self::classic_of(Arc::new(portal), Arc::new(cell))
    }

    fn classic_of(portal: Arc<DatFile>, cell: Arc<DatFile>) -> Result<Self, DatError> {
        let portal = in_layout(portal, ContainerEra::Classic)?;
        let cell = in_layout(cell, ContainerEra::Classic)?;
        Ok(Self {
            local: Arc::clone(&portal),
            portal,
            cell,
            highres: OnceLock::new(),
            companions: DatCompanions::default(),
            client_dir: None,
            overlay: None,
            pictures: PictureLevels::default(),
        })
    }

    /// A dat set from before Throne of Destiny with the modern interface beside it: `portal.dat`
    /// and `cell.dat` from `dir` answer the world, and the later `client_local_English.dat` and
    /// `client_portal.dat` from `later_dir` answer the language reads and every portal read the
    /// older portal file has no record for. This is what lets the later screens run over the
    /// older world: their layouts, strings, fonts and interface images come from the later files,
    /// and everything the world draws from the older ones. [`Self::era_of`] says which layout each
    /// record is in.
    ///
    /// # Errors
    ///
    /// A file is missing, does not open, or is in the other layout.
    pub fn open_classic_with_modern(dir: &Path, later_dir: &Path) -> Result<Self, DatError> {
        let later = |dat: ModernDat| shared::open(&dat.in_dir(later_dir));
        // The later interiors, for drawing only; a folder without them still opens.
        let cell = later(ModernDat::Cell)
            .and_then(|f| in_layout(f, ContainerEra::Modern))
            .ok();
        Self::open_classic_dir(dir)?.beside_modern(
            later(ModernDat::Portal)?,
            later(ModernDat::Local)?,
            cell,
        )
    }

    /// [`Self::open_classic_with_modern`] for an older store already open: the later
    /// `client_portal.dat` and `client_local_English.dat`, and the later `client_cell_1.dat` when
    /// there is one, already open, wherever they were read from.
    ///
    /// # Errors
    ///
    /// A file is in the other layout.
    pub fn with_modern_interface(
        self,
        portal: DatFile,
        local: DatFile,
        cell: Option<DatFile>,
    ) -> Result<Self, DatError> {
        self.beside_modern(
            Arc::new(portal),
            Arc::new(local),
            cell.map(Arc::new)
                .map(|f| in_layout(f, ContainerEra::Modern))
                .transpose()?,
        )
    }

    fn beside_modern(
        mut self,
        portal: Arc<DatFile>,
        local: Arc<DatFile>,
        cell: Option<Arc<DatFile>>,
    ) -> Result<Self, DatError> {
        if self.era() != ContainerEra::Classic {
            return Err(DatError::UnexpectedContainerEra {
                path: self.portal.path().to_path_buf(),
                found: self.era(),
                expected: ContainerEra::Classic,
            });
        }
        self.local = in_layout(local, ContainerEra::Modern)?;
        self.companions.modern_portal = Some(in_layout(portal, ContainerEra::Modern)?);
        self.companions.cell = cell;
        self.client_dir = None;
        Ok(self)
    }

    /// The container layout of the store's world files: the portal file's, which [`Self::open_dir`]
    /// and [`Self::open_classic_dir`] each require the others to share.
    #[must_use]
    pub fn era(&self) -> ContainerEra {
        self.portal.era()
    }

    /// The layout of the record `id` as this store reads it: the world files' (the portal and cell
    /// files hold it), else the later files' (a store with the modern interface beside an older
    /// world answers it from those).
    #[must_use]
    pub fn era_of(&self, id: DataId) -> ContainerEra {
        if self.portal.world_contains(id) {
            return self.portal.era();
        }
        if self.cell.contains(id) {
            return self.cell.era();
        }
        let later = self.modern_companion_answers(id)
            || (!Arc::ptr_eq(&self.local, &self.portal) && self.local.contains(id));
        if later {
            ContainerEra::Modern
        } else {
            self.portal.era()
        }
    }

    /// Whether the later portal file beside an older world answers the portal read of `id`: it
    /// holds the record and the older portal file does not, and the id is not one the older files
    /// imply for an object of their own. An older graphics object names no detail record; the
    /// one its id implies (the detail type's top byte over its low 24 bits) is its own only when
    /// the older files hold it. Most do not, and the later files' record under that id is another
    /// object's levels, which would draw that object's meshes in its place.
    ///
    /// The client's own records over the older portal ([`Self::with_client_layer`]) are the
    /// classic interface's, read from that file directly: the later files still answer the
    /// world's read of an id both hold.
    fn modern_companion_answers(&self, id: DataId) -> bool {
        let Some(later) = &self.companions.modern_portal else {
            return false;
        };
        if self.portal.world_contains(id) || !later.contains(id) {
            return false;
        }
        let implied_by_older = divine_type(id) == Some(DbType::DegradeInfo)
            && self
                .portal
                .contains(DataId(0x0100_0000 | (id.raw() & 0x00FF_FFFF)));
        !implied_by_older
    }

    /// Whether this store answers from the modern interface files beside an older world.
    #[must_use]
    pub fn has_modern_interface(&self) -> bool {
        self.companions.modern_portal.is_some()
    }

    /// Beside an older world, the later files as a store of their own: the later portal and
    /// language files answer every portal and language read, including the records the older
    /// portal file also holds, so a record both sets carry is read as the later set has it. There
    /// is no later cell file beside an older world, so cell reads still go to the world's.
    /// `None` for a store with no later files beside it.
    #[must_use]
    pub fn modern_companion_files(&self) -> Option<Self> {
        let portal = Arc::clone(self.companions.modern_portal.as_ref()?);
        Some(Self {
            portal,
            cell: Arc::clone(&self.cell),
            local: Arc::clone(&self.local),
            highres: OnceLock::new(),
            companions: DatCompanions::default(),
            client_dir: None,
            overlay: None,
            pictures: PictureLevels::default(),
        })
    }

    /// The files the modern interface's own screens read: their layouts, strings, fonts and art.
    /// Beside an older world these are the later files ([`Self::modern_companion_files`]), so a record both
    /// sets carry -- a panel's frame, a button's picture -- is the modern interface's and not the
    /// older world's picture under the same id. The pictures a world names (an item's icon, a
    /// spell's) stay this store's to answer.
    ///
    /// A later world with an overlay is the modern interface's own world at an earlier or a later
    /// day, so a picture its overlay holds is the one that interface had there, and is read from
    /// it. The layouts are the client's, though, and may name pictures the world's files never
    /// had: a picture the overlay deletes is read from the file beneath it, and so are the
    /// properties of the options its screens show, their captions and defaults. So are the entries
    /// an earlier day's id table lacks, by which the screens find their layouts and words; the
    /// entries it has stay its own. Nothing else the overlay deletes comes back.
    ///
    /// Otherwise this store itself.
    #[must_use]
    pub fn interface_files(self: &Arc<Self>) -> Arc<Self> {
        if let Some(later) = self.modern_companion_files() {
            return Arc::new(later);
        }
        let deletes = |l: &crate::overlay::Layer| !l.tombstones().is_empty();
        if self.era() == ContainerEra::Modern && self.portal.layer().is_some_and(deletes) {
            let mut view = Self::clone(self);
            view.companions.beneath_overlay = Some(Arc::new(self.portal.without_overlay()));
            return Arc::new(view);
        }
        Arc::clone(self)
    }

    /// The file beneath the world's overlay, when it answers the interface's read of `id`, a
    /// picture, an id table or an option's properties: the overlay deleted it, and the file has it
    /// ([`Self::interface_files`]).
    fn deleted_beneath_overlay(&self, id: DataId) -> Option<&DatFile> {
        let beneath = self.companions.beneath_overlay.as_deref()?;
        (matches!(
            divine_type(id),
            Some(DbType::RenderSurface | DbType::DidMapper | DbType::DbProperties)
        ) && !self.portal.contains(id)
            && beneath.contains(id))
        .then_some(beneath)
    }

    /// `own`, the world's record `id`, as the interface reads it: an id table with the entries it
    /// lacks from the file beneath the overlay ([`Self::interface_files`]), anything else as it is.
    fn for_interface(&self, id: DataId, own: Vec<u8>) -> Vec<u8> {
        let Some(beneath) = self.companions.beneath_overlay.as_deref() else {
            return own;
        };
        if divine_type(id) != Some(DbType::DidMapper) {
            return own;
        }
        beneath
            .read(id)
            .and_then(|b| id_table::with_missing_entries(&own, &b))
            .unwrap_or(own)
    }

    /// This store with a `portal.dat` from before Throne of Destiny beside it, for presentation
    /// alone: the older regions' ground and sky and what they name, read through
    /// [`Self::classic_files`]. Every read of this store itself is unchanged, so the world it reads
    /// is not touched. The folder needs only that one file; its `cell.dat`, when there, is the
    /// older interiors ([`Self::interior_files`]).
    ///
    /// # Errors
    ///
    /// The file is missing, does not open, or is in the later layout.
    pub fn with_classic_portal(self, dir: &Path) -> Result<Self, DatError> {
        let portal = shared::open(&ClassicDat::Portal.in_dir(dir))?;
        // The older interiors beside it, for drawing only, when the folder holds them.
        let cell = shared::open(&ClassicDat::Cell.in_dir(dir)).ok();
        self.beside_classic(portal, cell)
    }

    /// [`Self::with_classic_portal`] over files already open: the older `portal.dat`, and its
    /// `cell.dat` when there is one, wherever they were read from. A `cell.dat` in the later layout
    /// is left out, as a folder's is.
    ///
    /// # Errors
    ///
    /// The portal is in the later layout.
    pub fn with_classic_files(
        self,
        portal: DatFile,
        cell: Option<DatFile>,
    ) -> Result<Self, DatError> {
        self.beside_classic(Arc::new(portal), cell.map(Arc::new))
    }

    fn beside_classic(
        mut self,
        portal: Arc<DatFile>,
        cell: Option<Arc<DatFile>>,
    ) -> Result<Self, DatError> {
        self.companions.classic_portal = Some(in_layout(portal, ContainerEra::Classic)?);
        self.companions.cell = cell.filter(|f| f.era() == ContainerEra::Classic);
        Ok(self)
    }

    /// The files from before Throne of Destiny as a store of their own, for the older regions and
    /// the pictures and objects they name: an older world's own files, or the presentation portal
    /// beside a later world ([`Self::with_classic_portal`]). `None` for a later world with none
    /// beside it.
    #[must_use]
    pub fn classic_files(&self) -> Option<Self> {
        if self.era() == ContainerEra::Classic {
            return Some(self.clone());
        }
        let portal = Arc::clone(self.companions.classic_portal.as_ref()?);
        Some(Self {
            local: Arc::clone(&portal),
            portal,
            cell: Arc::clone(&self.cell),
            highres: OnceLock::new(),
            companions: DatCompanions::default(),
            client_dir: None,
            overlay: None,
            pictures: PictureLevels::default(),
        })
    }

    /// The files from Throne of Destiny on as a store of their own, for the later region and the
    /// pictures and objects it names: a later world's own files, or the later files beside an
    /// older world ([`Self::modern_companion_files`]). `None` for an older world with none beside it.
    #[must_use]
    pub fn modern_files(&self) -> Option<Self> {
        if self.era() == ContainerEra::Modern {
            return Some(self.clone());
        }
        self.modern_companion_files()
    }

    /// The files the world's objects draw with when they take the look of the files of `era`:
    /// that era's portal alone, so every record an object reads through it -- its model, the
    /// surfaces the model names, their pictures and palettes -- is that era's, and a record it
    /// lacks is missing rather than borrowed from the world. Which objects may draw from it is
    /// the caller's to decide (the eras number some records differently). Cell and language
    /// reads stay the world's.
    ///
    /// The other era's files are the presentation portal beside a later world
    /// ([`Self::with_classic_portal`]) for the files from before Throne of Destiny, and the later
    /// files beside an older world for the later ones. `None` when `era` is the world's own, or
    /// when those files are not here.
    #[must_use]
    pub fn object_files(&self, era: ContainerEra) -> Option<Self> {
        if era == self.era() {
            return None;
        }
        let other = match era {
            ContainerEra::Classic => self.companions.classic_portal.as_ref()?,
            ContainerEra::Modern => self.companions.modern_portal.as_ref()?,
        };
        // The high-resolution partition holds later image levels only: a later look keeps it if
        // it was granted, and an older look, whose files hold other records under those ids,
        // never reads it.
        let highres = OnceLock::new();
        if era == ContainerEra::Modern {
            if let Some(h) = self.highres.get() {
                let _ = highres.set(Arc::clone(h));
            }
        }
        Some(Self {
            portal: Arc::clone(other),
            cell: Arc::clone(&self.cell),
            local: Arc::clone(&self.local),
            highres,
            companions: DatCompanions::default(),
            client_dir: None,
            overlay: None,
            pictures: PictureLevels::default(),
        })
    }

    /// The files the world's interior cells draw with when they take the look of the files of
    /// `era`: that era's portal and cell files alone, so a room read from them is that era's room
    /// with that era's surfaces and pictures. Which rooms may draw from it is the caller's to
    /// decide. `None` when `era` is the world's own, or when either file is not here.
    #[must_use]
    pub fn interior_files(&self, era: ContainerEra) -> Option<Self> {
        let mut files = self.object_files(era)?;
        files.cell = Arc::clone(self.companions.cell.as_ref()?);
        Some(files)
    }

    /// A store from files already open. A `highres` handed in here counts as granted, which is
    /// what a test that opened the file on purpose means by it.
    ///
    /// These files are **not** entered into [`shared`]'s table: the caller opened them itself and
    /// may have opened them for a reason (a copy, a fixture, a file it is about to patch), so a
    /// later `open_dir` of the same path must not be handed them.
    #[must_use]
    pub fn open_with(
        portal: DatFile,
        cell: DatFile,
        local: DatFile,
        highres: Option<DatFile>,
    ) -> Self {
        let lock = OnceLock::new();
        if let Some(h) = highres {
            let _ = lock.set(Arc::new(h));
        }
        Self {
            portal: Arc::new(portal),
            cell: Arc::new(cell),
            local: Arc::new(local),
            highres: lock,
            companions: DatCompanions::default(),
            client_dir: None,
            overlay: None,
            pictures: PictureLevels::default(),
        }
    }

    /// Open `client_highres.dat` beside the other files and
    /// serve portal-type reads from it first. Idempotent; the
    /// client never closes the file once opened. Returns whether the store now has it -- `false`
    /// when the directory has no such file (ACE without the dat), or for a store built from
    /// files without one.
    ///
    /// # Errors
    ///
    /// The file exists and does not open.
    pub fn grant_highres(&self) -> Result<bool, DatError> {
        if self.highres.get().is_some() {
            return Ok(true);
        }
        let Some(dir) = &self.client_dir else {
            return Ok(false);
        };
        let path = ModernDat::HighRes.in_dir(dir);
        if !path.is_file() {
            return Ok(false);
        }
        let mut file = shared::open(&path)?;
        if let Some((dir, key)) = &self.overlay {
            match dir.layer_over(ModernDat::HighRes, &file, key.as_deref()) {
                Ok(Some(l)) => file = Arc::new(file.layered(Arc::new(l))),
                Ok(None) => {}
                Err(crate::overlay::OverlayError::Dat(e)) => return Err(e),
                // A refused overlay leaves the file as it is; the world's other files have
                // already been checked against the same folder.
                Err(_) => {}
            }
        }
        // A concurrent grant may have won; either file is the same file.
        let _ = self.highres.set(file);
        Ok(true)
    }

    /// This store with the world's overlay in `dir` laid over the world's own files: the portal,
    /// cell and language files (and the high-resolution file when it is granted) each read through
    /// the overlay container the folder has for them. The other era's files beside the world, read
    /// for presentation alone, never carry it. `world_key`, when given, is the world the overlay
    /// must belong to.
    ///
    /// An overlay is made against one base file and opens over no other: a container whose base is
    /// not the file this store reads is refused, as is one belonging to another world.
    ///
    /// # Errors
    /// The first container that is refused or will not open; the store is then unchanged.
    pub fn with_overlay(
        mut self,
        dir: &crate::overlay::OverlayDir,
        world_key: Option<&str>,
    ) -> Result<Self, crate::overlay::OverlayError> {
        let alias = Arc::ptr_eq(&self.local, &self.portal);
        let lay = |slot: &Arc<DatFile>,
                   target: ModernDat|
         -> Result<Option<Arc<DatFile>>, crate::overlay::OverlayError> {
            Ok(dir
                .layer_over(target, slot, world_key)?
                .map(|l| Arc::new(slot.layered(Arc::new(l)))))
        };
        let portal = lay(&self.portal, ModernDat::Portal)?;
        let cell = lay(&self.cell, ModernDat::Cell)?;
        let local = if alias {
            None
        } else {
            lay(&self.local, ModernDat::Local)?
        };
        let highres = match self.highres.get() {
            Some(h) => lay(h, ModernDat::HighRes)?,
            None => None,
        };
        if let Some(p) = portal {
            self.portal = p;
        }
        if let Some(c) = cell {
            self.cell = c;
        }
        if alias {
            self.local = Arc::clone(&self.portal);
        } else if let Some(l) = local {
            self.local = l;
        }
        if let Some(h) = highres {
            let lock = OnceLock::new();
            let _ = lock.set(h);
            self.highres = lock;
        }
        // Kept as the folder itself, never what one reading of it opened.
        self.overlay = Some((dir.fresh(), world_key.map(str::to_owned)));
        Ok(self)
    }

    /// This store with the client's own records (`layer`, [`crate::client_layer`]) beneath the
    /// world's overlay on every portal file of the layer's layout this store holds: the world's
    /// own portal when it is of that layout, and the other era's portal beside it (the older one
    /// a later world is drawn beside, or the later one beside an older world). A store whose
    /// overlay is laid afterwards ([`Self::with_overlay`]) keeps it beneath the overlay.
    ///
    /// Only the client lays one. Its records are in no iteration the store reports, and the base
    /// files the data-patch path writes against ([`DatFile::base`]) leave it out.
    #[must_use]
    pub fn with_client_layer(mut self, layer: &crate::client_layer::ClientLayer) -> Self {
        let alias = Arc::ptr_eq(&self.local, &self.portal);
        if self.era() == layer.era() {
            self.portal = Arc::new(layer.over(&self.portal));
            if alias {
                self.local = Arc::clone(&self.portal);
            }
        }
        let other = match layer.era() {
            ContainerEra::Classic => &mut self.companions.classic_portal,
            ContainerEra::Modern => &mut self.companions.modern_portal,
        };
        if let Some(f) = other {
            *f = Arc::new(layer.over(f));
        }
        self
    }

    /// This store with no world's overlay over its files: the files as the player installed
    /// them, with the client's own records still beneath. The high-resolution file stays open
    /// when it was granted.
    #[must_use]
    pub fn without_overlay(mut self) -> Self {
        let alias = Arc::ptr_eq(&self.local, &self.portal);
        let bare = |f: &Arc<DatFile>| {
            if f.layer().is_some() {
                Arc::new(f.without_overlay())
            } else {
                Arc::clone(f)
            }
        };
        self.portal = bare(&self.portal);
        self.cell = bare(&self.cell);
        self.local = if alias {
            Arc::clone(&self.portal)
        } else {
            bare(&self.local)
        };
        if let Some(h) = self.highres.get() {
            let lock = OnceLock::new();
            let _ = lock.set(bare(h));
            self.highres = lock;
        }
        self.overlay = None;
        self.companions.beneath_overlay = None;
        self
    }

    /// The world's overlay folder, when one is laid over this store.
    #[must_use]
    pub fn overlay_dir(&self) -> Option<&crate::overlay::OverlayDir> {
        self.overlay.as_ref().map(|(d, _)| d)
    }

    /// The world whose overlay the store's files read through, as its containers name it; `None`
    /// when no file reads through one.
    #[must_use]
    pub fn overlay_world(&self) -> Option<String> {
        [
            Some(&*self.portal),
            Some(&*self.cell),
            Some(&*self.local),
            self.highres(),
        ]
        .into_iter()
        .flatten()
        .find_map(|f| f.layer().map(|l| l.manifest().world_key.clone()))
    }

    /// Whether any of the world's files reads through an overlay.
    #[must_use]
    pub fn has_overlay(&self) -> bool {
        self.portal.layer().is_some()
            || self.cell.layer().is_some()
            || self.local.layer().is_some()
            || self.highres.get().is_some_and(|h| h.layer().is_some())
    }

    /// The file a data-patch target names as the world reads it (with its overlay); `None` for
    /// the high-resolution file before it is granted.
    #[must_use]
    pub fn target_file(&self, target: ModernDat) -> Option<&DatFile> {
        match target {
            ModernDat::Portal => Some(&self.portal),
            ModernDat::Cell => Some(&self.cell),
            ModernDat::Local => Some(&self.local),
            ModernDat::HighRes => self.highres(),
        }
    }

    /// Pick a picture's level at `detail` (`Render.EnvironmentTextureDetail`) from now on, for
    /// every reader that names none of its own ([`Self::picture_detail`]).
    pub fn set_picture_detail(&self, detail: u32) {
        self.pictures
            .detail
            .store(detail.saturating_add(1), Ordering::Relaxed);
    }

    /// The texture detail [`Self::set_picture_detail`] set; `None` before it is.
    #[must_use]
    pub fn picture_detail(&self) -> Option<u32> {
        self.pictures.detail.load(Ordering::Relaxed).checked_sub(1)
    }

    /// Keep each of `levels`, a picture's level as it is drawn, as the level its picture is read
    /// at, whatever the detail; any kept before and not among them is let go. A picture's two
    /// levels are picked once, when it is loaded: one drawn when the detail changes stays at its
    /// level.
    pub fn keep_picture_levels(&self, levels: HashSet<DataId>) {
        if let Ok(mut kept) = self.pictures.kept.write() {
            *kept = levels;
        }
    }

    /// Whether `level`, one level of a picture, is kept as the level its picture is read at
    /// ([`Self::keep_picture_levels`]).
    #[must_use]
    pub fn picture_level_kept(&self, level: DataId) -> bool {
        self.pictures
            .kept
            .read()
            .is_ok_and(|kept| kept.contains(&level))
    }

    /// Whether [`Self::grant_highres`] has opened the high-res dat -- the client's
    /// "is the high-res controller open" that asks
    /// through the asset cache (`0x69466948`, the `HiFi` subset).
    #[must_use]
    pub fn highres_granted(&self) -> bool {
        self.highres.get().is_some()
    }

    /// What is missing from `dir`, as one line, or `None` when it is complete.
    ///
    /// Takes the directory rather than finding one, so a caller can hand it a directory it knows
    /// is empty and see it answer "missing".
    #[must_use]
    pub fn shortfall_in(dir: &Path) -> Option<String> {
        let missing: Vec<&str> = Self::REQUIRED_DATS
            .iter()
            .copied()
            .filter(|n| !dir.join(n).is_file())
            .collect();
        if missing.is_empty() {
            return None;
        }
        Some(format!(
            "retail dats not found: {} under {}",
            missing.join(", "),
            dir.display()
        ))
    }

    /// Re-walk every open file's directory, for a store whose files a
    /// [`crate::write::DatWriter`] has patched.
    ///
    /// Takes `&mut self`, which is the honest signature and the one that names the problem: the
    /// client holds this store behind an `Arc` that many owners have cloned, so invalidating it
    /// means *replacing the `Arc`*, not mutating through it. `dereth_client_runtime::ddd` says which owners
    /// pick the replacement up and which do not.
    ///
    /// A container is shared, so reloading does not re-walk in place: it opens a new one and puts
    /// it in this handle's slot, which is what [`DatFile::reload`] does internally anyway
    /// (`*self = Self::open(&self.path)?`). Two consequences follow and both are wanted:
    /// another handle on the same file keeps the old view until it reloads too -- as it would if
    /// every handle had its own file -- and the fresh container
    /// is pushed into [`shared`]'s table, so the next `open_dir` of that directory sees the patch
    /// rather than the pre-patch walk.
    ///
    /// # Errors
    ///
    /// The first [`DatFile::reload`] that fails, with the remaining files left alone. A file that
    /// fails to reload keeps its old directory (see [`DatFile::reload`]), so the store is stale
    /// rather than broken.
    pub fn reload(&mut self) -> Result<(), DatError> {
        reload_one(&mut self.portal)?;
        reload_one(&mut self.cell)?;
        reload_one(&mut self.local)?;
        if let Some(hi) = self.highres.get_mut() {
            reload_one(hi)?;
        }
        Ok(())
    }

    #[must_use]
    pub fn portal(&self) -> &DatFile {
        &self.portal
    }

    #[must_use]
    pub fn cell(&self) -> &DatFile {
        &self.cell
    }

    /// The portal file as the store shares it: what a cache of what is read from it holds on
    /// to, so that it is told from the file a reload or another overlay makes.
    #[must_use]
    pub const fn portal_file(&self) -> &Arc<DatFile> {
        &self.portal
    }

    /// The cell file as the store shares it ([`Self::portal_file`]).
    #[must_use]
    pub const fn cell_file(&self) -> &Arc<DatFile> {
        &self.cell
    }

    #[must_use]
    pub fn local(&self) -> &DatFile {
        &self.local
    }

    /// The high-res dat, once granted. `None` until [`Self::grant_highres`].
    #[must_use]
    pub fn highres(&self) -> Option<&DatFile> {
        self.highres.get().map(|f| &**f)
    }

    /// The file a `DatKind` names, if this store has it open.
    #[must_use]
    pub fn file(&self, kind: DatKind) -> Option<&DatFile> {
        match kind {
            DatKind::Portal => Some(&self.portal),
            DatKind::Cell => Some(&self.cell),
            DatKind::Local => Some(&self.local),
            DatKind::None => None,
        }
    }

    /// Read an id whose type is already known, which is what the client always has: every request
    /// is a `QualifiedDataID`.
    pub fn read_typed(&self, kind: DbType, id: DataId) -> Result<Vec<u8>, DatError> {
        match kind.dat() {
            DatKind::Portal => self.read_portal(id),
            DatKind::Cell => self.cell.read(id),
            DatKind::Local => self.local.read(id),
            DatKind::None => Err(DatError::NotFound(id)),
        }
    }

    /// The portal-type path, high-res file first.
    pub fn read_portal(&self, id: DataId) -> Result<Vec<u8>, DatError> {
        if let Some(hi) = self.highres.get() {
            if hi.contains(id) {
                return hi.read(id);
            }
        }
        if self.modern_companion_answers(id) {
            if let Some(later) = &self.companions.modern_portal {
                return later.read(id);
            }
        }
        if let Some(beneath) = self.deleted_beneath_overlay(id) {
            return beneath.read(id);
        }
        Ok(self.for_interface(id, self.portal.read(id)?))
    }

    /// Read a cell-dat record.
    pub fn read_cell(&self, id: DataId) -> Result<Vec<u8>, DatError> {
        self.cell.read(id)
    }

    /// Resolve an id with no type in hand.
    ///
    /// The client never has to do this — every request carries its type — so this is a convenience
    /// with one documented ambiguity: cell ids are landblock-derived and can collide with a portal
    /// range (`0x0100FFFF` is landblock (1,0) and also lies inside `GFXOBJ`'s range). Portal and
    /// local membership is therefore checked first and the cell dat is the fallback. Cell consumers
    /// should call [`RetailDatStore::read_cell`].
    #[must_use]
    pub fn resolve(&self, id: DataId) -> Option<(DbType, DatKind)> {
        if let Some(t) = divine_type(id) {
            let kind = t.dat();
            if let Some(f) = self.file(kind) {
                let member = match kind {
                    DatKind::Portal => {
                        f.contains(id)
                            || self.highres.get().is_some_and(|h| h.contains(id))
                            || self.modern_companion_answers(id)
                            || self.deleted_beneath_overlay(id).is_some()
                    }
                    _ => f.contains(id),
                };
                if member {
                    return Some((t, kind));
                }
            }
        }
        if self.cell.contains(id) {
            return classify_cell_id(id).map(|t| (t, DatKind::Cell));
        }
        None
    }

    /// Every id of a `DbType`, ascending. For portal types the high-res partition is included.
    #[must_use]
    pub fn ids_of(&self, kind: DbType) -> Vec<DataId> {
        let mut v: Vec<DataId> = match kind.dat() {
            DatKind::Portal => {
                let mut ids: Vec<DataId> = self
                    .portal
                    .iter_ids()
                    .filter(|i| divine_type(*i) == Some(kind))
                    .collect();
                if let Some(hi) = self.highres.get() {
                    ids.extend(hi.iter_ids().filter(|i| divine_type(*i) == Some(kind)));
                }
                if let Some(later) = &self.companions.modern_portal {
                    ids.extend(later.iter_ids().filter(|i| {
                        divine_type(*i) == Some(kind) && self.modern_companion_answers(*i)
                    }));
                }
                if let Some(beneath) = &self.companions.beneath_overlay {
                    ids.extend(beneath.iter_ids().filter(|i| {
                        divine_type(*i) == Some(kind) && self.deleted_beneath_overlay(*i).is_some()
                    }));
                }
                ids
            }
            DatKind::Local => self
                .local
                .iter_ids()
                .filter(|i| divine_type(*i) == Some(kind))
                .collect(),
            DatKind::Cell => self
                .cell
                .iter_ids()
                .filter(|i| classify_cell_id(*i) == Some(kind))
                .collect(),
            DatKind::None => Vec::new(),
        };
        v.sort_unstable();
        // An id the later files answer may also be one of the client's over the older portal.
        v.dedup();
        v
    }

    /// Sanity-check the four headers against the values the client expects.
    /// Expected values come from the container header format.
    #[must_use]
    pub fn headers_match_retail(&self) -> bool {
        let p = self.portal.header();
        let c = self.cell.header();
        let l = self.local.header();
        p.data_set == PORTAL_DATFILE
            && p.data_subset == 0
            && p.block_size == 0x400
            && p.master_map_id == 0x2500_0000
            && c.data_set == CELL_DATFILE
            && c.data_subset == 1
            && c.block_size == 0x100
            && l.data_set == LOCAL_DATFILE
            && l.data_subset == 1
            && l.block_size == 0x400
            && self.highres.get().is_none_or(|h| {
                h.header().data_set == PORTAL_DATFILE && h.header().data_subset == HIRES_SUBSET
            })
    }
}

/// `file` when it is in the `expected` layout; else the error naming it.
fn in_layout(file: Arc<DatFile>, expected: ContainerEra) -> Result<Arc<DatFile>, DatError> {
    if file.era() == expected {
        Ok(file)
    } else {
        Err(DatError::UnexpectedContainerEra {
            path: file.path().to_path_buf(),
            found: file.era(),
            expected,
        })
    }
}

/// One slot of [`RetailDatStore::reload`]: walk the file again and swap the result in.
///
/// The old container is left in place when the open fails, which is [`DatFile::reload`]'s
/// contract word for word -- "a failed reload degrades to a stale reader rather than to no reader
/// at all" -- and the reason the `?` is on a temporary rather than on the slot.
fn reload_one(slot: &mut Arc<DatFile>) -> Result<(), DatError> {
    let fresh = Arc::new(DatFile::open(slot.path())?);
    shared::replace(fresh.path(), &fresh);
    // The client's records go back beneath it, and a file carrying the world's overlay carries it
    // again, reopened from its container too.
    let fresh = match slot.client_layer_arc() {
        Some(client) => Arc::new(fresh.with_client_layer(client)),
        None => fresh,
    };
    let fresh = match slot.layer() {
        Some(layer) => match layer.reopen_over(&fresh) {
            Ok(l) => Arc::new(fresh.layered(Arc::new(l))),
            Err(crate::overlay::OverlayError::Dat(e)) => return Err(e),
            Err(_) => fresh,
        },
        None => fresh,
    };
    *slot = fresh;
    Ok(())
}

/// The `DbType`s a seam [`DataType`] stands for. `DataType` is the shared vocabulary and names only
/// what other crates consume; anything it does not name yields an empty set.
#[must_use]
pub fn db_types_for(kind: DataType) -> Vec<DbType> {
    const ALL: &[DbType] = &[
        DbType::LandBlock,
        DbType::Lbi,
        DbType::Cell,
        DbType::GfxObj,
        DbType::Setup,
        DbType::Anim,
        DbType::Palette,
        DbType::SurfaceTexture,
        DbType::RenderSurface,
        DbType::Surface,
        DbType::MTable,
        DbType::Wave,
        DbType::Environment,
        DbType::PalSet,
        DbType::Clothing,
        DbType::DegradeInfo,
        DbType::Scene,
        DbType::Region,
        DbType::STable,
        DbType::ParticleEmitter,
        DbType::PhysicsScript,
        DbType::PhysicsScriptTable,
    ];
    ALL.iter()
        .copied()
        .filter(|t| t.seam_type() == Some(kind))
        .collect()
}

impl AssetSource for RetailDatStore {
    fn read(&self, id: DataId) -> Result<Vec<u8>, AssetError> {
        let (kind, _) = self.resolve(id).ok_or(AssetError::NotFound(id))?;
        Ok(self.read_typed(kind, id)?)
    }

    fn exists(&self, id: DataId) -> bool {
        self.resolve(id).is_some()
    }

    fn container_era(&self) -> ContainerEra {
        self.era()
    }

    fn container_era_of(&self, id: DataId) -> ContainerEra {
        self.era_of(id)
    }

    fn iter_type(&self, kind: DataType) -> Box<dyn Iterator<Item = DataId> + '_> {
        let mut ids: Vec<DataId> = db_types_for(kind)
            .into_iter()
            .flat_map(|t| self.ids_of(t))
            .collect();
        ids.sort_unstable();
        Box::new(ids.into_iter())
    }
}
