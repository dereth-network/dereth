//! A hosted world on any month of `empyrean-world`, Asheron's Call from 1999 to 2014 month by
//! month: a new world made on one, and a world moved on to a later one.
//!
//! - **The months** are the layers of the repository's newest release, as its manifest lists them
//!   ([`Month`]). One that isn't written can't be hosted.
//! - **What a month needs** is known from the manifest before anything is downloaded ([`needs`]):
//!   the repository, the base data files, the captures and pictures its data files are restored
//!   from, and ACE's world databases from February 2005 on. Each is got once and kept: the first
//!   three in the Library, the databases in Empyrean's own folder for them.
//! - **The world's own `empyrean-import`** makes the month in the world's folder (`world host`), so
//!   the rules are its: characters are backed up, checked against the new month and never go
//!   back, and a returning player is sent only what changed in the data files. Whatever fails, the
//!   world plays the month it did. It says each step as it goes ([`Step`]), and is stopped by
//!   ending it ([`Stop`]).
//! - **The month a release packs whole** (Launch, Infiltration and the end of retail) is a new
//!   world's as Get world database gets it, with its data files built as an update builds them
//!   ([`crate::release_restore`]), and follows the releases by itself as such a world always did
//!   ([`crate::host_world`]). A world on any other month, or moved on to one, is told of a release
//!   that changed it, and is made again from it when its host says so.
//! - **A month of the host's own world**, a copy of the repository they change in Lyceum
//!   ([`world_repos::own_copy`]), is made the same way, from that copy and the release it was made
//!   from, and with the changes they haven't written into it yet. Lyceum's `lyceum month rows` says
//!   what the month has ([`Means::rows`]). No release changes such a world.

use std::collections::BTreeSet;
use std::ffi::OsString;
use std::io::{BufRead as _, BufReader, Read as _};
use std::path::{Path, PathBuf};
use std::process::{Child, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use dereth_artwork::own::{Months as Updates, Own};
use dereth_datfetch::{CaptureSource, Catalogue, Progress, SetSource};
use dereth_launch::world::Game;
use dereth_pack::begun::{is_another, local};
use dereth_pack::borrowed::Source;
use dereth_pack::lineage::Lineage;
use dereth_pack::store::DiskStore;
use dereth_restore::recipe::Recipe;
use dereth_world_release::{Layer, Manifest, Restore, Served};
use serde::{Deserialize, Serialize};
use tauri::State;

use crate::backend::{self, Backend};
use crate::host_config::{self, Settings};
use crate::host_world::{self, Line, Releases, EMPYREAN_WORLD};
use crate::lyceum_world::{self, Begun};
use crate::release_restore::{self, Built};
use crate::world_repos::{self, Offered, Remote};
use crate::{components, host_publication, host_runtime, host_service, hosts};

/// The repository the months are in, kept in [`WORLDS`] of the Library.
const REPOSITORY: Offered = world_repos::DERETH;

/// The folder of the Library world repositories are kept in.
pub(crate) const WORLDS: &str = "worlds";

/// About how many bytes the repository's archive is, which GitHub doesn't say, and how many its
/// files take.
const REPOSITORY_BYTES: (u64, u64) = (131_000_000, 740_000_000);

/// What the repository is called while it is downloaded.
const MONTH_BY_MONTH: &str = "the game, month by month";

/// ACE's world databases a month is made from: the first layer that has one, how its file is
/// named, and the bytes of its download and of its file.
const DATABASES: [(&str, &str, u64, u64); 2] = [
    (
        "2005-02-infiltration",
        "ACE-World-16PY-db-",
        13_735_530,
        106_802_540,
    ),
    (
        "2014-05-may-patch",
        "ACE-World-Database-",
        19_590_727,
        155_494_807,
    ),
];

/// About how many bytes a month's own files take beside its world.
const MONTH_BYTES: u64 = 500_000_000;

/// The variable naming a copy of the repository to make months from in place of the release's,
/// with [`host_world::RELEASES_VAR`]: for a release tried out before it is published.
pub const REPOSITORY_VAR: &str = "DERETH_WORLD_REPOSITORY";

/// A month of the game.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Month {
    /// Its layer's id: `2001-06-chains-of-command`, or `base` for the launch.
    pub id: String,
    /// Its era: `launch`, `infiltration` or `eor`.
    pub era: String,
    /// It can be hosted.
    pub written: bool,
    /// Its name and the day it began (`YYYY-MM-DD`), when the release says them.
    pub title: Option<String>,
    pub date: Option<String>,
    /// The month it began in: `June 2001`.
    pub when: String,
}

impl Month {
    fn of(layer: &Layer) -> Self {
        Self {
            id: layer.id.clone(),
            era: layer.era.clone(),
            written: layer.written,
            title: layer.title.clone(),
            date: layer.date.clone(),
            when: match (layer.date.as_deref(), layer.id.as_str()) {
                (Some(date), _) => month_of(date),
                (None, "base") => month_of(LAUNCHED),
                (None, id) => month_of(id),
            },
        }
    }

    /// What a person calls it: `Chains of Command (June 2001)`, or `June 2001` alone in a release
    /// that doesn't name it.
    fn name(&self) -> String {
        match &self.title {
            Some(title) => format!("{title} ({})", self.when),
            None => called(&self.id),
        }
    }

    /// Its month in short: `Jun 2001`.
    fn short(&self) -> String {
        match self.when.split_once(' ') {
            Some((name, year)) => format!("{} {year}", name.get(..3).unwrap_or(name)),
            None => self.when.clone(),
        }
    }
}

/// When the game launched, for a release that gives its first month no date.
const LAUNCHED: &str = "1999-11";

/// What a person calls the month of layer `id` by its date: `June 2001`.
pub(crate) fn called(id: &str) -> String {
    match id {
        "base" => "Launch".into(),
        id => month_of(id),
    }
}

/// The month a date, or a layer's id, begins with: `June 2001` for `2001-06-19`.
fn month_of(date: &str) -> String {
    const NAMES: [&str; 12] = [
        "January",
        "February",
        "March",
        "April",
        "May",
        "June",
        "July",
        "August",
        "September",
        "October",
        "November",
        "December",
    ];
    let mut parts = date.splitn(3, '-');
    let (year, month) = (parts.next(), parts.next());
    month
        .and_then(|m| m.parse::<usize>().ok())
        .and_then(|m| NAMES.get(m.checked_sub(1)?))
        .zip(year)
        .map_or_else(|| date.to_owned(), |(name, year)| format!("{name} {year}"))
}

/// The newest release of the repository.
#[derive(Debug)]
pub struct Release {
    pub manifest: Manifest,
    /// Its change log entries.
    pub notes: String,
}

/// The newest release as last read, kept so that a page asking about one month after another
/// asks GitHub once.
#[derive(Default)]
pub struct Newest(Mutex<Option<Arc<Release>>>, Mutex<Vec<Arc<Release>>>);

pub type Shared = Arc<Newest>;

impl Newest {
    /// The newest release, read now.
    ///
    /// # Errors
    /// It couldn't be read, or isn't what GitHub published.
    pub fn read(&self, net: &dyn Releases) -> Result<Arc<Release>, String> {
        let (manifest, notes) = host_world::newest(net, EMPYREAN_WORLD)?;
        let release = Arc::new(Release { manifest, notes });
        *held(&self.0) = Some(release.clone());
        Ok(release)
    }

    /// The newest release, read now; the one last read when it can't be.
    ///
    /// # Errors
    /// The releases couldn't be read, now or before.
    fn last(&self, net: &dyn Releases) -> Result<Arc<Release>, String> {
        self.read(net).or_else(|why| {
            let kept = held(&self.0).clone();
            kept.ok_or(why)
        })
    }

    /// The months of [`Self::last`].
    ///
    /// # Errors
    /// The releases couldn't be read, now or before.
    fn months(&self, net: &dyn Releases) -> Result<Months, String> {
        Ok(Months::of(&self.last(net)?.manifest))
    }

    /// The release that the host's own world `own` was made from, which has its months; the newest
    /// for the official world, or one that doesn't say. A release once read never changes. One that
    /// begins at a month of another world has that world's months up to it, then its own updates.
    ///
    /// # Errors
    /// As [`Self::read`]; or the other world isn't there, or hasn't the month.
    fn of(&self, net: &dyn Releases, own: Option<&Path>) -> Result<Arc<Release>, String> {
        self.within(net, own, WITHIN)
    }

    /// [`Self::of`], for a world that begins in others at most `within` deep.
    fn within(
        &self,
        net: &dyn Releases,
        own: Option<&Path>,
        within: usize,
    ) -> Result<Arc<Release>, String> {
        if let Some((world, begun)) = own.and_then(|w| Some((w, lyceum_world::begun(w)?))) {
            let is = |w: &&Path| w.is_file() && !is_another(&DiskStore, w, &begun.key);
            let Some(from) = begun.world.as_deref().filter(is) else {
                let folder = begun.world.as_deref().and_then(Path::parent);
                let place = folder.map_or_else(
                    || "on this computer".to_owned(),
                    |f| format!("in {} any more. Put it back there", f.display()),
                );
                return Err(format!(
                    "This world starts from {}, which isn't {place}.",
                    begun.title
                ));
            };
            let within = within.checked_sub(1);
            let within = within.ok_or("Too many worlds, each started from the next.")?;
            let other = self.within(net, Some(from), within)?;
            return Ok(Arc::new(begun_in(&other, &begun, world)?));
        }
        let Some(tag) = own.and_then(release_of) else {
            return self.kept(net);
        };
        let is = |r: &&Arc<Release>| r.manifest.release == tag;
        if let Some(there) = held(&self.1).iter().find(is) {
            return Ok(there.clone());
        }
        let (manifest, notes) = host_world::published(net, EMPYREAN_WORLD, Some(&tag))?;
        let release = Arc::new(Release { manifest, notes });
        held(&self.1).push(release.clone());
        Ok(release)
    }

