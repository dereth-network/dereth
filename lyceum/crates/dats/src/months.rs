//! The data files of all the months of a world: which of them are here, how the others are to be
//! had, and the two threads that make them and get what they are made from.
//!
//! A month's files are made when somebody works in it ([`Months::want`]), from the captures on this
//! computer. What isn't on it is only ever got when a person says so ([`Months::get`]).

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError, RwLock, Weak};
use std::time::Duration;

use dereth_artwork::borrow::Borrow;
use dereth_artwork::own::Own as Brings;
use dereth_dat::{holds_classic_dats, holds_modern_dats, PairIterations};
use dereth_datfetch::disk;
use dereth_datfetch::files::{capture_file, data_folders, image_held, End, Net, Place, Run, DEPTH};
use dereth_datfetch::{CaptureSource, Catalogue, Fetch, Stage};
use dereth_pack::borrowed::{Borrowed, Source};
use dereth_pack::land::WorldLand;
use dereth_primitives::asset::ContainerEra;
use dereth_restore::recipe::Recipe;

use crate::borrowed::{self, Lender, Spot};
use crate::brought::Brought;
use crate::capture::{self, Had};
use crate::index::{Changes, Index};
use crate::laid::{self, Laid, Lent};
use crate::month::{self, Month};
use crate::net::Https;
use crate::own::{self, Own};
use crate::pair::{File, Known, Pair};
use crate::recipe::Makes;
use crate::store::{Writer, CAPTURES};

/// How many months stay open that nobody shows any more, for whoever goes back and forth.
const OPEN: usize = 6;
/// In how many steps a download says how far it is.
const STEPS: u64 = 400;

/// How often it is looked whether files that were missing have come.
const LOOKS: Duration = Duration::from_secs(5);

/// Where the files of the months are had from, and where they are kept.
#[derive(Clone, Default)]
pub struct Places {
    /// The folder of what is made of captures, the same for every world: a program's own.
    pub store: PathBuf,
    /// The world's file, or that of the world it begins in: what its first month is played on.
    pub base: PathBuf,
    /// Folders of data files, or with such folders in them, for the pairs the months are made over.
    pub pairs: Vec<PathBuf>,
    /// Folders with more such folders in them, as the launcher's library has them; those named
    /// themselves come first.
    pub libraries: Vec<PathBuf>,
    /// Folders of captures, each in a folder of its id, as the launcher's library has them. They
    /// are read, never written.
    pub captures: Vec<PathBuf>,
    /// The index the world brings with it.
    pub index: Option<PathBuf>,
    /// Where what is learned here beside it is kept.
    pub learned: Option<PathBuf>,
    /// The way to the archive of captures; without one nothing can be got.
    pub net: Option<Arc<dyn Net>>,
    /// The captures there are, and where each is; the list this program was built with otherwise.
    pub catalogue: Option<Catalogue>,
    /// What the world says of the land it is on, or why that doesn't read, when it is one of its
    /// own: it is looked for where the pairs are.
    pub land: Option<Result<WorldLand, String>>,
}

impl std::fmt::Debug for Places {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Places")
            .field("store", &self.store)
            .field("pairs", &self.pairs)
            .field("libraries", &self.libraries)
            .field("captures", &self.captures)
            .finish_non_exhaustive()
    }
}

/// How it is with a month's own files.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum State {
    /// They are here.
    Own,
    /// They can be made from what is here, or are being made: so many of so many steps are done.
    Making { done: usize, of: usize },
    /// So many bytes have to be got first.
    Needs { bytes: u64 },
    /// These are being got.
    Getting { done: u64, of: u64 },
    /// That didn't work.
    Failed(String),
    /// The data files they are made over aren't here: those of these iterations.
    NoPair {
        portal: u32,
        cell: u32,
        local: Option<u32>,
    },
    /// The world has a land of its own, and that isn't here.
    NoLand,
    /// Nobody can make them.
    Never(String),
}

/// Whose files a month is shown with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Whose {
    /// Its own.
    Own,
    /// Those of the month at this place, the nearest there are.
    Month(usize),
    /// Those of a base pair of this layout.
    Pair(ContainerEra),
}

/// The months' files.
pub struct Months(Arc<Shared>);

struct Shared {
    places: Places,
    /// The land of the world's own, which all its months are on.
    own: Option<Own>,
    /// The folder of each month's layer.
    layers: Vec<PathBuf>,
    makes: Vec<Result<Makes, String>>,
    /// What each month's files are kept as ([`kept_as`]).
    names: Vec<String>,
    /// The base pairs that are here; more may come.
    pairs: RwLock<Vec<Arc<Pair>>>,
    /// The image files at hand that pictures of the months are made from, by their SHA-256.
    images: HashMap<String, PathBuf>,
    captures: HashMap<String, CaptureSource>,
    /// The iteration of the portal file of each whole set of data files, by the set's id.
    sets: HashMap<String, u32>,
    wake: Box<dyn Fn() + Send + Sync>,
    now: Mutex<Now>,
    /// Told when something is made, and when a thread has nothing more to do.
    rests: Condvar,
    closing: AtomicBool,
    /// Stops the download that is running.
    cancel: AtomicBool,
}

#[derive(Default)]
struct Now {
    /// What the months whose files are kept are kept as.
    kept: HashSet<String>,
    /// The captures that were read, each with the iteration of the file it is laid over.
    read: HashSet<(String, u32)>,
    /// The files of the captures at hand.
    hand: HashMap<String, PathBuf>,
    /// The files of captures that didn't read: nobody takes them again.
    broken: HashSet<PathBuf>,
    /// How much of the others was got before that stopped.
    parts: HashMap<String, u64>,
    /// The months to make, the first first.
    wanted: Vec<usize>,
    asked: Vec<Asked>,
    failed: HashMap<usize, String>,
    /// The capture that is being got, and how much of it is there.
    getting: Option<(String, u64)>,
    index: Arc<Index>,
    /// The months that can't be told of, though their files are here.
    dumb: HashSet<usize>,
    open: VecDeque<(usize, Arc<Month>)>,
    /// What the world brings of its own: a month for each of its updates.
    brings: Arc<Brings>,
    /// The files it borrows from, in any month.
    lends: BTreeSet<Source>,
    /// Months shown with it.
    over: VecDeque<Over>,
    makes: bool,
    gets: bool,
}

