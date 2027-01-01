//! The Library's downloads on this computer: a data set, or the retail client's whole install, from
//! the community's archive, got into the launcher's library folder by `dereth-datfetch`'s steps, run
//! on the disk by [`dereth_datfetch::files`] with this module's requests ([`Https`]), in a thread of
//! its own and one more for each connection of a download.
//!
//! A set's files are written to its folder in the library (`<library>/<set id>`), an install's
//! to its own (`<library>/<install id>`), and a capture's (one data file a host builds a past
//! month of the game from, never a set of the Library's) to `<library>/captures/<capture id>`.
//! Each folder holds [`downloads::INCOMPLETE`] until every file is in and checked; a set or an
//! install is only added to the Library then. The archives are kept in `<library>/downloads` until
//! each is unpacked, so a download stopped part way goes on from where it stopped the next time.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::time::Duration;

use dereth_datfetch::files::Run;
pub use dereth_datfetch::files::{Answer, End, Net, Place, CAPTURES};
use dereth_datfetch::{CaptureSource, Catalogue, Fetch, InstallSource, Progress, SetSource, Stage};
use dereth_launch::datset::{self, DatFileState, SetKind};
use dereth_launch::downloads;
use serde::Serialize;

/// How a download is going, as the Library shows it in line.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Status {
    pub id: String,
    pub label: String,
    /// `asking`, `downloading`, `checking`, `unpacking`, `done`, `failed` or `cancelled`.
    pub stage: &'static str,
    /// Which archive of how many.
    pub archive: usize,
    pub archives: usize,
    /// The stage's bytes so far, of how many.
    pub done: u64,
    pub total: u64,
    /// Why it failed, for the player.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
}

impl Status {
    pub fn starting(source: &SetSource) -> Status {
        Status {
            id: source.id.clone(),
            label: source.label.clone(),
            stage: Stage::Asking.name(),
            archive: 1,
            archives: source.archives.len(),
            done: 0,
            total: 0,
            message: None,
        }
    }

    pub fn starting_capture(source: &CaptureSource) -> Status {
        Status {
            id: source.id.clone(),
            label: source.label.clone(),
            stage: Stage::Asking.name(),
            archive: 1,
            archives: source.archives.len(),
            done: 0,
            total: 0,
            message: None,
        }
    }

    pub fn starting_install(source: &InstallSource) -> Status {
        Status {
            id: source.id.clone(),
            label: source.label.clone(),
            stage: Stage::Asking.name(),
            archive: 1,
            archives: source.archives.len(),
            done: 0,
            total: 0,
            message: None,
        }
    }

    pub fn at(&mut self, p: Progress) {
        self.stage = p.stage.name();
        self.archive = p.archive;
        self.archives = p.archives;
        self.done = p.done;
        self.total = p.total;
    }