    /// The newest release as it was read before, or read now.
    fn kept(&self, net: &dyn Releases) -> Result<Arc<Release>, String> {
        let kept = held(&self.0).clone();
        kept.map_or_else(|| self.read(net), Ok)
    }
}

/// The file `path`, read as a table.
fn read_table(path: &Path) -> Result<toml::Table, String> {
    let text = std::fs::read_to_string(path);
    let text = text.map_err(|e| format!("{}: {e}", path.display()))?;
    text.parse()
        .map_err(|_| format!("{} can't be read.", path.display()))
}

fn text_of(table: &toml::Table, key: &str) -> Option<String> {
    let said = table.get(key).and_then(toml::Value::as_str);
    said.map(str::to_owned)
}

/// The updates that the world whose file is `world` has of its own, in their order, each of the era
/// `era`.
///
/// # Errors
/// A world file, or an update's, that doesn't read.
fn updates_of(world: &Path, era: &str) -> Result<Vec<Month>, String> {
    let top = read_table(world)?;
    let lineage = top.get("lineage").and_then(toml::Value::as_array);
    let folder = world.with_file_name("patches");
    let ids = lineage.into_iter().flatten();
    ids.filter_map(toml::Value::as_str)
        .filter(|id| dereth_pack::lineage::is_patch_id(id))
        .map(|id| {
            let patch = read_table(&folder.join(id).join("patch.toml"))?;
            let date = text_of(&patch, "date");
            Ok(Month {
                id: id.to_owned(),
                era: era.to_owned(),
                // One that is a whole known world is there by that alone.
                written: text_of(&patch, "status").is_some_and(|s| s == "written")
                    || folder.join(id).join("checkpoint.toml").is_file(),
                title: text_of(&patch, "title"),
                when: month_of(date.as_deref().unwrap_or(id)),
                date,
            })
        })
        .collect()
}

/// `other`, a release of the world that the world whose file is `world` begins in, with that world's
/// own updates in the place of the months after the one it begins at, as `begun` says.
///
/// # Errors
/// A release without that month, or files that don't read.
fn begun_in(other: &Release, begun: &Begun, world: &Path) -> Result<Release, String> {
    let mut manifest = other.manifest.clone();
    let at = manifest.layers.iter().position(|l| l.id == begun.month);
    let at = at.ok_or_else(|| {
        format!(
            "This world starts from {}, which {} {} doesn't have.",
            called(&begun.month),
            begun.title,
            manifest.release
        )
    })?;
    manifest.layers.truncate(at + 1);
    let below = manifest.layers[at].clone();
    for update in updates_of(world, &below.era)? {
        manifest.layers.push(Layer {
            id: update.id,
            title: update.title,
            date: update.date,
            written: update.written,
            // Nobody released it. It is played on the data files of the month it follows.
            dataset_id: String::new(),
            digest: None,
            version: None,
            pack: None,
            era: below.era.clone(),
            restore: below.restore.clone(),
        });
    }
    Ok(Release {
        manifest,
        notes: other.notes.clone(),
    })
}

/// How many worlds may each begin in the next.
const WITHIN: usize = 8;

/// The release the world whose file is `world` was copied or fetched from, by its tag.
fn release_of(world: &Path) -> Option<String> {
    let dir = world.parent()?;
    let copied = world_repos::made_from(dir).map(|m| m.version);
    let tag = copied.or_else(|| world_repos::fetched(dir)?.release)?;
    dereth_world_release::version(&tag).is_some().then_some(tag)
}

fn held<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Where the repository's releases are read: GitHub, or the folder [`host_world::RELEASES_VAR`]
/// names.
fn releases() -> Box<dyn Releases> {
    match host_world::releases_folder() {
        Some(folder) => Box::new(host_world::Folder(folder)),
        None => Box::new(host_world::GitHub),
    }
}

/// Every month of the newest release, oldest first.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Months {
    /// The release's tag.
    pub release: String,
    pub months: Vec<Month>,
    /// The same months by the eras players know them by.
    pub eras: Vec<Era>,
    /// The month the host's own world was last worked in, in Lyceum.
    pub open: Option<String>,
}

/// An era as players name it: the months from the one that began it to the next era's.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Era {
    pub name: &'static str,
    /// Its first month and its last: `Nov 1999 to Oct 2001`.
    pub span: String,
    /// The ids of its months that can be hosted, oldest first.
    pub months: Vec<String>,
}

/// Those eras, and the layer each began with.
const ERAS: [(&str, &str); 4] = [
    ("Launch", "base"),
    ("Dark Majesty", "2001-10-dark-majesty"),
    ("Throne of Destiny", "2005-07-throne-of-destiny"),
    ("End of Retail", "2014-05-may-patch"),
];

impl Months {
    fn of(manifest: &Manifest) -> Self {
        let months: Vec<Month> = manifest.layers.iter().map(Month::of).collect();
        Self {
            release: manifest.release.clone(),
            eras: Era::all(&months),
            months,
            open: None,
        }
    }
}

impl Months {
    /// These, of the host's own world whose file is `world`, which Lyceum was last at the month `open`
    /// of. One that begins at a month of another world is at its own updates: the last, unless it
    /// was at another of them, and at that month while none of them is written.
    fn opened(self, open: Option<String>, world: &Path) -> Self {
        let begun = lyceum_world::begun(world);
        let from = begun.and_then(|b| self.months.iter().position(|m| m.id == b.month));
        let open = match from {
            None => open,
            Some(from) => {
                let (below, own) = self.months.split_at(from + 1);
                let mut own = own.iter().filter(|m| m.written);
                let is = |m: &&Month| Some(&m.id) == open.as_ref();
                own.clone()
                    .find(is)
                    .or(own.next_back())
                    .or(below.last())
                    .map(|m| m.id.clone())
            }
        };
        Self { open, ..self }
    }

    /// The months in the files of the world of months `world`, for a world of one's own to begin at:
    /// they are read without asking anybody.
    ///
    /// # Errors
    /// A world file that doesn't read.
    pub fn in_files(world: &Path) -> Result<Self, String> {
        let era = text_of(&read_table(world)?, "era").unwrap_or_default();
        let mut months = vec![Month {
            id: "base".into(),
            era: era.clone(),
            written: true,
            title: Some("Launch".into()),
            date: None,
            when: month_of(LAUNCHED),
        }];
        months.extend(updates_of(world, &era)?);
        Ok(Self {
            release: String::new(),
            eras: Era::all(&months),
            months,
            open: None,
        })
    }
}

impl Era {
    /// The eras of `months`, those it has the first month of.
    fn all(months: &[Month]) -> Vec<Self> {
        let at = |id: &str| months.iter().position(|m| m.id == id);
        let begun: Vec<_> = ERAS
            .iter()
            .filter_map(|(name, first)| Some((*name, at(first)?)))
            .collect();
        let ends = begun
            .iter()
            .skip(1)
            .map(|(_, at)| *at)
            .chain([months.len()]);
        begun
            .iter()
            .zip(ends)
            .map(|((name, from), to)| {
                let own = months.get(*from..to).unwrap_or_default();
                let mut span: Vec<String> = own.iter().map(Month::short).collect();
                span.dedup();
                let written = own.iter().filter(|m| m.written);
                Self {
                    name,
                    span: match span.as_slice() {
                        [first, .., last] => format!("{first} to {last}"),
                        one => one.concat(),
                    },
                    months: written.map(|m| m.id.clone()).collect(),
                }
            })
            .collect()
    }
}

/// What this computer keeps for making months.
#[derive(Clone, Debug, Default)]
pub struct Here {
    /// The Library's folder.
    pub library: PathBuf,
    /// The folders of its Asheron's Call data sets.
    pub sets: Vec<PathBuf>,
    /// The folder Empyrean keeps ACE's world databases in.
    pub databases: Option<PathBuf>,
    /// The copy of the repository [`REPOSITORY_VAR`] names.
    pub repository: Option<PathBuf>,
}

impl Here {
    fn of(backend: &backend::Shared) -> Self {
        let b = backend::lock(backend);
        Self {
            library: b.library_folder(),
            sets: b.dereth_set_folders(),
            databases: dereth_places::cache_dir(),
            repository: std::env::var_os(REPOSITORY_VAR)
                .filter(|v| !v.is_empty())
                .map(PathBuf::from),
        }
    }

    /// The folder holding the data set `set`'s files, `first` looked in before the Library's.
    fn data_set(&self, set: &SetSource, first: Option<&Path>) -> Option<PathBuf> {
        let own = self.library.join(&set.id);
        let kept = self.sets.iter().chain([&own]).map(PathBuf::as_path);
        let found = first.into_iter().chain(kept).find(|dir| holds(dir, set));
        found.map(Path::to_path_buf)
    }

    /// Whether the repository is here as release `release` has it.
    fn has_repository(&self, release: &str) -> bool {
        let kept = self.library.join(WORLDS).join(REPOSITORY.folder);
        self.repository.is_some()
            || world_repos::fetched(&kept).is_some_and(|f| f.release.as_deref() == Some(release))
    }
}

/// Whether the folder `dir` holds the portal and cell files of `set`, by their iterations.
fn holds(dir: &Path, set: &SetSource) -> bool {
    !dir.join(dereth_datfetch::INCOMPLETE).exists()
        && set
            .iterations
            .portal
            .zip(set.iterations.cell)
            .is_some_and(|(portal, cell)| host_config::holds_pair(dir, portal, cell))
}

