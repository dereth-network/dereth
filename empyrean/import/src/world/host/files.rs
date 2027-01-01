//! What a month is built from: its base pair, its captures and its world databases, each found on
//! this computer or fetched. Everything is looked for before anything is fetched or built, so what
//! is missing is said all at once ([`look`]).
//!
//! | what | looked for in, in order | fetched from |
//! |---|---|---|
//! | the base pair | the `--dats` folders, the launcher's Library, what was fetched before | the archive, as the launcher's Library downloads a set |
//! | a land of the world's own | as the base pair | nowhere: the launcher's Library builds it |
//! | a capture | the `--captures` folders, the launcher's captures, what was fetched before | the archive, as the launcher downloads a capture |
//! | an image file | as a capture | its own address, once; a month is hosted without one that can't be got |
//! | a world database | the `--dumps` folder, or the per-user cache | its release, as `empyrean-import fetch` does |
//!
//! A folder of data files is the one named or up to [`DEPTH`] below it, by the same rule as the world
//! builder's ([`data_folders`], [`pairs_in`]).
//!
//! What is fetched here is kept beside the world databases in the per-user cache, or in the `--keep`
//! folder, laid out as the launcher's Library is. The launcher names its Library, and nobody else
//! writes there.

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::io::Read as _;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Duration;

use dereth_dat::{pairs_in, ClassicDat, ModernDat};
use dereth_datfetch::files::{
    capture_file, data_folders, image, image_held, land_folders, Answer, End, Net, Place, Run,
    CAPTURES, DEPTH,
};
use dereth_datfetch::{CaptureSource, Catalogue, Fetch, Progress, SetSource, Stage};
use dereth_pack::land::{BuiltLand, WorldLand};
use dereth_primitives::ContainerEra;
use empyrean_common::world_release;
use empyrean_world_db::checkpoint::{Pin, DUMPS_VAR};

use super::months::{Month, Pair};
use crate::fetch;
use crate::steps::Steps;

/// Where a month's files are looked for, and where what is fetched is kept.
#[derive(Debug, Clone, Default)]
pub(super) struct Places {
    /// Folders the person named as holding the base pair (`--dats`).
    pub(super) dats: Vec<PathBuf>,
    /// Folders the person named as holding captures (`--captures`), each capture in one of its id.
    pub(super) captures: Vec<PathBuf>,
    /// The folder the person named as holding the world databases (`--dumps`, else
    /// [`DUMPS_VAR`]).
    pub(super) dumps: Option<PathBuf>,
    /// The data sets the launcher's Library knows.
    pub(super) sets: Vec<PathBuf>,
    /// The launcher's library folder, when there is a launcher.
    pub(super) library: Option<PathBuf>,
    /// Where what is fetched is kept, laid out as the launcher's library folder.
    pub(super) fetched: PathBuf,
    /// Fetch nothing: what isn't here is missing.
    pub(super) offline: bool,
}

impl Places {
    /// What this computer has of its own, its environment read through `var`: the launcher's
    /// Library, as its state file tells it, and the per-user cache.
    pub(super) fn here(var: &dyn Fn(&str) -> Option<OsString>) -> Result<Self, String> {
        let cache = world_release::cache_dir_for(world_release::Host::current(), var)
            .and_then(|d| d.parent().map(Path::to_path_buf))
            .ok_or("This account has no folder to keep downloaded files in.")?;
        let mut places = Self {
            fetched: cache.join("data-files"),
            dumps: var(DUMPS_VAR).map(PathBuf::from),
            ..Self::default()
        };
        if let Some((settings, data)) = launcher_folders(var) {
            let state = std::fs::read_to_string(settings.join("launcher-state.json"))
                .ok()
                .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
                .unwrap_or_default();
            let path = |v: &serde_json::Value| v.as_str().map(PathBuf::from);
            places.sets = state["dat_sets"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|s| path(&s["path"]))
                .collect();
            places.library = Some(
                path(&state["settings"]["library_dir"]).unwrap_or_else(|| data.join("library")),
            );
        }
        Ok(places)
    }

    /// The folders captures are looked for in.
    fn captures(&self) -> Vec<PathBuf> {
        let kept = [self.library.as_ref(), Some(&self.fetched)];
        self.captures
            .iter()
            .cloned()
            .chain(kept.into_iter().flatten().map(|l| l.join(CAPTURES)))
            .collect()
    }

    /// The folder on this computer holding the pair `pair` whole, the named folders first.
    pub(super) fn pair(&self, pair: Pair) -> Option<PathBuf> {
        let mut all = self.data().flatten();
        all.find(|dir| pair_files(dir, pair).is_some())
    }

