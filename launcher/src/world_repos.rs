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
//!   [`update`] touches nothing and names the files; only [`update_overwriting`], once the player
//!   has said their changes may go, replaces the folder over them.
//!
//! A world author who wants the branch rather than its releases keeps a clone of the repository
//! in the world's folder: the launcher never updates a folder it didn't fetch.
//!
//! The network is behind [`Remote`], so what is fetched and how is checked without it.

use std::collections::BTreeMap;
use std::io::Read as _;
use std::path::{Component, Path, PathBuf};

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
}

/// New Dereth's world repository, which the Library's New Dereth data set is built for.
pub const NEW_DERETH: Offered = Offered {
    name: "New Dereth",
    folder: "New Dereth",
    about: "The official New Dereth world database. Open and edit with Lyceum and contribute your changes back to the community!",
    owner: "dereth-network",
    repo: "empyrean-world-newdereth",
    branch: "main",
};

/// Every world repository the launcher knows: one fetched before is brought up to date whether or
/// not it is still offered ([`offered`]).
pub const OFFERED: [Offered; 1] = [NEW_DERETH];

/// The world repositories offered to fetch: New Dereth's only while the launcher offers New Dereth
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

/// The largest archive fetched.
const MAX_ARCHIVE: u64 = 512 * 1024 * 1024;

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
}

impl Fetched {
    /// Where its files are from, in words for the page: the release (`New Dereth v0.1.0`), or the
    /// branch's commit while the repository has no release. A repository no longer offered is
    /// named by its address's last part.
    #[must_use]
    pub fn words(&self) -> String {
        let name = OFFERED
            .iter()
            .find(|o| {
                GitHub {
                    owner: o.owner,
                    repo: o.repo,
                }
                .source_is(&self.source)
            })
            .map_or_else(
                || self.source.rsplit('/').next().unwrap_or_default(),
                |o| o.name,
            );
        match &self.release {
            Some(tag) => format!("{name} {tag}"),
            None => format!(
                "{} at {} ({name} has no release yet)",
                self.branch,
                &self.commit[..self.commit.len().min(10)]
            ),
        }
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
    fn archive(&self, commit: &str) -> Result<Vec<u8>, String>;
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

    fn archive(&self, commit: &str) -> Result<Vec<u8>, String> {
        let url = format!(
            "https://codeload.github.com/{}/{}/tar.gz/{commit}",
            self.owner, self.repo
        );
        crate::components::download(&url, MAX_ARCHIVE, &mut |_, _| {})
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
    let mut files = BTreeMap::new();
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
        let to = into.join(&rel);
        match entry.header().entry_type() {
            tar::EntryType::Directory => {
                std::fs::create_dir_all(&to).map_err(|e| format!("{}: {e}", to.display()))?;
            }
            tar::EntryType::Regular => {
                let mut bytes = Vec::new();
                entry
                    .read_to_end(&mut bytes)
                    .map_err(|e| format!("{}: {e}", rel.display()))?;
                if let Some(d) = to.parent() {
                    std::fs::create_dir_all(d).map_err(|e| format!("{}: {e}", d.display()))?;
                }
                std::fs::write(&to, &bytes).map_err(|e| format!("{}: {e}", to.display()))?;
                files.insert(slashed(&rel), hex(&bytes));
            }
            // GitHub's archives hold a global header and directories besides files; links and the
            // rest a world's rows never are.
            _ => {}
        }
    }
    Ok(files)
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

/// Every file under `dir` but the marker, by its path there, with its SHA-256.
fn hashes(dir: &Path) -> Result<BTreeMap<String, String>, String> {
    let mut out = BTreeMap::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d).map_err(|e| format!("{}: {e}", d.display()))? {
            let p = e.map_err(|e| format!("{}: {e}", d.display()))?.path();
            if p.is_dir() {
                stack.push(p);
                continue;
            }
            let rel = p.strip_prefix(dir).unwrap_or(&p);
            if rel == Path::new(MARKER) {
                continue;
            }
            let bytes = std::fs::read(&p).map_err(|e| format!("{}: {e}", p.display()))?;
            out.insert(slashed(rel), hex(&bytes));
        }
    }
    Ok(out)
}