/// The recipe of the month `layer`'s data files, when they aren't the base files as they are.
fn recipe(layer: &Layer) -> Result<Option<Recipe>, String> {
    let Some(restore) = &layer.restore else {
        return Ok(None);
    };
    Recipe::from_json(&restore.recipe)
        .map(Some)
        .map_err(|e| format!("The release's data files for {} don't read: {e}", layer.id))
}

/// The data set the month `layer`'s files are made over: the one its recipe names by its
/// iterations, else its era's.
fn base_set<'a>(
    catalogue: &'a Catalogue,
    layer: &Layer,
    recipe: Option<&Recipe>,
) -> Result<&'a SetSource, String> {
    let base = |file: &str| recipe?.files.get(file).map(|f| f.base);
    let named = base("portal").zip(base("cell"));
    let found = match named {
        Some((portal, cell)) => catalogue
            .sets
            .iter()
            .find(|s| (s.iterations.portal, s.iterations.cell) == (Some(portal), Some(cell))),
        None => era_set(catalogue, &layer.era),
    };
    found.ok_or_else(|| {
        format!(
            "{} is made over data files the Library doesn't offer.",
            called(&layer.id)
        )
    })
}

/// The data set the months of the era `era` are made over.
fn era_set<'a>(catalogue: &'a Catalogue, era: &str) -> Option<&'a SetSource> {
    catalogue.set(match era {
        "eor" => "end-of-retail",
        _ => "infiltration",
    })
}

/// Something a month needs that isn't on this computer.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Download {
    /// `months` (the repository), `data-files`, `capture`, `picture`, `database` or `world` (a
    /// month's world, built).
    pub kind: &'static str,
    /// What it is, for a person.
    pub what: String,
    /// How the steps of its download name it, or begin to.
    #[serde(skip)]
    told: String,
    /// Its size, when that is known.
    pub bytes: Option<u64>,
}

/// What a month needs downloaded before it can be hosted, and the room it takes.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Needs {
    pub month: Month,
    /// The data files it is made over, by the Library's name for them, and the folder holding them
    /// when they are on this computer.
    pub data_files: String,
    pub dats: Option<PathBuf>,
    pub downloads: Vec<Download>,
    /// The bytes of those together whose size is known.
    pub bytes: u64,
    /// The bytes the month and what it needs take on the disk, about.
    pub disk: u64,
    /// The bytes free there, when that is known.
    pub free: Option<u64>,
    /// There is room for it.
    pub fits: bool,
}

/// The line whose worlds play the month `layer` as its release packs it, for the months that are
/// an era's own world.
fn own_line(layer: &Layer) -> Option<&'static Line> {
    let packed = layer.pack.is_some();
    era_lines().find(|l| packed && l.layer == layer.id)
}

/// Whether the worlds of the era `era` play a month of the repository.
#[must_use]
pub fn has_months(era: &str) -> bool {
    era_lines().any(|l| l.era == era)
}

/// The eras' own worlds in the repository, oldest first.
fn era_lines() -> impl Iterator<Item = &'static Line> {
    host_world::LINES
        .iter()
        .filter(|l| l.repository == EMPYREAN_WORLD)
}

/// What a month is made from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum From<'a> {
    /// For a new world: the release's own pack, for a month that has one, else the repository.
    Release,
    Repository,
    /// The host's own world, which is here in this file.
    Own(&'a Path),
}

/// The files that the month `month` of the host's own world `world` needs for what it borrows from
/// other months, as its lockfile says. A world that doesn't read has none: making it says why.
fn lent(world: &Path, month: &str) -> BTreeSet<Source> {
    let Ok(lineage) = Lineage::read_world_file::<Updates>(&DiskStore, world) else {
        return BTreeSet::new();
    };
    let (own, _) = Own::of_world(&lineage, world);
    let all = own.borrows(month).filter_map(|(_, at)| at);
    all.flat_map(|at| &at.files)
        .map(|f| f.source.clone())
        .collect()
}

/// What hosting the month `month` of `manifest`, made `from` that, needs that isn't `here`. `dats`
/// is the folder the world plays its data files from.
///
/// # Errors
/// A month the release doesn't have or that isn't written, or made from files nobody offers.
pub fn needs(
    here: &Here,
    catalogue: &Catalogue,
    manifest: &Manifest,
    month: &str,
    from: From<'_>,
    dats: Option<&Path>,
) -> Result<Needs, String> {
    let layer = written(manifest, month)?;
    let recipe = recipe(layer)?;
    let mut downloads = Vec::new();
    let mut disk = MONTH_BYTES;
    let mut need = |kind, what: String, told: String, bytes: Option<u64>, unpacked: u64| {
        disk += unpacked;
        downloads.push(Download {
            kind,
            what,
            told,
            bytes,
        });
    };
    let set = base_set(catalogue, layer, recipe.as_ref())?;
    let dats = here.data_set(set, dats);
    let lent = match from {
        From::Own(world) => lent(world, &layer.id),
        From::Release | From::Repository => BTreeSet::new(),
    };
    let (mut sets, mut captures) = (Vec::new(), BTreeSet::new());
    sets.extend(dats.is_none().then_some(set));
    for source in &lent {
        match source {
            Source::Capture(id) => drop(captures.insert(id.as_str())),
            Source::Set(id) => {
                let other = catalogue.set(id).filter(|s| s.id != set.id);
                sets.extend(other.filter(|s| here.data_set(s, None).is_none()));
            }
        }
    }
    for set in sets {
        need(
            "data-files",
            format!("{} data files", set.label),
            data_files(set),
            Some(set.download_bytes()),
            set.set_bytes(),
        );
    }
    let packed = layer.pack.as_ref().filter(|_| from == From::Release);
    if let Some((line, pack)) = own_line(layer).zip(packed) {
        let what = format!("{}'s world", line.name);
        need("world", what.clone(), what, Some(pack.size), pack.size);
    } else {
        if !matches!(from, From::Own(_)) && !here.has_repository(&manifest.release) {
            let (bytes, unpacked) = REPOSITORY_BYTES;
            let what = MONTH_BY_MONTH.to_owned();
            need("months", what.clone(), what, Some(bytes), unpacked);
        }
        let at = |id: &str| manifest.layers.iter().position(|l| l.id == id);
        let kept = here.databases.as_deref().map(names).unwrap_or_default();
        for (first, file, bytes, unpacked) in DATABASES {
            let wants = at(first).is_some_and(|first| at(&layer.id) >= Some(first));
            let is = |name: &String| name.starts_with(file) && name.ends_with(".sql");
            if wants && !kept.iter().any(is) {
                let what = "ACE's world database".to_owned();
                let told = format!("the world database {file}");
                need("database", what, told, Some(bytes), unpacked);
            }
        }
    }
    captures.extend(recipe.iter().flat_map(Recipe::captures));
    for id in captures {
        let source = catalogue
            .capture(id)
            .ok_or_else(|| format!("{id} is not a capture the archive offers."))?;
        if !crate::downloads::capture_held(&here.library, source) {
            need(
                "capture",
                source.label.clone(),
                capture_file(id),
                Some(source.download_bytes()),
                file_bytes(source),
            );
        }
    }
    if let Some(recipe) = &recipe {
        let captures = here.library.join(dereth_datfetch::files::CAPTURES);
        for image in recipe.images() {
            if dereth_datfetch::files::image_held(&captures, &image.sha256).is_none() {
                need("picture", "a picture".to_owned(), String::new(), None, 0);
            }
        }
    }
    let bytes = downloads.iter().filter_map(|d| d.bytes).sum();
    let free = crate::art::free_space(&here.library);
    Ok(Needs {
        month: Month::of(layer),
        data_files: set.label.clone(),
        dats,
        downloads,
        bytes,
        disk,
        free,
        fits: dereth_launch::art::room_for(free, disk, 0),
    })
}

/// The names in the folder `dir`.
fn names(dir: &Path) -> Vec<String> {
    let read = std::fs::read_dir(dir).into_iter().flatten().flatten();
    read.map(|e| e.file_name().to_string_lossy().into_owned())
        .collect()
}

/// The bytes a capture's file takes.
fn file_bytes(source: &CaptureSource) -> u64 {
    let files = source.archives.iter().flat_map(|a| &a.files);
    files.map(|f| f.size).sum()
}

/// The layer of the month `month`, which can be hosted.
fn written<'a>(manifest: &'a Manifest, month: &str) -> Result<&'a Layer, String> {
    let layer = manifest.layer(month)?;
    if layer.written {
        Ok(layer)
    } else {
        Err(format!(
            "{} isn't finished yet, so it can't be hosted.",
            Month::of(layer).name()
        ))
    }
}

/// The month the world in `dir`, configured by `text`, serves: the one made in its folder, else the
/// layer its record says, else its era's own when it has a world database or characters. `None`
/// for a world that has served nothing.
fn serves(dir: &Path, text: &str) -> Option<String> {
    let pack = host_publication::pack_path(dir);
    if let Some(m) = host_config::month_made(&pack, dir) {
        return Some(m.layer);
    }
    if let Some(served) = host_world::record(dir).served {
        return Some(served.layer);
    }
    let used = pack.is_file() || host_world::shard_path(dir).is_file();
    let era = Settings::from_config(text).ok()?.era;
    let line = line_played(dir, &era)?;
    used.then(|| line.layer.to_owned())
}

/// The era's own world the world in `dir`, set to the era `era`, has played, when no record says:
/// the latest whose world database is there, which one only just set to a later era doesn't have
/// yet.
fn line_played(dir: &Path, era: &str) -> Option<&'static Line> {
    let here = |l: &&Line| dir.join(host_config::era_pack(l.era)).is_file();
    era_lines()
        .filter(here)
        .last()
        .or_else(|| host_world::line_of(era))
}