    /// The folder on this computer holding a land the world that asks for `land` can be served on.
    fn land(&self, land: &WorldLand) -> Option<PathBuf> {
        let built = |dir: &Path| BuiltLand::read(dir).ok().flatten();
        let all = self.data();
        let mut all = all.flat_map(|f| land_folders(&f).collect::<Vec<_>>());
        all.find(|dir| built(dir).is_some_and(|b| b.serves(land)))
    }

    /// The folders of data files there may be, the named ones first: those of each place at once.
    fn data(&self) -> impl Iterator<Item = Vec<PathBuf>> + '_ {
        let kept = [self.library.as_ref(), Some(&self.fetched)];
        let all = self.dats.iter().chain(&self.sets);
        all.chain(kept.into_iter().flatten())
            .map(|d| data_folders(d, DEPTH))
    }
}

/// The launcher's settings and data folders, as it lays them out on each system.
fn launcher_folders(var: &dyn Fn(&str) -> Option<OsString>) -> Option<(PathBuf, PathBuf)> {
    let var = |name: &str| var(name).filter(|v| !v.is_empty()).map(PathBuf::from);
    if let Some(one) = var("DERETH_STATE_DIR") {
        return Some((one.clone(), one));
    }
    if cfg!(windows) {
        let own = |d: PathBuf| d.join("Dereth").join("launcher");
        return Some((own(var("APPDATA")?), own(var("LOCALAPPDATA")?)));
    }
    let home = var("HOME")?;
    if cfg!(target_os = "macos") {
        let one = home.join("Library/Application Support/Dereth/launcher");
        return Some((one.clone(), one));
    }
    let xdg = |name: &str, default: &str| {
        var(name)
            .filter(|p| p.is_absolute())
            .unwrap_or_else(|| home.join(default))
            .join("dereth/launcher")
    };
    Some((
        xdg("XDG_CONFIG_HOME", ".config"),
        xdg("XDG_DATA_HOME", ".local/share"),
    ))
}

/// The portal and the cell file of `pair` in the folder `dir`, which may hold another pair beside
/// it under the other names.
pub(super) fn pair_files(dir: &Path, pair: Pair) -> Option<[PathBuf; 2]> {
    let (era, _) = pairs_in(dir).into_iter().find(|(_, i)| i.serves(pair))?;
    Some(match era {
        ContainerEra::Classic => [ClassicDat::Portal, ClassicDat::Cell].map(|f| f.in_dir(dir)),
        ContainerEra::Modern => [ModernDat::Portal, ModernDat::Cell].map(|f| f.in_dir(dir)),
    })
}

/// The pair in the folder `dir` a server of the era `era`'s files opens; `None` where there is none.
pub(super) fn pair_in(dir: &Path, era: ContainerEra) -> Option<Pair> {
    let mut pairs = pairs_in(dir).into_iter();
    pairs.find(|(of, _)| *of == era).map(|(_, pair)| pair)
}

/// Something a month needs: where it is on this computer, or where it is got from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Need<T> {
    Here(PathBuf),
    Get(T),
}

/// What a month needs, each found or known where to get.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Needs {
    pub(super) pair: Need<SetSource>,
    /// The folder of the land of its world's own, for a month on one.
    pub(super) land: Option<PathBuf>,
    /// The whole sets of data files that hold what the world borrows, by their ids.
    pub(super) sets: BTreeMap<String, Need<SetSource>>,
    pub(super) captures: BTreeMap<String, Need<CaptureSource>>,
    /// Each image file, by its SHA-256, or its address.
    pub(super) images: BTreeMap<String, Need<String>>,
    /// The world databases to get; those here are found again as the world is read.
    pub(super) dumps: Vec<Pin>,
}

/// The files a month is built from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Files {
    /// The folder holding the base pair.
    pub(super) pair: PathBuf,
    /// The folder of the land of its world's own, for a month on one.
    pub(super) land: Option<PathBuf>,
    /// The portal files of the whole sets that hold what the world borrows.
    pub(super) sets: Vec<PathBuf>,
    /// Each capture's file, by its id, and each image's, by its SHA-256.
    pub(super) captures: BTreeMap<String, PathBuf>,
}

/// `n` bytes, for a person.
fn size(n: u64) -> String {
    format!("{} MB", n.div_ceil(1_000_000))
}