impl Now {
    /// Takes in what is kept in the folder `store`.
    fn look_in(&mut self, store: &Path) {
        self.kept.extend(names(&store.join(crate::store::MONTHS)));
        for name in names(&store.join(CAPTURES)) {
            if let Some((id, base)) = name.rsplit_once('.') {
                let base = base.parse().map(|base| (id.to_owned(), base));
                self.read.extend(base);
            }
        }
    }
}

/// A month's files with what the world brings to it over them.
#[derive(Clone)]
struct Over {
    at: usize,
    /// The files it lies over, and their pair.
    whose: Whose,
    pair: Arc<Pair>,
    /// The digest of what is brought.
    digest: String,
    month: Arc<Month>,
    brought: Arc<Brought>,
}

/// A month a person said to get, and the captures it lacked then.
struct Asked {
    at: usize,
    lacked: Vec<String>,
}

/// Why a job didn't work out.
enum Fault {
    /// The capture isn't the file it should be, or doesn't read.
    File(String),
    /// Something on this computer, as a disk that is full: the capture is as good as it was.
    Here(String),
}

impl From<String> for Fault {
    fn from(why: String) -> Self {
        Self::Here(why)
    }
}

impl From<&str> for Fault {
    fn from(why: &str) -> Self {
        Self::Here(why.to_owned())
    }
}

/// The next thing there is to do.
enum Job {
    Read(String, PathBuf, File, usize),
    Make(usize),
    Learn(usize),
}

impl std::fmt::Debug for Months {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Months")
            .field("months", &self.0.makes.len())
            .field("places", &self.0.places)
            .finish_non_exhaustive()
    }
}

impl Drop for Months {
    fn drop(&mut self) {
        self.0.closing.store(true, Ordering::Release);
        self.0.cancel.store(true, Ordering::Release);
    }
}

impl Months {
    /// The files of a world's months, whose layers are in the folders `layers`, in order; `wake`
    /// is called whenever something is otherwise than it was, on the thread that did it. It looks
    /// at what there is on the disk, some tens of milliseconds' work.
    pub fn new(
        layers: &[PathBuf],
        mut places: Places,
        wake: impl Fn() + Send + Sync + 'static,
    ) -> Self {
        let catalogue = places.catalogue.clone().unwrap_or_else(Catalogue::built_in);
        let own = places.land.take().map(|asks| Own::new(asks, &catalogue));
        if own.is_some() {
            // It may be built anew, and holds other things then.
            (places.index, places.learned) = (None, None);
        }
        let makes = |layer: &PathBuf| match &own {
            Some(own) => own.makes(),
            None => Makes::read(layer, &places.base),
        };
        let makes: Vec<Result<Makes, String>> = layers.iter().map(makes).collect();
        let sets = catalogue.sets.iter();
        let sets = sets.filter_map(|s| Some((s.id.clone(), s.iterations.portal?)));
        let sets: HashMap<String, u32> = sets.collect();
        let captures = catalogue.captures.into_iter();
        let captures: HashMap<_, _> = captures.map(|c| (c.id.clone(), c)).collect();
        let mut now = Now::default();
        now.look_in(&places.store);
        let folders = places.captures.iter().cloned().chain([places.got()]);
        let recipes = || makes.iter().flatten().filter_map(|m| m.recipe.as_ref());
        let mut images = HashMap::new();
        for folder in folders.filter(|f| f.is_dir()) {
            for image in recipes().flat_map(Recipe::images) {
                if !images.contains_key(&image.sha256) {
                    let held = image_held(&folder, &image.sha256);
                    images.extend(held.map(|file| (image.sha256.clone(), file)));
                }
            }
            for (id, source) in &captures {
                if !now.hand.contains_key(id) {
                    let held = capture_file(&folder, source);
                    now.hand.extend(held.map(|file| (id.clone(), file)));
                }
            }
        }
        let digests: Vec<String> = makes
            .iter()
            .map(|m| {
                m.as_ref()
                    .map_or_else(|_| String::new(), |m| m.digest.clone())
            })
            .collect();
        let empty = || Index::new(digests.iter().map(|d| (d.clone(), None)).collect());
        let open = |path: &Option<PathBuf>| Index::open(path.as_ref()?, &digests);
        let ships = open(&places.index).unwrap_or_else(empty);
        let mut index = match open(&places.learned) {
            Some(learned) => ships.with(learned),
            None => ships,
        };
        // A month that has no files of its own is played on those of the one before it.
        for at in (1..layers.len()).filter(|at| layers[*at] == layers[at - 1]) {
            index.learn(at, Changes::default());
        }
        now.index = Arc::new(index);
        for source in captures.values() {
            let part = places.place(&source.id).kept(&source.archive_names());
            let part = part.iter().sum::<u64>();
            if part > 0 {
                now.parts.insert(source.id.clone(), part);
            }
        }
        let out = Self(Arc::new(Shared {
            places,
            own,
            layers: layers.to_vec(),
            names: makes.iter().map(|m| kept_as(m, &images)).collect(),
            makes,
            images,
            pairs: RwLock::default(),
            captures,
            sets,
            wake: Box::new(wake),
            now: Mutex::new(now),
            rests: Condvar::new(),
            closing: AtomicBool::new(false),
            cancel: AtomicBool::new(false),
        }));
        out.0.look();
        out.0.start_making();
        out.0.keep_looking();
        out
    }

    /// Looks whether data files or captures have come that weren't here before, as when a download
    /// is done: the months that waited for them are made, and shown with them. While there are
    /// such months that is done by itself every few seconds.
    pub fn look_again(&self) {
        self.0.look_again();
    }

    /// How it is with the files of the month at `at`.
    #[must_use]
    pub fn state(&self, at: usize) -> State {
        self.0.state(&self.0.hold(), at)
    }

    /// The files to show the month at `at` with now, and whose they are: its own when they are
    /// here, and the nearest there are otherwise. A world on a land of its own is shown with that or
    /// with nothing. The first time files of a layout are opened that
    /// takes some tenths of a second.
    ///
    /// # Errors
    /// No files at all, or some that don't open.
    pub fn nearest(&self, at: usize) -> Result<(Arc<Month>, Whose), String> {
        let shared = &self.0;
        // One that nobody can make is shown with files like the last before it.
        let like = shared.makes.iter().take(at + 1).rposition(Result::is_ok);
        let pair = shared.pair_of(like.unwrap_or(at));
        let near = {
            let now = shared.hold();
            let here = |m: &usize| {
                let same = |p: &Arc<Pair>| shared.pair_of(*m).is_some_and(|o| Arc::ptr_eq(&o, p));
                shared.is_own(&now, *m) && pair.as_ref().is_none_or(same)
            };
            (0..shared.makes.len())
                .filter(here)
                .min_by_key(|m| (m.abs_diff(at), *m))
        };
        if let Some(m) = near {
            let whose = if m == at { Whose::Own } else { Whose::Month(m) };
            if let Some(month) = shared.open(m)? {
                return Ok((shared.over(at, whose, month).0, whose));
            }
        }
        if shared.own.is_some() {
            return Err("this world's own land isn't on this computer".to_owned());
        }
        let pair = pair
            .or_else(|| shared.pairs().first().cloned())
            .ok_or("there are no DAT files on this computer")?;
        let (month, whose) = (Month::of_pair(&pair)?, Whose::Pair(pair.era));
        Ok((shared.over(at, whose, Arc::new(month)).0, whose))
    }