/// Why the world in `dir`, configured by `text`, can't be put on another month whatever the month,
/// when it can't.
fn stays(dir: &Path, text: &str) -> Option<String> {
    let era = match Settings::from_config(text) {
        Ok(s) => s.era,
        Err(why) => return Some(why),
    };
    match host_world::line_of(&era) {
        Some(line) if line.repository == EMPYREAN_WORLD => {
            host_world::hold_of(text, dir).map(|hold| hold.words(line.name))
        }
        Some(line) => Some(format!("{} has no other months.", line.name)),
        None => Some("Its era has no other months.".into()),
    }
}

/// Whether the world in `dir`, which serves `from` of `manifest`, may be put on `to`: never back,
/// once it has characters.
fn may_move(dir: &Path, manifest: &Manifest, from: &str, to: &str) -> Result<(), String> {
    if !host_world::shard_path(dir).is_file() {
        return Ok(());
    }
    let at = |id: &str| manifest.layers.iter().position(|l| l.id == id);
    let name = |id: &str| {
        let layer = manifest.layers.iter().find(|l| l.id == id);
        layer.map_or_else(|| called(id), |l| Month::of(l).name())
    };
    match at(from) {
        None => Err(format!(
            "This world has characters who have played {}, which {} doesn't have.",
            name(from),
            manifest.release
        )),
        was if at(to) < was => Err(format!(
            "This world has characters who have played {}, and they can't go back to {}. Make another world for it.",
            name(from),
            name(to)
        )),
        _ => Ok(()),
    }
}

/// The months a hosted world can be moved to.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Moves {
    /// The month it is on; none while it has served nothing.
    pub on: Option<Month>,
    /// Those it can go to, oldest first: the later ones, or any other while it has no characters.
    pub to: Vec<Month>,
    /// It has characters, which never go back to an earlier month.
    pub characters: bool,
    /// Why it can go to none, when it can't.
    pub why: Option<String>,
}

/// The months of `manifest` the world in `dir` can be moved to.
///
/// # Errors
/// A configuration that can't be read.
pub fn moves(dir: &Path, manifest: &Manifest) -> Result<Moves, String> {
    let text = std::fs::read_to_string(dir.join("empyrean.toml")).map_err(|e| e.to_string())?;
    let from = serves(dir, &text).or_else(|| host_world::record(dir).month);
    let layer = |id: &String| manifest.layers.iter().find(|l| l.id == *id);
    let on = from.as_ref().and_then(layer).map(Month::of);
    let characters = host_world::shard_path(dir).is_file();
    if let Some(why) = stays(dir, &text) {
        return Ok(Moves {
            on,
            to: Vec::new(),
            characters,
            why: Some(why),
        });
    }
    let other = |l: &&Layer| {
        let from = from.as_deref();
        let may = from.is_none_or(|from| may_move(dir, manifest, from, &l.id).is_ok());
        l.written && Some(l.id.as_str()) != from && may
    };
    Ok(Moves {
        on,
        to: manifest
            .layers
            .iter()
            .filter(other)
            .map(Month::of)
            .collect(),
        characters,
        why: None,
    })
}

/// Whether the world in `dir`, configured by `text`, may be set to the era `next` in its settings:
/// one on a month keeps that month's, and no other goes to an earlier one of the repository's own
/// worlds than its characters have played.
///
/// # Errors
/// Why not, in words for a person.
pub fn may_change_era(dir: &Path, text: &str, next: &str) -> Result<(), String> {
    let record = host_world::record(dir);
    let era = Settings::from_config(text)?.era;
    if era != next && record.month.is_some() {
        return Err("This world plays one month of the game, so its era stays as it is.".into());
    }
    if era != next && record.from_ace.is_some() {
        return Err("This world came from your ACE server, so its era stays as it is.".into());
    }
    if !host_world::shard_path(dir).is_file() {
        return Ok(());
    }
    let served = record.served.map(|s| s.layer);
    let was = era_lines().position(|l| served.as_deref() == Some(l.layer));
    let was = was.or_else(|| {
        let played = line_played(dir, &era)?;
        era_lines().position(|l| l.era == played.era)
    });
    let to = era_lines().position(|l| l.era == next);
    let (Some(was), Some(to)) = (was, to) else {
        return Ok(());
    };
    if to >= was {
        return Ok(());
    }
    let name = |at: usize| era_lines().nth(at).map_or("", |l| l.name);
    Err(format!(
        "This world has characters who have played {}, and they can't go back to {}. Make another world for it.",
        name(was),
        name(to)
    ))
}

/// How far making a month has got.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Step {
    /// `looking` (for the newest release), `downloading`, `unpacking`, `backing-up`, `building` or
    /// `checking`.
    pub step: String,
    /// What is downloaded or unpacked.
    #[serde(default)]
    pub what: Option<String>,
    /// The bytes downloaded, and of how many when that is known: on a world's page, those of all
    /// that is downloaded for it ([`Sum`]).
    #[serde(default)]
    pub done: Option<u64>,
    #[serde(default)]
    pub total: Option<u64>,
}

impl Step {
    pub(crate) fn named(step: &str) -> Self {
        Self {
            step: step.into(),
            ..Self::default()
        }
    }

    fn of(step: &str, what: &str) -> Self {
        Self {
            what: Some(what.into()),
            ..Self::named(step)
        }
    }

    fn downloading(what: &str, done: u64, total: Option<u64>) -> Self {
        Self {
            done: Some(done),
            total,
            ..Self::of("downloading", what)
        }
    }

    /// A line `empyrean-import` printed, when it is one that says a step.
    pub(crate) fn said(line: &str) -> Option<Self> {
        line.starts_with('{')
            .then(|| serde_json::from_str(line).ok())
            .flatten()
    }
}

/// The downloads a month needs, told as one: a step's bytes are those of all of them that are in,
/// of all there are.
#[derive(Default)]
struct Sum(Mutex<Vec<Part>>);

/// One download of a [`Sum`].
struct Part {
    /// How its steps name it.
    told: String,
    bytes: u64,
    /// Those of its files that are in, and of the one that is coming: how many, and of how many.
    done: u64,
    file: (u64, Option<u64>),
    begun: bool,
}

impl Part {
    /// `done` bytes of `total` of a file of its are in. Another file counts from nothing, and so
    /// does the same one asked for again, which adds nothing until it is past where it was.
    fn at(&mut self, done: u64, total: Option<u64>) {
        self.begun = true;
        let (was, of) = self.file;
        if of == total {
            self.file.0 = was.max(done);
        } else {
            self.done += was;
            self.file = (done, total);
        }
    }

    /// Its bytes that are in, never more than were counted.
    fn held(&self) -> u64 {
        (self.done + self.file.0).min(self.bytes)
    }
}

impl Sum {
    fn of(need: &Needs) -> Self {
        let part = |d: &Download| {
            Some(Part {
                told: d.told.clone(),
                bytes: d.bytes?,
                done: 0,
                file: (0, None),
                begun: false,
            })
        };
        Self(Mutex::new(need.downloads.iter().filter_map(part).collect()))
    }

    /// `step` with the bytes of all the downloads, when it is one: those before it are in whole,
    /// whatever size they turned out to have. One that is only unpacked, its archive kept from a
    /// making that was stopped, is in once the next one comes.
    fn step(&self, step: Step) -> Step {
        let mut parts = held(&self.0);
        let what = step.what.as_deref().unwrap_or_default();
        let named = |(_, p): &(usize, &Part)| what.starts_with(&p.told);
        let at = parts.iter().enumerate().filter(named);
        let at = at.max_by_key(|(_, p)| p.told.len()).map(|(at, _)| at);
        if step.step != "downloading" {
            if let Some(at) = at {
                parts[at].begun = true;
            }
            return step;
        }
        for (i, part) in parts.iter_mut().enumerate() {
            if Some(i) == at {
                part.at(step.done.unwrap_or_default(), step.total);
            } else if part.begun {
                part.done = part.bytes;
            }
        }
        let held: u64 = parts.iter().map(Part::held).sum();
        if parts.is_empty() || (step.done.is_none() && held == 0) {
            return step;
        }
        Step {
            done: Some(held),
            total: Some(parts.iter().map(|p| p.bytes).sum()),
            ..step
        }
    }
}

/// Stops the making of a month: its download, or the program that builds it. The world plays the
/// month it did.
#[derive(Debug, Default)]
pub struct Stop {
    stopped: AtomicBool,
    program: Mutex<Option<Child>>,
}

/// What a making that was stopped says.
pub(crate) const STOPPED: &str = "Stopped.";

/// What is said of an `empyrean-import` that doesn't know what it was asked.
pub(crate) const TOO_OLD: &str = "This world's Empyrean can't host a month: update Empyrean first.";

impl Stop {
    pub fn stop(&self) {
        let mut program = held(&self.program);
        self.stopped.store(true, Ordering::Relaxed);
        if let Some(child) = program.as_mut() {
            let _ = child.kill();
        }
    }

    #[must_use]
    pub fn stopped(&self) -> bool {
        self.stopped.load(Ordering::Relaxed)
    }

