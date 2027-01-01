//! World repositories the launcher fetches for the player: a server world's rows (New Dereth's),
//! brought into Lyceum's folder for worlds so Lyceum opens them as it opens any world, and brought
//! up to date later.
//!
//! - **Fetching** takes the repository's newest release, as the worlds hosted on it do
//!   ([`crate::host_world`]): the release is read and checked as a hosted world checks it, and the
//!   commit its tag is at is read from the repository's public list of refs (`info/refs`). Before
//!   the repository's first release, it takes the commit its branch is at instead. That commit's
//!   archive is unpacked into a folder of its own named for the world. Beside the files, [`MARKER`]
//!   records where they came from, the release and the commit, and each file's SHA-256 as fetched.
//!   No git is needed on the player's computer.
//! - **Updating** replaces the folder with the newest release (or, before the first, the branch's
//!   newest commit) when every file is still as fetched. When any was changed, added or taken away,
//!   [`update`] touches nothing and names the files, unless the player has said their changes may
//!   go: then it replaces the folder over them.
//!
//! - **A copy of one's own** ([`own_copy`]) is how Dereth itself, month by month, is changed: every
//!   file of its newest release, under the player's own name. The release it was made from is kept
//!   as it was in a folder of its own ([`keep_release`]), and [`MADE_FROM`] beside the copy says
//!   which that is, so that what the player changed can always be told from it.
//!
//! A world author who wants the branch rather than its releases keeps a clone of the repository
//! in the world's folder: the launcher never updates a folder it didn't fetch.
//!
//! Each says how far it has got as it goes ([`Step`]): the player's files checked, the newest
//! release looked for, its archive downloaded, its files written. Checking and writing go over
//! many small files, so each is spread over the computer's cores.
//!
//! The network is behind [`Remote`], so what is fetched and how is checked without it.

use std::collections::{BTreeMap, HashSet};
use std::fs::File;
use std::path::{Component, Path, PathBuf};
use std::time::Duration;

use dereth_pack::store::{DiskStore, SourceStore as _};
use dereth_pack::turns;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

/// A world repository the launcher offers to fetch.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct Offered {
    /// Its name, as the page shows it, and the folder it is fetched into.
    pub name: &'static str,
    pub folder: &'static str,
    /// What it is, as the page shows it under its name before it is fetched.
    pub about: &'static str,
    /// Its public address's owner and repository (the mirror of the world's own), and the branch
    /// fetched before its first release.
    pub owner: &'static str,
    pub repo: &'static str,
    pub branch: &'static str,
    /// It is changed in a copy of the player's own ([`own_copy`]), rather than fetched to be opened
    /// as it is.
    pub copied: bool,
}

/// The repository of Dereth, month by month, which hosted months are made from too
/// ([`crate::host_months`]).
pub const DERETH: Offered = Offered {
    name: "Dereth",
    folder: "empyrean-world",
    about: "Asheron's Call from 1999 to 2014, month by month.",
    owner: "dereth-network",
    repo: "empyrean-world",
    branch: "main",
    copied: true,
};

/// New Dereth's world repository, which the Library's New Dereth data set is built for.
pub const NEW_DERETH: Offered = Offered {
    name: "New Dereth",
    folder: "New Dereth",
    about: "The official New Dereth world database. Open and edit with Lyceum and contribute your changes back to the community!",
    owner: "dereth-network",
    repo: "empyrean-world-newdereth",
    branch: "main",
    copied: false,
};

/// Every world repository the launcher knows: one fetched before is brought up to date whether or
/// not it is still offered ([`offered`]).
pub const OFFERED: [Offered; 2] = [DERETH, NEW_DERETH];

/// The world repositories offered: New Dereth's only while the launcher offers New Dereth
/// (`new_dereth`, [`dereth_launch::eras::offers_new_dereth`]).
#[must_use]
pub fn offered(new_dereth: bool) -> Vec<Offered> {
    OFFERED
        .into_iter()
        .filter(|o| new_dereth || *o != NEW_DERETH)
        .collect()
}

/// The file beside a fetched repository's own that says what was fetched.
pub const MARKER: &str = ".dereth-fetched.json";

/// The same while it is written, before it takes the other's place.
const MARKER_PART: &str = ".dereth-fetched.json.new";

/// The largest archive fetched.
const MAX_ARCHIVE: u64 = 512 * 1024 * 1024;

/// What fetching or updating a world repository is doing, as it goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    /// Comparing the folder's files with those fetched: `done` of `total` files.
    Checking { done: u64, total: u64 },
    /// Finding the newest release.
    Looking,
    /// Downloading its archive: `done` bytes, of `total` when the address says.
    Downloading { done: u64, total: Option<u64> },
    /// Writing its files: `done` of `total`.
    Unpacking { done: u64, total: u64 },
    /// Copying them into the player's own world: `done` of `total`.
    Copying { done: u64, total: u64 },
}

impl Step {
    /// What it is doing, in plain words.
    #[must_use]
    pub fn words(self) -> &'static str {
        match self {
            Self::Checking { .. } => "Checking your files",
            Self::Looking => "Looking for the newest release",
            Self::Downloading { .. } => "Downloading",
            Self::Unpacking { .. } => "Unpacking",
            Self::Copying { .. } => "Making your copy",
        }
    }
}

/// What is told each [`Step`] as it goes.
pub type Progress<'a> = dyn FnMut(Step) + 'a;

/// How many files are checked or written between two words of how far it has got.
const BATCH: usize = 1024;

/// The most bytes of an archive's files held at once, to be written together.
const BATCH_BYTES: usize = 32 * 1024 * 1024;

/// `work` done on every one of `items`, spread over the computer's cores (up to eight), each
/// answer in the order of `items`.
///
/// # Errors
/// The first item's error, of those that had one.
fn on_every<T: Sync, R: Send>(
    items: &[T],
    work: &(dyn Fn(&T) -> Result<R, String> + Sync),
) -> Result<Vec<R>, String> {
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get().min(8));
    let share = items.len().div_ceil(threads).max(1);
    std::thread::scope(|s| {
        let running: Vec<_> = items
            .chunks(share)
            .map(|part| s.spawn(move || part.iter().map(work).collect::<Result<Vec<R>, String>>()))
            .collect();
        let mut out = Vec::with_capacity(items.len());
        for r in running {
            out.extend(
                r.join()
                    .map_err(|_| "A file could not be read or written.".to_owned())??,
            );
        }
        Ok(out)
    })
}

/// What a fetched folder holds: where it came from, at which release (`None`: its branch's commit,
/// before the repository's first release) and commit, and each file's SHA-256 as fetched, by its
/// path in the folder (`/`-separated).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Fetched {
    pub source: String,
    pub branch: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub release: Option<String>,
    pub commit: String,
    pub files: BTreeMap<String, String>,
    /// Each file's size and modified time (nanoseconds since 1970) once fetched, in the order of
    /// `files` ([`Self::stats_by_path`]); a file whose size and time are these is taken to be as
    /// fetched without reading it. A marker from before the launcher recorded them has none, and
    /// its files are all read.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub stats: Vec<Stat>,
}

/// A file's size and modified time (nanoseconds since 1970), as a fetch records them.
pub type Stat = [u64; 2];

/// What a fetch records of a file whose time it couldn't say: no file's, so it is always read.
const NO_STAT: Stat = [u64::MAX, u64::MAX];

/// What `m` says of a file's size and modified time; `None` when it gives no time it can say.
fn stat_of(m: &std::fs::Metadata) -> Option<Stat> {
    let t = m
        .modified()
        .ok()?
        .duration_since(std::time::UNIX_EPOCH)
        .ok()?;
    Some([m.len(), u64::try_from(t.as_nanos()).ok()?])
}

/// The size and modified time of each of `files` in folder `dir`, read over the computer's cores;
/// a file whose time can't be said is left out, to be read whenever it is checked.
fn stats_of(
    dir: &Path,
    files: &BTreeMap<String, String>,
) -> Result<BTreeMap<String, Stat>, String> {
    let paths: Vec<&String> = files.keys().collect();
    let read = on_every(&paths, &|p: &&String| {
        Ok(std::fs::metadata(dir.join(p.as_str()))
            .ok()
            .and_then(|m| stat_of(&m))
            .map(|s| ((*p).clone(), s)))
    })?;
    Ok(read.into_iter().flatten().collect())
}

impl Fetched {
    /// Each file's recorded size and modified time, by its path; none when the record has not one
    /// for each file.
    #[must_use]
    pub fn stats_by_path(&self) -> BTreeMap<&str, Stat> {
        if self.stats.len() != self.files.len() {
            return BTreeMap::new();
        }
        self.files
            .keys()
            .map(String::as_str)
            .zip(self.stats.iter().copied())
            .collect()
    }

    /// `stats` (each file's size and modified time, by its path) in the order of the files, as
    /// the record keeps them.
    fn stats_in_order(&self, stats: &BTreeMap<String, Stat>) -> Vec<Stat> {
        self.files
            .keys()
            .map(|p| stats.get(p).copied().unwrap_or(NO_STAT))
            .collect()
    }

    /// Its release alone, as the page shows it under the world's name (`v0.1.0`), or its branch's
    /// commit while the repository has no release (`main at 0123456789`).
    #[must_use]
    pub fn version(&self) -> String {
        self.release.clone().unwrap_or_else(|| {
            format!(
                "{} at {}",
                self.branch,
                &self.commit[..self.commit.len().min(10)]
            )
        })
    }
}

/// Where a repository is fetched from.
pub trait Remote {
    /// The commit `branch` is at.
    ///
    /// # Errors
    /// The address that won't answer, or a branch it lacks.
    fn head(&self, branch: &str) -> Result<String, String>;
    /// The repository's tags, each with the commit it is at.
    ///
    /// # Errors
    /// The address that won't answer.
    fn tags(&self) -> Result<BTreeMap<String, String>, String>;
    /// Where its releases are read, and the repository's name there (`owner/repo`).
    fn releases(&self) -> (&dyn crate::host_world::Releases, String);
    /// The archive (`.tar.gz`) of commit `commit`'s files, under one top folder.
    ///
    /// # Errors
    /// The address that won't answer.
    fn archive(&self, commit: &str) -> Result<Vec<u8>, String> {
        self.archive_reporting(commit, &mut |_, _| {})
    }
    /// [`Self::archive`], telling `progress` the bytes downloaded so far, and of how many when the
    /// address says.
    ///
    /// # Errors
    /// The address that won't answer.
    fn archive_reporting(
        &self,
        commit: &str,
        progress: &mut dyn FnMut(u64, Option<u64>),
    ) -> Result<Vec<u8>, String>;
    /// The address the repository is fetched from, as the marker records it.
    fn source(&self) -> String;
}

/// A repository on GitHub, read by its public addresses.
pub struct GitHub<'a> {
    pub owner: &'a str,
    pub repo: &'a str,
}

impl GitHub<'_> {
    /// Whether `source`, a marker's address, is this repository's.
    #[must_use]
    pub fn source_is(&self, source: &str) -> bool {
        source == Remote::source(self)
    }
}

impl GitHub<'_> {
    /// Its list of refs, as git's smart protocol sends it.
    fn refs(&self) -> Result<String, String> {
        let url = format!(
            "https://github.com/{}/{}.git/info/refs?service=git-upload-pack",
            self.owner, self.repo
        );
        let bytes = crate::components::download(&url, 4 * 1024 * 1024, &mut |_, _| {})?;
        Ok(String::from_utf8_lossy(&bytes).into_owned())
    }

    /// [`Remote::archive_reporting`], ended when `progress` answers false.
    ///
    /// # Errors
    /// The address that won't answer, or a download that was ended.
    pub fn archive_while(
        &self,
        commit: &str,
        progress: &mut dyn FnMut(u64, Option<u64>) -> bool,
    ) -> Result<Vec<u8>, String> {
        let url = format!(
            "https://codeload.github.com/{}/{}/tar.gz/{commit}",
            self.owner, self.repo
        );
        crate::components::download_while(&url, MAX_ARCHIVE, progress)
    }
}

impl Remote for GitHub<'_> {
    fn head(&self, branch: &str) -> Result<String, String> {
        let refs = self.refs()?;
        head_in(&refs, branch).ok_or_else(|| {
            if refs.contains("capabilities^{}") {
                format!("Nothing is published at {} yet.", self.source())
            } else {
                format!("{} has no branch {branch}.", self.source())
            }
        })
    }

    fn archive_reporting(
        &self,
        commit: &str,
        progress: &mut dyn FnMut(u64, Option<u64>),
    ) -> Result<Vec<u8>, String> {
        self.archive_while(commit, &mut |done, total| {
            progress(done, total);
            true
        })
    }

    fn tags(&self) -> Result<BTreeMap<String, String>, String> {
        Ok(tags_in(&self.refs()?))
    }

    fn releases(&self) -> (&dyn crate::host_world::Releases, String) {
        (
            &crate::host_world::GitHub,
            format!("{}/{}", self.owner, self.repo),
        )
    }

    fn source(&self) -> String {
        format!("https://github.com/{}/{}", self.owner, self.repo)
    }
}

/// Each ref in a list of refs as git's smart protocol sends it (each line a length, the commit and
/// the ref's name), with the commit it names.
fn refs_in(refs: &str) -> impl Iterator<Item = (&str, String)> {
    refs.lines().filter_map(|line| {
        let mut words = line.split(|c: char| c.is_whitespace() || c == '\0');
        let first = words.next()?;
        let name = words.next()?;
        // The first line of a list starts with its length; the commit is its last forty digits.
        let commit = first.get(first.len().checked_sub(40)?..)?;
        commit
            .bytes()
            .all(|b| b.is_ascii_hexdigit())
            .then(|| (name, commit.to_ascii_lowercase()))
    })
}

/// The commit branch `branch` is at in a list of refs as git's smart protocol sends it.
#[must_use]
pub fn head_in(refs: &str, branch: &str) -> Option<String> {
    let want = format!("refs/heads/{branch}");
    refs_in(refs).find_map(|(name, commit)| (name == want).then_some(commit))
}

/// Every tag in a list of refs as git's smart protocol sends it, with the commit it is at: an
/// annotated tag's own line names the tag, and the line named for it with `^{}` after, its commit.
#[must_use]
pub fn tags_in(refs: &str) -> BTreeMap<String, String> {
    let mut tags = BTreeMap::new();
    let mut peeled = BTreeMap::new();
    for (name, commit) in refs_in(refs) {
        let Some(tag) = name.strip_prefix("refs/tags/") else {
            continue;
        };
        match tag.strip_suffix("^{}") {
            Some(tag) => peeled.insert(tag.to_owned(), commit),
            None => tags.insert(tag.to_owned(), commit),
        };
    }
    tags.extend(peeled);
    tags
}