    /// The month's own files at `at`, when they are here.
    ///
    /// # Errors
    /// Files that don't open.
    pub fn own(&self, at: usize) -> Result<Option<Arc<Month>>, String> {
        let own = self.0.is_own(&self.0.hold(), at);
        let month = if own { self.0.open(at)? } else { None };
        Ok(month.map(|m| self.0.over(at, Whose::Own, m).0))
    }

    /// Where the month's own files at `at` are on the disk, for a program that opens data files
    /// itself and makes what the world brings of its own. They have what the world borrows from
    /// other months, as far as the files of those are here ([`Self::borrowed`]), and nothing else
    /// that it brings. What they are made from has to be here; they are made of that now unless
    /// they are made already, and the first time an overlay of them is written. That takes a while,
    /// so it is for a thread that nobody waits for.
    ///
    /// # Errors
    /// How it is with the month when its files can't be had as it is: most of all
    /// [`State::Needs`], for nothing is got that nobody asked for ([`Self::get`]).
    pub fn overlay(&self, at: usize) -> Result<Laid, State> {
        let shared = &self.0;
        // One that was damaged is only found out when it is opened, and is made again then.
        for _ in 0..2 {
            shared.make_now(at)?;
            let Some(month) = shared.open(at).map_err(State::Failed)? else {
                continue;
            };
            let path = shared.layers[at].file_name().unwrap_or_default();
            let (called, made) = (path.to_string_lossy(), &*shared.names[at]);
            let stops = || shared.closes();
            let store = &shared.places.store;
            let lent = shared.lent_records(at, &month);
            let overlay = laid::overlay(store, (&called, made), &month, &lent, &stops);
            let overlay = overlay.map_err(|why| State::Failed(disk::plainly(&why, store)))?;
            return Ok(Laid::over(month.pair(), overlay));
        }
        Err(State::Failed("its files are missing".to_owned()))
    }

    /// Has the months from now on have what the world brings of its own, as `brings` says it for
    /// each of them, in order, in place of what they had. Only what is otherwise is made again, when
    /// it is asked for. A world on a land of its own has what it brings in its land.
    pub fn bring(&self, brings: Brings) {
        if self.0.own.is_some() {
            return;
        }
        let mut now = self.0.hold();
        // Who asked for a month that has all it lacked didn't ask for what it lacks from now on.
        let has_all = |now: &Now, at: usize| {
            self.0.is_own(now, at) && self.0.lacks_borrowed(now, at).is_empty()
        };
        let asked = now.asked.iter().map(|a| a.at);
        let done: Vec<usize> = asked.filter(|at| has_all(&now, *at)).collect();
        now.asked.retain(|a| !done.contains(&a.at));
        let updates: Vec<&str> = brings.updates().collect();
        let digest = |at: usize| brings.digest(updates.get(at)?);
        let digests: HashMap<usize, Option<String>> =
            now.over.iter().map(|o| (o.at, digest(o.at))).collect();
        now.over
            .retain(|o| digests[&o.at].as_ref() == Some(&o.digest));
        let mut index = Index::clone(&now.index);
        index.bring(brings.numbered());
        now.index = Arc::new(index);
        now.lends = updates
            .last()
            .map_or_else(BTreeSet::new, |u| borrowed::sources(&brings, u));
        now.brings = Arc::new(brings);
        drop(now);
        (self.0.wake)();
    }

    /// What the world brings to the month at `at`, made for the files it is shown with; nothing
    /// when that is nothing. It takes a moment the first time.
    ///
    /// # Errors
    /// As [`Self::nearest`].
    pub fn brought(&self, at: usize) -> Result<Option<Arc<Brought>>, String> {
        let (month, whose) = self.nearest(at)?;
        let now = self.0.hold();
        let mut over = now.over.iter();
        let it = over.find(|o| o.at == at && o.whose == whose && Arc::ptr_eq(&o.month, &month));
        Ok(it.map(|o| Arc::clone(&o.brought)))
    }

    /// What reads the records that `own` borrows from other months up to `update`, from the files
    /// that are here now.
    #[must_use]
    pub fn lender(&self, own: &Brings, update: &str) -> Lender {
        self.0.lender(own, update).0
    }

    /// Where `b` is in the month at `at`, whose own files are here: what the lockfile of a world
    /// says that borrows it. What this world brings of its own isn't looked at.
    ///
    /// # Errors
    /// Files that aren't here or don't open, and as [`dereth_artwork::borrow::pin`].
    pub fn find(&self, at: usize, b: &Borrow) -> Result<Borrowed, String> {
        let shared = &self.0;
        let own = shared.is_own(&shared.hold(), at);
        let month = if own { shared.open(at)? } else { None };
        let month = month.ok_or("its DAT files aren't on this computer")?;
        let laid = shared.laid(at).into_iter();
        let from: Vec<&str> = laid
            .filter(|(_, file, _)| *file == File::Portal)
            .map(|(id, ..)| id)
            .collect();
        let base = month.pair().iterations.portal;
        let mut sets = shared.sets.iter();
        let set = sets
            .find(|(_, portal)| **portal == base)
            .map(|(id, _)| &**id);
        borrowed::find(&shared.places.store, &month, (&from, set), b)
    }

    /// How it is with the files that what the month at `at` borrows from another is read from;
    /// nothing when they are all here, or it borrows nothing. [`Self::get`] gets them too.
    #[must_use]
    pub fn borrowed(&self, at: usize) -> Option<State> {
        self.0.borrowed(&self.0.hold(), at)
    }

    /// Makes the files of these months, the first first, as far as what is on this computer goes.
    /// What was wanted before isn't any more.
    pub fn want(&self, months: &[usize]) {
        self.0.hold().wanted = months.to_vec();
        self.0.start_making();
    }