/// What a month needs and can't have.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Lacks {
    /// A sentence for each.
    pub(super) said: Vec<String>,
    /// The bytes to download, when it lacks only what nobody allowed to be downloaded.
    pub(super) bytes: Option<u64>,
}

/// What `month` needs, found in `places` or offered by the archive's list `catalogue`.
///
/// # Errors
/// What is neither.
pub(super) fn look(month: &Month, places: &Places, catalogue: &Catalogue) -> Result<Needs, Lacks> {
    let mut missing = Vec::new();
    let mut offered = Vec::new();
    for dir in places
        .dats
        .iter()
        .chain(&places.captures)
        .chain(&places.dumps)
    {
        if !dir.is_dir() {
            missing.push(format!("There is no folder {}.", dir.display()));
        }
    }
    let pair = pair(month, places, catalogue).map_err(|(why, bytes)| {
        missing.push(why);
        offered.extend(bytes);
    });
    let land = month.land.as_ref().and_then(|land| {
        let here = places.land(land);
        if here.is_none() {
            missing.push(format!(
                "The land of {} is not on this computer. Build it in the launcher's Library.",
                month.of
            ));
        }
        here
    });
    let mut sets = BTreeMap::new();
    for id in &month.sets {
        // The pair the month is built over is had already.
        let had = |p: &Pair| month.pair.is_some_and(|own| p.serves(own));
        let pair = catalogue.set(id).and_then(pair_of);
        let pair = pair.filter(|p| !had(p));
        let Some(pair) = pair else { continue };
        let what = "holds something its world borrows";
        match pair_at((&month.id, what), pair, places, catalogue) {
            Ok(need) => drop(sets.insert(id.clone(), need)),
            Err((why, bytes)) => {
                missing.push(why);
                offered.extend(bytes);
            }
        }
    }
    let mut captures = BTreeMap::new();
    let folders = places.captures();
    for id in &month.captures {
        let Some(source) = catalogue.capture(id) else {
            missing.push(format!(
                "{} names the capture {id}, which the archive's list doesn't offer.",
                month.id
            ));
            continue;
        };
        let here = folders.iter().find_map(|f| capture_file(f, source));
        let need = match here {
            Some(path) => Need::Here(path),
            None if places.offline => {
                missing.push(format!(
                    "The capture {id} is not on this computer. Name the folder holding it with --captures, or leave out --offline to download it ({}).",
                    size(source.download_bytes())
                ));
                offered.push(source.download_bytes());
                continue;
            }
            None => Need::Get(source.clone()),
        };
        captures.insert(id.clone(), need);
    }
    let mut images = BTreeMap::new();
    for (url, sha256) in &month.images {
        let need = match folders.iter().find_map(|f| image_held(f, sha256)) {
            Some(path) => Need::Here(path),
            None if places.offline => continue,
            None => Need::Get(url.clone()),
        };
        images.insert(sha256.clone(), need);
    }
    let mut dumps = Vec::new();
    for pin in &month.pins {
        match pin.dump(places.dumps.as_deref()) {
            Ok(_) => {}
            Err(why) if places.dumps.is_some() => missing.push(format!("{why}.")),
            Err(_) if places.offline => missing.push(format!(
                "The world database {} is not on this computer. Leave out --offline to download it, or name the folder holding it with --dumps.",
                pin.world.sql_name(&pin.tag)
            )),
            Err(_) => dumps.push(pin.clone()),
        }
    }
    match pair {
        Ok(pair) if missing.is_empty() => Ok(Needs {
            pair,
            land,
            sets,
            captures,
            images,
            dumps,
        }),
        _ => Err(Lacks {
            bytes: (offered.len() == missing.len()).then(|| offered.iter().sum()),
            said: missing,
        }),
    }
}

/// What is said of a month whose data files its world doesn't name.
pub(super) fn unsaid(month: &Month) -> String {
    format!("{} doesn't say which data files it is played on.", month.id)
}

/// The pair the files of the set `s` are.
pub(super) fn pair_of(s: &SetSource) -> Option<Pair> {
    Some(Pair {
        portal: s.iterations.portal?,
        cell: s.iterations.cell?,
        local: s.iterations.local,
    })
}

/// The iterations of `pair`'s files, for a person.
fn numbers(pair: Pair) -> String {
    let local = pair.local.map(|n| format!(", language {n}"));
    let local = local.unwrap_or_default();
    format!("portal {}, cell {}{local}", pair.portal, pair.cell)
}