/// The newest release of `remote`, read and checked as a hosted world checks it
/// ([`crate::host_world`]): its tag, and the commit the tag is at. `None` while the repository has
/// tagged no release.
///
/// # Errors
/// The remote's errors, a release that doesn't check (its manifest is not the file published, or
/// is another release's), and a release whose tag the repository lacks.
pub fn newest_release(remote: &dyn Remote) -> Result<Option<(String, String)>, String> {
    let tags = remote.tags()?;
    if !tags
        .keys()
        .any(|t| dereth_world_release::version(t).is_some())
    {
        return Ok(None);
    }
    let (net, repository) = remote.releases();
    let (manifest, _) = crate::host_world::newest(net, &repository)?;
    let commit = tags
        .get(&manifest.release)
        .cloned()
        .ok_or_else(|| format!("{} has no tag {}.", remote.source(), manifest.release))?;
    Ok(Some((manifest.release, commit)))
}

/// What a remote is followed at now: its newest release and the commit its tag is at, or, before
/// its first release, the commit `branch` is at.
fn newest(remote: &dyn Remote, branch: &str) -> Result<(Option<String>, String), String> {
    Ok(match newest_release(remote)? {
        Some((tag, commit)) => (Some(tag), commit),
        None => (None, remote.head(branch)?),
    })
}

/// What a fetched folder says it holds, when it is one.
#[must_use]
pub fn fetched(dir: &Path) -> Option<Fetched> {
    serde_json::from_str(&std::fs::read_to_string(dir.join(MARKER)).ok()?).ok()
}

/// Unpack archive `tar_gz` into the new folder `into`, its top folder taken off: each file's
/// SHA-256 by its path there. A path that would leave the folder is refused.
pub(crate) fn unpack(tar_gz: &[u8], into: &Path) -> Result<BTreeMap<String, String>, String> {
    unpack_reporting(tar_gz, into, None, &mut |_| {}).map(|(files, _)| files)
}

/// What a folder an update replaces has that it can keep: each of its files that is as fetched (its
/// SHA-256 by its path there).
type Keepable<'a> = Option<&'a BTreeMap<String, String>>;

/// What an update knows of the folder it replaces: how it was fetched, the files the player
/// changed, added or took away that may go, in their order, and whether every file is read to find
/// them ([`changes`]).
struct Keep<'a> {
    fetched: &'a Fetched,
    changed: &'a [String],
    full: bool,
}

/// What [`each_entry`] is given each entry with: its path, whether it is a file, and the entry to
/// read it from.
type Visit<'a> = dyn FnMut(PathBuf, bool, &mut dyn std::io::Read) -> Result<(), String> + 'a;

/// Each entry of archive `tar_gz` that [`unpack`] takes: its path in the folder, with its top
/// folder taken off, and whether it is a file (else a folder); `visit` is given each with the
/// entry to read it from.
///
/// # Errors
/// An archive that won't read, a path that would leave the folder, or `visit`'s error.
fn each_entry(tar_gz: &[u8], visit: &mut Visit) -> Result<(), String> {
    let mut archive = tar::Archive::new(flate2::read::GzDecoder::new(tar_gz));
    let entries = archive.entries().map_err(|e| e.to_string())?;
    for entry in entries {
        let mut entry = entry.map_err(|e| e.to_string())?;
        let path = entry.path().map_err(|e| e.to_string())?.into_owned();
        let rel: PathBuf = path.components().skip(1).collect();
        if rel.as_os_str().is_empty() {
            continue;
        }
        if rel.components().any(|c| !matches!(c, Component::Normal(_))) {
            return Err(format!(
                "the archive names {}, outside its folder",
                path.display()
            ));
        }
        match entry.header().entry_type() {
            tar::EntryType::Directory => visit(rel, false, &mut entry)?,
            tar::EntryType::Regular => visit(rel, true, &mut entry)?,
            // GitHub's archives hold a global header and directories besides files; links and the
            // rest a world's rows never are.
            _ => {}
        }
    }
    Ok(())
}

/// [`unpack`], telling `progress` how many of the archive's files are written. They are read a
/// batch at a time and each batch written over the computer's cores: a world repository is tens of
/// thousands of small files, and writing them one by one is most of the time an update takes. A
/// file `keep` has as the archive has it is not written: it is answered among the files, and
/// apart (the second answer), for the folder it is in to give up. Of the files told to
/// `progress`, those kept come last.
pub(crate) fn unpack_reporting(
    tar_gz: &[u8],
    into: &Path,
    keep: Keepable,
    progress: &mut Progress,
) -> Result<(BTreeMap<String, String>, Vec<String>), String> {
    // Counted first, to say how far it has got: reading the archive is quick beside writing it.
    // With files to keep, each file's last copy in the archive is hashed too, to see which.
    let mut total = 0u64;
    let mut last: BTreeMap<String, String> = BTreeMap::new();
    each_entry(tar_gz, &mut |rel, file, entry| {
        total += u64::from(file);
        if file && keep.is_some() {
            let mut bytes = Vec::new();
            entry
                .read_to_end(&mut bytes)
                .map_err(|e| format!("{}: {e}", rel.display()))?;
            last.insert(slashed(&rel), hex(&bytes));
        }
        Ok(())
    })?;
    let kept: Vec<String> = keep.map_or_else(Vec::new, |keep| {
        last.into_iter()
            .filter(|(p, h)| keep.get(p) == Some(h))
            .map(|(p, _)| p)
            .collect()
    });
    let kept_set: HashSet<&str> = kept.iter().map(String::as_str).collect();
    progress(Step::Unpacking { done: 0, total });
    let mut files = BTreeMap::new();
    let mut made: HashSet<PathBuf> = HashSet::new();
    let mut batch: Vec<(PathBuf, Vec<u8>)> = Vec::new();
    let mut in_batch: HashSet<PathBuf> = HashSet::new();
    let mut held = 0;
    let mut written = 0u64;
    let mut write = |batch: &mut Vec<(PathBuf, Vec<u8>)>,
                     files: &mut BTreeMap<String, String>|
     -> Result<(), String> {
        for (rel, _) in batch.iter() {
            let d = into.join(rel).parent().map(Path::to_path_buf);
            if let Some(d) = d.filter(|d| !made.contains(d)) {
                std::fs::create_dir_all(&d).map_err(|e| format!("{}: {e}", d.display()))?;
                made.insert(d);
            }
        }
        let done = on_every(batch, &|(rel, bytes): &(PathBuf, Vec<u8>)| {
            let to = into.join(rel);
            std::fs::write(&to, bytes).map_err(|e| format!("{}: {e}", to.display()))?;
            Ok((slashed(rel), hex(bytes)))
        })?;
        written += batch.len() as u64;
        files.extend(done);
        batch.clear();
        progress(Step::Unpacking {
            done: written,
            total,
        });
        Ok(())
    };
    each_entry(tar_gz, &mut |rel, file, entry| {
        if !file {
            let to = into.join(&rel);
            std::fs::create_dir_all(&to).map_err(|e| format!("{}: {e}", to.display()))?;
            return Ok(());
        }
        if kept_set.contains(slashed(&rel).as_str()) {
            return Ok(());
        }
        // A path named twice is written in the order the archive gives it.
        if in_batch.contains(&rel) {
            write(&mut batch, &mut files)?;
            in_batch.clear();
            held = 0;
        }
        let mut bytes = Vec::new();
        entry
            .read_to_end(&mut bytes)
            .map_err(|e| format!("{}: {e}", rel.display()))?;
        held += bytes.len();
        in_batch.insert(rel.clone());
        batch.push((rel, bytes));
        if batch.len() >= BATCH || held >= BATCH_BYTES {
            write(&mut batch, &mut files)?;
            in_batch.clear();
            held = 0;
        }
        Ok(())
    })?;
    if !batch.is_empty() {
        write(&mut batch, &mut files)?;
    }
    for p in &kept {
        files.insert(
            p.clone(),
            keep.and_then(|k| k.get(p)).cloned().unwrap_or_default(),
        );
    }
    Ok((files, kept))
}

/// Move each of `items` (files and folders, by their paths `/`-separated, each with how many files
/// it holds) from folder `from` to the same place in folder `to`, over the computer's cores,
/// telling `progress` (as [`Step::Unpacking`], from `done` of `total`) how many files have gone.
/// A folder takes the place of one there that holds no files. Each one moved is added to `moved`,
/// also when one fails.
fn move_files(
    items: &[(String, u64)],
    from: &Path,
    to: &Path,
    moved: &mut Vec<(String, u64)>,
    (done, total): (u64, u64),
    progress: &mut Progress,
) -> Result<(), String> {
    let mut made: HashSet<PathBuf> = HashSet::new();
    let mut done = done;
    for part in items.chunks(BATCH) {
        for (p, _) in part {
            let there = to.join(p);
            if there.is_dir() {
                remove_empty(&there)?;
            }
            if let Some(d) = there.parent().filter(|d| !made.contains(*d)) {
                std::fs::create_dir_all(d).map_err(|e| format!("{}: {e}", d.display()))?;
                made.insert(d.to_path_buf());
            }
        }
        let went = on_every(part, &|(p, _): &(String, u64)| {
            Ok(std::fs::rename(from.join(p), to.join(p)).map_err(|e| format!("{p}: {e}")))
        })?;
        let mut failed = None;
        for (item, r) in part.iter().zip(went) {
            match r {
                Ok(()) => {
                    done += item.1;
                    moved.push(item.clone());
                }
                Err(e) => failed = failed.or(Some(e)),
            }
        }
        if let Some(e) = failed {
            return Err(e);
        }
        progress(Step::Unpacking { done, total });
    }
    Ok(())
}

/// Folder `dir` and the folders in it, when none holds a file.
///
/// # Errors
/// A file in it, or a folder that won't go.
fn remove_empty(dir: &Path) -> Result<(), String> {
    for e in std::fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))? {
        let p = e.map_err(|e| format!("{}: {e}", dir.display()))?.path();
        if !p.is_dir() {
            return Err(format!("{} is in the way", p.display()));
        }
        remove_empty(&p)?;
    }
    std::fs::remove_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))
}

/// What to move to keep `kept` (each file of the new folder `new` that the old one gives it):
/// whole, each highest folder whose every file, in the old folder and the new, is kept, and the
/// other kept files one by one; each with how many files it holds. `as_fetched` is each file of
/// the old folder as fetched and so still, and `changed` each the player changed, added or took
/// away.
fn moves(
    kept: &[String],
    new: &BTreeMap<String, String>,
    as_fetched: &BTreeMap<String, String>,
    changed: &[String],
) -> Vec<(String, u64)> {
    /// How many of `paths` each folder holds, by its path.
    fn per_folder<'a>(paths: impl Iterator<Item = &'a String>) -> BTreeMap<&'a str, u64> {
        let mut out = BTreeMap::new();
        for p in paths {
            for (i, _) in p.match_indices('/') {
                *out.entry(&p[..i]).or_insert(0) += 1;
            }
        }
        out
    }
    let (n, k) = (per_folder(new.keys()), per_folder(kept.iter()));
    let (f, c) = (per_folder(as_fetched.keys()), per_folder(changed.iter()));
    let whole = |d: &str| {
        let k = k.get(d).copied().unwrap_or(0);
        n.get(d) == Some(&k) && f.get(d) == Some(&k) && !c.contains_key(d)
    };
    let mut out: Vec<(String, u64)> = Vec::new();
    let mut taken: HashSet<&str> = HashSet::new();
    for p in kept {
        match p
            .match_indices('/')
            .map(|(i, _)| &p[..i])
            .find(|d| whole(d))
        {
            Some(d) => {
                if taken.insert(d) {
                    out.push((d.to_owned(), k[d]));
                }
            }
            None => out.push((p.clone(), 1)),
        }
    }
    out
}