    /// Whether the month at `at` is one of those that are wanted.
    #[must_use]
    pub fn is_wanted(&self, at: usize) -> bool {
        self.0.hold().wanted.contains(&at)
    }

    /// Gets what the month at `at` lacks, and makes its files. A download that was stopped goes on
    /// from where it was.
    pub fn get(&self, at: usize) {
        // Another program may have got them by now.
        self.0.look_for_captures();
        let mut now = self.0.hold();
        now.failed.remove(&at);
        let mut lacked = self.0.lacks(&now, at);
        lacked.extend(self.0.lacks_borrowed(&now, at));
        lacked.sort_unstable();
        lacked.dedup();
        now.asked.retain(|a| a.at != at);
        now.asked.push(Asked { at, lacked });
        drop(now);
        self.0.start_getting();
        self.0.start_making();
        (self.0.wake)();
    }

    /// Stops getting anything. What was got stays.
    pub fn stop(&self) {
        self.0.hold().asked.clear();
        self.0.cancel.store(true, Ordering::Release);
        (self.0.wake)();
    }

    /// Whether the world is on a land of its own: its months have no files but those, and none
    /// changes them.
    #[must_use]
    pub fn is_own_land(&self) -> bool {
        self.0.own.is_some()
    }

    /// Whether anything can be got.
    #[must_use]
    pub fn can_get(&self) -> bool {
        self.0.places.net.is_some()
    }

    /// How many months were made here, and base pairs found, and files that the world borrows from,
    /// and how often what it brings was given: another number, and the nearest may be another.
    #[must_use]
    pub fn made(&self) -> usize {
        let own = usize::from(self.0.own.as_ref().is_some_and(|o| o.pair().is_some()));
        let now = self.0.hold();
        let lent = now.lends.iter().filter(|s| self.0.spot(&now, s).is_some());
        now.kept.len() + self.0.pairs().len() + own + lent.count() + now.index.version().1
    }

    /// What each month changed in the files, as far as it is known now.
    #[must_use]
    pub fn index(&self) -> Arc<Index> {
        Arc::clone(&self.0.hold().index)
    }

    /// Whether anything is being made or got.
    #[must_use]
    pub fn is_busy(&self) -> bool {
        let now = self.0.hold();
        now.makes || now.gets
    }

    /// Waits until everything that is wanted and asked for is done or can't be, for a program that
    /// has nothing else to do.
    pub fn wait(&self) {
        let mut now = self.0.hold();
        while now.makes || now.gets {
            now = (self.0.rests.wait(now)).unwrap_or_else(PoisonError::into_inner);
        }
    }
}

/// What the files of a month that is made so are kept as: by the digest of what they are made from,
/// and beside it which of its image files weren't at hand, for whoever has them makes others.
fn kept_as(makes: &Result<Makes, String>, images: &HashMap<String, PathBuf>) -> String {
    let Ok(makes) = makes else {
        return String::new();
    };
    let recipe = makes.recipe.iter().flat_map(Recipe::images);
    let without = recipe.filter(|i| !images.contains_key(&i.sha256));
    let without = without.map(|i| format!("-{}", &i.sha256[..8]));
    makes.digest.clone() + &without.collect::<String>()
}

/// The names of what is in the folder `dir`.
fn names(dir: &Path) -> Vec<String> {
    let all = std::fs::read_dir(dir).into_iter().flatten().flatten();
    all.filter_map(|e| e.file_name().into_string().ok())
        .collect()
}

/// The file that says what each month of a world changed in the data files, beside the world's own.
const INDEX: &str = "restore.index";

impl Places {
    /// For the world whose file is `world`, with the data files and captures there are in
    /// `folders`, or beside one of them, as the launcher's library has them: each set of files in
    /// a folder of its own, and the captures in one called `captures`; the folder that has them may
    /// be named itself. What is made is kept in `cache`, a program's own folder, and what is learned of the world in
    /// `kept`, that world's own. What a person asks for is got over HTTPS.
    #[must_use]
    pub fn new(world: &Path, folders: &[PathBuf], cache: &Path, kept: &Path) -> Self {
        // A folder that has no set of files itself may be the one that has them all.
        let is_set = |f: &&PathBuf| holds_modern_dats(f) || holds_classic_dats(f);
        let inside = folders.iter().filter(|f| !is_set(f)).map(PathBuf::as_path);
        let beside = folders.iter().filter_map(|f| f.parent());
        let mut libraries: Vec<PathBuf> = beside.chain(inside).map(Path::to_owned).collect();
        libraries.sort_unstable();
        libraries.dedup();
        let captures = libraries.iter().map(|l| l.join("captures"));
        let base = own::base(world);
        Self {
            store: cache.join("lyceum-dats"),
            pairs: folders.to_vec(),
            captures: folders.iter().cloned().chain(captures).collect(),
            libraries,
            index: Some(world.with_file_name(INDEX)),
            learned: Some(kept.join(INDEX)),
            net: Some(Arc::new(Https::default())),
            catalogue: None,
            land: base.as_deref().and_then(own::asks),
            base: base.unwrap_or_else(|| world.to_owned()),
        }
    }

    /// The same for the months of the world whose file is `world`, which something is borrowed from.
    #[must_use]
    pub fn of(&self, world: &Path) -> Self {
        Self {
            base: world.to_owned(),
            index: Some(world.with_file_name(INDEX)),
            learned: None,
            land: None,
            ..self.clone()
        }
    }

    /// The folder what is got is unpacked in, each capture in a folder of its own, until it is
    /// read.
    fn got(&self) -> PathBuf {
        self.store.join("got")
    }

    fn place(&self, id: &str) -> Place {
        Place {
            set: self.got().join(id),
            archives: self.store.join("downloads"),
        }
    }
}

impl Shared {
    fn hold(&self) -> MutexGuard<'_, Now> {
        self.now.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn closes(&self) -> bool {
        self.closing.load(Ordering::Acquire)
    }

    fn pairs(&self) -> Vec<Arc<Pair>> {
        let pairs = self.pairs.read().unwrap_or_else(PoisonError::into_inner);
        pairs.clone()
    }

    /// The pair the month at `at` is made over, when it is here.
    fn pair_of(&self, at: usize) -> Option<Arc<Pair>> {
        let makes = self.makes.get(at)?.as_ref().ok()?;
        if let Some(own) = &self.own {
            return own.pair();
        }
        let pairs = self.pairs.read().unwrap_or_else(PoisonError::into_inner);
        let one = pairs.iter().find(|p| p.iterations.serves(makes.pair));
        one.cloned()
    }