    /// Whether it is still going.
    #[must_use]
    pub fn going(&self) -> bool {
        !matches!(self.stage, "done" | "failed" | "cancelled")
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
pub struct Https(ureq::Agent);

impl Https {
    #[must_use]
    pub fn new() -> Https {
        Https(
            ureq::Agent::config_builder()
                .https_only(true)
                .http_status_as_error(false)
                .timeout_connect(Some(Duration::from_secs(20)))
                .timeout_recv_response(Some(Duration::from_secs(60)))
                .timeout_recv_body(Some(Duration::from_secs(120)))
                .build()
                .into(),
        )
    }
}

impl Default for Https {
    fn default() -> Self {
        Self::new()
    }
}

impl Net for Https {
    fn post(&self, url: &str, body: &str, hashcash: Option<&str>) -> Result<Answer, String> {
        let mut request = self
            .0
            .post(url)
            .header("Content-Type", "application/json")
            .header("User-Agent", "Dereth-launcher");
        if let Some(h) = hashcash {
            request = request.header("X-Hashcash", h);
        }
        let mut response = request.send(body).map_err(|e| words(&e))?;
        if let Some(c) = response
            .headers()
            .get("X-Hashcash")
            .and_then(|v| v.to_str().ok())
        {
            if hashcash.is_none() {
                return Ok(Answer::Challenge(c.to_owned()));
            }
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
        let mut response = crate::github::access()
            .get(&self.0, url)
            .header("User-Agent", "Dereth-launcher")
            .call()
            .map_err(|e| words(&e))?;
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

/// The set `id` on offer in `catalogue`, by the kind of set it ends as.
#[must_use]
pub fn source<'a>(catalogue: &'a Catalogue, id: &str) -> Option<(&'a SetSource, SetKind)> {
    let s = catalogue.set(id)?;
    Some((s, downloads::kind_of(s).1))
}

/// The files a folder holds as a set of `kind`, read as the Library reads them.
#[must_use]
pub fn read_set(kind: SetKind, dir: &Path) -> Vec<DatFileState> {
    match kind {
        SetKind::Modern => datset::scan_dir(dir),
        SetKind::Classic => datset::scan_classic_dir(dir),
        SetKind::Auberean => dereth_launch::auberean::scan_dir(dir, &[]),
    }
}

/// Run `fetch`, of `label`, into `place`; once every file is in, `check` the folder before it is
/// left whole.
fn get(
    fetch: Fetch,
    label: &str,
    place: &Place,
    net: &dyn Net,
    cancel: &AtomicBool,
    report: &(dyn Fn(Progress) + Sync),
    check: &dyn Fn(&Path) -> Result<(), String>,
) -> End {
    Run {
        place,
        net,
        cancel,
        report,
        without: &|what| eprintln!("dereth-launcher: {label} goes on without {what}"),
        check,
    }
    .get(fetch)
}

/// Get `source`, a set of `kind`, into `place`, telling `report` how far it has got, until it is
/// done, fails or `cancel` is set. A folder not left whole is removed; archives are kept.
pub fn run(
    source: &SetSource,
    kind: SetKind,
    place: &Place,
    net: &dyn Net,
    cancel: &AtomicBool,
    report: &(dyn Fn(Progress) + Sync),
) -> End {
    let fetch = Fetch::new(source.clone(), &place.kept(&source.archive_names()));
    // The files are each checked by their hashes as they were written; last, that the Library
    // reads them as the set they are listed as.
    let check = |dir: &Path| downloads::check(source, &read_set(kind, dir));
    get(fetch, &source.label, place, net, cancel, report, &check)
}

/// Get the capture `source` into `place` as [`run`] gets a set. Its folder is whole once its file,
/// checked by its hash as it was written, opens as a data file reporting the iteration it is listed
/// with; anything else is removed, and says why.
pub fn run_capture(
    source: &CaptureSource,
    place: &Place,
    net: &dyn Net,
    cancel: &AtomicBool,
    report: &(dyn Fn(Progress) + Sync),
) -> End {
    let fetch = Fetch::capture(source.clone(), &place.kept(&source.archive_names()));
    let check = |dir: &Path| check_capture(source, dir);
    get(fetch, &source.label, place, net, cancel, report, &check)
}

/// Whether the library folder `library` keeps the capture `source` whole
/// ([`dereth_datfetch::files::capture_held`]).
#[must_use]
pub fn capture_held(library: &Path, source: &CaptureSource) -> bool {
    dereth_datfetch::files::capture_held(&library.join(CAPTURES), source)
}

/// The file of capture `id` the archive's list `catalogue` offers, kept in the library folder
/// `library`: got through `net` first when it isn't kept whole there, telling `report` how far it
/// has got, until `cancel` is set.
///
/// # Errors
/// An id the list doesn't offer, or a download that fails, is stopped or is the wrong file.
pub fn get_capture(
    library: &Path,
    catalogue: &Catalogue,
    id: &str,
    net: &dyn Net,
    cancel: &AtomicBool,
    report: &(dyn Fn(Progress) + Sync),
) -> Result<PathBuf, String> {
    let source = catalogue
        .capture(id)
        .ok_or_else(|| format!("{id} is not a capture the archive offers."))?;
    let place = Place::for_capture(library, id);
    if !capture_held(library, source) {
        match run_capture(source, &place, net, cancel, report) {
            End::Done(_) => {}
            End::Failed(why) => return Err(format!("{}: {why}", source.label)),
            End::Cancelled => return Err(format!("{}: stopped", source.label)),
        }
    }
    let held = dereth_datfetch::files::capture_file(&library.join(CAPTURES), source);
    held.ok_or_else(|| format!("{}: its file isn't there.", source.label))
}

/// Whether the capture `source` in `dir` is the file it is listed as: a data file whose iteration
/// is the one listed.
fn check_capture(source: &CaptureSource, dir: &Path) -> Result<(), String> {
    let name = source.file_name().ok_or("the capture lists no file")?;
    let path = dir.join(name);
    let file = dereth_dat::DatFile::open(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let iteration = dereth_dat::overlay::base_iterations(&file)
        .into_iter()
        .max()
        .unwrap_or(0);
    if iteration == source.iteration {
        Ok(())
    } else {
        Err(format!(
            "{} reports iteration {iteration}, not {}",
            source.label, source.iteration
        ))
    }
}

/// Get `source`, the retail client's install, into `place` as [`run`] gets a set. Its folder is
/// whole only once its `acclient.exe` is acclient 00.00.11.6096 and every file of that build's
/// manifest matches; anything else is removed, and says why.
pub fn run_install(
    source: &InstallSource,
    place: &Place,
    net: &dyn Net,
    cancel: &AtomicBool,
    report: &(dyn Fn(Progress) + Sync),
) -> End {
    let fetch = Fetch::install(source.clone(), &place.kept(&source.archive_names()));
    let check = |dir: &Path| dereth_launch::install::check_downloaded_retail(dir, 0).map(drop);
    get(fetch, &source.label, place, net, cancel, report, &check)
}

#[cfg(test)]
mod tests;