/// The files of fetched folder `dir` that are not as fetched: changed, added or taken away.
///
/// # Errors
/// A folder that won't read.
pub fn changes(dir: &Path, f: &Fetched) -> Result<Vec<String>, String> {
    let now = hashes(dir)?;
    let mut out: Vec<String> = now
        .iter()
        .filter(|(p, h)| f.files.get(*p) != Some(*h))
        .map(|(p, _)| p.clone())
        .collect();
    out.extend(f.files.keys().filter(|p| !now.contains_key(*p)).cloned());
    out.sort();
    Ok(out)
}

/// Commit `commit` of `remote` (release `release`'s, when it is one) unpacked into `dir`, made
/// whole before it takes `dir`'s place.
fn take(
    remote: &dyn Remote,
    branch: &str,
    release: Option<&str>,
    commit: &str,
    dir: &Path,
) -> Result<(), String> {
    let archive = remote.archive(commit)?;
    let name = dir
        .file_name()
        .map_or_else(|| "world".into(), |n| n.to_string_lossy().into_owned());
    let staging = dir.with_file_name(format!(".{name}-fetching"));
    let old = dir.with_file_name(format!(".{name}-before"));
    for d in [&staging, &old] {
        if d.exists() {
            std::fs::remove_dir_all(d).map_err(|e| format!("{}: {e}", d.display()))?;
        }
    }
    let made = (|| -> Result<(), String> {
        std::fs::create_dir_all(&staging).map_err(|e| format!("{}: {e}", staging.display()))?;
        let files = unpack(&archive, &staging)?;
        if !files.contains_key("world.toml") {
            return Err(format!("{} holds no world.toml", remote.source()));
        }
        let marker = Fetched {
            source: remote.source(),
            branch: branch.to_owned(),
            release: release.map(str::to_owned),
            commit: commit.to_owned(),
            files,
        };
        let text = serde_json::to_string_pretty(&marker).map_err(|e| e.to_string())?;
        std::fs::write(staging.join(MARKER), text).map_err(|e| e.to_string())?;
        if dir.exists() {
            std::fs::rename(dir, &old).map_err(|e| format!("{}: {e}", dir.display()))?;
        }
        std::fs::rename(&staging, dir).map_err(|e| format!("{}: {e}", dir.display()))
    })();
    if made.is_err() && old.exists() && !dir.exists() {
        let _ = std::fs::rename(&old, dir);
    }
    let _ = std::fs::remove_dir_all(&staging);
    let _ = std::fs::remove_dir_all(&old);
    made
}