    /// Looks for the base pairs: whether there are more than were known. Those that were known
    /// keep their places.
    fn look(&self) -> bool {
        let Places {
            pairs, libraries, ..
        } = &self.places;
        let named = pairs.iter().flat_map(|f| data_folders(f, DEPTH));
        let inside = libraries.iter().flat_map(|l| data_folders(l, 1));
        let folders: Vec<PathBuf> = named.chain(inside).collect();
        let found: Vec<Pair> = folders.iter().flat_map(|p| Pair::all_in(p)).collect();
        let mut pairs = self.pairs.write().unwrap_or_else(PoisonError::into_inner);
        let before = pairs.len();
        for pair in found {
            if pairs.iter().all(|p| p.iterations != pair.iterations) {
                pairs.push(Arc::new(pair));
            }
        }
        let more = pairs.len() > before;
        let own = |own: &Own| own.look(&folders, &pairs);
        self.own.as_ref().is_some_and(own) || more
    }

    /// Looks for captures that have come since, as when a month was played that needs them:
    /// whether there are any.
    fn look_for_captures(&self) -> bool {
        let mut found = Vec::new();
        for folder in &self.places.captures {
            for id in names(folder) {
                let source = self.captures.get(&id);
                let held = source.and_then(|s| capture_file(folder, s));
                found.extend(held.map(|file| (id, file)));
            }
        }
        let mut now = self.hold();
        let before = now.hand.len() + now.read.len() + now.kept.len();
        // Another that reads them for other months keeps them in the same place.
        now.look_in(&self.places.store);
        for (id, file) in found {
            if !now.broken.contains(&file) {
                now.hand.entry(id).or_insert(file);
            }
        }
        now.hand.len() + now.read.len() + now.kept.len() > before
    }

    fn look_again(self: &Arc<Self>) {
        let pairs = self.look();
        if self.look_for_captures() || pairs {
            self.start_making();
            (self.wake)();
        }
    }

    /// Whether files that a month is made of aren't here.
    fn waits(&self) -> bool {
        let mut can = (0..self.makes.len()).filter(|at| self.makes[*at].is_ok());
        let now = self.hold();
        can.any(|at| self.pair_of(at).is_none() || !self.lacks(&now, at).is_empty())
            || now.lends.iter().any(|s| self.spot(&now, s).is_none())
    }

    /// Looks for more every few seconds, as long as a month waits for them.
    fn keep_looking(self: &Arc<Self>) {
        let of: Weak<Self> = Arc::downgrade(self);
        if !self.waits() {
            return;
        }
        let thread = std::thread::Builder::new().name("lyceum files".to_owned());
        // Without a thread to be had they are found the next time.
        let _ = thread.spawn(move || loop {
            std::thread::sleep(LOOKS);
            let Some(shared) = of.upgrade().filter(|s| !s.closes() && s.waits()) else {
                break;
            };
            shared.look_again();
        });
    }

    /// The last month before the one at `at` whose files can be made: what that one changed is told
    /// against it.
    fn before(&self, at: usize) -> Option<usize> {
        self.makes[..at].iter().rposition(Result::is_ok)
    }

    /// Whether the month's own files are here.
    fn is_own(&self, now: &Now, at: usize) -> bool {
        let Some(Ok(makes)) = self.makes.get(at) else {
            return false;
        };
        let made = makes.recipe.is_none() || now.kept.contains(&self.names[at]);
        made && self.pair_of(at).is_some()
    }

    /// Which file each capture of the month at `at` is laid over, by that file's iteration.
    fn laid(&self, at: usize) -> Vec<(&str, File, u32)> {
        let Some(Ok(makes)) = self.makes.get(at) else {
            return Vec::new();
        };
        let files = makes.recipe.iter().flat_map(|r| &r.files);
        let mut out: Vec<(&str, File, u32)> = files
            .filter_map(|(name, recipe)| Some((File::named(name)?, recipe)))
            .flat_map(|(file, recipe)| {
                let ids = recipe.steps.iter().flat_map(|s| s.captures());
                ids.map(move |id| (id, file, recipe.base))
            })
            .collect();
        out.sort_unstable();
        out.dedup();
        out
    }

    /// The captures the month at `at` needs that aren't here in any form.
    fn lacks(&self, now: &Now, at: usize) -> Vec<String> {
        let laid = self.laid(at).into_iter();
        laid.filter(|(id, _, base)| {
            !now.read.contains(&((*id).to_owned(), *base)) && !now.hand.contains_key(*id)
        })
        .map(|(id, ..)| id.to_owned())
        .collect()
    }

    /// Where the file `source` of another month is on this computer.
    fn spot(&self, now: &Now, source: &Source) -> Option<Spot> {
        let pairs = self.pairs();
        let over = |base: u32| pairs.iter().find(|p| p.iterations.portal == base).cloned();
        match source {
            Source::Set(id) => over(*self.sets.get(id)?).map(Spot::Pair),
            Source::Capture(id) => {
                let bases = now.read.iter().filter(|r| r.0 == *id);
                let kept = bases.filter_map(|r| over(r.1)).next();
                // A file that was got is gone once it is kept.
                let file = || now.hand.get(id).cloned().map(Spot::File);
                kept.map(Spot::Kept).or_else(file)
            }
        }
    }

    /// The files that what the month at `at` borrows is read from, and where those are.
    fn lent(&self, now: &Now, at: usize) -> Vec<(Source, Option<Spot>)> {
        let Some(update) = now
            .brings
            .updates()
            .nth(at)
            .filter(|_| !now.lends.is_empty())
        else {
            return Vec::new();
        };
        let all = borrowed::sources(&now.brings, update).into_iter();
        all.map(|s| (s.clone(), self.spot(now, &s))).collect()
    }

    /// What reads what `own` borrows up to `update`, and the files of it that aren't here.
    fn lender(&self, own: &Brings, update: &str) -> (Lender, BTreeSet<Source>) {
        let now = self.hold();
        let (mut here, mut gone) = (BTreeMap::new(), BTreeSet::new());
        for source in borrowed::sources(own, update) {
            match self.spot(&now, &source) {
                Some(spot) => drop(here.insert(source, spot)),
                None => drop(gone.insert(source)),
            }
        }
        (Lender::new(self.places.store.clone(), here), gone)
    }