/// Folder `dir` as it was before an update a crash cut short: the update finished, when its new
/// folder was whole and had taken the old one's place but for the last step, else the old folder
/// put back and the files it had given the new one returned to it. Nothing for a folder no update
/// was making.
///
/// # Errors
/// A folder that can't be renamed, or a file that can't be moved back.
fn recover(dir: &Path) -> Result<(), String> {
    let (staging, old) = (staging_of(dir), old_of(dir));
    if !dir.exists() && staging.join(MARKER).is_file() {
        std::fs::rename(&staging, dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    } else if !dir.exists() && old.exists() {
        std::fs::rename(&old, dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    if let (Some(f), true) = (fetched(dir), staging.is_dir()) {
        // The files moved to the new folder are the ones as fetched that the old one lacks now.
        let back: Vec<String> = f
            .files
            .iter()
            .filter(|(p, h)| {
                !dir.join(p).exists()
                    && std::fs::read(staging.join(p)).is_ok_and(|b| hex(&b) == **h)
            })
            .map(|(p, _)| p.clone())
            .collect();
        let back: Vec<(String, u64)> = back.into_iter().map(|p| (p, 1)).collect();
        let total = back.len() as u64;
        move_files(
            &back,
            &staging,
            dir,
            &mut Vec::new(),
            (0, total),
            &mut |_| {},
        )?;
    }
    for d in [&staging, &old] {
        if d.exists() {
            std::fs::remove_dir_all(d).map_err(|e| format!("{}: {e}", d.display()))?;
        }
    }
    Ok(())
}

/// Ends an update of `dir` that was cut short ([`recover`]), if there is one.
///
/// # Errors
/// As [`recover`], and a folder another program is writing in.
pub(crate) fn settle(dir: &Path) -> Result<(), String> {
    if !turns::is_partly_updated(dir) {
        return Ok(());
    }
    let _alone = alone(dir)?;
    recover(dir)
}

/// How often a world that another program is writing in is asked for, and how long between.
const ASKS: (u32, Duration) = (300, Duration::from_millis(100));

/// Holds the world in `dir`, for nobody else to write in ([`turns::hold`]). Lyceum has it only as
/// long as a merge takes, so that is waited for.
///
/// # Errors
/// One that is still written in after that.
fn alone(dir: &Path) -> Result<File, String> {
    for _ in 0..ASKS.0 {
        if let Some(held) = turns::hold(dir)? {
            return Ok(held);
        }
        std::thread::sleep(ASKS.1);
    }
    Err("Lyceum is saving to this world. Try again in a moment.".into())
}

/// The folder an update of `dir` makes its new files in.
fn staging_of(dir: &Path) -> PathBuf {
    turns::coming(dir)
}

/// The folder `dir` is moved to while its new one takes its place.
fn old_of(dir: &Path) -> PathBuf {
    turns::before(dir)
}

fn hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

fn slashed(rel: &Path) -> String {
    rel.components()
        .map(|c| c.as_os_str().to_string_lossy())
        .collect::<Vec<_>>()
        .join("/")
}

/// Every file under `dir` but the marker, by its path there, with its SHA-256 and its size and
/// modified time, read over the computer's cores, telling `progress` how many are done. A file
/// whose size and time are as `known` records them (a fetch's marker) is not read: its hash is
/// the one recorded. A file changed so that both stayed the same, its size too, is missed.
fn hashes(
    dir: &Path,
    known: Option<&Fetched>,
    progress: &mut Progress,
) -> Result<BTreeMap<String, (String, Option<Stat>)>, String> {
    let mut paths: Vec<(PathBuf, Option<Stat>)> = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d).map_err(|e| format!("{}: {e}", d.display()))? {
            let e = e.map_err(|e| format!("{}: {e}", d.display()))?;
            // The listing says what each is, where asking each path would cost a call apiece; a
            // link is asked what it leads to.
            let kind = e
                .file_type()
                .map_err(|err| format!("{}: {err}", e.path().display()))?;
            let p = e.path();
            let folder = if kind.is_symlink() {
                p.is_dir()
            } else {
                kind.is_dir()
            };
            if folder {
                stack.push(p);
            } else if ![MARKER, MARKER_PART].map(|m| dir.join(m)).contains(&p) {
                // The listing gives a file's size and time too, on some systems for nothing.
                let meta = if kind.is_symlink() {
                    std::fs::metadata(&p).ok()
                } else {
                    e.metadata().ok()
                };
                paths.push((p, meta.as_ref().and_then(stat_of)));
            }
        }
    }
    let total = paths.len() as u64;
    progress(Step::Checking { done: 0, total });
    let recorded_stats = known.map(Fetched::stats_by_path).unwrap_or_default();
    let mut out = BTreeMap::new();
    for part in paths.chunks(BATCH) {
        let hashed = on_every(part, &|(p, stat): &(PathBuf, Option<Stat>)| {
            let rel = slashed(p.strip_prefix(dir).unwrap_or(p));
            let recorded = known.and_then(|f| {
                (stat.is_some() && recorded_stats.get(rel.as_str()) == stat.as_ref())
                    .then(|| f.files.get(&rel))
                    .flatten()
            });
            let hash = match recorded {
                Some(h) => h.clone(),
                None => hex(&std::fs::read(p).map_err(|e| format!("{}: {e}", p.display()))?),
            };
            Ok((rel, (hash, *stat)))
        })?;
        out.extend(hashed);
        progress(Step::Checking {
            done: out.len() as u64,
            total,
        });
    }
    Ok(out)
}

/// The files of fetched folder `dir` that are not as fetched: changed, added or taken away, and
/// each file's size and modified time now. Tells `progress` how many are checked. Unless `full`,
/// a file whose size and time are as fetched is taken to be so ([`hashes`]); a marker that
/// records none has every file read.
///
/// # Errors
/// A folder that won't read.
fn changes(
    dir: &Path,
    f: &Fetched,
    full: bool,
    progress: &mut Progress,
) -> Result<(Vec<String>, BTreeMap<String, Stat>), String> {
    let now = hashes(dir, (!full).then_some(f), progress)?;
    let mut out: Vec<String> = now
        .iter()
        .filter(|(p, (h, _))| f.files.get(*p) != Some(h))
        .map(|(p, _)| p.clone())
        .collect();
    out.extend(f.files.keys().filter(|p| !now.contains_key(*p)).cloned());
    out.sort();
    let stats = now
        .into_iter()
        .filter_map(|(p, (_, s))| Some((p, s?)))
        .collect();
    Ok((out, stats))
}

/// Commit `commit` of `remote` (release `release`'s, when it is one) unpacked into `dir`, made
/// whole before it takes `dir`'s place. Of the files `dir` has that `keep` says are as fetched,
/// those the commit has as they are are moved into the new folder rather than written again (on
/// any failure before it takes `dir`'s place, moved back), so an update writes only what changed.
/// What the player changed while the commit was downloaded is found before anything is done: then
/// all they changed is answered, the inner `Err`, and `dir` is as it was.
fn take(
    remote: &dyn Remote,
    branch: &str,
    release: Option<&str>,
    commit: &str,
    dir: &Path,
    keep: Option<&Keep>,
    progress: &mut Progress,
) -> Result<Result<(), Vec<String>>, String> {
    progress(Step::Downloading {
        done: 0,
        total: None,
    });
    let archive = remote.archive_reporting(commit, &mut |done, total| {
        progress(Step::Downloading { done, total });
    })?;
    // Nobody else writes in it from here on.
    let _alone = keep.map(|_| alone(dir)).transpose()?;
    recover(dir)?;
    let mut as_fetched = BTreeMap::new();
    let mut changed = Vec::new();
    if let Some(k) = keep {
        (changed, _) = changes(dir, k.fetched, k.full, &mut |_| {})?;
        if changed.iter().any(|p| k.changed.binary_search(p).is_err()) {
            return Ok(Err(changed));
        }
        // The files as fetched, but those the player changed, which the commit replaces.
        as_fetched.clone_from(&k.fetched.files);
        as_fetched.retain(|p, _| changed.binary_search(p).is_err());
    }
    let keep = keep.map(|_| &as_fetched);
    let (staging, old) = (staging_of(dir), old_of(dir));
    let mut moved = Vec::new();
    let made = (|| -> Result<(), String> {
        std::fs::create_dir_all(&staging).map_err(|e| format!("{}: {e}", staging.display()))?;
        let (files, kept) = unpack_reporting(&archive, &staging, keep, progress)?;
        if !files.contains_key("world.toml") {
            return Err(format!("{} holds no world.toml", remote.source()));
        }
        let total = files.len() as u64;
        let written = total - kept.len() as u64;
        let items = keep.map_or_else(Vec::new, |k| moves(&kept, &files, k, &changed));
        move_files(
            &items,
            dir,
            &staging,
            &mut moved,
            (written, total),
            progress,
        )?;
        let stats = stats_of(&staging, &files)?;
        let mut marker = Fetched {
            source: remote.source(),
            branch: branch.to_owned(),
            release: release.map(str::to_owned),
            commit: commit.to_owned(),
            files,
            stats: Vec::new(),
        };
        marker.stats = marker.stats_in_order(&stats);
        let text = serde_json::to_string(&marker).map_err(|e| e.to_string())?;
        keep_record(&staging, &text)?;
        if dir.exists() {
            if keep.is_none() {
                // It came while the download ran, and is somebody's.
                return Err(format!("There is already a folder {}.", dir.display()));
            }
            std::fs::rename(dir, &old).map_err(|e| format!("{}: {e}", dir.display()))?;
        }
        std::fs::rename(&staging, dir).map_err(|e| format!("{}: {e}", dir.display()))
    })();
    let mut whole = true;
    if made.is_err() {
        if old.exists() && !dir.exists() {
            whole = std::fs::rename(&old, dir).is_ok();
        }
        let total = moved.iter().map(|(_, n)| n).sum();
        let back = whole.then(|| {
            move_files(
                &moved,
                &staging,
                dir,
                &mut Vec::new(),
                (0, total),
                &mut |_| {},
            )
        });
        whole = back.is_some_and(|b| b.is_ok());
    }
    // What couldn't be put back is in them, until the world is next opened ([`recover`]).
    if whole {
        let _ = std::fs::remove_dir_all(&staging);
        let _ = std::fs::remove_dir_all(&old);
    }
    made.map(Ok)
}

/// The same into `dir`, which isn't there yet.
fn take_new(
    remote: &dyn Remote,
    branch: &str,
    release: Option<&str>,
    commit: &str,
    dir: &Path,
    progress: &mut Progress,
) -> Result<(), String> {
    take(remote, branch, release, commit, dir, None, progress).map(drop)
}

/// Fetch `offered` from `remote` into the folder for worlds `home`: its newest release (before its
/// first, its branch's newest commit), in a folder named for it, telling `progress` each step as it
/// goes. Answers its world file.
///
/// # Errors
/// A folder of that name already there, the remote's errors, a release that doesn't check, and an
/// archive that won't unpack or holds no world.
pub fn fetch(
    remote: &dyn Remote,
    offered: &Offered,
    home: &Path,
    progress: &mut Progress,
) -> Result<PathBuf, String> {
    let dir = home.join(offered.folder);
    recover(&dir)?;
    if dir.exists() {
        return Err(format!(
            "There is already a {} folder in {}.",
            offered.folder,
            home.display()
        ));
    }
    std::fs::create_dir_all(home).map_err(|e| format!("{}: {e}", home.display()))?;
    progress(Step::Looking);
    let (release, commit) = newest(remote, offered.branch)?;
    take_new(
        remote,
        offered.branch,
        release.as_deref(),
        &commit,
        &dir,
        progress,
    )?;
    Ok(dir.join("world.toml"))
}

/// Start a new world of the player's own in the new folder `dir` as a fork of `offered`: its newest
/// release (before its first, its branch's newest commit), every layer and row of it, with one
/// layer of the player's own on top, the patch `<yyyy-mm>-<key>` holding the pack `<key>`, where
/// the world's edits go. The folder's name is the world's key. Its patch is dated `today`
/// (`YYYY-MM-DD`), or the first day the world's layers allow when that is later: the base's month,
/// or the newest patch's date. The fork is the player's world, not a fetched one: it carries no
/// [`MARKER`], so Update never touches it. Answers its world file.
///
/// # Errors
/// A folder already there, a key the world has as a pack or patch name, the remote's errors, a
/// release that doesn't check, and an archive that won't unpack or holds no world repository.
pub fn fork(
    remote: &dyn Remote,
    offered: &Offered,
    dir: &Path,
    today: &str,
) -> Result<PathBuf, String> {
    let key = new_key(dir)?;
    let (release, commit) = newest(remote, offered.branch)?;
    let archive = remote.archive(&commit)?;
    let staging = dir.with_file_name(format!(".{key}-forking"));
    if staging.exists() {
        std::fs::remove_dir_all(&staging).map_err(|e| format!("{}: {e}", staging.display()))?;
    }
    let made = (|| -> Result<(), String> {
        std::fs::create_dir_all(&staging).map_err(|e| format!("{}: {e}", staging.display()))?;
        unpack(&archive, &staging)?;
        let from = match &release {
            Some(tag) => format!("{} {tag}", offered.name),
            None => format!("{} at {}", offered.name, &commit[..commit.len().min(10)]),
        };
        for (path, text) in own_layer(&staging, &key, &from, &remote.source(), today)? {
            let written = DiskStore.write(&path, text.as_bytes());
            written.map_err(|e| format!("{}: {e}", path.display()))?;
        }
        std::fs::rename(&staging, dir).map_err(|e| format!("{}: {e}", dir.display()))
    })();
    let _ = std::fs::remove_dir_all(&staging);
    made?;
    Ok(dir.join("world.toml"))
}

/// The key of the new world in the folder `dir`, which the folder's name is.
///
/// # Errors
/// A name that can't be a key, and a folder already there.
fn new_key(dir: &Path) -> Result<String, String> {
    let key = dir
        .file_name()
        .and_then(|n| n.to_str())
        .filter(|k| {
            !k.is_empty()
                && k.bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        })
        .ok_or_else(|| format!("{} cannot name a world.", dir.display()))?;
    if dir.exists() {
        return Err(format!(
            "There is already a {key} folder there. Choose another name."
        ));
    }
    Ok(key.to_owned())
}

/// The file beside a player's own copy of a world ([`own_copy`]) that says which release it was
/// made from. Where that is kept is said outside the copy ([`crate::lyceum_world::origins`]), which
/// can be given to others as it is.
pub const MADE_FROM: &str = "made-from.toml";

/// What [`MADE_FROM`] says.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct MadeFrom {
    /// The release's own key.
    pub world: String,
    /// The release, by its tag (`v0.3.0`); its branch's commit before the first.
    pub version: String,
    /// The address it was fetched from, and its commit there, to fetch it again by.
    pub source: String,
    pub commit: String,
}

/// What the world in the folder `dir` was made from, when it is somebody's own copy.
#[must_use]
pub fn made_from(dir: &Path) -> Option<MadeFrom> {
    toml::from_str(&std::fs::read_to_string(dir.join(MADE_FROM)).ok()?).ok()
}

/// The folder in the Library's folder for worlds that the releases somebody's own copy was made
/// from are kept in.
pub const RELEASES: &str = "releases";

/// The folder in `home` that holds the newest release of `offered` as it was published, fetched
/// when it isn't there yet. No two releases share a folder, and nothing updates or deletes one:
/// a copy made from it is compared with it later ([`MADE_FROM`]).
///
/// # Errors
/// The remote's errors, a release that doesn't check, and a folder of its name that isn't one.
fn keep_release(
    remote: &dyn Remote,
    offered: &Offered,
    home: &Path,
    progress: &mut Progress,
) -> Result<PathBuf, String> {
    progress(Step::Looking);
    let (release, commit) = newest(remote, offered.branch)?;
    let short = &commit[..commit.len().min(10)];
    let version = release.as_deref().unwrap_or(offered.branch);
    let dir = home.join(format!("{}-{version}-{short}", offered.folder));
    recover(&dir)?;
    match fetched(&dir) {
        Some(f) if f.commit == commit => return Ok(dir),
        None if !dir.exists() => {}
        _ => {
            return Err(format!(
                "{} is not a release the launcher fetched. Move that folder away and try again.",
                dir.display()
            ))
        }
    }
    std::fs::create_dir_all(home).map_err(|e| format!("{}: {e}", home.display()))?;
    take_new(
        remote,
        offered.branch,
        release.as_deref(),
        &commit,
        &dir,
        progress,
    )?;
    Ok(dir)
}

/// A release kept on this computer ([`keep_release`]).
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Kept {
    /// The release, by its tag (`v0.3.0`); its branch's name before the first.
    pub version: String,
    /// Its world file.
    pub world: PathBuf,
}

/// The newest release of `offered` kept in `home`, by its folder's name alone: what the folder holds
/// is too much to read each time it is asked.
#[must_use]
pub fn kept(offered: &Offered, home: &Path) -> Option<Kept> {
    newest_kept(offered, home, None)
}

/// The release `version` of `offered` kept in `home`, as [`kept`] finds the newest.
#[must_use]
pub fn kept_release(offered: &Offered, home: &Path, version: &str) -> Option<Kept> {
    newest_kept(offered, home, Some(version))
}

fn newest_kept(offered: &Offered, home: &Path, only: Option<&str>) -> Option<Kept> {
    let named = |name: &str| -> Option<String> {
        let (version, commit) = name
            .strip_prefix(offered.folder)?
            .strip_prefix('-')?
            .rsplit_once('-')?;
        let hex = commit.bytes().all(|b| b.is_ascii_hexdigit());
        (hex && !version.is_empty()).then(|| version.to_owned())
    };
    std::fs::read_dir(home)
        .ok()?
        .flatten()
        .filter_map(|e| {
            let version = named(e.file_name().to_str()?)?;
            if only.is_some_and(|only| only != version) {
                return None;
            }
            let world = e.path().join("world.toml");
            let written = std::fs::metadata(&world).ok()?.modified().ok();
            let order = (dereth_world_release::version(&version), written);
            Some((order, Kept { version, world }))
        })
        .max_by(|a, b| a.0.cmp(&b.0))
        .map(|(_, kept)| kept)
}