    /// Run `program` with `args` in `dir`, each line it prints given to `line`, until it ends or is
    /// stopped.
    ///
    /// # Errors
    /// It couldn't be run, it was stopped, or it failed: what it said.
    pub fn run(
        &self,
        program: &Path,
        args: &[OsString],
        dir: &Path,
        line: &mut dyn FnMut(&str),
    ) -> Result<(), String> {
        let mut child = components::command(program)
            .args(args)
            .current_dir(dir)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| format!("{}: {e}", program.display()))?;
        let (out, err) = (child.stdout.take(), child.stderr.take());
        {
            let mut running = held(&self.program);
            if self.stopped() {
                let _ = child.kill();
            }
            *running = Some(child);
        }
        let errors = std::thread::spawn(move || {
            let mut said = Vec::new();
            if let Some(mut err) = err {
                let _ = err.read_to_end(&mut said);
            }
            String::from_utf8_lossy(&said).into_owned()
        });
        for said in out
            .map(BufReader::new)
            .into_iter()
            .flat_map(|o| o.split(b'\n'))
        {
            let Ok(said) = said else { break };
            line(String::from_utf8_lossy(&said).trim_end());
        }
        let errors = errors.join().unwrap_or_default();
        let child = held(&self.program).take();
        let ended = child.map(|mut c| c.wait());
        if self.stopped() {
            return Err(STOPPED.into());
        }
        match ended {
            Some(Ok(status)) if status.success() => Ok(()),
            _ if errors.contains("usage:") => Err(TOO_OLD.into()),
            _ => Err(host_config::redact(errors.trim())),
        }
    }
}

/// Runs `empyrean-import` with arguments, each line it prints given on.
type Import<'a> = dyn Fn(&[OsString], &mut dyn FnMut(&str)) -> Result<(), String> + 'a;

/// Gets a data set into the Library, its steps told; its folder.
type GetsSet<'a> = dyn Fn(&SetSource, &dyn Fn(Step)) -> Result<PathBuf, String> + 'a;

/// Writes everything the month named has in the world whose file is given, with the changes a person
/// hasn't written into it yet, in a new folder; what those were.
type GetsRows<'a> = dyn Fn(&Path, &str, &Path) -> Result<Yours, String> + 'a;

/// Builds a month's data files from its release's restore over the data set in a folder, in the
/// Library, what they are made from got first, its steps told.
type GetsFiles<'a> = dyn Fn(&Restore, &Path, &(dyn Fn(Step) + Sync)) -> Result<Built, String> + 'a;

/// Gets the world database of a world's era as its newest release packs it, its steps told; what
/// its page says.
type GetsDatabase<'a> = dyn Fn(&dyn Fn(Step)) -> Result<String, String> + 'a;

/// What a month is made by.
pub struct Means<'a> {
    pub here: Here,
    pub catalogue: &'a Catalogue,
    pub newest: &'a Newest,
    pub releases: &'a dyn Releases,
    /// The repository.
    pub remote: &'a dyn Remote,
    /// Gets a data set into the Library, its steps told; its folder.
    pub data_set: &'a GetsSet<'a>,
    /// Runs the world's own `empyrean-import` with arguments, each line it prints given on.
    pub import: &'a Import<'a>,
    /// Writes everything a month of the host's own world has, with their changes, in a new folder.
    pub rows: &'a GetsRows<'a>,
    /// Builds the data files of an era's own month, and gets its world database.
    pub month_files: &'a GetsFiles<'a>,
    pub database: &'a GetsDatabase<'a>,
    pub tell: &'a (dyn Fn(Step) + Sync),
    pub stopped: &'a dyn Fn() -> bool,
}

impl Means<'_> {
    /// The world file of the repository as `release` has it, got first when it isn't here, its
    /// steps told to `tell`.
    fn repository(&self, release: &str, tell: &dyn Fn(Step)) -> Result<PathBuf, String> {
        if let Some(named) = &self.here.repository {
            return Ok(named.join("world.toml"));
        }
        let home = self.here.library.join(WORLDS);
        let dir = home.join(REPOSITORY.folder);
        world_repos::settle(&dir)?;
        if self.here.has_repository(release) {
            return Ok(dir.join("world.toml"));
        }
        if let Some(from) = host_world::releases_folder() {
            return Err(format!(
                "World releases are read from {}: name a copy of the repository with {REPOSITORY_VAR} too.",
                from.display()
            ));
        }
        let mut tell = |s: world_repos::Step| {
            tell(match s {
                world_repos::Step::Downloading { done, total } => {
                    Step::downloading(MONTH_BY_MONTH, done, total)
                }
                world_repos::Step::Unpacking { .. } => Step::of("unpacking", MONTH_BY_MONTH),
                _ => Step::named("looking"),
            });
        };
        // Somebody's own work may be in there, so nothing in it is replaced or deleted.
        let theirs = |what: &str| {
            format!(
                "{} {what}. Move that folder away and try again: it is downloaded anew.",
                dir.display()
            )
        };
        if world_repos::fetched(&dir).is_some() {
            world_repos::update(self.remote, &dir, false, false, &mut tell)?
                .map_err(|_| theirs("has changed files in it"))?;
        } else if dir.exists() {
            return Err(theirs("was not downloaded by the launcher"));
        } else {
            world_repos::fetch(self.remote, &REPOSITORY, &home, &mut tell)?;
        }
        if self.here.has_repository(release) {
            Ok(dir.join("world.toml"))
        } else {
            Err("A newer world release came out just now. Try again.".into())
        }
    }

    /// The folder of the data set `set`, `first` looked in before the Library, which gets it when
    /// it is nowhere.
    fn pair(&self, set: &SetSource, first: &Path, tell: &dyn Fn(Step)) -> Result<PathBuf, String> {
        match self.here.data_set(set, Some(first)) {
            Some(folder) => Ok(folder),
            None => (self.data_set)(set, tell),
        }
    }

    fn go_on(&self) -> Result<(), String> {
        if (self.stopped)() {
            Err(STOPPED.into())
        } else {
            Ok(())
        }
    }
}

/// Put the stopped world in `dir` on the month `month`, or make the month it is on again from the
/// newest release. What was done, for its page.
///
/// # Errors
/// Why it couldn't be, for a person. The world plays what it did.
pub fn host(dir: &Path, month: &str, by: &Means<'_>) -> Result<String, String> {
    let guard = std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .open(dir.join("run.lock"))
        .map_err(|e| e.to_string())?;
    guard
        .try_lock()
        .map_err(|_| "Stop the world before changing its month.")?;
    (by.tell)(Step::named("looking"));
    let own = host_world::record(dir).made_of;
    if let Some(folder) = own.as_ref().and_then(|own| own.world.parent()) {
        // What an update that was cut short left out would be missing from the month.
        world_repos::settle(folder)?;
    }
    let release = match &own {
        Some(own) if !own.world.is_file() => {
            return Err(format!(
                "{} isn't at {} any more.",
                own.title,
                own.world.display()
            ));
        }
        Some(own) => {
            find_start(&own.world, &by.here.library)?;
            by.newest.of(by.releases, Some(&own.world))?
        }
        None => by.newest.read(by.releases)?,
    };
    let manifest = &release.manifest;
    let layer = written(manifest, month)?;
    let config = dir.join("empyrean.toml");
    let text = std::fs::read_to_string(&config).map_err(|e| e.to_string())?;
    if let Some(why) = stays(dir, &text) {
        return Err(why);
    }
    let from = serves(dir, &text);
    if let Some(from) = &from {
        may_move(dir, manifest, from, month)?;
    }
    let dats = Settings::from_config(&text)?.dats;
    let made = own
        .as_ref()
        .map_or(From::Repository, |o| From::Own(&o.world));
    let need = needs(&by.here, by.catalogue, manifest, month, made, Some(&dats))?;
    if !need.fits {
        return Err(no_room(&need));
    }
    let sum = Sum::of(&need);
    let tell = |step| (by.tell)(sum.step(step));
    let set = base_set(by.catalogue, layer, recipe(layer)?.as_ref())?;
    if cfg!(windows) && host_service::installed(dir) && !holds(&dats, set) {
        return Err(
            "Turn off running in the background first: this month plays other data files.".into(),
        );
    }
    let pair = by.pair(set, &dats, &tell)?;
    by.go_on()?;
    let world = match &own {
        Some(own) => own.world.clone(),
        None => by.repository(&manifest.release, &tell)?,
    };
    by.go_on()?;
    let rows = dir.join(ROWS);
    clear(&rows)?;
    let yours = own.as_ref().map(|_| {
        // Lyceum gets what isn't here of ACE's before it reads the month.
        let database = need.downloads.iter().find(|d| d.kind == "database");
        tell(database.map_or_else(
            || Step::named("reading"),
            |d| Step::of("downloading", &d.what),
        ));
        (by.rows)(&world, month, &rows)
    });
    let yours = yours.transpose().inspect_err(|_| drop(clear(&rows)))?;
    let has_characters = host_world::shard_path(dir).is_file();
    let mut args: Vec<OsString> = ["world", "host", month].map(Into::into).to_vec();
    let mut option = |name: &str, value: OsString| args.extend([name.into(), value]);
    option("--world", world.into());
    option("--out", dir.into());
    option(
        "--serves",
        from.as_deref().unwrap_or("none").to_owned().into(),
    );
    option("--dats", pair.into());
    option("--keep", by.here.library.clone().into());
    if yours.is_some() {
        option("--rows", rows.clone().into());
    }
    args.push("--progress".into());
    // Asked for now: once the world is on the month nothing slow comes before its record says so.
    let served = Served::of(manifest, layer);
    let line = host_world::line_of(&layer.era).filter(|_| own.is_none());
    let notes = line.map_or_else(String::new, |line| {
        host_world::notes_of(
            by.releases,
            line,
            &host_world::changed_in(&served),
            &manifest.release,
            &release.notes,
        )
    });
    let made = (by.import)(&args, &mut |line| {
        if let Some(step) = Step::said(line) {
            tell(step);
        }
    });
    let _ = clear(&rows);
    made?;
    // The month's files are sent to every Dereth player: that is how they get them.
    let text = std::fs::read_to_string(&config).map_err(|e| e.to_string())?;
    let sent = host_config::with_files_sent(&text)?;
    if sent != text {
        host_config::write(&config, &sent)?;
    }
    host_world::on_month(dir, served, host_world::named(layer), notes)?;
    let mut name = Month::of(layer).name();
    if let Some(own) = &own {
        name = format!("{name} of {}", own.title);
    }
    let mut said = format!("This world plays {name}.");
    if let Some(yours) = yours {
        said.push_str(&yours.words());
    }
    if has_characters {
        said.push_str(" Its characters as they were are in its backups folder.");
    }
    Ok(said)
}