/// The base pair `month` needs, here or where to get it.
///
/// # Errors
/// Why it can't be had, and the bytes to download when nobody allowed that.
fn pair(
    month: &Month,
    places: &Places,
    catalogue: &Catalogue,
) -> Result<Need<SetSource>, (String, Option<u64>)> {
    let pair = month.pair.ok_or_else(|| (unsaid(month), None))?;
    pair_at((&month.id, "is built over"), pair, places, catalogue)
}

/// The data files `pair`, which the month `of` needs because it `does` something with them, here or
/// where to get them.
///
/// # Errors
/// Why they can't be had, and the bytes to download when nobody allowed that.
fn pair_at(
    (of, does): (&str, &str),
    pair: Pair,
    places: &Places,
    catalogue: &Catalogue,
) -> Result<Need<SetSource>, (String, Option<u64>)> {
    if let Some(dir) = places.pair(pair) {
        return Ok(Need::Here(dir));
    }
    let asked = numbers(pair);
    let mut sets = catalogue.sets.iter();
    match sets.find(|s| pair_of(s).is_some_and(|p| p.serves(pair))) {
        None => Err((
            format!(
                "The archive's list doesn't offer the data files {of} {does} ({asked}). Name the folder holding them with --dats."
            ),
            None,
        )),
        Some(s) if places.offline => Err((
            format!(
                "The {} data files ({asked}), which {of} {does}, are not on this computer. Name the folder holding them with --dats, or leave out --offline to download them ({}).",
                s.label,
                size(s.download_bytes())
            ),
            Some(s.download_bytes()),
        )),
        Some(s) => Ok(Need::Get(s.clone())),
    }
}

impl Needs {
    /// The files, whatever isn't here got first through `net` and kept in `places`' folder, each
    /// download told to `steps`.
    ///
    /// # Errors
    /// A download that fails, or is the wrong file.
    pub(super) fn get(
        self,
        month: &Month,
        places: &Places,
        net: &dyn Net,
        steps: &Steps,
    ) -> Result<Files, String> {
        for pin in &self.dumps {
            let what = format!("the world database {}", pin.world.sql_name(&pin.tag));
            let told = steps.download(&what);
            let version = if pin.tag == pin.world.pinned_tag {
                fetch::Version::Pinned
            } else {
                fetch::Version::Tag(pin.tag.clone())
            };
            let options = fetch::Options {
                world: pin.world,
                version,
                dir: None,
                pack: None,
            };
            fetch::fetch_telling(&options, &mut |done, total| told.at(done, total))?;
        }
        let set = |need: Need<SetSource>, is: Option<Pair>| {
            let source = match need {
                Need::Here(dir) => return Ok::<_, String>(dir),
                Need::Get(source) => source,
            };
            let place = Place::in_library(&places.fetched, &source.id);
            let fetch = Fetch::new(source.clone(), &place.kept(&source.archive_names()));
            let check = |dir: &Path| match is {
                Some(p) if pair_files(dir, p).is_some() => Ok(()),
                _ => Err("the files are not the ones listed".to_owned()),
            };
            println!(
                "Downloading the {} data files ({}) ...",
                source.label,
                size(source.download_bytes())
            );
            let what = format!("the {} data files", source.label);
            run(&what, steps, &place, fetch, net, &check)?;
            Ok(place.set)
        };
        let pair = set(self.pair, month.pair)?;
        let catalogue = Catalogue::built_in();
        let mut sets = Vec::new();
        for (id, need) in self.sets {
            let is = match &need {
                Need::Here(_) => catalogue.set(&id).and_then(pair_of),
                Need::Get(source) => pair_of(source),
            };
            let dir = set(need, is)?;
            let [portal, _] = is
                .and_then(|p| pair_files(&dir, p))
                .ok_or_else(|| format!("{}: the {id} data files are gone", dir.display()))?;
            sets.push(portal);
        }
        let mut captures = BTreeMap::new();
        for (id, need) in self.captures {
            let file = match need {
                Need::Here(file) => file,
                Need::Get(source) => {
                    let place = Place::for_capture(&places.fetched, &id);
                    let fetch =
                        Fetch::capture(source.clone(), &place.kept(&source.archive_names()));
                    // Its hash is the check: it was compared as the file was written.
                    let check = |_: &Path| Ok(());
                    println!(
                        "Downloading the capture {id} ({}) ...",
                        size(source.download_bytes())
                    );
                    let what = format!("the capture {id}");
                    run(&what, steps, &place, fetch, net, &check)?;
                    capture_file(&places.fetched.join(CAPTURES), &source)
                        .ok_or_else(|| format!("{}: no data file in it", place.set.display()))?
                }
            };
            captures.insert(id, file);
        }
        for (sha256, need) in self.images {
            let got = match need {
                Need::Here(file) => Ok(file),
                Need::Get(url) => image(&places.fetched.join(CAPTURES), &url, &sha256, net)
                    .map_err(|why| format!("{url}: {why}")),
            };
            match got {
                Ok(file) => drop(captures.insert(sha256, file)),
                Err(why) => println!("Goes on without a picture: {why}"),
            }
        }
        Ok(Files {
            pair,
            land: self.land,
            sets,
            captures,
        })
    }
}