/// Whether `world` is the world file of a release kept in the Library, by where it is.
#[must_use]
pub fn is_kept(world: &Path) -> bool {
    let mut up = world.ancestors().skip(2).filter_map(Path::file_name);
    up.next().is_some_and(|n| n == RELEASES)
        && up.next().is_some_and(|n| n == crate::host_months::WORLDS)
}

/// Fetch the newest release of `offered` into `home` unless it is there.
///
/// # Errors
/// As [`keep_release`].
pub fn keep(
    remote: &dyn Remote,
    offered: &Offered,
    home: &Path,
    progress: &mut Progress,
) -> Result<Kept, String> {
    let dir = keep_release(remote, offered, home, progress)?;
    let version = kept(offered, home).map(|k| k.version);
    Ok(Kept {
        version: version.unwrap_or_default(),
        world: dir.join("world.toml"),
    })
}

/// Move the kept release `dir`, whose files somebody changed, out of the way of the release as it
/// was published, so that what they changed isn't lost.
fn set_aside(dir: &Path) -> Result<(), String> {
    let name = dir.file_name().unwrap_or_default().to_string_lossy();
    let aside = (1..1000)
        .map(|n| dir.with_file_name(format!("changed-{n}-{name}")))
        .find(|d| !d.exists())
        .ok_or_else(|| format!("{} can't be moved.", dir.display()))?;
    std::fs::rename(dir, &aside).map_err(|e| format!("{}: {e}", dir.display()))
}

/// Every file of the release `f`, kept in the folder `from`, copied into the new folder `into`.
/// `false` when one isn't as it was published, or isn't there.
///
/// # Errors
/// A file that won't write.
fn copy_release(
    f: &Fetched,
    from: &Path,
    into: &Path,
    progress: &mut Progress,
) -> Result<bool, String> {
    let files: Vec<(&String, &String)> = f.files.iter().collect();
    let folders: std::collections::BTreeSet<PathBuf> = files
        .iter()
        .filter_map(|(path, _)| into.join(path).parent().map(Path::to_path_buf))
        .collect();
    std::fs::create_dir_all(into).map_err(|e| format!("{}: {e}", into.display()))?;
    for folder in &folders {
        std::fs::create_dir_all(folder).map_err(|e| format!("{}: {e}", folder.display()))?;
    }
    let total = files.len() as u64;
    let mut done = 0;
    progress(Step::Copying { done, total });
    for batch in files.chunks(BATCH) {
        let same = on_every(batch, &|(path, hash)| {
            let Ok(bytes) = std::fs::read(from.join(path)) else {
                return Ok(false);
            };
            if hex(&bytes) != **hash {
                return Ok(false);
            }
            let to = into.join(path);
            std::fs::write(&to, bytes).map_err(|e| format!("{}: {e}", to.display()))?;
            Ok(true)
        })?;
        if same.contains(&false) {
            return Ok(false);
        }
        done += batch.len() as u64;
        progress(Step::Copying { done, total });
    }
    Ok(true)
}

/// Make a copy of `offered` the player's own world in the new folder `dir`, called `title`: every
/// file of its newest release as it is, but for the world's key, which is the folder's name, and
/// its title. Changes go into the months themselves, so no layer is added. The release is kept as it
/// was in `home` ([`keep_release`]), fetched only the first time, and [`MADE_FROM`] in the copy says
/// so. The copy is the player's: it carries no [`MARKER`], so Update never touches it. Answers its
/// world file.
///
/// # Errors
/// A folder already there, the world's own key, the remote's errors, a release that doesn't check,
/// and files that won't write.
pub fn own_copy(
    remote: &dyn Remote,
    offered: &Offered,
    home: &Path,
    dir: &Path,
    title: &str,
    progress: &mut Progress,
) -> Result<PathBuf, String> {
    let key = new_key(dir)?;
    let release = keep_release(remote, offered, home, progress)?;
    let said = || format!("{} is not a release any more.", release.display());
    let f = fetched(&release).ok_or_else(said)?;
    let staging = dir.with_file_name(format!(".{key}-copying"));
    let clear = || match staging.exists() {
        true => {
            std::fs::remove_dir_all(&staging).map_err(|e| format!("{}: {e}", staging.display()))
        }
        false => Ok(()),
    };
    clear()?;
    let made = (|| -> Result<(), String> {
        if !copy_release(&f, &release, &staging, progress)? {
            // Somebody changed the release's own files: it is fetched again as published, and what
            // they changed is kept beside it.
            set_aside(&release)?;
            let tag = f.release.as_deref();
            take_new(remote, &f.branch, tag, &f.commit, &release, progress)?;
            clear()?;
            if !copy_release(&f, &release, &staging, progress)? {
                return Err(format!("{} can't be read.", release.display()));
            }
        }
        let path = staging.join("world.toml");
        let text = std::fs::read_to_string(&path).map_err(|e| e.to_string())?;
        let mut world: toml_edit::DocumentMut = text
            .parse()
            .map_err(|e| format!("{}: world.toml: {e}", f.source))?;
        let official = world.get("key").and_then(toml_edit::Item::as_str);
        let official = official.unwrap_or_default().to_owned();
        if official == key {
            return Err(format!("{key} is the official world. Choose another name."));
        }
        world["key"] = toml_edit::value(&key);
        world["title"] = toml_edit::value(title);
        let written = DiskStore.write(&path, world.to_string().as_bytes());
        written.map_err(|e| e.to_string())?;
        let from = MadeFrom {
            world: official,
            version: f.version(),
            source: f.source.clone(),
            commit: f.commit.clone(),
        };
        let says = toml::to_string(&from).map_err(|e| e.to_string())?;
        let head = "# The release this world was copied from, which its changes are told by. Keep this file.\n";
        let written = DiskStore.write(&staging.join(MADE_FROM), format!("{head}{says}").as_bytes());
        written.map_err(|e| e.to_string())?;
        let its = release.join("world.toml");
        crate::lyceum_world::origins()?.keep(&dir.join("world.toml"), &key, &from.world, &its)?;
        std::fs::rename(&staging, dir).map_err(|e| format!("{}: {e}", dir.display()))
    })();
    let _ = clear();
    made?;
    Ok(dir.join("world.toml"))
}

/// The files that make world repository `root` the player's world `key`, forked from `from`
/// (`New Dereth v0.1.0`, at address `source`): its world file with the key and the player's layer
/// at the end of its lineage, and that layer's patch, notes and empty pack, as a world builder's
/// New Patch writes them.
fn own_layer(
    root: &Path,
    key: &str,
    from: &str,
    source: &str,
    today: &str,
) -> Result<Vec<(PathBuf, String)>, String> {
    let world_path = root.join("world.toml");
    let text = std::fs::read_to_string(&world_path)
        .map_err(|_| format!("{source} holds no world.toml"))?;
    let mut world: toml_edit::DocumentMut = text
        .parse()
        .map_err(|e| format!("{source}: world.toml: {e}"))?;
    let lineage: Vec<String> = world
        .get("lineage")
        .and_then(toml_edit::Item::as_array)
        .ok_or_else(|| format!("{source} is no world repository: its world.toml has no lineage"))?
        .iter()
        .filter_map(|v| v.as_str().map(str::to_owned))
        .collect();
    // Every pack the world has, the base's and each patch's, by name: no two may share one.
    let mut packs: Vec<String> = world
        .get("packs")
        .and_then(toml_edit::Item::as_array)
        .map(|a| {
            a.iter()
                .filter_map(|v| v.as_str())
                .map(|p| p.rsplit('/').next().unwrap_or(p).to_owned())
                .collect()
        })
        .unwrap_or_default();
    // The first day the player's layer may take: the base's month, then each patch's date.
    let mut first = world
        .get("base")
        .and_then(|b| b.get("month"))
        .and_then(toml_edit::Item::as_str)
        .map(|m| format!("{m}-01"))
        .unwrap_or_default();
    for id in &lineage {
        let path = root.join("patches").join(id).join("patch.toml");
        let patch: toml::Table = std::fs::read_to_string(&path)
            .ok()
            .and_then(|t| toml::from_str(&t).ok())
            .ok_or_else(|| format!("{source}: patches/{id}/patch.toml does not read"))?;
        if let Some(date) = patch.get("date").and_then(toml::Value::as_str) {
            first = first.max(date.to_owned());
        }
        if let Some(list) = patch.get("packs").and_then(toml::Value::as_array) {
            packs.extend(
                list.iter()
                    .filter_map(toml::Value::as_str)
                    .map(str::to_owned),
            );
        }
    }
    if packs.iter().any(|p| p == key) {
        return Err(format!(
            "{from} has a pack called {key}. Choose another name."
        ));
    }
    let date = first.max(today.to_owned());
    let id = format!("{}-{key}", &date[..7.min(date.len())]);
    if lineage.contains(&id) {
        return Err(format!("{from} has a patch {id}. Choose another name."));
    }
    let q = |s: &str| toml::Value::String(s.to_owned()).to_string();
    world["key"] = toml_edit::value(key);
    world["lineage"]
        .as_array_mut()
        .ok_or("world.toml's lineage is not a list")?
        .push(id.as_str());
    let after = lineage.last().map_or("", String::as_str);
    let dir = root.join("patches").join(&id);
    Ok(vec![
        (
            world_path,
            format!(
                "# {key}: a world of your own, forked from {from} ({source}). Your changes go in\n\
                 # the last layer, {id}.\n{world}"
            ),
        ),
        (
            dir.join("patch.toml"),
            format!(
                "id = {}\ntitle = {}\ndate = {}\nafter = {}\npacks = [{}]\n",
                q(&id),
                q(key),
                q(&date),
                q(after),
                q(key)
            ),
        ),
        (dir.join("NOTES.md"), format!("# {key}\n")),
        (
            dir.join("packs").join(key).join("pack.toml"),
            format!("name = {}\nversion = \"1\"\n", q(key)),
        ),
    ])
}

/// Today's date in UTC, `YYYY-MM-DD`.
#[must_use]
pub fn today() -> String {
    let days = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() / 86_400);
    // The civil date of a day count from 1970-01-01 (Howard Hinnant's days-to-civil).
    let z = i64::try_from(days).unwrap_or(0) + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02}")
}

/// What [`update`] did.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Updated {
    /// The folder is at the newest release (or, before the first, the branch's newest commit)
    /// already.
    Current {
        commit: String,
        release: Option<String>,
    },
    /// It was brought from one commit to the other, release `release`'s when it is one.
    Moved {
        from: String,
        to: String,
        release: Option<String>,
    },
}

/// Keeps `text` as the record of what was fetched into `dir`, whole or not at all, also when the power
/// goes: without it the release would be taken for the person's own.
fn keep_record(dir: &Path, text: &str) -> Result<(), String> {
    let part = dir.join(MARKER_PART);
    // One that was never finished is in the way of the next.
    let _ = std::fs::remove_file(&part);
    let kept = DiskStore.replace(&dir.join(MARKER), &part, text.as_bytes());
    kept.map_err(|e| {
        let _ = std::fs::remove_file(&part);
        e.to_string()
    })
}

/// Bring fetched folder `dir` up to the newest release of `remote` (before its first, its
/// branch's newest commit), telling `progress` each step as it goes. While any of its files is not
/// as fetched, it is left as it is and answered with them (the inner `Err`), unless `overwrite`,
/// once the player has said those changes may go: then the newest release replaces it, even one at
/// that release already. What they change while it is downloaded is answered in the same way. Its files are read once, and only those whose size or modified time is
/// not as fetched, unless `full_check` or the folder's record predates those ([`changes`]); a
/// record without them, of a folder found as fetched, gets them.
///
/// # Errors
/// A folder that wasn't fetched, the remote's errors, and a release that doesn't check.
pub fn update(
    remote: &dyn Remote,
    dir: &Path,
    overwrite: bool,
    full_check: bool,
    progress: &mut Progress,
) -> Result<Result<Updated, Vec<String>>, String> {
    recover(dir)?;
    let f =
        fetched(dir).ok_or_else(|| format!("{} was not fetched by the launcher", dir.display()))?;
    let (changed, stats) = changes(dir, &f, full_check, progress)?;
    if !changed.is_empty() && !overwrite {
        return Ok(Err(changed));
    }
    progress(Step::Looking);
    let (release, commit) = newest(remote, &f.branch)?;
    if commit == f.commit && changed.is_empty() {
        // The same files, now a release's, or as they were with their sizes and times now: only
        // the record says so.
        let stats = f.stats_in_order(&stats);
        if release != f.release || stats != f.stats {
            let marker = Fetched {
                release: release.clone(),
                stats,
                ..f
            };
            let text = serde_json::to_string(&marker).map_err(|e| e.to_string())?;
            keep_record(dir, &text)?;
        }
        return Ok(Ok(Updated::Current { commit, release }));
    }
    let taken = take(
        remote,
        &f.branch,
        release.as_deref(),
        &commit,
        dir,
        Some(&Keep {
            fetched: &f,
            changed: &changed,
            full: full_check,
        }),
        progress,
    )?;
    Ok(taken.map(|()| Updated::Moved {
        from: f.commit,
        to: commit,
        release,
    }))
}

#[cfg(test)]
pub(crate) mod tests {
    //! Behaviour: none (tooling: the launcher fetching a world repository for the player)
    use super::*;
    use std::cell::RefCell;

    /// [`super::fetch`], nothing told of how it goes.
    fn fetch(remote: &dyn Remote, offered: &Offered, home: &Path) -> Result<PathBuf, String> {
        super::fetch(remote, offered, home, &mut |_| {})
    }

    /// [`super::update`] of a folder the player has not said may lose its changes: one with any is
    /// refused, naming them.
    fn update(remote: &dyn Remote, dir: &Path) -> Result<Updated, String> {
        super::update(remote, dir, false, false, &mut |_| {})?
            .map_err(|changed| format!("changed here: {}", changed.join(", ")))
    }

    /// [`super::update`] over the player's own changes.
    fn update_overwriting(remote: &dyn Remote, dir: &Path) -> Result<Updated, String> {
        super::update(remote, dir, true, false, &mut |_| {})?
            .map_err(|changed| format!("changed here: {}", changed.join(", ")))
    }

    /// A commit as a test has it: its id, and each file's path and text.
    type Commit = (String, Vec<(&'static str, &'static str)>);

    /// A release as a test has it: its tag, the commit it tags, and the release its manifest says
    /// it is.
    type Release = (String, String, String);

    /// A repository as a test has it: its branch's commits and its releases, newest last.
    pub(crate) struct Fake {
        commits: RefCell<Vec<Commit>>,
        releases: RefCell<Vec<Release>>,
    }

