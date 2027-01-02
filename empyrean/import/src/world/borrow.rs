//! What a world borrows from another month of the game ([`dereth_artwork::borrow`]): which files it
//! is read from, and where those are on this computer.
//!
//! `world number` looks each thing up once, in the month its row names, and writes in `world.lock`
//! which files that month has its records from. Whoever makes a month of the world afterwards reads
//! them from there.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use dereth_artwork::borrow::{self, Opened, Sources};
use dereth_artwork::own::Own;
use dereth_dat::{ContainerEra, DatFile};
use dereth_datfetch::sources::SetKind;
use dereth_datfetch::{Catalogue, SetSource};
use dereth_pack::borrowed::{PinnedFile, Source};
use dereth_pack::lineage::Lineage;
use dereth_pack::store::DiskStore;
use dereth_primitives::DataId;
use dereth_restore::recipe::Recipe;
use empyrean_world_db::closure::Dats;
use empyrean_world_db::world::Ac1World;

use super::restores::{self, Scratch};

/// The files on this computer that borrowed records are read from.
pub(super) struct AtHand<'a> {
    dats: &'a Dats,
    capture: &'a dyn Fn(&str) -> Option<PathBuf>,
    catalogue: Catalogue,
    opened: Opened,
}

impl<'a> AtHand<'a> {
    pub(super) fn new(dats: &'a Dats, capture: &'a dyn Fn(&str) -> Option<PathBuf>) -> Self {
        Self {
            dats,
            capture,
            catalogue: Catalogue::built_in(),
            opened: Opened::default(),
        }
    }

    fn path(&self, source: &Source) -> Option<PathBuf> {
        match source {
            Source::Capture(id) => (self.capture)(id),
            Source::Set(id) => {
                let portal = self.catalogue.set(id)?.iterations.portal?;
                self.dats.path("portal", portal).map(Path::to_path_buf)
            }
        }
    }

    /// The record `id` of `file`, for [`Own::make`].
    pub(super) fn read(
        &self,
        file: &PinnedFile,
        id: DataId,
    ) -> Result<(ContainerEra, Vec<u8>), String> {
        self.opened
            .read(file, self.path(&file.source).as_deref(), id)
    }

    /// The files that the month of `layer` needs for what the world borrows and that aren't here.
    pub(super) fn lacks(&self, own: &Own, layer: &str) -> Vec<String> {
        let all = files(own, layer).into_iter();
        let gone = all.filter(|s| self.path(s).is_none());
        gone.map(|s| s.id().to_owned()).collect()
    }
}

/// The files that the month of `layer` needs for what the world borrows.
pub(super) fn files(own: &Own, layer: &str) -> BTreeSet<Source> {
    let all = own.borrows(layer).filter_map(|(_, at)| at);
    all.flat_map(|at| &at.files)
        .map(|f| f.source.clone())
        .collect()
}

/// The set of data files of this game whose portal file is at `iteration`.
fn set_of(catalogue: &Catalogue, iteration: u32) -> Option<&SetSource> {
    let mut sets = catalogue.sets.iter();
    sets.find(|s| s.kind != SetKind::Auberean && s.iterations.portal == Some(iteration))
}

/// The portal file of one month of the game, and the files it is put together from.
struct Month {
    /// Where it was built, when it was.
    _scratch: Option<Scratch>,
    file: Arc<DatFile>,
    from: Sources,
}