    /// The captures among them that aren't here and can be got.
    fn lacks_borrowed(&self, now: &Now, at: usize) -> Vec<String> {
        let gone = self
            .lent(now, at)
            .into_iter()
            .filter(|(_, spot)| spot.is_none());
        let ids = gone.filter_map(|(source, _)| match source {
            Source::Capture(id) => Some(id),
            Source::Set(_) => None,
        });
        ids.filter(|id| self.captures.contains_key(id)).collect()
    }

    /// The records the month at `at`, whose own files are `month`, borrows from others.
    fn lent_records(&self, at: usize, month: &Arc<Month>) -> Lent {
        let brings = Arc::clone(&self.hold().brings);
        let Some(update) = brings.updates().nth(at) else {
            return Lent::default();
        };
        if brings.borrows(update).next().is_none() {
            return Lent::default();
        }
        let (_, brought) = self.over(at, Whose::Own, Arc::clone(month));
        Lent {
            to: self.places.base.clone(),
            records: brought.of_these(&brings.borrowed_ids(update)),
        }
    }

    fn borrowed(&self, now: &Now, at: usize) -> Option<State> {
        let mut gone = self.lent(now, at);
        gone.retain(|(_, spot)| spot.is_none());
        let first = gone.first()?;
        if let Some(why) = now.failed.get(&at) {
            return Some(State::Failed(why.clone()));
        }
        let lacks = self.lacks_borrowed(now, at);
        if lacks.len() < gone.len() {
            let other = gone
                .iter()
                .find(|(s, _)| !lacks.iter().any(|l| l == s.id()));
            let id = other.unwrap_or(first).0.id();
            return Some(State::Never(format!("{id} isn't on this computer")));
        }
        Some(self.getting(now, at, &lacks))
    }

    /// How it is with the captures `lacks`, which the month at `at` lacks: they have to be got, or
    /// are being got.
    fn getting(&self, now: &Now, at: usize, lacks: &[String]) -> State {
        let size = |id: &str| {
            self.captures
                .get(id)
                .map_or(0, CaptureSource::download_bytes)
        };
        let part = |id: &str| match &now.getting {
            Some((it, done)) if it == id => *done,
            _ => now.parts.get(id).copied().unwrap_or(0).min(size(id)),
        };
        if let Some(asked) = now.asked.iter().find(|a| a.at == at) {
            let got = |id: &String| {
                if lacks.contains(id) {
                    part(id)
                } else {
                    size(id)
                }
            };
            return State::Getting {
                done: asked.lacked.iter().map(got).sum(),
                of: asked.lacked.iter().map(|id| size(id)).sum(),
            };
        }
        let bytes = lacks.iter().map(|id| size(id) - part(id)).sum();
        State::Needs { bytes }
    }

    fn state(&self, now: &Now, at: usize) -> State {
        let makes = match self.makes.get(at) {
            None => return State::Never("this month doesn't exist".to_owned()),
            Some(Err(why)) => return State::Never(why.clone()),
            Some(Ok(makes)) => makes,
        };
        if self.own.as_ref().is_some_and(Own::lacks_land) {
            return State::NoLand;
        }
        if self.pair_of(at).is_none() {
            let PairIterations {
                portal,
                cell,
                local,
            } = makes.pair;
            return State::NoPair {
                portal,
                cell,
                local,
            };
        }
        if self.is_own(now, at) {
            return State::Own;
        }
        if let Some(why) = now.failed.get(&at) {
            return State::Failed(why.clone());
        }
        let lacks = self.lacks(now, at);
        if let Some(id) = lacks.iter().find(|id| !self.captures.contains_key(*id)) {
            return State::Never(format!("there's no known download for {id}"));
        }
        if !lacks.is_empty() {
            return self.getting(now, at, &lacks);
        }
        let laid = self.laid(at);
        let read =
            |(id, _, base): &&(&str, File, u32)| now.read.contains(&((*id).to_owned(), *base));
        State::Making {
            done: laid.iter().filter(read).count(),
            of: laid.len() + 1,
        }
    }

    /// The month at `at`, whose own files are here; nothing when they turn out not to be.
    fn open(&self, at: usize) -> Result<Option<Arc<Month>>, String> {
        let known = |now: &mut Now| {
            let i = now.open.iter().position(|o| o.0 == at)?;
            let it = now.open.remove(i)?;
            now.open.push_front(it.clone());
            Some(it.1)
        };
        if let Some(month) = known(&mut self.hold()) {
            return Ok(Some(month));
        }
        let (Some(Ok(makes)), Some(pair)) = (self.makes.get(at), self.pair_of(at)) else {
            return Ok(None);
        };
        let month = if makes.recipe.is_none() {
            Some(Month::of_pair(&pair)?)
        } else {
            Month::kept(&self.places.store, &self.names[at], &pair)?
        };
        let mut now = self.hold();
        let Some(month) = month.map(Arc::new) else {
            // It was damaged, and is made again.
            now.kept.remove(&self.names[at]);
            let kept = self.places.store.join(crate::store::MONTHS);
            let _ = std::fs::remove_file(kept.join(&self.names[at]));
            return Ok(None);
        };
        // Whoever was first is shared, so that two who ask see one month.
        if let Some(first) = known(&mut now) {
            return Ok(Some(first));
        }
        now.open.push_front((at, Arc::clone(&month)));
        now.open.truncate(OPEN);
        Ok(Some(month))
    }

    /// `month`, whose files are those of `whose`, with what the world brings to the month at `at`
    /// over them; `month` itself when that is nothing. The same again while nothing changes.
    fn over(&self, at: usize, whose: Whose, month: Arc<Month>) -> (Arc<Month>, Arc<Brought>) {
        let brings = Arc::clone(&self.hold().brings);
        let update = brings.updates().nth(at).filter(|u| !brings.is_empty(u));
        let Some(update) = update else {
            return (month, Arc::default());
        };
        let known = |now: &mut Now| {
            // What it was made without may have come since.
            let gone = |now: &Now, o: &Over| {
                let mut lacks = o.brought.lacks.iter();
                lacks.all(|s| self.spot(now, s).is_none())
            };
            let stays: Vec<bool> = now.over.iter().map(|o| gone(now, o)).collect();
            let mut stays = stays.into_iter();
            now.over.retain(|_| stays.next().unwrap_or(true));
            let same =
                |o: &Over| o.at == at && o.whose == whose && Arc::ptr_eq(&o.pair, month.pair());
            let i = now.over.iter().position(same)?;
            let it = now.over.remove(i)?;
            now.over.push_front(it.clone());
            Some((it.month, it.brought))
        };
        if let Some(it) = known(&mut self.hold()) {
            return it;
        }
        let (lender, gone) = self.lender(&brings, update);
        let brought = Arc::new(Brought::of(&brings, update, &month, (&lender, gone)));
        let made = Arc::new(month.with(Arc::clone(&brought)));
        let digest = brings.digest(update).unwrap_or_default();
        let mut now = self.hold();
        // Something else may be brought by now: this is for whoever asked, and no one after.
        if Arc::ptr_eq(&now.brings, &brings) {
            if let Some(first) = known(&mut now) {
                return first;
            }
            now.over.push_front(Over {
                at,
                whose,
                pair: Arc::clone(month.pair()),
                digest,
                month: Arc::clone(&made),
                brought: Arc::clone(&brought),
            });
            now.over.truncate(OPEN);
        }
        (made, brought)
    }