    impl Fake {
        pub(crate) fn new(files: Vec<(&'static str, &'static str)>) -> Self {
            Self {
                commits: RefCell::new(vec![(format!("{:040x}", 1), files)]),
                releases: RefCell::new(Vec::new()),
            }
        }
        pub(crate) fn commit(&self, files: Vec<(&'static str, &'static str)>) {
            let mut c = self.commits.borrow_mut();
            let n = c.len() + 1;
            c.push((format!("{n:040x}"), files));
        }
        /// Release the branch's newest commit as `tag`, its manifest saying it is `says`.
        fn release_as(&self, tag: &str, says: &str) {
            let head = self.head("main").unwrap();
            self.releases
                .borrow_mut()
                .push((tag.to_owned(), head, says.to_owned()));
        }
        pub(crate) fn release(&self, tag: &str) {
            self.release_as(tag, tag);
        }
        fn manifest(says: &str) -> String {
            format!(
                "{{\"format\": 2, \"world\": \"a-world\", \"release\": \"{says}\", \"layers\": []}}"
            )
        }
    }

    impl crate::host_world::Releases for Fake {
        fn release(&self, repository: &str, tag: Option<&str>) -> Result<String, String> {
            assert_eq!(repository, "example/a-world");
            let releases = self.releases.borrow();
            let (tag, _, says) = match tag {
                Some(t) => releases.iter().find(|r| r.0 == t),
                None => releases.last(),
            }
            .ok_or("not found (HTTP 404)")?;
            let manifest = Self::manifest(says);
            Ok(serde_json::json!({
                "tag_name": tag,
                "body": "",
                "assets": [{
                    "name": dereth_world_release::MANIFEST,
                    "browser_download_url": format!("fake:{tag}"),
                    "digest": format!("sha256:{}", hex(manifest.as_bytes())),
                }],
            })
            .to_string())
        }
        fn bytes(&self, url: &str, _limit: u64) -> Result<Vec<u8>, String> {
            let tag = url.strip_prefix("fake:").ok_or("not the stand-in's")?;
            let releases = self.releases.borrow();
            let (_, _, says) = releases.iter().find(|r| r.0 == tag).ok_or("no release")?;
            Ok(Self::manifest(says).into_bytes())
        }
    }

    impl Remote for Fake {
        fn head(&self, branch: &str) -> Result<String, String> {
            (branch == "main")
                .then(|| self.commits.borrow().last().unwrap().0.clone())
                .ok_or_else(|| format!("no branch {branch}"))
        }
        fn tags(&self) -> Result<BTreeMap<String, String>, String> {
            Ok(self
                .releases
                .borrow()
                .iter()
                .map(|(t, c, _)| (t.clone(), c.clone()))
                .collect())
        }
        fn releases(&self) -> (&dyn crate::host_world::Releases, String) {
            (self, "example/a-world".into())
        }
        /// The archive of `commit`, said to be downloaded in two halves, as a download says how
        /// far it has got.
        fn archive_reporting(
            &self,
            commit: &str,
            progress: &mut dyn FnMut(u64, Option<u64>),
        ) -> Result<Vec<u8>, String> {
            let commits = self.commits.borrow();
            let (_, files) = commits
                .iter()
                .find(|(c, _)| c == commit)
                .ok_or("no such commit")?;
            let mut out = Vec::new();
            {
                let gz = flate2::write::GzEncoder::new(&mut out, flate2::Compression::fast());
                let mut tar = tar::Builder::new(gz);
                for (path, text) in files {
                    let mut h = tar::Header::new_gnu();
                    h.set_size(text.len() as u64);
                    h.set_mode(0o644);
                    h.set_cksum();
                    tar.append_data(&mut h, format!("repo-{commit}/{path}"), text.as_bytes())
                        .unwrap();
                }
                tar.into_inner().unwrap().finish().unwrap();
            }
            let size = out.len() as u64;
            progress(size / 2, Some(size));
            progress(size, Some(size));
            Ok(out)
        }
        fn source(&self) -> String {
            "https://example.invalid/a-world".into()
        }
    }

    /// New Dereth's world is offered to fetch only while the launcher offers New Dereth; one
    /// fetched already is still brought up to date.
    #[test]
    fn new_dereths_world_is_offered_to_fetch_only_while_new_dereth_is_offered() {
        assert_eq!(offered(true), [DERETH, NEW_DERETH]);
        assert_eq!(offered(false), [DERETH]);
        assert!(OFFERED.contains(&NEW_DERETH), "updated when fetched before");
        assert_eq!(
            NEW_DERETH.about,
            "The official New Dereth world database. Open and edit with Lyceum and contribute your changes back to the community!"
        );
    }

    const WORLD: &str = "format_version = 1\nkey = \"a-world\"\nera = \"newdereth\"\npacks = [\"base/emergence\"]\nlineage = []\n";

    fn home(tag: &str) -> PathBuf {
        let d =
            std::env::temp_dir().join(format!("launcher-world-repos-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    /// From a launcher with no repository, fetching one that has no release yet gives a folder of
    /// the branch's newest commit in the folder for worlds, which the Lyceum page lists and opens
    /// as a world repository, and which says what it was fetched from, at which commit, and that it
    /// is no release.
    #[test]
    fn before_its_first_release_fetching_a_world_repository_gives_its_branchs_newest_files() {
        let home = home("fetch");
        let remote = Fake::new(vec![
            ("world.toml", WORLD),
            ("base/emergence/pack.toml", "name = \"emergence\"\n"),
        ]);
        remote.commit(vec![
            ("world.toml", WORLD),
            (
                "base/emergence/pack.toml",
                "name = \"emergence\"\nversion = \"2\"\n",
            ),
        ]);
        let world = fetch(&remote, &NEW_DERETH, &home).unwrap();
        assert_eq!(world, home.join("New Dereth").join("world.toml"));
        assert!(crate::lyceum_world::is_repository(&world));
        assert_eq!(
            std::fs::read_to_string(home.join("New Dereth/base/emergence/pack.toml")).unwrap(),
            "name = \"emergence\"\nversion = \"2\"\n",
            "the newest commit's"
        );
        let f = fetched(&home.join("New Dereth")).unwrap();
        assert_eq!(f.commit, format!("{:040x}", 2));
        assert_eq!(f.release, None);
        assert_eq!(f.version(), "main at 0000000000");
        assert_eq!(f.files.len(), 2);
        assert!(changes(&home.join("New Dereth"), &f, true, &mut |_| {})
            .unwrap()
            .0
            .is_empty());
        let listed = crate::components::list_worlds(Some(&home), &[]);
        assert!(
            listed.iter().any(|(w, mine)| *w == world && *mine),
            "{listed:?}"
        );
        // A second fetch finds the folder there.
        assert!(fetch(&remote, &NEW_DERETH, &home)
            .unwrap_err()
            .contains("already"));
        let _ = std::fs::remove_dir_all(&home);
    }

    /// Before the repository's first release, an update takes the branch's newest commit when
    /// every file is as fetched (a file the new commit drops goes), says so when there is nothing
    /// newer, and refuses, naming the files and touching nothing, when any was changed or added.
    #[test]
    fn an_update_fast_forwards_an_unchanged_folder_and_refuses_one_with_local_changes() {
        let home = home("update");
        let remote = Fake::new(vec![
            ("world.toml", WORLD),
            ("base/emergence/old.toml", "[[weenie]]\nclass = 1\n"),
        ]);
        let world = fetch(&remote, &NEW_DERETH, &home).unwrap();
        let dir = world.parent().unwrap();
        assert_eq!(
            update(&remote, dir).unwrap(),
            Updated::Current {
                commit: format!("{:040x}", 1),
                release: None,
            }
        );
        remote.commit(vec![
            ("world.toml", WORLD),
            ("base/emergence/new.toml", "[[weenie]]\nclass = 2\n"),
        ]);
        // A change of the player's own stops it, and nothing is touched.
        std::fs::write(
            dir.join("base/emergence/mine.toml"),
            "[[weenie]]\nclass = 3\n",
        )
        .unwrap();
        let refused = update(&remote, dir).unwrap_err();
        assert!(refused.contains("base/emergence/mine.toml"), "{refused}");
        assert!(dir.join("base/emergence/old.toml").exists());
        assert_eq!(fetched(dir).unwrap().commit, format!("{:040x}", 1));
        std::fs::remove_file(dir.join("base/emergence/mine.toml")).unwrap();

        assert_eq!(
            update(&remote, dir).unwrap(),
            Updated::Moved {
                from: format!("{:040x}", 1),
                to: format!("{:040x}", 2),
                release: None,
            }
        );
        assert!(dir.join("base/emergence/new.toml").exists());
        assert!(
            !dir.join("base/emergence/old.toml").exists(),
            "dropped upstream"
        );
        assert_eq!(fetched(dir).unwrap().commit, format!("{:040x}", 2));
        let _ = std::fs::remove_dir_all(&home);
    }

    fn files(n: &'static str) -> Vec<(&'static str, &'static str)> {
        vec![("world.toml", WORLD), ("base/emergence/pack.toml", n)]
    }

    fn at(n: u32) -> String {
        format!("{n:040x}")
    }

    /// Each step a fetch or an update told, its kind once for each run of it, and the last word
    /// of each that counts.
    #[derive(Default)]
    struct Told {
        steps: Vec<Step>,
    }

    impl Told {
        fn kinds(&self) -> Vec<&'static str> {
            let mut out: Vec<&'static str> = Vec::new();
            for s in &self.steps {
                let k = s.words();
                if out.last() != Some(&k) {
                    out.push(k);
                }
            }
            out
        }
        fn last(&self, words: &str) -> Option<Step> {
            self.steps
                .iter()
                .rev()
                .find(|s| s.words() == words)
                .copied()
        }
        /// Whether every step of the kind `words` says no less than the one before it.
        fn rising(&self, words: &str) -> bool {
            let done = |s: &Step| match *s {
                Step::Checking { done, .. }
                | Step::Unpacking { done, .. }
                | Step::Copying { done, .. }
                | Step::Downloading { done, .. } => done,
                Step::Looking => 0,
            };
            let of: Vec<u64> = self
                .steps
                .iter()
                .filter(|s| s.words() == words)
                .map(done)
                .collect();
            of.windows(2).all(|w| w[0] <= w[1])
        }
    }

    /// A fetch says it looks for the newest release, downloads it and unpacks it, in that order,
    /// and each count reaches its end; an update checks the player's files first, and reads them
    /// once; one held off by the player's changes goes no further.
    #[test]
    fn fetching_and_updating_say_each_step_in_order_and_reach_the_end() {
        let home = home("steps");
        let remote = Fake::new(files("one"));
        remote.release("v0.1.0");
        let mut told = Told::default();
        let world = super::fetch(&remote, &NEW_DERETH, &home, &mut |s| told.steps.push(s)).unwrap();
        let dir = world.parent().unwrap();
        assert_eq!(
            told.kinds(),
            ["Looking for the newest release", "Downloading", "Unpacking"]
        );
        let Some(Step::Downloading {
            done,
            total: Some(total),
        }) = told.last("Downloading")
        else {
            panic!("no download said: {:?}", told.steps)
        };
        assert_eq!(done, total);
        assert_eq!(
            told.last("Unpacking"),
            Some(Step::Unpacking { done: 2, total: 2 })
        );
        assert!(told.rising("Downloading") && told.rising("Unpacking"));

        remote.commit(files("two"));
        remote.release("v0.2.0");
        let mut told = Told::default();
        let updated =
            super::update(&remote, dir, false, false, &mut |s| told.steps.push(s)).unwrap();
        assert!(matches!(updated, Ok(Updated::Moved { .. })), "{updated:?}");
        assert_eq!(
            told.kinds(),
            [
                "Checking your files",
                "Looking for the newest release",
                "Downloading",
                "Unpacking"
            ]
        );
        assert_eq!(
            told.last("Checking your files"),
            Some(Step::Checking { done: 2, total: 2 })
        );
        assert_eq!(
            told.steps
                .iter()
                .filter(|s| matches!(s, Step::Checking { done: 0, .. }))
                .count(),
            1,
            "the files are read once"
        );

        // Current already: it checks and looks, and goes no further.
        let mut told = Told::default();
        super::update(&remote, dir, false, false, &mut |s| told.steps.push(s))
            .unwrap()
            .unwrap();
        assert_eq!(
            told.kinds(),
            ["Checking your files", "Looking for the newest release"]
        );

        // The player's change holds it off after the check, naming the file.
        std::fs::write(dir.join("base/emergence/pack.toml"), "mine").unwrap();
        remote.commit(files("three"));
        remote.release("v0.3.0");
        let mut told = Told::default();
        let held = super::update(&remote, dir, false, false, &mut |s| told.steps.push(s)).unwrap();
        assert_eq!(held, Err(vec!["base/emergence/pack.toml".to_owned()]));
        assert_eq!(told.kinds(), ["Checking your files"]);
        let _ = std::fs::remove_dir_all(&home);
    }

    /// A long-ago time, which a file keeps when it is moved and loses when it is written.
    fn long_ago() -> std::time::SystemTime {
        std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_000_000_000)
    }

    fn set_long_ago(p: &Path) {
        std::fs::File::options()
            .write(true)
            .open(p)
            .unwrap()
            .set_modified(long_ago())
            .unwrap();
    }

    fn written_since(p: &Path) -> bool {
        std::fs::metadata(p).unwrap().modified().unwrap() != long_ago()
    }

    /// An update writes only the files the newer release changed or added: one it has as it was is
    /// kept, not written again, a changed one takes its new bytes, a dropped one goes, and the
    /// folder is then as fetched; the files are all said as unpacked.
    #[test]
    fn an_update_writes_only_the_files_that_changed() {
        let home = home("changed-only");
        let remote = Fake::new(vec![
            ("world.toml", WORLD),
            ("base/emergence/same.toml", "[[weenie]]\nclass = 1\n"),
            ("base/emergence/changed.toml", "[[weenie]]\nclass = 2\n"),
            ("base/emergence/dropped.toml", "[[weenie]]\nclass = 3\n"),
            ("base/untouched/a.toml", "[[weenie]]\nclass = 5\n"),
            ("base/untouched/deep/b.toml", "[[weenie]]\nclass = 6\n"),
        ]);
        let world = fetch(&remote, &NEW_DERETH, &home).unwrap();
        let dir = world.parent().unwrap();
        for f in ["world.toml", "same.toml", "changed.toml"] {
            let p = if f == "world.toml" {
                dir.join(f)
            } else {
                dir.join("base/emergence").join(f)
            };
            set_long_ago(&p);
        }
        remote.commit(vec![
            ("world.toml", WORLD),
            ("base/emergence/same.toml", "[[weenie]]\nclass = 1\n"),
            ("base/emergence/changed.toml", "[[weenie]]\nclass = 20\n"),
            ("base/added/new.toml", "[[weenie]]\nclass = 4\n"),
            ("base/untouched/a.toml", "[[weenie]]\nclass = 5\n"),
            ("base/untouched/deep/b.toml", "[[weenie]]\nclass = 6\n"),
        ]);
        let mut told = Vec::new();
        let updated = super::update(&remote, dir, false, false, &mut |s| told.push(s)).unwrap();
        assert!(matches!(updated, Ok(Updated::Moved { .. })), "{updated:?}");

        let em = dir.join("base/emergence");
        assert!(!written_since(&dir.join("world.toml")), "kept");
        assert!(!written_since(&em.join("same.toml")), "kept");
        assert!(written_since(&em.join("changed.toml")));
        assert_eq!(
            std::fs::read_to_string(em.join("changed.toml")).unwrap(),
            "[[weenie]]\nclass = 20\n"
        );
        assert!(dir.join("base/added/new.toml").exists());
        assert!(!em.join("dropped.toml").exists());
        assert_eq!(
            std::fs::read_to_string(dir.join("base/untouched/deep/b.toml")).unwrap(),
            "[[weenie]]\nclass = 6\n"
        );
        assert_eq!(
            told.iter()
                .rev()
                .find(|s| matches!(s, Step::Unpacking { .. })),
            Some(&Step::Unpacking { done: 6, total: 6 })
        );
        // Every file is as the record says it was fetched.
        assert!(
            matches!(update(&remote, dir).unwrap(), Updated::Current { .. }),
            "as fetched"
        );
        let _ = std::fs::remove_dir_all(&home);
    }

    /// The files an update keeps are moved a whole folder at a time where every file of the folder,
    /// old and new, is kept, and one by one elsewhere: never a folder that a changed, added or
    /// dropped file is in, or one holding a file the player changed or added.
    #[test]
    fn kept_files_move_by_their_highest_folder_whose_every_file_is_kept() {
        let map = |paths: &[&str]| -> BTreeMap<String, String> {
            paths
                .iter()
                .map(|p| ((*p).to_owned(), "h".to_owned()))
                .collect()
        };
        let old = map(&[
            "world.toml",
            "base/a/x.toml",
            "base/a/deep/y.toml",
            "base/b/x.toml",
            "base/b/gone.toml",
            "base/c/x.toml",
            "base/d/x.toml",
            "patches/p/x.toml",
        ]);
        let new = map(&[
            "world.toml",
            "base/a/x.toml",
            "base/a/deep/y.toml",
            "base/b/x.toml",
            "base/c/x.toml",
            "base/c/added.toml",
            "base/d/x.toml",
            "patches/p/x.toml",
        ]);
        let kept: Vec<String> = [
            "base/a/deep/y.toml",
            "base/a/x.toml",
            "base/b/x.toml",
            "base/c/x.toml",
            "base/d/x.toml",
            "patches/p/x.toml",
            "world.toml",
        ]
        .map(str::to_owned)
        .to_vec();
        let changed = ["base/d/mine.toml".to_owned()];
        assert_eq!(
            moves(&kept, &new, &old, &changed),
            [
                ("base/a".to_owned(), 2),
                ("base/b/x.toml".to_owned(), 1),
                ("base/c/x.toml".to_owned(), 1),
                ("base/d/x.toml".to_owned(), 1),
                ("patches".to_owned(), 1),
                ("world.toml".to_owned(), 1),
            ]
        );
    }

    /// [`super::update`] with the check that reads every file.
    fn update_checking_all(remote: &dyn Remote, dir: &Path) -> Result<Updated, String> {
        super::update(remote, dir, false, true, &mut |_| {})?
            .map_err(|changed| format!("changed here: {}", changed.join(", ")))
    }

    /// `p` written with `text`, its modified time put back as it was.
    fn write_keeping_time(p: &Path, text: &str) {
        let was = std::fs::metadata(p).unwrap().modified().unwrap();
        std::fs::write(p, text).unwrap();
        std::fs::File::options()
            .write(true)
            .open(p)
            .unwrap()
            .set_modified(was)
            .unwrap();
    }

    #[test]
    fn a_record_is_kept_whole_over_one_that_was_cut_off_and_leaves_nothing_when_it_cant_be() {
        let home = home("record");
        let dir = home.join("world");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(MARKER_PART), "{\"sour").unwrap();
        keep_record(&dir, "{}").unwrap();
        assert_eq!(std::fs::read_to_string(dir.join(MARKER)).unwrap(), "{}");
        assert!(!dir.join(MARKER_PART).exists());
        // Something else has its place.
        std::fs::remove_file(dir.join(MARKER)).unwrap();
        std::fs::create_dir_all(dir.join(MARKER).join("in the way")).unwrap();
        assert!(keep_record(&dir, "{}").is_err());
        assert!(!dir.join(MARKER_PART).exists());
        let _ = std::fs::remove_dir_all(&home);
    }