/// Fetch `offered` from `remote` into the folder for worlds `home`: its newest release (before its
/// first, its branch's newest commit), in a folder named for it. Answers its world file.
///
/// # Errors
/// A folder of that name already there, the remote's errors, a release that doesn't check, and an
/// archive that won't unpack or holds no world.
pub fn fetch(remote: &dyn Remote, offered: &Offered, home: &Path) -> Result<PathBuf, String> {
    let dir = home.join(offered.folder);
    if dir.exists() {
        return Err(format!(
            "There is already a {} folder in {}.",
            offered.folder,
            home.display()
        ));
    }
    std::fs::create_dir_all(home).map_err(|e| format!("{}: {e}", home.display()))?;
    let (release, commit) = newest(remote, offered.branch)?;
    take(remote, offered.branch, release.as_deref(), &commit, &dir)?;
    Ok(dir.join("world.toml"))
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

/// Bring fetched folder `dir` up to the newest release of `remote` (before its first, its
/// branch's newest commit): refused, naming them, while any of its files is not as fetched.
///
/// # Errors
/// A folder that wasn't fetched, local changes, the remote's errors, and a release that doesn't
/// check.
pub fn update(remote: &dyn Remote, dir: &Path) -> Result<Updated, String> {
    update_with(remote, dir, false)
}

/// Bring fetched folder `dir` up to the newest release of `remote` as [`update`] does, but over
/// the player's own changes, once they have said those may go: a folder with any is replaced by
/// the newest release, even one at that release already.
///
/// # Errors
/// A folder that wasn't fetched, the remote's errors, and a release that doesn't check.
pub fn update_overwriting(remote: &dyn Remote, dir: &Path) -> Result<Updated, String> {
    update_with(remote, dir, true)
}

fn update_with(remote: &dyn Remote, dir: &Path, overwrite: bool) -> Result<Updated, String> {
    let f =
        fetched(dir).ok_or_else(|| format!("{} was not fetched by the launcher", dir.display()))?;
    let changed = changes(dir, &f)?;
    if !changed.is_empty() && !overwrite {
        let shown: Vec<&str> = changed.iter().take(5).map(String::as_str).collect();
        return Err(format!(
            "This world's files were changed here ({}{}), so it isn't updated: an update would lose those changes. Move the folder aside to fetch it again.",
            shown.join(", "),
            if changed.len() > shown.len() {
                format!(" and {} more", changed.len() - shown.len())
            } else {
                String::new()
            }
        ));
    }
    let (release, commit) = newest(remote, &f.branch)?;
    if commit == f.commit && changed.is_empty() {
        // The same files, now a release's: only the record says so.
        if release != f.release {
            let marker = Fetched {
                release: release.clone(),
                ..f
            };
            let text = serde_json::to_string_pretty(&marker).map_err(|e| e.to_string())?;
            std::fs::write(dir.join(MARKER), text).map_err(|e| e.to_string())?;
        }
        return Ok(Updated::Current { commit, release });
    }
    take(remote, &f.branch, release.as_deref(), &commit, dir)?;
    Ok(Updated::Moved {
        from: f.commit,
        to: commit,
        release,
    })
}

#[cfg(test)]
mod tests {
    //! Behaviour: none (tooling: the launcher fetching a world repository for the player)
    use super::*;
    use std::cell::RefCell;

    /// A commit as a test has it: its id, and each file's path and text.
    type Commit = (String, Vec<(&'static str, &'static str)>);

    /// A release as a test has it: its tag, the commit it tags, and the release its manifest says
    /// it is.
    type Release = (String, String, String);

    /// A repository as a test has it: its branch's commits and its releases, newest last.
    struct Fake {
        commits: RefCell<Vec<Commit>>,
        releases: RefCell<Vec<Release>>,
    }

    impl Fake {
        fn new(files: Vec<(&'static str, &'static str)>) -> Self {
            Self {
                commits: RefCell::new(vec![(format!("{:040x}", 1), files)]),
                releases: RefCell::new(Vec::new()),
            }
        }
        fn commit(&self, files: Vec<(&'static str, &'static str)>) {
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
        fn release(&self, tag: &str) {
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
        fn archive(&self, commit: &str) -> Result<Vec<u8>, String> {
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
        assert_eq!(offered(true), [NEW_DERETH]);
        assert!(offered(false).is_empty());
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
        let world = fetch(&remote, &OFFERED[0], &home).unwrap();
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
        assert_eq!(f.words(), "main at 0000000000 (a-world has no release yet)");
        assert_eq!(f.files.len(), 2);
        assert!(changes(&home.join("New Dereth"), &f).unwrap().is_empty());
        let listed = crate::components::list_worlds(Some(&home), &[]);
        assert!(
            listed.iter().any(|(w, mine)| *w == world && *mine),
            "{listed:?}"
        );
        // A second fetch finds the folder there.
        assert!(fetch(&remote, &OFFERED[0], &home)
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
        let world = fetch(&remote, &OFFERED[0], &home).unwrap();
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
        let world = fetch(&remote, &OFFERED[0], &home).unwrap();
        let dir = world.parent().unwrap();
        assert_eq!(
            std::fs::read_to_string(dir.join("base/emergence/pack.toml")).unwrap(),
            "two"
        );
        let f = fetched(dir).unwrap();
        assert_eq!(f.release.as_deref(), Some("v0.2.0"));
        assert_eq!(f.commit, at(2));
        assert_eq!(f.words(), "a-world v0.2.0");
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
        let world = fetch(&remote, &OFFERED[0], &home).unwrap();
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
        assert!(changes(dir, &f).unwrap().is_empty());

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
        let world = fetch(&remote, &OFFERED[0], &home).unwrap();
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
        let refused = fetch(&remote, &OFFERED[0], &home).unwrap_err();
        assert!(refused.contains("is of v0.0.9"), "{refused}");
        assert!(!home.join("New Dereth").exists());

        let remote = Fake::new(files("one"));
        remote.release("v0.1.0");
        let world = fetch(&remote, &OFFERED[0], &home).unwrap();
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