    /// What there is to do on this computer: the months that are wanted before those that were
    /// asked for, and then what is to be learned from the months there are.
    fn job(&self, now: &Now) -> Option<Job> {
        let asked = now.asked.iter().map(|a| a.at);
        for at in now.wanted.iter().copied().chain(asked) {
            let State::Making { done, of } = self.state(now, at) else {
                continue;
            };
            if done + 1 == of {
                return Some(Job::Make(at));
            }
            let unread =
                |(id, _, base): &(&str, File, u32)| !now.read.contains(&((*id).to_owned(), *base));
            if let Some((id, file, _)) = self.laid(at).into_iter().find(unread) {
                return Some(Job::Read(
                    id.to_owned(),
                    now.hand.get(id)?.clone(),
                    file,
                    at,
                ));
            }
        }
        let learns = |at: &usize| {
            let here = |at: usize| self.is_own(now, at);
            now.index.month(*at).is_none()
                && !now.dumb.contains(at)
                && here(*at)
                && self.before(*at).is_none_or(here)
        };
        (0..self.makes.len()).find(learns).map(Job::Learn)
    }

    /// Makes the files of the month at `at` before any other, of what is here, and waits for them.
    fn make_now(self: &Arc<Self>, at: usize) -> Result<(), State> {
        {
            let mut now = self.hold();
            if !now.wanted.contains(&at) {
                now.wanted.insert(0, at);
            }
        }
        self.start_making();
        let mut now = self.hold();
        loop {
            match self.state(&now, at) {
                State::Own => return Ok(()),
                State::Making { .. } if now.makes => {
                    now = (self.rests.wait(now)).unwrap_or_else(PoisonError::into_inner);
                }
                State::Making { .. } => {
                    return Err(State::Failed("it wasn't made".to_owned()));
                }
                other => return Err(other),
            }
        }
    }

    fn start_making(self: &Arc<Self>) {
        let mut now = self.hold();
        if now.makes || self.job(&now).is_none() {
            return;
        }
        let shared = Arc::clone(self);
        let thread = std::thread::Builder::new().name("lyceum months".to_owned());
        now.makes = thread.spawn(move || shared.work()).is_ok();
    }

    /// Does what there is to do, one thing after another.
    fn work(self: Arc<Self>) {
        let cores = std::thread::available_parallelism().map_or(1, usize::from);
        // Half of them, for whoever works in the window meanwhile.
        let pool = rayon::ThreadPoolBuilder::new()
            .num_threads((cores / 2).max(1))
            .thread_name(|i| format!("lyceum months {i}"))
            .build();
        let mut known = HashMap::new();
        loop {
            let job = {
                let mut now = self.hold();
                let job = self.job(&now).filter(|_| !self.closes());
                let Some(job) = job else {
                    now.makes = false;
                    self.rests.notify_all();
                    break;
                };
                job
            };
            let mut done = || self.do_it(&job, &mut known);
            let done = match &pool {
                Ok(pool) => pool
                    .install(|| std::panic::catch_unwind(std::panic::AssertUnwindSafe(&mut done))),
                Err(_) => std::panic::catch_unwind(std::panic::AssertUnwindSafe(&mut done)),
            };
            let done = done.unwrap_or_else(|_| Err("unexpected error".to_owned().into()));
            if let Err(why) = &done {
                if !self.closes() {
                    self.fails(&job, why);
                    self.start_getting();
                }
            }
            // Whoever waits for one month waits for no more than that.
            self.rests.notify_all();
            (self.wake)();
        }
        (self.wake)();
    }

    /// What becomes of a job that didn't work out.
    fn fails(&self, job: &Job, why: &Fault) {
        let mut now = self.hold();
        match (job, why) {
            (Job::Read(_, _, _, at) | Job::Make(at), Fault::Here(why)) => {
                now.failed
                    .insert(*at, disk::plainly(why, &self.places.store));
                now.asked.retain(|a| a.at != *at);
            }
            (Job::Read(id, path, _, at), Fault::File(why)) => {
                now.hand.remove(id);
                now.broken.insert(path.clone());
                if path.starts_with(self.places.got()) {
                    let _ = std::fs::remove_dir_all(self.places.got().join(id));
                }
                // One that was got and still is no good is for the person to know of. Any other is
                // to be got like those that never were here.
                if now.asked.iter().any(|a| a.lacked.contains(id)) {
                    now.failed.insert(*at, format!("{id}: {why}"));
                    now.asked.retain(|a| !a.lacked.contains(id));
                }
                for asked in &mut now.asked {
                    if self.laid(asked.at).iter().any(|l| l.0 == id) {
                        asked.lacked.push(id.clone());
                    }
                }
            }
            (Job::Make(at), Fault::File(why)) => {
                now.failed.insert(*at, why.clone());
            }
            (Job::Learn(at), _) => {
                now.dumb.insert(*at);
            }
        }
    }