    /// A fetch records each file's size and modified time, and a file touched since (its time
    /// moved, its bytes as they were) is still found as fetched; the record takes its new time.
    #[test]
    fn a_file_touched_but_unchanged_is_found_as_fetched() {
        let home = home("stats-touched");
        let remote = Fake::new(files("one"));
        let world = fetch(&remote, &NEW_DERETH, &home).unwrap();
        let dir = world.parent().unwrap();
        let f = fetched(dir).unwrap();
        assert_eq!(
            f.stats_by_path().into_keys().collect::<Vec<_>>(),
            f.files.keys().map(String::as_str).collect::<Vec<_>>(),
            "every file's size and time"
        );
        let pack = dir.join("base/emergence/pack.toml");
        set_long_ago(&pack);
        assert!(matches!(
            update(&remote, dir).unwrap(),
            Updated::Current { .. }
        ));
        let now = fetched(dir).unwrap().stats_by_path()["base/emergence/pack.toml"];
        assert_eq!(
            now,
            stat_of(&std::fs::metadata(&pack).unwrap()).unwrap(),
            "the record takes the new time"
        );
        let _ = std::fs::remove_dir_all(&home);
    }

    /// A file changed with its modified time put back is found by its size when that changed. The
    /// check's limit: one changed to the same size with its time put back is missed, and only the
    /// check that reads every file finds it.
    #[test]
    fn a_file_changed_with_its_time_put_back_is_found_by_its_size_or_a_full_check() {
        let home = home("stats-kept-time");
        let remote = Fake::new(files("one"));
        let world = fetch(&remote, &NEW_DERETH, &home).unwrap();
        let dir = world.parent().unwrap();
        let pack = dir.join("base/emergence/pack.toml");

        write_keeping_time(&pack, "three");
        let refused = update(&remote, dir).unwrap_err();
        assert!(refused.contains("base/emergence/pack.toml"), "{refused}");

        write_keeping_time(&pack, "two");
        assert!(
            matches!(update(&remote, dir).unwrap(), Updated::Current { .. }),
            "missed: its size and time are as fetched"
        );
        let refused = update_checking_all(&remote, dir).unwrap_err();
        assert!(refused.contains("base/emergence/pack.toml"), "{refused}");
        let _ = std::fs::remove_dir_all(&home);
    }

    /// A folder fetched before the launcher recorded sizes and times has every file read, so a
    /// change no size or time shows is found; one found as fetched has its record given them.
    #[test]
    fn a_record_without_sizes_and_times_has_every_file_read_and_then_gets_them() {
        let home = home("stats-old-marker");
        let remote = Fake::new(files("one"));
        let world = fetch(&remote, &NEW_DERETH, &home).unwrap();
        let dir = world.parent().unwrap();
        let old_marker = |dir: &Path| {
            let f = Fetched {
                stats: Vec::new(),
                ..fetched(dir).unwrap()
            };
            let text = serde_json::to_string(&f).unwrap();
            assert!(!text.contains("stats"), "as an older launcher wrote it");
            std::fs::write(dir.join(MARKER), text).unwrap();
        };

        old_marker(dir);
        let pack = dir.join("base/emergence/pack.toml");
        write_keeping_time(&pack, "two");
        let refused = update(&remote, dir).unwrap_err();
        assert!(refused.contains("base/emergence/pack.toml"), "{refused}");

        write_keeping_time(&pack, "one");
        old_marker(dir);
        assert!(matches!(
            update(&remote, dir).unwrap(),
            Updated::Current { .. }
        ));
        let f = fetched(dir).unwrap();
        assert_eq!(
            f.stats_by_path().len(),
            f.files.len(),
            "the record has them now"
        );
        let _ = std::fs::remove_dir_all(&home);
    }

    /// A file the player changed is written again from the release they said may replace it, even
    /// when the release has it as it was fetched.
    #[test]
    fn an_update_over_the_players_changes_writes_the_files_they_changed() {
        let home = home("changed-only-overwrite");
        let remote = Fake::new(files("one"));
        let world = fetch(&remote, &NEW_DERETH, &home).unwrap();
        let dir = world.parent().unwrap();
        std::fs::write(dir.join("world.toml"), "mine").unwrap();
        remote.commit(files("two"));
        update_overwriting(&remote, dir).unwrap();
        assert_eq!(
            std::fs::read_to_string(dir.join("world.toml")).unwrap(),
            WORLD
        );
        assert!(matches!(
            update(&remote, dir).unwrap(),
            Updated::Current { .. }
        ));
        let _ = std::fs::remove_dir_all(&home);
    }

    /// An update a crash cut short is undone before the next, when its new folder hadn't taken the
    /// old one's place: the files the old folder had given the new one are back, and nothing of
    /// the new one is left. When the new folder was whole and had taken its place but for the last
    /// step, the update is finished.
    #[test]
    fn an_update_a_crash_cut_short_is_undone_or_finished() {
        let home = home("crash");
        let remote = Fake::new(files("one"));
        let world = fetch(&remote, &NEW_DERETH, &home).unwrap();
        let dir = world.parent().unwrap().to_path_buf();
        let (staging, old) = (staging_of(&dir), old_of(&dir));

        // Cut short while the old folder was giving the new one its files.
        std::fs::create_dir_all(staging.join("base/emergence")).unwrap();
        std::fs::write(staging.join("base/emergence/pack.toml"), "two").unwrap();
        std::fs::rename(dir.join("world.toml"), staging.join("world.toml")).unwrap();
        assert!(matches!(
            update(&remote, &dir).unwrap(),
            Updated::Current { .. }
        ));
        assert_eq!(
            std::fs::read_to_string(dir.join("world.toml")).unwrap(),
            WORLD
        );
        assert_eq!(
            std::fs::read_to_string(dir.join("base/emergence/pack.toml")).unwrap(),
            "one"
        );
        assert!(!staging.exists());

        // Cut short between the old folder going and the whole new one taking its place.
        remote.commit(files("two"));
        let newer = home.join("newer");
        fetch(
            &remote,
            &Offered {
                folder: "newer",
                ..OFFERED[0]
            },
            &home,
        )
        .unwrap();
        std::fs::rename(&dir, &old).unwrap();
        std::fs::rename(&newer, &staging).unwrap();
        assert!(matches!(
            update(&remote, &dir).unwrap(),
            Updated::Current { .. }
        ));
        assert_eq!(
            std::fs::read_to_string(dir.join("base/emergence/pack.toml")).unwrap(),
            "two"
        );
        assert!(!staging.exists() && !old.exists());
        let _ = std::fs::remove_dir_all(&home);
    }

    /// What Lyceum merges into a world while its update is downloaded stays: the update is refused as
    /// it is for changes made before, also when those were said to go.
    #[test]
    fn what_is_changed_while_an_update_is_downloaded_is_not_lost() {
        for before in [false, true] {
            let home = home(if before {
                "meanwhile-more"
            } else {
                "meanwhile"
            });
            let remote = Fake::new(files("one"));
            let world = fetch(&remote, &NEW_DERETH, &home).unwrap();
            let dir = world.parent().unwrap();
            let pack = dir.join("base/emergence/pack.toml");
            if before {
                std::fs::write(dir.join("notes.txt"), "mine").unwrap();
            }
            remote.commit(files("two"));
            let mut merged = |step: Step| {
                if matches!(step, Step::Downloading { done, .. } if done > 0) {
                    std::fs::write(&pack, "merged meanwhile").unwrap();
                }
            };
            let done = super::update(&remote, dir, before, false, &mut merged).unwrap();
            let mut changed = vec!["base/emergence/pack.toml".to_owned()];
            changed.extend(before.then(|| "notes.txt".to_owned()));
            assert_eq!(done, Err(changed));
            assert_eq!(std::fs::read_to_string(&pack).unwrap(), "merged meanwhile");
            assert!(!turns::is_partly_updated(dir));
            // Said to go, they do.
            super::update(&remote, dir, true, false, &mut |_| {})
                .unwrap()
                .unwrap();
            assert_eq!(std::fs::read_to_string(&pack).unwrap(), "two");
            let _ = std::fs::remove_dir_all(&home);
        }
    }

    /// A folder somebody makes where a world is being downloaded to stays as it is.
    #[test]
    fn a_folder_that_came_while_a_world_is_downloaded_stays() {
        let home = home("came");
        let dir = home.join(NEW_DERETH.folder);
        let mut made = |step: Step| {
            if matches!(step, Step::Downloading { done, .. } if done > 0) {
                std::fs::create_dir_all(&dir).unwrap();
                std::fs::write(dir.join("world.toml"), "mine").unwrap();
            }
        };
        let remote = Fake::new(files("one"));
        let done = super::fetch(&remote, &NEW_DERETH, &home, &mut made);
        assert!(done.unwrap_err().contains("already"));
        assert_eq!(
            std::fs::read_to_string(dir.join("world.toml")).unwrap(),
            "mine"
        );
        assert!(!turns::is_partly_updated(&dir));
        let _ = std::fs::remove_dir_all(&home);
    }

    /// Files an update that failed can't put back stay in the folder they were moved to.
    #[test]
    fn files_that_cant_be_put_back_are_kept() {
        let home = home("kept");
        let remote = Fake::new(files("one"));
        let world = fetch(&remote, &NEW_DERETH, &home).unwrap();
        let dir = world.parent().unwrap();
        let aside = home.join("aside");
        let (staging, mut once) = (staging_of(dir), false);
        remote.commit(files("one"));
        let count = |of: &Path| hashes(of, None, &mut |_| {}).map_or(0, |h| h.len());
        let whole = count(dir);
        let mut spoil = |_: Step| {
            // Once all were moved: no record can be written, and nothing be moved back.
            if !once && staging.join("world.toml").exists() && !dir.join("world.toml").exists() {
                once = true;
                std::fs::create_dir_all(staging.join(MARKER)).unwrap();
                std::fs::rename(dir, &aside).unwrap();
                std::fs::write(dir, "in the way").unwrap();
            }
        };
        assert!(super::update(&remote, dir, true, false, &mut spoil).is_err());
        assert!(once);
        assert_eq!(count(&staging) + count(&aside), whole);
        let _ = std::fs::remove_dir_all(&home);
    }

    /// An update that was cut short is ended before the world is opened, without another update.
    #[test]
    fn a_world_whose_update_was_cut_short_is_whole_before_it_is_opened() {
        let home = home("settled");
        let remote = Fake::new(files("one"));
        let world = fetch(&remote, &NEW_DERETH, &home).unwrap();
        let dir = world.parent().unwrap();
        let staging = staging_of(dir);
        std::fs::create_dir_all(&staging).unwrap();
        std::fs::rename(&world, staging.join("world.toml")).unwrap();
        settle(dir).unwrap();
        assert_eq!(std::fs::read_to_string(&world).unwrap(), WORLD);
        assert!(!staging.exists());
        settle(dir).unwrap();
        let _ = std::fs::remove_dir_all(&home);
    }