/// The folder in a hosted world's that has what a month of the host's own world is made of, while
/// it is made.
const ROWS: &str = "month-rows";

fn clear(folder: &Path) -> Result<(), String> {
    match std::fs::remove_dir_all(folder) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
            Err(format!("{}: {e}", folder.display()))
        }
        _ => Ok(()),
    }
}

/// What `lyceum month rows` says of the changes a person hasn't written into their world yet.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct Yours {
    /// How many it took along, and what the person calls them.
    pub changes: usize,
    pub title: String,
    /// It passed over changes that somebody sent them.
    pub sent: bool,
    /// What the person calls their other change sets, which aren't in it.
    pub others: Vec<String>,
}

impl Yours {
    fn words(&self) -> String {
        let named = match self.title.as_str() {
            "" => String::new(),
            title => format!(", “{title}”,"),
        };
        let mut said = match self.changes {
            0 => String::new(),
            1 => format!(" The change{named} you haven't written into it yet is in it too."),
            n => format!(" The {n} changes{named} you haven't written into it yet are in it too."),
        };
        if self.sent {
            said.push_str(" The changes somebody sent you aren't.");
        }
        if !self.others.is_empty() {
            said.push_str(&format!(" Not included: {}.", self.others.join(", ")));
        }
        said
    }
}

/// The last thing the `lyceum` command said in `errors`, which is why it stopped; before it may be
/// what it found on its way.
fn said_last(errors: &str) -> &str {
    let last = errors.rsplit("\nlyceum: ").next().unwrap_or(errors);
    last.strip_prefix("lyceum: ").unwrap_or(last)
}

/// Writes everything the month `month` of the world whose file is `world` has in the new folder
/// `into`, by Lyceum's command `lyceum`, over the schema of the server whose import tool is
/// `import`. `settings` is the folder of Lyceum's settings, where the changes a person hasn't
/// written into their world are.
///
/// # Errors
/// As [`Stop::run`]: among them that those changes can't be done over the world as it is now.
fn rows_of(
    stop: &Stop,
    (lyceum, import): (&Path, &Path),
    settings: Option<&Path>,
    (world, month, into): (&Path, &str, &Path),
) -> Result<Yours, String> {
    let mut args: Vec<OsString> = ["month", "rows"].map(Into::into).to_vec();
    args.extend([
        world.into(),
        month.into(),
        into.into(),
        "--fetch".into(),
        "--json".into(),
    ]);
    if let Some(settings) = settings {
        args.extend(["--yours".into(), settings.into()]);
    }
    if let Some(tools) = import.parent() {
        args.extend(["--empyrean".into(), tools.into()]);
    }
    let mut said = None;
    let dir = import.parent().unwrap_or(Path::new("."));
    stop.run(lyceum, &args, dir, &mut |line| {
        said = serde_json::from_str(line).ok().or(said.take());
    })
    .map_err(|why| match why.as_str() {
        TOO_OLD => components::MONTHS_NEED_LYCEUM.to_owned(),
        STOPPED => why,
        said => format!(
            "Lyceum can't make this month with your changes: {}",
            said_last(said)
        ),
    })?;
    said.ok_or_else(|| "Lyceum didn't say what the month has.".into())
}

/// Whether the world in `dir` is still to be made on its month: it has no world database, and was
/// made on a month, or is its era's own over the data files a new one is given.
pub(crate) fn unmade(backend: &backend::Shared, dir: &Path) -> bool {
    !host_publication::prepared(dir)
        && (host_world::record(dir).month.is_some() || own_unmade(&Here::of(backend), dir))
}

/// Whether the world in `dir`, which has no world database, plays its era's own month over the data
/// files a new one is given: the base files, or the Library's folder for them.
fn own_unmade(here: &Here, dir: &Path) -> bool {
    let text = std::fs::read_to_string(dir.join("empyrean.toml")).unwrap_or_default();
    let Ok(settings) = Settings::from_config(&text) else {
        return false;
    };
    has_months(&settings.era)
        && host_world::hold_of(&text, dir).is_none()
        && era_set(backend::catalogue(), &settings.era).is_some_and(|set| {
            settings.dats == here.library.join(&set.id) || holds(&settings.dats, set)
        })
}

/// Make the stopped world in `dir` ready on its era's own month, as the newest release packs it,
/// with the data files that release restores. What was done, for its page. While the releases can't
/// be read it gets its world database alone, and the next check for updates brings the rest.
///
/// # Errors
/// Why it couldn't be, for a person. The world plays what it did.
fn host_own(dir: &Path, by: &Means<'_>) -> Result<String, String> {
    (by.tell)(Step::named("looking"));
    let Ok(release) = by.newest.last(by.releases) else {
        return (by.database)(by.tell);
    };
    let manifest = &release.manifest;
    let settings = host_runtime::read_settings(dir, Game::Dereth)?;
    let line = host_world::line_of(&settings.era).ok_or("Its era has no world.")?;
    let layer = manifest.layer(line.layer)?;
    let dats = settings.dats.as_path();
    let need = needs(
        &by.here,
        by.catalogue,
        manifest,
        line.layer,
        From::Release,
        Some(dats),
    )?;
    if !need.fits {
        return Err(no_room(&need));
    }
    let sum = Sum::of(&need);
    let tell = |step| (by.tell)(sum.step(step));
    let set = base_set(by.catalogue, layer, recipe(layer)?.as_ref())?;
    let pair = by.pair(set, dats, &tell)?;
    by.go_on()?;
    // The data files first: with its world database the world can be started.
    let files = match &layer.restore {
        Some(restore) => Some((by.month_files)(restore, &pair, &tell)?),
        None => None,
    };
    by.go_on()?;
    let what = format!("{}'s world", line.name);
    tell(Step::of("downloading", &what));
    let said = (by.database)(&|step| {
        tell(Step {
            what: Some(what.clone()),
            ..step
        });
    })?;
    host_world::own_month(dir, layer, files.as_ref())?;
    Ok(said)
}

fn no_room(need: &Needs) -> String {
    let gb = |bytes: u64| {
        let tenths = bytes / 100_000_000;
        format!("{}.{} GB", tenths / 10, tenths % 10)
    };
    format!(
        "{} takes about {} on the disk, and {} are free.",
        need.month.name(),
        gb(need.disk),
        gb(need.free.unwrap_or_default())
    )
}

/// The settings of a new world on the month `layer`, its data files in `dats`.
fn settings_on(mut settings: Settings, layer: &Layer, dats: PathBuf) -> Settings {
    settings.era.clone_from(&layer.era);
    settings.dats = dats;
    settings.patching.enabled = true;
    settings
}

/// How a download's steps name the data set `set`.
fn data_files(set: &SetSource) -> String {
    format!("the {} data files", set.label)
}

/// How a download's steps name the capture `id`.
fn capture_file(id: &str) -> String {
    format!("the capture {id}")
}

/// The step of a download of the Library's that is at `stage`, `what` it gets, when it is one to
/// tell: between its archives it asks for the next one, which is no step of its own.
fn at_stage(what: &str, stage: &str, done: u64, total: u64) -> Option<Step> {
    match stage {
        "downloading" => Some(Step::downloading(what, done, Some(total))),
        "checking" | "unpacking" => Some(Step::of("unpacking", what)),
        _ => None,
    }
}

/// Gets the data set `set` into the Library through `net`, as the Library's own Download does; its
/// folder.
fn get_data_set(
    backend: &backend::Shared,
    net: Arc<dyn crate::downloads::Net>,
    catalogue: &Catalogue,
    set: &SetSource,
    tell: &dyn Fn(Step),
    stopped: &dyn Fn() -> bool,
) -> Result<PathBuf, String> {
    let what = data_files(set);
    let getting = Backend::start_get_dats(backend, net, catalogue, &set.id)?;
    while !getting.is_finished() {
        if stopped() {
            backend::lock(backend).cancel_get_dats();
        }
        let status = backend::lock(backend).download_status();
        if let Some(step) = status.and_then(|s| at_stage(&what, s.stage, s.done, s.total)) {
            tell(step);
        }
        std::thread::sleep(std::time::Duration::from_millis(200));
    }
    let _ = getting.join();
    let b = backend::lock(backend);
    match b.download_status() {
        Some(s) if s.stage == "done" => Ok(b.library_folder().join(&set.id)),
        Some(s) if s.stage == "cancelled" => Err(STOPPED.into()),
        s => Err(format!(
            "Could not download {what}: {}",
            s.and_then(|s| s.message).unwrap_or_default()
        )),
    }
}

/// What the page asks with.
#[derive(Clone)]
pub struct Ask {
    pub hosts: hosts::Shared,
    pub backend: backend::Shared,
    pub newest: Shared,
    pub components: components::Shared,
}

impl Ask {
    /// Every month there is, asked for now; those last read when it can't be. Those of the host's
    /// own world `own` are the ones of the release it was made from.
    ///
    /// # Errors
    /// The releases couldn't be read, now or before.
    pub fn months(&self, own: Option<&Path>) -> Result<Months, String> {
        match own {
            Some(world) => {
                find_start(world, &self.library())?;
                let settings = components::lyceum_settings();
                let open = settings.and_then(|s| lyceum_world::month_open(&s, world));
                let months = Months::of(&self.newest.of(&*releases(), own)?.manifest);
                Ok(months.opened(open, world))
            }
            None => self.newest.months(&*releases()),
        }
    }