    fn do_it(&self, job: &Job, known: &mut HashMap<(usize, File), Known>) -> Result<(), Fault> {
        let words = |e: std::io::Error| e.to_string();
        let stops = || self.closes();
        let store = &self.places.store;
        let pair = |at: usize| {
            let of = self
                .pair_of(at)
                .ok_or("the base DAT files aren't on this computer")?;
            let place = self.pairs().iter().position(|p| Arc::ptr_eq(p, &of));
            Ok::<_, String>((of, place.unwrap_or(0)))
        };
        let mut hashes = |at: usize, file: File| -> Result<(), String> {
            let (pair, n) = pair(at)?;
            if let std::collections::hash_map::Entry::Vacant(e) = known.entry((n, file)) {
                e.insert(Known::new(pair.file(file)?, &self.places.store)?);
            }
            Ok(())
        };
        match job {
            Job::Read(id, path, file, at) => {
                let source = self.captures.get(id);
                let named = source.and_then(|s| s.archives.first()?.files.first());
                let named = named.ok_or("it isn't in the list of captures")?;
                if !capture::is_the_one(path, named, &stops).map_err(Fault::File)? {
                    let why = "the downloaded file isn't the expected one";
                    return Err(Fault::File(why.to_owned()));
                }
                // It is the file it should be: what goes wrong from here on would with any other.
                if capture::which(path)? != *file {
                    return Err(format!("it isn't a {} file", file.name()).into());
                }
                hashes(*at, *file)?;
                let (pair, n) = pair(*at)?;
                let base = match file {
                    File::Portal => pair.iterations.portal,
                    File::Cell => pair.iterations.cell,
                    File::Local => pair.iterations.local.unwrap_or(0),
                };
                let mut kept = Writer::open(store, &stops).map_err(words)?;
                let had = Had::read(path, &known[&(n, *file)], *file, &mut kept, &stops)?;
                had.keep(store, id, base).map_err(words)?;
                let mut now = self.hold();
                now.read.insert((id.clone(), base));
                if path.starts_with(self.places.got()) {
                    // It was got to be read, and is a hundred times what was kept of it.
                    now.hand.remove(id);
                    drop(now);
                    let _ = std::fs::remove_dir_all(self.places.got().join(id));
                }
            }
            Job::Make(at) => {
                let Some(Ok(makes)) = self.makes.get(*at) else {
                    return Err("this month doesn't exist".to_owned().into());
                };
                let recipe = makes.recipe.as_ref().ok_or(
                    "there are no instructions for building \
                                                          it",
                )?;
                for file in recipe.files.keys().filter_map(|name| File::named(name)) {
                    hashes(*at, file)?;
                }
                let (_, n) = pair(*at)?;
                let mut kept = Writer::open(store, &stops).map_err(words)?;
                let records = kept.records().map_err(words)?;
                let mut had = HashMap::new();
                for (id, _, base) in self.laid(*at) {
                    let Some(one) = Had::kept(store, id, base, &records) else {
                        // It was damaged, and is read or got again.
                        let _ = std::fs::remove_file(Had::path(store, id, base));
                        self.hold().read.remove(&(id.to_owned(), base));
                        return Ok(());
                    };
                    had.insert(id.to_owned(), one);
                }
                drop(records);
                let (name, pair) = (&self.names[*at], |file| known.get(&(n, file)));
                month::make(name, recipe, pair, had, &self.images, &mut kept, store)?;
                self.hold().kept.insert(name.clone());
            }
            Job::Learn(at) => {
                let open = |at| {
                    self.open(at)?
                        .ok_or_else(|| "its files are missing".to_owned())
                };
                let before = self.before(*at).map(open).transpose()?;
                let did = Changes::between(before.as_deref(), &*open(*at)?);
                let mut now = self.hold();
                let mut index = Index::clone(&now.index);
                index.learn(*at, did);
                now.index = Arc::new(index);
                let index = Arc::clone(&now.index);
                drop(now);
                if let Some(path) = &self.places.learned {
                    index.save(path).map_err(words)?;
                }
            }
        }
        Ok(())
    }

    fn start_getting(self: &Arc<Self>) {
        let mut now = self.hold();
        if now.gets || self.next(&now).is_none() {
            return;
        }
        let shared = Arc::clone(self);
        let thread = std::thread::Builder::new().name("lyceum captures".to_owned());
        now.gets = thread.spawn(move || shared.fetch()).is_ok();
    }

    /// The next capture that somebody asked for and that isn't here.
    fn next(&self, now: &Now) -> Option<CaptureSource> {
        let of = |at: usize| [self.lacks(now, at), self.lacks_borrowed(now, at)].concat();
        let ids = now.asked.iter().flat_map(|a| of(a.at));
        ids.filter_map(|id| self.captures.get(&id)).next().cloned()
    }

    /// Gets what was asked for, one capture after another.
    fn fetch(self: Arc<Self>) {
        loop {
            let next = {
                let mut now = self.hold();
                let next = self.next(&now).filter(|_| !self.closes());
                now.getting = next.as_ref().map(|n| (n.id.clone(), 0));
                let Some(next) = next else {
                    now.gets = false;
                    self.rests.notify_all();
                    break;
                };
                self.cancel.store(self.closes(), Ordering::Release);
                next
            };
            let end = self.fetch_one(&next);
            let mut now = self.hold();
            now.getting = None;
            let names = next.archive_names();
            let part = self.places.place(&next.id).kept(&names).iter().sum::<u64>();
            now.parts.remove(&next.id);
            if part > 0 {
                now.parts.insert(next.id.clone(), part);
            }
            match end {
                End::Done(_) => {
                    let file = capture_file(&self.places.got(), &next);
                    now.hand.extend(file.map(|file| (next.id.clone(), file)));
                }
                End::Failed(why) => {
                    let lack = now.asked.iter().filter(|a| a.lacked.contains(&next.id));
                    let lack: Vec<usize> = lack.map(|a| a.at).collect();
                    now.failed.extend(lack.iter().map(|at| (*at, why.clone())));
                    now.asked.retain(|a| !lack.contains(&a.at));
                }
                End::Cancelled => {}
            }
            drop(now);
            self.start_making();
            (self.wake)();
        }
        (self.wake)();
    }

    fn fetch_one(&self, source: &CaptureSource) -> End {
        let Some(net) = &self.places.net else {
            return End::Failed("downloads aren't available".to_owned());
        };
        let place = self.places.place(&source.id);
        let size = source.download_bytes().max(1);
        let report = |p: dereth_datfetch::Progress| {
            let done = match p.stage {
                Stage::Asking => return,
                Stage::Downloading => p.done.min(size),
                _ => size,
            };
            let mut now = self.hold();
            let Some(getting) = now.getting.as_mut() else {
                return;
            };
            let step = |done: u64| done * STEPS / size;
            let news = step(getting.1) != step(done);
            getting.1 = done;
            drop(now);
            if news {
                (self.wake)();
            }
        };
        let run = Run {
            place: &place,
            net: &**net,
            cancel: &self.cancel,
            report: &report,
            without: &|_| {},
            // Whether it is the file it should be is asked of every capture before it is read.
            check: &|_| Ok(()),
        };
        run.get(Fetch::capture(
            source.clone(),
            &place.kept(&source.archive_names()),
        ))
    }
}