/// Get one thing, telling the person and the program that asked how it goes.
fn run(
    what: &str,
    steps: &Steps,
    place: &Place,
    fetch: Fetch,
    net: &dyn Net,
    check: &dyn Fn(&Path) -> Result<(), String>,
) -> Result<(), String> {
    let told = steps.download(what);
    // A line at each quarter of a large download.
    let quarter = AtomicU64::new(1);
    let report = |p: Progress| {
        match p.stage {
            Stage::Downloading => told.at(p.done, Some(p.total)),
            Stage::Checking | Stage::Unpacking => told.unpacking(),
            Stage::Asking | Stage::Done | Stage::Failed => {}
        }
        if p.stage == Stage::Downloading && p.total > 50_000_000 {
            let at = p.done * 4 / p.total;
            if at < 4 && at == quarter.load(Ordering::Relaxed) {
                quarter.store(at + 1, Ordering::Relaxed);
                println!("  {}% of {}", at * 25, size(p.total));
            }
        }
    };
    let end = Run {
        place,
        net,
        cancel: &AtomicBool::new(false),
        report: &report,
        without: &|which| println!("  goes on without {which}"),
        check,
    }
    .get(fetch);
    match end {
        End::Done(_) => Ok(()),
        End::Failed(why) => Err(format!("Could not download {what}: {why}")),
        End::Cancelled => Err(format!("The download of {what} was stopped.")),
    }
}

/// What went wrong with a request, if it is more than that there is no connection.
fn words(e: &ureq::Error) -> String {
    match e {
        ureq::Error::HostNotFound
        | ureq::Error::ConnectionFailed
        | ureq::Error::Io(_)
        | ureq::Error::Timeout(_) => String::new(),
        other => other.to_string(),
    }
}

/// Requests over HTTPS.
pub(super) struct Https(ureq::Agent);

impl Https {
    pub(super) fn new() -> Self {
        Self(Self::config().into())
    }

    /// How its requests are made: over HTTPS alone, wherever an answer sends them on to.
    pub(super) fn config() -> ureq::config::Config {
        ureq::Agent::config_builder()
            .user_agent(concat!("empyrean-import/", env!("CARGO_PKG_VERSION")))
            .https_only(true)
            .http_status_as_error(false)
            .timeout_connect(Some(Duration::from_secs(20)))
            .timeout_recv_response(Some(Duration::from_secs(60)))
            .timeout_recv_body(Some(Duration::from_secs(120)))
            .build()
    }
}

impl Net for Https {
    fn post(&self, url: &str, body: &str, hashcash: Option<&str>) -> Result<Answer, String> {
        let mut request = self.0.post(url).header("Content-Type", "application/json");
        if let Some(h) = hashcash {
            request = request.header("X-Hashcash", h);
        }
        let mut response = request.send(body).map_err(|e| words(&e))?;
        let challenge = response
            .headers()
            .get("X-Hashcash")
            .and_then(|v| v.to_str().ok());
        if let (Some(c), None) = (challenge, hashcash) {
            return Ok(Answer::Challenge(c.to_owned()));
        }
        let status = response.status().as_u16();
        if status != 200 {
            return Err(format!("error {status}"));
        }
        response
            .body_mut()
            .with_config()
            .limit(1 << 20)
            .read_to_string()
            .map(Answer::Body)
            .map_err(|e| words(&e))
    }

    fn get(&self, url: &str, piece: &mut dyn FnMut(&mut [u8]) -> bool) -> Result<u16, String> {
        let mut response = self.0.get(url).call().map_err(|e| words(&e))?;
        let status = response.status().as_u16();
        if status != 200 {
            return Ok(status);
        }
        let mut body = response.body_mut().with_config().limit(u64::MAX).reader();
        let mut buf = vec![0u8; 1 << 20];
        loop {
            // The connection is gone: there is no other way for this to fail.
            let n = body.read(&mut buf).map_err(|_| String::new())?;
            if n == 0 || !piece(&mut buf[..n]) {
                return Ok(status);
            }
        }
    }
}