    fn library(&self) -> PathBuf {
        backend::lock(&self.backend).library_folder()
    }

    /// What `month` needs for a new world, made from the host's own world `own` when that is
    /// named, or for the hosted world `id`.
    ///
    /// # Errors
    /// As [`needs`].
    pub fn needs(
        &self,
        month: &str,
        id: Option<&str>,
        own: Option<&Path>,
    ) -> Result<Needs, String> {
        let dir = id.map(|id| hosts::dir_of(&self.hosts, id)).transpose()?;
        let settings = |dir: &PathBuf| host_runtime::read_settings(dir, Game::Dereth).ok();
        let dats = dir.as_ref().and_then(settings).map(|s| s.dats);
        let made_of = dir.and_then(|dir| host_world::record(&dir).made_of);
        let own = own.map(Path::to_path_buf).or(made_of.map(|m| m.world));
        if let Some(own) = &own {
            find_start(own, &self.library())?;
        }
        let from = match (&own, id) {
            (Some(own), _) => From::Own(own),
            (None, Some(_)) => From::Repository,
            (None, None) => From::Release,
        };
        needs(
            &Here::of(&self.backend),
            backend::catalogue(),
            &self.newest.of(&*releases(), own.as_deref())?.manifest,
            month,
            from,
            dats.as_deref(),
        )
    }

    /// The months the hosted world `id` can be moved to.
    ///
    /// # Errors
    /// As [`moves`].
    pub fn moves(&self, id: &str) -> Result<Moves, String> {
        let dir = hosts::dir_of(&self.hosts, id)?;
        let own = host_world::record(&dir).made_of.map(|m| m.world);
        if let Some(own) = &own {
            find_start(own, &self.library())?;
        }
        moves(
            &dir,
            &self.newest.of(&*releases(), own.as_deref())?.manifest,
        )
    }

    /// Make a new world on `month` with `settings`, run by `server`, and start getting it ready;
    /// its id. The month decides its era, and its data files too: the ones `settings` names are
    /// used when they are the month's, else the Library's, downloaded when it has none. `own` is the
    /// host's own world the month is made from, when it isn't the official one.
    ///
    /// # Errors
    /// Nothing is made: a month that can't be hosted, no room for it, settings that won't do, or
    /// another world's month being made.
    pub async fn create(
        &self,
        server: components::Server,
        mut settings: Settings,
        month: String,
        own: Option<PathBuf>,
    ) -> Result<String, String> {
        hosts::may_make_month(&self.hosts)?;
        let own = own.map(made_of).transpose()?;
        if own.is_some() {
            components::lyceum_for_months(&self.components)?;
        }
        let ask = self.clone();
        let (settings, kept, own) = tauri::async_runtime::spawn_blocking(move || {
            let here = Here::of(&ask.backend);
            let catalogue = backend::catalogue();
            if let Some(own) = &own {
                find_start(&own.world, &here.library)?;
            }
            let release = ask
                .newest
                .of(&*releases(), own.as_ref().map(|o| o.world.as_path()))?;
            let from = own.as_ref().map_or(From::Release, |o| From::Own(&o.world));
            let named = Some(settings.dats.as_path()).filter(|d| d.is_absolute());
            let need = needs(&here, catalogue, &release.manifest, &month, from, named)?;
            if !need.fits {
                return Err(no_room(&need));
            }
            let layer = written(&release.manifest, &month)?;
            let set = base_set(catalogue, layer, recipe(layer)?.as_ref())?;
            // Where the download will put them, when they aren't here yet.
            let dats = here.data_set(set, named);
            let dats = dats.unwrap_or_else(|| here.library.join(&set.id));
            settings.status_port = hosts::free_status_port(&ask.hosts)?;
            let settings = settings_on(settings, layer, dats);
            settings.validate()?;
            let kept = own.is_some() || own_line(layer).is_none();
            Ok((settings, kept.then_some(month), own))
        })
        .await
        .map_err(|e| e.to_string())??;
        let write = move |program: &Path, dir: &Path| {
            let mut text = settings.update_config("")?;
            if kept.is_some() {
                text = host_config::with_portals_sent(&text)?;
            }
            hosts::validate_config(program, dir, &text)?;
            let record = host_world::Record {
                month: kept,
                made_of: own,
                ..Default::default()
            };
            host_world::save(dir, &record)
        };
        let id = hosts::create(&self.hosts, server, Game::Dereth, write).await?;
        self.start(&id, None)?;
        Ok(id)
    }

    /// Put the hosted world `id` on `month`, in a thread; or, with none, get ready a world that
    /// was made on one. Its page says how it goes.
    ///
    /// # Errors
    /// The world is busy, or another's month is being made.
    pub fn start(&self, id: &str, month: Option<String>) -> Result<(), String> {
        let (dir, stop) = hosts::begin_month(&self.hosts, id)?;
        let (ask, id) = (self.clone(), id.to_owned());
        std::thread::spawn(move || {
            let result = ask.make(&id, &dir, month, &stop);
            let (result, said) = match result {
                Ok(said) => (Ok(()), said),
                Err(why) => (Err(why), String::new()),
            };
            if result.is_ok() {
                backend::lock(&ask.backend).hosted_eras_changed();
            }
            hosts::finish(&ask.hosts, &id, result, &said);
        });
        Ok(())
    }

    fn make(
        &self,
        id: &str,
        dir: &Path,
        month: Option<String>,
        stop: &Stop,
    ) -> Result<String, String> {
        let tell = |step: Step| hosts::at_step(&self.hosts, id, step);
        let stopped = || stop.stopped();
        let here = Here::of(&self.backend);
        let catalogue = backend::catalogue();
        let data_set = |set: &SetSource, tell: &dyn Fn(Step)| {
            let net = Arc::new(crate::downloads::Https::new());
            get_data_set(&self.backend, net, catalogue, set, tell, &stopped)
        };
        let net = releases();
        let library = here.library.clone();
        let month_files = |restore: &Restore, pair: &Path, tell: &(dyn Fn(Step) + Sync)| {
            let report = |id: &str, p: Progress| {
                if let Some(step) = at_stage(&capture_file(id), p.stage.name(), p.done, p.total) {
                    tell(step);
                }
            };
            release_restore::get(
                &library,
                &[pair.to_path_buf()],
                restore,
                &stop.stopped,
                &report,
            )
            .map_err(|why| if stopped() { STOPPED.into() } else { why })
        };
        let program = host_world::Import::of(dir)?.program;
        let settings = components::lyceum_settings();
        let rows = |world: &Path, month: &str, into: &Path| {
            let lyceum = components::lyceum_for_months(&self.components)?;
            let tools = (lyceum.as_path(), program.as_path());
            rows_of(stop, tools, settings.as_deref(), (world, month, into))
        };
        let remote = Stoppable {
            repository: world_repos::GitHub {
                owner: REPOSITORY.owner,
                repo: REPOSITORY.repo,
            },
            stopped: &stopped,
        };
        let by = Means {
            here,
            catalogue,
            newest: &self.newest,
            releases: &*net,
            remote: &remote,
            data_set: &data_set,
            import: &|args, line| stop.run(&program, args, dir, line),
            rows: &rows,
            month_files: &month_files,
            database: &|tell| hosts::get_own_database(dir, stop, tell),
            tell: &tell,
            stopped: &stopped,
        };
        match month.or_else(|| host_world::record(dir).month) {
            Some(month) => host(dir, &month, &by),
            None => host_own(dir, &by),
        }
    }
}

/// The repository on GitHub, its download ended once `stopped`.
struct Stoppable<'a> {
    repository: world_repos::GitHub<'a>,
    stopped: &'a dyn Fn() -> bool,
}

impl Remote for Stoppable<'_> {
    fn head(&self, branch: &str) -> Result<String, String> {
        self.repository.head(branch)
    }
    fn tags(&self) -> Result<std::collections::BTreeMap<String, String>, String> {
        self.repository.tags()
    }
    fn releases(&self) -> (&dyn Releases, String) {
        self.repository.releases()
    }
    fn archive_reporting(
        &self,
        commit: &str,
        progress: &mut dyn FnMut(u64, Option<u64>),
    ) -> Result<Vec<u8>, String> {
        self.repository.archive_while(commit, &mut |done, total| {
            progress(done, total);
            !(self.stopped)()
        })
    }
    fn source(&self) -> String {
        self.repository.source()
    }
}

/// The host's own world whose file is `world`, as a hosted world keeps it.
///
/// # Errors
/// It isn't a world of months.
fn made_of(world: PathBuf) -> Result<host_world::MadeOf, String> {
    if !lyceum_world::has_months(&world) {
        return Err(format!("{} is no world of months.", world.display()));
    }
    let header = lyceum_world::header(&world);
    let folder = || Some(world.parent()?.file_name()?.to_string_lossy().into_owned());
    let title = header.title.or_else(folder).unwrap_or_default();
    Ok(host_world::MadeOf { world, title })
}

pub(crate) fn ask(
    hosts: &State<'_, hosts::Shared>,
    backend: &State<'_, backend::Shared>,
    newest: &State<'_, Shared>,
    components: &State<'_, components::Shared>,
) -> Ask {
    Ask {
        hosts: hosts.inner().clone(),
        backend: backend.inner().clone(),
        newest: newest.inner().clone(),
        components: components.inner().clone(),
    }
}

async fn away<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(work)
        .await
        .map_err(|e| e.to_string())?
}