    /// A repository of more files than one batch holds is unpacked and checked whole, each file as
    /// the archive has it, and a path the archive names twice takes its later bytes.
    #[test]
    fn many_files_are_unpacked_and_checked_whole_a_path_named_twice_taking_its_later_bytes() {
        let home = home("many");
        let count = BATCH * 2 + 7;
        let mut tar_gz = Vec::new();
        {
            let gz = flate2::write::GzEncoder::new(&mut tar_gz, flate2::Compression::fast());
            let mut tar = tar::Builder::new(gz);
            let mut add = |path: String, text: String| {
                let mut h = tar::Header::new_gnu();
                h.set_size(text.len() as u64);
                h.set_mode(0o644);
                h.set_cksum();
                tar.append_data(&mut h, format!("repo/{path}"), text.as_bytes())
                    .unwrap();
            };
            add("world.toml".into(), "first".into());
            for i in 0..count {
                add(format!("rows/{}/{i}.toml", i % 13), format!("row {i}"));
            }
            add("world.toml".into(), WORLD.into());
            tar.into_inner().unwrap().finish().unwrap();
        }
        let into = home.join("unpacked");
        let mut told = Told::default();
        let (files, _) =
            unpack_reporting(&tar_gz, &into, None, &mut |s| told.steps.push(s)).unwrap();
        assert_eq!(files.len(), count + 1);
        assert_eq!(
            std::fs::read_to_string(into.join("world.toml")).unwrap(),
            WORLD
        );
        assert_eq!(files["world.toml"], hex(WORLD.as_bytes()));
        assert_eq!(
            std::fs::read_to_string(into.join(format!("rows/{}/1000.toml", 1000 % 13))).unwrap(),
            "row 1000"
        );
        // Every entry written, the twice-named path twice.
        let all = (count + 2) as u64;
        assert_eq!(
            told.last("Unpacking"),
            Some(Step::Unpacking {
                done: all,
                total: all
            })
        );
        assert!(told.rising("Unpacking"));
        let mut told = Told::default();
        let hashed: BTreeMap<String, String> = hashes(&into, None, &mut |s| told.steps.push(s))
            .unwrap()
            .into_iter()
            .map(|(p, (h, _))| (p, h))
            .collect();
        assert_eq!(hashed, files, "read back as written");
        let n = files.len() as u64;
        assert_eq!(
            told.last("Checking your files"),
            Some(Step::Checking { done: n, total: n })
        );
        let _ = std::fs::remove_dir_all(&home);
    }

    /// Once the repository has releases, fetching takes the newest release's files, not the
    /// branch's newer commits, and records the release, which the page names.
    #[test]
    fn fetching_a_world_repository_takes_its_newest_release() {
        let home = home("release");
        let remote = Fake::new(files("one"));
        remote.release("v0.1.0");
        remote.commit(files("two"));
        remote.release("v0.2.0");
        remote.commit(files("three, not released"));
        let world = fetch(&remote, &NEW_DERETH, &home).unwrap();
        let dir = world.parent().unwrap();
        assert_eq!(
            std::fs::read_to_string(dir.join("base/emergence/pack.toml")).unwrap(),
            "two"
        );
        let f = fetched(dir).unwrap();
        assert_eq!(f.release.as_deref(), Some("v0.2.0"));
        assert_eq!(f.commit, at(2));
        assert_eq!(f.version(), "v0.2.0", "the page's line under its name");
        let _ = std::fs::remove_dir_all(&home);
    }

    /// Before the repository's first release, the line under a fetched world's name is its
    /// branch's commit.
    #[test]
    fn before_its_first_release_a_fetched_worlds_version_is_its_branchs_commit() {
        let f = Fetched {
            branch: "main".into(),
            commit: "0123456789abcdef0123456789abcdef01234567".into(),
            ..Fetched::default()
        };
        assert_eq!(f.version(), "main at 0123456789");
    }

    /// When the player says yes to losing their changes, an update replaces a changed folder with
    /// the newest release: their edits and files of their own go, the release's come back, and the
    /// record is the release's. Saying no is the plain update, which touches nothing.
    #[test]
    fn an_update_the_player_says_yes_to_overwrites_their_changes_and_no_leaves_them() {
        let home = home("overwrite");
        let remote = Fake::new(files("one"));
        remote.release("v0.1.0");
        let world = fetch(&remote, &NEW_DERETH, &home).unwrap();
        let dir = world.parent().unwrap();
        remote.commit(files("two"));
        remote.release("v0.2.0");
        std::fs::write(dir.join("base/emergence/pack.toml"), "mine").unwrap();
        std::fs::write(dir.join("base/emergence/extra.toml"), "also mine").unwrap();

        // No: the plain update refuses and touches nothing.
        assert!(update(&remote, dir).is_err());
        assert_eq!(
            std::fs::read_to_string(dir.join("base/emergence/pack.toml")).unwrap(),
            "mine"
        );
        assert!(dir.join("base/emergence/extra.toml").exists());
        assert_eq!(fetched(dir).unwrap().release.as_deref(), Some("v0.1.0"));

        // Yes: the newest release takes the folder's place.
        assert_eq!(
            update_overwriting(&remote, dir).unwrap(),
            Updated::Moved {
                from: at(1),
                to: at(2),
                release: Some("v0.2.0".into()),
            }
        );
        assert_eq!(
            std::fs::read_to_string(dir.join("base/emergence/pack.toml")).unwrap(),
            "two"
        );
        assert!(!dir.join("base/emergence/extra.toml").exists());
        let f = fetched(dir).unwrap();
        assert_eq!(f.release.as_deref(), Some("v0.2.0"));
        assert!(changes(dir, &f, true, &mut |_| {}).unwrap().0.is_empty());

        // At the newest release already, yes still puts the release's files back.
        std::fs::write(dir.join("base/emergence/pack.toml"), "mine again").unwrap();
        assert_eq!(
            update_overwriting(&remote, dir).unwrap(),
            Updated::Moved {
                from: at(2),
                to: at(2),
                release: Some("v0.2.0".into()),
            }
        );
        assert_eq!(
            std::fs::read_to_string(dir.join("base/emergence/pack.toml")).unwrap(),
            "two"
        );
        // An unchanged folder updates as before.
        assert_eq!(
            update_overwriting(&remote, dir).unwrap(),
            Updated::Current {
                commit: at(2),
                release: Some("v0.2.0".into()),
            }
        );
        let _ = std::fs::remove_dir_all(&home);
    }

    /// A folder fetched before the first release moves to the first release; after that an update
    /// follows releases, not the branch: it takes a newer release, stays on its release while the
    /// branch moves on, and refuses, touching nothing, while the player's own edits are there.
    #[test]
    fn an_update_takes_a_newer_release_and_never_a_folder_with_local_changes() {
        let home = home("update-release");
        let remote = Fake::new(files("one"));
        let world = fetch(&remote, &NEW_DERETH, &home).unwrap();
        let dir = world.parent().unwrap();
        assert_eq!(fetched(dir).unwrap().release, None);

        // The first release tags the commit fetched: only the record changes.
        remote.release("v0.1.0");
        assert_eq!(
            update(&remote, dir).unwrap(),
            Updated::Current {
                commit: at(1),
                release: Some("v0.1.0".into()),
            }
        );
        assert_eq!(fetched(dir).unwrap().release.as_deref(), Some("v0.1.0"));

        // The branch moving on is no release.
        remote.commit(files("two"));
        assert_eq!(
            update(&remote, dir).unwrap(),
            Updated::Current {
                commit: at(1),
                release: Some("v0.1.0".into()),
            }
        );
        remote.release("v0.2.0");
        assert_eq!(
            update(&remote, dir).unwrap(),
            Updated::Moved {
                from: at(1),
                to: at(2),
                release: Some("v0.2.0".into()),
            }
        );
        assert_eq!(
            std::fs::read_to_string(dir.join("base/emergence/pack.toml")).unwrap(),
            "two"
        );

        // The player's edit holds the next release off, and nothing is touched.
        std::fs::write(dir.join("base/emergence/pack.toml"), "mine").unwrap();
        remote.commit(files("three"));
        remote.release("v0.3.0");
        let refused = update(&remote, dir).unwrap_err();
        assert!(refused.contains("base/emergence/pack.toml"), "{refused}");
        assert_eq!(
            std::fs::read_to_string(dir.join("base/emergence/pack.toml")).unwrap(),
            "mine"
        );
        assert_eq!(fetched(dir).unwrap().release.as_deref(), Some("v0.2.0"));
        let _ = std::fs::remove_dir_all(&home);
    }

    /// A release whose manifest says it is another release is refused: nothing is fetched, and a
    /// fetched folder is not updated to it.
    #[test]
    fn a_release_whose_manifest_is_another_releases_is_refused() {
        let home = home("mismatch");
        let remote = Fake::new(files("one"));
        remote.release_as("v0.1.0", "v0.0.9");
        let refused = fetch(&remote, &NEW_DERETH, &home).unwrap_err();
        assert!(refused.contains("is of v0.0.9"), "{refused}");
        assert!(!home.join("New Dereth").exists());

        let remote = Fake::new(files("one"));
        remote.release("v0.1.0");
        let world = fetch(&remote, &NEW_DERETH, &home).unwrap();
        let dir = world.parent().unwrap();
        remote.commit(files("two"));
        remote.release_as("v0.2.0", "v0.1.0");
        let refused = update(&remote, dir).unwrap_err();
        assert!(refused.contains("is of v0.1.0"), "{refused}");
        assert_eq!(
            std::fs::read_to_string(dir.join("base/emergence/pack.toml")).unwrap(),
            "one"
        );
        assert_eq!(fetched(dir).unwrap().release.as_deref(), Some("v0.1.0"));
        let _ = std::fs::remove_dir_all(&home);
    }

    /// A world repository's words for the shared pack format, enough to read its layers.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    struct Layers;

    #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
    enum Class {
        Class,
    }