impl Month {
    /// The month or the whole set of files called `from`, of the world whose file is `world`.
    fn open(
        world: &Path,
        from: &str,
        dats: &Dats,
        captures: Option<&Path>,
    ) -> Result<Self, String> {
        let open = |path: &Path| {
            let file = DatFile::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
            Ok::<_, String>(Arc::new(file))
        };
        let catalogue = Catalogue::built_in();
        let set = catalogue.set(from).filter(|s| s.kind != SetKind::Auberean);
        let mut sources = Sources::default();
        if let Some(set) = set {
            let portal = set.iterations.portal.and_then(|n| dats.path("portal", n));
            let portal = portal.ok_or_else(|| {
                let label = &set.label;
                format!("It is from the {label} data files. Name their folder with --dats.")
            })?;
            let file = open(portal)?;
            sources.add(Source::Set(set.id.clone()), Arc::clone(&file));
            return Ok(Self {
                _scratch: None,
                file,
                from: sources,
            });
        }
        let mut f = empyrean_world_db::world::open_bare(world, from)
            .map_err(|e| format!("There is no month {from} to borrow from: {e}"))?;
        f.restore_unchanged(from, "portal");
        let restore = f.restores().into_iter().find(|(id, _)| id == from);
        let (_, restore) = restore
            .ok_or_else(|| format!("{from} doesn't say which data files it is played on"))?;
        let mut looks = restore.clone();
        // They are in the portal file alone.
        looks.files.retain(|name, _| name == "portal");
        let recipe = Recipe::from_json(&super::digest::restore_of(&looks).recipe)
            .map_err(|e| format!("{from}/restore.toml: {e}"))?;
        let here = |id: &str| restores::capture_file(&captures?.join(id));
        for id in recipe.captures() {
            let path = here(id).ok_or_else(|| {
                format!("{from} needs the capture {id}. Name the folder it is in with --captures.")
            })?;
            sources.add(Source::Capture(id.to_owned()), open(&path)?);
        }
        let base = restore.files.get("portal").map(|f| f.base);
        if let Some((set, path)) =
            base.and_then(|n| Some((set_of(&catalogue, n)?, dats.path("portal", n)?)))
        {
            sources.add(Source::Set(set.id.clone()), open(path)?);
        }
        let scratch = Scratch::fresh();
        let [file, _] = restores::files(from, &restore, dats, captures, &scratch, false)?;
        let file = file.ok_or_else(|| format!("{from}: it has no portal file"))?;
        Ok(Self {
            _scratch: Some(scratch),
            file: Arc::new(file),
            from: sources,
        })
    }
}

/// The file of the world whose months the world `world` may borrow from: the one it begins in, or
/// itself.
fn lender(world: &Path) -> Result<PathBuf, String> {
    let lineage =
        Lineage::read_world_file::<Ac1World>(&DiskStore, world).map_err(|e| e.to_string())?;
    Ok(lineage
        .begun
        .map_or_else(|| world.to_path_buf(), |b| b.world))
}

/// Looks up everything the updates of `own` up to `last` borrow that its lockfile doesn't say the
/// files of, and has it say them: how many things that was.
///
/// # Errors
/// A month or a file that isn't there, and a record the month hasn't.
pub(super) fn pin(
    own: &mut Own,
    world: &Path,
    last: &str,
    dats: &[PathBuf],
    captures: Option<&Path>,
) -> Result<usize, String> {
    let open = own.borrows(last).filter(|(_, at)| at.is_none());
    let open: Vec<_> = open.map(|(b, _)| b.clone()).collect();
    if open.is_empty() {
        return Ok(0);
    }
    if dats.is_empty() {
        let e = "what it borrows is looked up in the data files, so this needs them (--dats, --captures)";
        return Err(format!("{}: {e}", open[0].at));
    }
    let (world, dats) = (lender(world)?, Dats::scan(dats)?);
    let mut months: BTreeMap<String, Month> = BTreeMap::new();
    for b in &open {
        let told = |e: String| format!("{}: {e}", b.at);
        let from = &b.item.from;
        if !months.contains_key(from) {
            let month = Month::open(&world, from, &dats, captures).map_err(told)?;
            months.insert(from.clone(), month);
        }
        let month = &months[from];
        let record = |id: DataId| match month.file.read(id) {
            Ok(bytes) => month.from.found(id, bytes).map(Some),
            Err(_) => Ok(None),
        };
        let at = borrow::pin(&b.item, &record).map_err(told)?;
        own.lock.borrow_from(&b.item.symbol, at);
    }
    Ok(open.len())
}