/// The months of the Dereth kept on this computer, for a world of one's own to begin at.
///
/// # Errors
/// There is none, or its files don't read.
#[tauri::command(async)]
pub fn dereth_months(backend: State<'_, backend::Shared>) -> Result<Months, String> {
    let kept = kept_dereth(&backend::lock(&backend).library_folder());
    Months::in_files(&kept.ok_or(NO_DERETH)?.world)
}

/// What is said to somebody who begins a world at a month of a Dereth that isn't here.
pub(crate) const NO_DERETH: &str = "Download Dereth first.";

/// The folder in the Library's folder `library` that Dereth's releases are kept in.
pub(crate) fn releases_in(library: &Path) -> PathBuf {
    library.join(WORLDS).join(world_repos::RELEASES)
}

/// Finds the world that the world whose file is `world` starts from, when it isn't where anything
/// says it is here, and keeps where it is ([`lyceum_world::origins`]). Of Dereth, which the world
/// was made over on another computer or which is gone, that is the one in the Library's folder
/// `library`, the release the world was started from before any other. Any other world is looked for
/// beside this one and where it was, for its folder may have another name now. The world itself
/// isn't written, and nothing is done for one whose other world is there, or isn't found.
///
/// # Errors
/// There is no Dereth here, it hasn't the month, or that can't be kept.
pub(crate) fn find_start(world: &Path, library: &Path) -> Result<(), String> {
    let Some(begun) = lyceum_world::begun(world) else {
        return Ok(());
    };
    let another = |w: &Path| is_another(&DiskStore, w, &begun.key);
    let there = |w: &PathBuf| w.is_file() && !another(w);
    if begun.world.as_ref().is_some_and(there) {
        return Ok(());
    }
    let key = lyceum_world::header(world).key.unwrap_or_default();
    if begun.key != REPOSITORY.repo {
        let Some(found) = near(&begun, world) else {
            return Ok(());
        };
        return lyceum_world::origins()?.keep(world, &key, &begun.key, &found);
    }
    let home = releases_in(library);
    let same = begun
        .release
        .and_then(|r| world_repos::kept_release(&REPOSITORY, &home, &r));
    let here = same
        .or_else(|| world_repos::kept(&REPOSITORY, &home))
        .ok_or_else(|| {
            format!(
                "This world starts from {}, which isn't on this computer. {NO_DERETH}",
                begun.title
            )
        })?;
    let patch = here.world.with_file_name(month_file(&begun.month));
    if begun.month != "base" && !patch.is_file() {
        return Err(format!(
            "This world starts from {}, which the {} in your Library ({}) doesn't have. Update it first.",
            called(&begun.month),
            begun.title,
            here.version
        ));
    }
    lyceum_world::origins()?.keep(world, &key, &begun.key, &here.world)
}

/// The world that `begun`, of the world file `world`, names, in a folder beside that world's or
/// beside the one it was in: the only one there by its key that has the month.
fn near(begun: &Begun, world: &Path) -> Option<PathBuf> {
    let beside = |w: &Path| Some(w.parent()?.parent()?.to_owned());
    let was = begun.world.as_deref().and_then(beside);
    let mut found: Vec<PathBuf> = [beside(world), was]
        .into_iter()
        .flatten()
        .filter_map(|folder| std::fs::read_dir(folder).ok())
        .flat_map(|all| all.flatten().map(|e| e.path().join("world.toml")))
        .filter(|w| lyceum_world::header(w).key.as_ref() == Some(&begun.key))
        .filter(|w| begun.month == "base" || w.with_file_name(month_file(&begun.month)).is_file())
        .filter_map(|w| Some(components::plain_path(&w.canonicalize().ok()?)))
        .filter(|w| local(Path::new(""), w).is_ok())
        .collect();
    found.sort();
    found.dedup();
    match &found[..] {
        [one] => Some(one.clone()),
        _ => None,
    }
}

/// Where the month `id` is in the folder of a world.
fn month_file(id: &str) -> PathBuf {
    Path::new("patches").join(id).join("patch.toml")
}

/// The newest Dereth kept in the Library's folder `library`.
pub fn kept_dereth(library: &Path) -> Option<world_repos::Kept> {
    world_repos::kept(&REPOSITORY, &releases_in(library))
}

/// Every month a world can be made on, and those that can't be yet: of the host's own world `world`,
/// or of the official one.
#[tauri::command]
pub async fn world_months(
    hosts: State<'_, hosts::Shared>,
    backend: State<'_, backend::Shared>,
    newest: State<'_, Shared>,
    components: State<'_, components::Shared>,
    world: Option<PathBuf>,
) -> Result<Months, String> {
    let ask = ask(&hosts, &backend, &newest, &components);
    away(move || ask.months(world.as_deref())).await
}

/// What the month `month` needs downloaded: for a new world, or to move the hosted world `id`.
#[tauri::command]
pub async fn month_needs(
    hosts: State<'_, hosts::Shared>,
    backend: State<'_, backend::Shared>,
    newest: State<'_, Shared>,
    components: State<'_, components::Shared>,
    month: String,
    id: Option<String>,
    world: Option<PathBuf>,
) -> Result<Needs, String> {
    let ask = ask(&hosts, &backend, &newest, &components);
    away(move || ask.needs(&month, id.as_deref(), world.as_deref())).await
}

/// Make a new Empyrean world on the month `month`, of the host's own world `world` when that is
/// named; its id. It gets ready by itself, and its view
/// says how far that is.
#[tauri::command]
pub async fn create_month_host(
    hosts: State<'_, hosts::Shared>,
    components: State<'_, components::Shared>,
    backend: State<'_, backend::Shared>,
    newest: State<'_, Shared>,
    settings: Settings,
    month: String,
    world: Option<PathBuf>,
) -> Result<String, String> {
    let server = components::server(&components)?;
    let ask = ask(&hosts, &backend, &newest, &components);
    ask.create(server, settings, month, world).await
}

/// The months the hosted world `id` can be moved to.
#[tauri::command]
pub async fn host_moves(
    hosts: State<'_, hosts::Shared>,
    backend: State<'_, backend::Shared>,
    newest: State<'_, Shared>,
    components: State<'_, components::Shared>,
    id: String,
) -> Result<Moves, String> {
    let ask = ask(&hosts, &backend, &newest, &components);
    away(move || ask.moves(&id)).await
}

/// Move the stopped hosted world `id` to the month `month`. Its view says how far that is.
#[tauri::command]
pub fn move_host_month(
    hosts: State<'_, hosts::Shared>,
    backend: State<'_, backend::Shared>,
    newest: State<'_, Shared>,
    components: State<'_, components::Shared>,
    id: String,
    month: String,
) -> Result<(), String> {
    ask(&hosts, &backend, &newest, &components).start(&id, Some(month))
}

/// Make the stopped hosted world `id`'s month again, from what it is made of as that is now: the
/// host's own world with what they changed since. Its characters are kept.
#[tauri::command]
pub fn remake_host_month(
    hosts: State<'_, hosts::Shared>,
    backend: State<'_, backend::Shared>,
    newest: State<'_, Shared>,
    components: State<'_, components::Shared>,
    id: String,
) -> Result<(), String> {
    ask(&hosts, &backend, &newest, &components).start(&id, None)
}

/// Stop making the hosted world `id`'s month. The world plays the month it did.
#[tauri::command]
pub fn cancel_host_month(hosts: State<'_, hosts::Shared>, id: String) -> Result<(), String> {
    hosts::stop_month(&hosts, &id)
}

/// `--hosted-month`: the page's commands with no window, for scripts. Each answer is a line of
/// JSON.
pub const USAGE: &str = "usage: dereth --hosted-month list | needs <month> [<world id>] | create <month> <name> <port> [<your world's world.toml>] | moves <world id> | move <month> <world id> | again <world id>";

/// Run the `--hosted-month` command `args`; what it answers.
///
/// # Errors
/// As the page's commands, or [`USAGE`].
pub fn command(ask: &Ask, server: &components::Shared, args: &[String]) -> Result<String, String> {
    fn json(answer: &impl Serialize) -> Result<String, String> {
        serde_json::to_string(answer).map_err(|e| e.to_string())
    }
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    // Each step as it changes, until the world is no longer busy; its view then.
    let watch = |id: &str| {
        let mut last = None;
        loop {
            let view = hosts::views(&ask.hosts).into_iter().find(|v| v.id == id);
            let view = view.ok_or("There is no such world.")?;
            if view.busy.is_none() {
                return json(&serde_json::json!({
                    "id": id, "folder": view.folder, "prepared": view.prepared,
                    "message": view.message, "world": view.world_release,
                }));
            }
            if view.making.is_some() && view.making != last {
                println!("{}", json(&view.making)?);
                last = view.making;
            }
            std::thread::sleep(std::time::Duration::from_millis(500));
        }
    };
    match args.as_slice() {
        ["list"] => json(&ask.months(None)?),
        ["needs", month] => json(&ask.needs(month, None, None)?),
        ["needs", month, id] => json(&ask.needs(month, Some(id), None)?),
        ["moves", id] => json(&ask.moves(id)?),
        ["create", month, name, port, own @ ..] if own.len() < 2 => {
            let settings = Settings {
                name: (*name).to_owned(),
                port: port.parse().map_err(|_| USAGE)?,
                ..Settings::default()
            };
            let server = components::server(server)?;
            let own = own.first().map(PathBuf::from);
            let making = ask.create(server, settings, (*month).to_owned(), own);
            watch(&tauri::async_runtime::block_on(making)?)
        }
        ["again", id] => {
            ask.start(id, None)?;
            watch(id)
        }
        ["move", month, id] => {
            ask.start(id, Some((*month).to_owned()))?;
            watch(id)
        }
        _ => Err(USAGE.into()),
    }
}

#[cfg(test)]
mod tests;