    impl std::fmt::Display for Class {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.write_str("class")
        }
    }

    impl dereth_pack::SymbolKind for Class {
        const KINDS: &'static [Self] = &[Self::Class];
        fn kind_name(self) -> &'static str {
            "class"
        }
        fn numbering(self) -> dereth_pack::Numbering {
            dereth_pack::Numbering::Counted {
                start: 1_000_000,
                world_sets: true,
            }
        }
        fn written_in_hex(self) -> bool {
            false
        }
    }

    impl dereth_pack::Dialect for Layers {
        const GAME: &'static str = dereth_pack::DEFAULT_GAME;
        const PRODUCT: &'static str = "a world builder";
        const BUILD_COMMAND: &'static str = "a world build";
        const ITEM_FORMS: &'static str = "an item as the world's rows name it";
        const NAMES_LINEAGE: bool = true;
        type Kind = Class;
        type Era = ();
        fn era(_name: Option<&str>) -> Result<(), String> {
            Ok(())
        }
        fn item(text: &str, _words: &[&str]) -> Option<String> {
            Some(text.trim().to_owned())
        }
    }

    /// The repository forked, as a test names it.
    const OFFICIAL_REPO: Offered = Offered {
        name: "a-world",
        ..NEW_DERETH
    };

    const OFFICIAL: &str = "# The official world.\nformat_version = 1\nkey = \"official\"\ngame = \"ac1\"\nera = \"newdereth\"\npacks = [\"base\"]\nlineage = []\n\n[base]\nmonth = \"2026-12\"\n\n[land]\ncontent_sha256 = \"00\"\n";

    fn official(world: &'static str) -> Vec<(&'static str, &'static str)> {
        vec![
            ("world.toml", world),
            ("base/pack.toml", "name = \"base\"\nversion = \"1\"\n"),
            (
                "base/weenie/2000001.toml",
                "class = 2000001\nname = \"Guard\"\n",
            ),
            (
                "base/landblock/A9B4.toml",
                "[[spawn]]\nguid = 0x7A9B4001\nclass = 2000001\n",
            ),
        ]
    }

    fn layer_ids(world: &Path) -> Vec<String> {
        dereth_pack::lineage::Lineage::read_world_file::<Layers>(
            &dereth_pack::store::DiskStore,
            world,
        )
        .unwrap()
        .layers
        .into_iter()
        .map(|l| l.id)
        .collect()
    }

    /// Every file under `dir` with its bytes, by its path there.
    fn all_files(dir: &Path) -> BTreeMap<String, Vec<u8>> {
        fn walk(root: &Path, dir: &Path, out: &mut BTreeMap<String, Vec<u8>>) {
            for e in std::fs::read_dir(dir).unwrap().flatten() {
                let path = e.path();
                if path.is_dir() {
                    walk(root, &path, out);
                } else {
                    let rel = path.strip_prefix(root).unwrap().to_string_lossy();
                    let bytes = std::fs::read(&path).unwrap();
                    out.insert(rel.replace('\\', "/"), bytes);
                }
            }
        }
        let mut out = BTreeMap::new();
        walk(dir, dir, &mut out);
        out
    }

    const MONTHS: &str = "# Dereth.\nformat_version = 2\nkey = \"official\"\ntitle = \"Dereth\"\npacks = [\"base\"]\nlineage = [\"1999-12-snow\"]\n\n[land]\ncell_iteration = 1593\n";
    const GUARD: &str = "class = 1\nname = \"Guard\"\n";

    fn months(guard: &'static str) -> Vec<(&'static str, &'static str)> {
        vec![
            ("world.toml", MONTHS),
            ("base/weenie/1.toml", guard),
            ("patches/1999-12-snow/patch.toml", "id = \"1999-12-snow\"\n"),
        ]
    }

    /// The Dereth on this computer is the newest of the releases kept, by its number and not by when it
    /// came; it is fetched once, and an older one stays for the worlds that begin at it.
    #[test]
    fn the_newest_dereth_kept_is_the_one_here() {
        let home = home("newest-kept")
            .join(crate::host_months::WORLDS)
            .join(RELEASES);
        assert_eq!(kept(&DERETH, &home), None);
        let remote = Fake::new(months(GUARD));
        remote.release("v0.9.0");
        let mut steps = 0;
        let first = keep(&remote, &DERETH, &home, &mut |_| steps += 1).unwrap();
        assert!(steps > 1);
        assert_eq!(first.version, "v0.9.0");
        assert_eq!(kept(&DERETH, &home).as_ref(), Some(&first));
        assert!(is_kept(&first.world) && !is_kept(&home.join("world.toml")));
        let again = keep(&remote, &DERETH, &home, &mut |s| {
            assert_eq!(s, Step::Looking)
        });
        assert_eq!(again.unwrap(), first);

        remote.commit(months("class = 1\nname = \"Newer\"\n"));
        remote.release("v0.10.0");
        let second = keep(&remote, &DERETH, &home, &mut |_| {}).unwrap();
        assert_eq!(second.version, "v0.10.0");
        assert_eq!(kept(&DERETH, &home).as_ref(), Some(&second));
        assert!(first.world.is_file());
        // Neither what somebody changed and was put aside, nor another folder, is one.
        set_aside(second.world.parent().unwrap()).unwrap();
        std::fs::create_dir_all(home.join("empyrean-world")).unwrap();
        assert_eq!(kept(&DERETH, &home), Some(first));
    }

    /// A player's own copy has every file of the newest release under their name, and says which
    /// release it was made from and where that is kept. The player's changes, and a newer release
    /// fetched beside it, leave the release as it was published.
    #[test]
    fn a_copy_of_ones_own_says_its_release_which_stays_as_it_was_published() {
        let home = home("own");
        let (kept, worlds) = (home.join("library").join(RELEASES), home.join("worlds"));
        std::fs::create_dir_all(&worlds).unwrap();
        let remote = Fake::new(months(GUARD));
        remote.release("v0.3.0");
        let copy = |name: &str, steps: &mut Vec<Step>| {
            let dir = worlds.join(name);
            own_copy(&remote, &DERETH, &kept, &dir, "My Dereth", &mut |s| {
                steps.push(s)
            })
        };
        let mut steps = Vec::new();
        let world = copy("my-dereth", &mut steps).unwrap();
        let dir = worlds.join("my-dereth");
        assert_eq!(world, dir.join("world.toml"));
        assert_eq!(steps.last(), Some(&Step::Copying { done: 3, total: 3 }));

        let from = made_from(&dir).expect("it says what it was made from");
        assert_eq!((&*from.world, &*from.version), ("official", "v0.3.0"));
        assert_eq!(from.source, remote.source());
        assert_eq!(from.commit, remote.head("main").unwrap());
        // Where that release is is known here, and isn't in the copy.
        let at = |name: &str| {
            let origins = crate::lyceum_world::origins().unwrap();
            let world = origins.find(&worlds.join(name).join("world.toml"), name, "official");
            world.unwrap().parent().unwrap().to_owned()
        };
        let first = at("my-dereth");
        assert!(first.is_absolute() && first.starts_with(&kept));
        let said = std::fs::read_to_string(dir.join(MADE_FROM)).unwrap();
        assert!(!said.contains("library"), "{said}");
        let release = all_files(&first);
        assert_eq!(release["world.toml"], MONTHS.as_bytes());
        let mut mine = all_files(&dir);
        assert!(mine.remove(MADE_FROM).is_some());
        let named = MONTHS.replace("official", "my-dereth");
        let named = named.replace("\"Dereth\"", "\"My Dereth\"");
        assert_eq!(mine.remove("world.toml").unwrap(), named.as_bytes());
        for (path, bytes) in &mine {
            assert_eq!(release.get(path), Some(bytes), "{path}");
        }
        assert_eq!(mine.len(), 2, "every file, and nothing of the launcher's");
        assert!(crate::lyceum_world::has_months(&world));
        assert!(update(&remote, &dir).is_err(), "it is the player's");

        // Changed in place, as a text editor does.
        std::fs::write(dir.join("base/weenie/1.toml"), "class = 1\nname = \"Me\"\n").unwrap();
        assert_eq!(all_files(&first), release);

        // A second copy of the same release downloads nothing.
        let mut steps = Vec::new();
        copy("another", &mut steps).unwrap();
        let downloaded = |steps: &[Step]| {
            let mut all = steps.iter();
            all.any(|s| matches!(s, Step::Downloading { .. }))
        };
        assert!(!downloaded(&steps), "{steps:?}");

        // A newer release has a folder of its own.
        remote.commit(months("class = 1\nname = \"Captain\"\n"));
        remote.release("v0.4.0");
        copy("newer", &mut Vec::new()).unwrap();
        let newer = made_from(&worlds.join("newer")).unwrap();
        assert_eq!(newer.version, "v0.4.0");
        let second = at("newer");
        assert_ne!(second, first);
        assert_eq!(all_files(&first), release);

        // One whose files somebody changed is fetched again before it is copied.
        std::fs::write(second.join("base/weenie/1.toml"), "class = 9\n").unwrap();
        let mut steps = Vec::new();
        copy("mended", &mut steps).unwrap();
        assert!(downloaded(&steps));
        let text = std::fs::read_to_string(worlds.join("mended/base/weenie/1.toml")).unwrap();
        assert!(text.contains("Captain"), "{text}");
        // What they changed is still there.
        let folders = std::fs::read_dir(&kept).unwrap().flatten();
        let mut names = folders.map(|e| e.file_name().to_string_lossy().into_owned());
        let aside = names.find(|n| n.starts_with("changed-1-")).expect("kept");
        let text = std::fs::read_to_string(kept.join(aside).join("base/weenie/1.toml"));
        assert_eq!(text.unwrap(), "class = 9\n");
        let _ = std::fs::remove_dir_all(&home);
    }

    /// Bringing the launcher's own copy of the repository up to a newer release leaves the release
    /// somebody's copy was made from as it was.
    #[test]
    fn updating_the_launchers_copy_leaves_a_kept_release_as_it_was() {
        let home = home("kept");
        let remote = Fake::new(months(GUARD));
        remote.release("v0.3.0");
        let used = fetch(&remote, &DERETH, &home).unwrap();
        let used = used.parent().unwrap();
        let kept = keep_release(&remote, &DERETH, &home.join(RELEASES), &mut |_| {}).unwrap();
        let before = all_files(&kept);
        std::fs::write(used.join("base/weenie/1.toml"), "class = 9\n").unwrap();
        assert_eq!(all_files(&kept), before);
        remote.commit(months("class = 1\nname = \"Captain\"\n"));
        remote.release("v0.4.0");
        update_overwriting(&remote, used).unwrap();
        assert_eq!(all_files(&kept), before);
        let _ = std::fs::remove_dir_all(&home);
    }

    /// A copy can't have the official world's key, a name no key can be, or a folder that is there;
    /// one refused or stopped leaves nothing behind but the release.
    #[test]
    fn a_copy_that_cant_be_made_leaves_no_folder() {
        let home = home("refused");
        std::fs::create_dir_all(home.join("taken")).unwrap();
        let remote = Fake::new(months(GUARD));
        remote.release("v0.3.0");
        for (name, why) in [
            ("official", "Choose another name"),
            ("taken", "already"),
            ("My Dereth", "cannot name a world"),
        ] {
            let kept = home.join(RELEASES);
            let made = own_copy(&remote, &DERETH, &kept, &home.join(name), "x", &mut |_| {});
            let said = made.unwrap_err();
            assert!(said.contains(why), "{name}: {said}");
        }
        let mut left: Vec<String> = std::fs::read_dir(&home)
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        left.sort();
        assert_eq!(left, [RELEASES, "taken"]);
        let _ = std::fs::remove_dir_all(&home);
    }

    /// A new New Dereth world is a fork of the official world's newest release: every row of it,
    /// in the official layers, with one layer of the player's own on top, named for the world and
    /// holding the empty pack its edits go into. It is the player's world: named by its folder,
    /// listed among their own, and never updated by the launcher.
    #[test]
    fn a_new_new_dereth_world_holds_the_official_rows_under_a_layer_of_its_own() {
        let home = home("fork");
        let remote = Fake::new(official(OFFICIAL));
        remote.release("v0.1.0");
        remote.commit(official(
            "format_version = 1\nkey = \"official\"\nera = \"newdereth\"\npacks = [\"base\"]\nlineage = []\n# unreleased\n",
        ));
        let dir = home.join("my-dereth");
        std::fs::create_dir_all(&home).unwrap();
        let world = fork(&remote, &OFFICIAL_REPO, &dir, "2027-02-14").unwrap();
        assert_eq!(world, dir.join("world.toml"));
        // The release's rows, not the branch's newer commit.
        for row in ["base/weenie/2000001.toml", "base/landblock/A9B4.toml"] {
            assert!(dir.join(row).is_file(), "{row}");
        }
        let text = std::fs::read_to_string(&world).unwrap();
        assert!(!text.contains("unreleased"), "{text}");
        assert!(text.contains("forked from a-world v0.1.0"), "{text}");
        let table: toml::Table = toml::from_str(&text).unwrap();
        assert_eq!(table["key"].as_str(), Some("my-dereth"));
        assert_eq!(table["era"].as_str(), Some("newdereth"));
        assert!(
            table.contains_key("land"),
            "its land is the official world's"
        );
        // Its layers: the official base, then the player's own, whose pack is the last.
        let lineage = dereth_pack::lineage::Lineage::read_world_file::<Layers>(
            &dereth_pack::store::DiskStore,
            &world,
        )
        .unwrap();
        assert_eq!(
            layer_ids(&world),
            [dereth_pack::lineage::BASE, "2027-02-my-dereth"]
        );
        assert_eq!(lineage.layers[0].packs, [dir.join("base")]);
        let own = dir.join("patches/2027-02-my-dereth/packs/my-dereth");
        assert_eq!(lineage.layers[1].packs, std::slice::from_ref(&own));
        assert!(own.join("pack.toml").is_file());
        assert!(crate::lyceum_world::is_repository(&world));
        // The player's world, not a fetched one.
        assert!(fetched(&dir).is_none());
        assert!(update(&remote, &dir).is_err());
        let listed = crate::components::list_worlds(Some(&home), &[]);
        assert!(
            listed.iter().any(|(w, mine)| *w == world && *mine),
            "{listed:?}"
        );
        let _ = std::fs::remove_dir_all(&home);
    }

    /// The player's layer comes after every official one: dated today, or the first day the world
    /// allows when that is later (the base's month, the newest patch's date), after the newest
    /// patch.
    #[test]
    fn the_players_layer_comes_after_every_official_layer() {
        let home = home("fork-dates");
        std::fs::create_dir_all(&home).unwrap();
        // Before the base's month: the first of that month.
        let remote = Fake::new(official(OFFICIAL));
        let world = fork(&remote, &OFFICIAL_REPO, &home.join("early"), "2026-11-29").unwrap();
        let patch =
            std::fs::read_to_string(home.join("early/patches/2026-12-early/patch.toml")).unwrap();
        assert!(patch.contains("date = \"2026-12-01\""), "{patch}");
        assert!(patch.contains("after = \"\""), "{patch}");
        assert_eq!(
            layer_ids(&world),
            [dereth_pack::lineage::BASE, "2026-12-early"]
        );
        // After an official patch dated later than today.
        let mut files = official(
            "format_version = 1\nkey = \"official\"\nera = \"newdereth\"\npacks = [\"base\"]\nlineage = [\"2027-01-frost\"]\n",
        );
        files.push((
            "patches/2027-01-frost/patch.toml",
            "id = \"2027-01-frost\"\ntitle = \"Frost\"\ndate = \"2027-01-20\"\nafter = \"\"\npacks = [\"frost\"]\n",
        ));
        files.push((
            "patches/2027-01-frost/packs/frost/pack.toml",
            "name = \"frost\"\nversion = \"1\"\n",
        ));
        let remote = Fake::new(files);
        let world = fork(&remote, &OFFICIAL_REPO, &home.join("late"), "2026-11-29").unwrap();
        assert_eq!(
            layer_ids(&world),
            [dereth_pack::lineage::BASE, "2027-01-frost", "2027-01-late"]
        );
        let patch =
            std::fs::read_to_string(home.join("late/patches/2027-01-late/patch.toml")).unwrap();
        assert!(patch.contains("date = \"2027-01-20\""), "{patch}");
        assert!(patch.contains("after = \"2027-01-frost\""), "{patch}");
        let _ = std::fs::remove_dir_all(&home);
    }

    /// A name the official world has as a pack, a folder already there, or a repository that is
    /// no world repository is refused, and nothing is left behind.
    #[test]
    fn a_fork_named_as_an_official_pack_or_onto_a_folder_is_refused() {
        let home = home("fork-refused");
        std::fs::create_dir_all(home.join("taken")).unwrap();
        let remote = Fake::new(official(OFFICIAL));
        let refused = fork(&remote, &OFFICIAL_REPO, &home.join("base"), "2027-02-14").unwrap_err();
        assert!(refused.contains("has a pack called base"), "{refused}");
        assert!(
            fork(&remote, &OFFICIAL_REPO, &home.join("taken"), "2027-02-14")
                .unwrap_err()
                .contains("already")
        );
        let remote = Fake::new(vec![(
            "world.toml",
            "format_version = 1\nkey = \"a-world\"\npacks = [\"base\"]\n",
        )]);
        assert!(fork(&remote, &OFFICIAL_REPO, &home.join("plain"), "2027-02-14").is_err());
        let names: Vec<_> = std::fs::read_dir(&home)
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        assert_eq!(
            names,
            [std::ffi::OsString::from("taken")],
            "nothing left behind"
        );
        let _ = std::fs::remove_dir_all(&home);
    }

    /// A tag's commit is read from git's list of refs: an annotated tag's peeled line wins over the
    /// tag's own.
    #[test]
    fn a_tags_commit_is_read_from_the_list_of_refs() {
        let refs = "001e# service=git-upload-pack\n0000\n003f6283f6d0a1b2c3d4e5f60718293a4b5c6d7e8f90 refs/heads/main\n003fabcdefabcdefabcdefabcdefabcdefabcdefab refs/tags/v0.1.0\n0042111111111111111111111111111111111111111a refs/tags/v0.1.0^{}\n003f2222222222222222222222222222222222222222 refs/tags/v0.2.0\n0000";
        let tags = tags_in(refs);
        assert_eq!(tags.len(), 2);
        assert_eq!(tags["v0.1.0"], "111111111111111111111111111111111111111a");
        assert_eq!(tags["v0.2.0"], "2222222222222222222222222222222222222222");
    }

    /// The commit a branch is at is read from git's list of refs, the first line's length and
    /// capabilities aside.
    #[test]
    fn a_branchs_commit_is_read_from_the_list_of_refs() {
        let refs = "001e# service=git-upload-pack\n0000015534e6d0f1b6d2cbf6a0b1f9c2d0e0a1b2c3d4e5f6 HEAD\0multi_ack side-band-64k\n003f6283f6d0a1b2c3d4e5f60718293a4b5c6d7e8f90 refs/heads/main\n003fabcdefabcdefabcdefabcdefabcdefabcdefab refs/heads/other\n0000";
        assert_eq!(
            head_in(refs, "main").as_deref(),
            Some("6283f6d0a1b2c3d4e5f60718293a4b5c6d7e8f90")
        );
        assert_eq!(head_in(refs, "missing"), None);
        // An empty repository lists no refs, only its capabilities.
        let empty = "001e# service=git-upload-pack\n000001480000000000000000000000000000000000000000 capabilities^{}\0multi_ack\n0000";
        assert_eq!(head_in(empty, "main"), None);
    }
}
