//! A hosted world following its world repository's releases: the world's own rows, released with
//! every change to the repository, put in by themselves as the world's server updates are.
//!
//! A world whose era plays a world repository ([`LINES`]: New Dereth's) serves one layer of it,
//! fetched from a release by Get world database ([`fetched`] records which). Each check reads the
//! newest release's `manifest.json` (that one release, never a list of them) and compares the layer
//! served with it ([`dereth_world_release::step`]):
//!
//! - its pack and its land are what the world serves: nothing to do, or, when only the layer's
//!   text moved, the release is recorded and nothing is swapped;
//! - its pack changed, or the land's recipe did: the new world is downloaded (or, for a layer no
//!   release packs, built from the release's rows) into the world's folder, and goes in when the
//!   world next stops or starts. A world that updates by itself ([`host_updates::automatic`], on
//!   unless turned off) downloads it at once and, while it runs, counts down for its players with
//!   its own `shutdown` and restarts into it ([`crate::host_runtime`]); otherwise it waits for the
//!   host to take it;
//! - a world that plays the host's own edits (a published Lyceum world, or changes made in the
//!   world over the database it plays), or a world database or land of its own, is held and says
//!   so: it is never overwritten;
//! - a pack that needs a newer Empyrean waits for the server's own update;
//! - a world whose land changed waits until the land it plays can serve the new one
//!   ([`land_is_built`]).
//!
//! The world database replaced is kept beside the new one, so Undo puts it back
//! ([`rollback`]), and an update undone isn't taken by itself again. Anything that fails on the
//! way leaves the world on the one it played. What the world serves, and the change log entries of
//! the release its layer last changed in, are on its page ([`view`]).
//!
//! The network is behind [`Releases`] and the download and build behind [`Fetcher`], so how a world
//! follows its releases is checked without either.

use std::path::{Path, PathBuf};

use dereth_world_release::{self as release, Fetch, Hold, Manifest, Served, Step};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::{host_config, host_runtime, host_updates};

/// A world repository an era plays: the line `empyrean-import fetch --world` names, the
/// repository its releases are published in, and the layer served (empty: the newest written
/// layer of each release).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Line {
    pub era: &'static str,
    pub line: &'static str,
    pub repository: &'static str,
    pub layer: &'static str,
    /// The world's name, as the page says it.
    pub name: &'static str,
}

/// Every era that plays a world repository, and its line.
pub const LINES: [Line; 1] = [Line {
    era: "newdereth",
    line: "newdereth-emergence",
    repository: "dereth-network/empyrean-world-newdereth",
    layer: "",
    name: "New Dereth",
}];

/// The line era `era` plays, when it plays one.
#[must_use]
pub fn line_of(era: &str) -> Option<&'static Line> {
    LINES.iter().find(|l| l.era == era)
}

/// The file in a world's folder that says what it serves of its world repository.
pub const RECORD: &str = "world-release.json";

/// The new world a check downloads into, in the world's folder, until it goes in.
const CANDIDATE: &str = "world-update.pack";

/// The folder a layer no release packs is built in, from its release's rows.
const SOURCE: &str = "world-update-source";

/// The largest release answer and manifest read.
const MANIFEST_LIMIT: u64 = 16 * 1024 * 1024;

/// A newer world a check found: what the world serves once it is in, whether it is built rather
/// than downloaded, whether the land changed with it, and the change log entries of its release.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Offer {
    pub to: Served,
    /// No release packs its world, which is built from the release's rows.
    #[serde(default)]
    pub build: bool,
    /// The world is the one served, and only the land changed.
    #[serde(default)]
    pub land_only: bool,
    #[serde(default)]
    pub notes: String,
}

/// What a world keeps of its world repository ([`RECORD`]).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Record {
    /// What it serves.
    pub served: Option<Served>,
    /// The change log entries of the release the layer served last changed in.
    pub notes: String,
    /// A newer world found, which waits for the host to take it.
    pub offer: Option<Offer>,
    /// A newer world downloaded, which goes in when the world next stops or starts.
    pub pending: Option<Offer>,
    /// What it served before its last update, which Undo puts back.
    pub undo: Option<Served>,
    /// A release whose update was undone, canceled or did not go in: it is not taken by itself
    /// again.
    pub skipped: Option<String>,
    /// What the last check, update or undo said.
    pub message: Option<String>,
    /// When the world's releases were last checked, in seconds since 1970.
    pub checked: Option<u64>,
}

/// The record of the world in `dir`; empty when it has none.
#[must_use]
pub fn record(dir: &Path) -> Record {
    std::fs::read(dir.join(RECORD))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}

fn save(dir: &Path, record: &Record) -> Result<(), String> {
    host_runtime::write_json(&dir.join(RECORD), record)
}

/// What a world's page shows of its world repository.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct View {
    /// The world's name.
    pub name: String,
    /// The layer served and the release it was taken from, once known.
    pub layer: Option<String>,
    pub release: Option<String>,
    /// The change log entries of the release the layer last changed in.
    pub notes: String,
    /// A newer release found, waiting for the host, and its change log entries.
    pub offered: Option<String>,
    pub offered_notes: String,
    /// A newer release downloaded, going in at the next stop or start.
    pub pending: Option<String>,
    /// The release Undo goes back to.
    pub undo: Option<String>,
    pub message: Option<String>,
    pub checked: Option<u64>,
}

/// What the page shows of the world in `dir`'s world repository; `None` for a world whose era
/// plays none.
#[must_use]
pub fn view(dir: &Path) -> Option<View> {
    let text = std::fs::read_to_string(dir.join("empyrean.toml")).ok()?;
    let line = line_of(&host_config::Settings::from_config(&text).ok()?.era)?;
    let r = record(dir);
    Some(View {
        name: line.name.to_owned(),
        layer: r.served.as_ref().map(|s| s.layer.clone()),
        release: r.served.as_ref().map(|s| s.release.clone()),
        notes: r.notes,
        offered: r.offer.as_ref().map(|o| o.to.release.clone()),
        offered_notes: r.offer.map(|o| o.notes).unwrap_or_default(),
        pending: r.pending.map(|o| o.to.release),
        undo: r.undo.map(|s| s.release),
        message: r.message,
        checked: r.checked,
    })
}

/// The release a world's next stop or start puts in, when one is downloaded.
#[must_use]
pub fn pending_release(dir: &Path) -> Option<String> {
    record(dir).pending.map(|o| o.to.release)
}

/// The words the world's countdown gives for its pending world: `New Dereth v0.2.0`.
#[must_use]
pub fn pending_words(dir: &Path) -> Option<String> {
    let text = std::fs::read_to_string(dir.join("empyrean.toml")).ok()?;
    let line = line_of(&host_config::Settings::from_config(&text).ok()?.era)?;
    pending_release(dir).map(|r| format!("{} {r}", line.name))
}

/// Get world database's output (`empyrean-import fetch --world <line>`), read for what it fetched:
/// `layer <id> of <world> <tag> is dataset <id>, already cached`, or `cached layer <id> of <world>
/// <tag> (dataset <id>, ...)`. The world, the release, the layer and its dataset id.
#[must_use]
pub fn fetched_layer(said: &str) -> Option<Served> {
    said.lines().find_map(|line| {
        let line = line.trim();
        let rest = line
            .strip_prefix("cached layer ")
            .or_else(|| line.strip_prefix("layer "))?;
        let words: Vec<&str> = rest.split_whitespace().collect();
        // <id> of <world> <tag> is dataset <id>, | <id> of <world> <tag> (dataset <id>,
        let (layer, world, tag) = match words.as_slice() {
            [layer, "of", world, tag, ..] => (*layer, *world, *tag),
            _ => return None,
        };
        let at = words
            .iter()
            .position(|w| w.trim_start_matches('(') == "dataset")?;
        let dataset = words.get(at + 1)?.trim_end_matches([',', ')']);
        (release::version(tag).is_some()
            && !dataset.is_empty()
            && dataset.bytes().all(|b| b.is_ascii_hexdigit()))
        .then(|| Served {
            world: world.to_owned(),
            release: tag.to_owned(),
            layer: layer.to_owned(),
            dataset_id: dataset.to_owned(),
            ..Served::default()
        })
    })
}

/// After Get world database fetched the world in `dir` a layer of its line's release, as its
/// output `said` names it: that is what it serves now. The next check fills in the rest from that
/// release's manifest. What Undo would have put back, and any update waiting, are dropped: the
/// world database they were made against is gone.
///
/// # Errors
/// A record that can't be written.
pub fn fetched(dir: &Path, said: &str) -> Result<(), String> {
    let Some(served) = fetched_layer(said) else {
        return Ok(());
    };
    let _ = std::fs::remove_file(dir.join(CANDIDATE));
    save(
        dir,
        &Record {
            served: Some(served),
            ..Record::default()
        },
    )
}

/// What a check reads from the network: GitHub's releases API answer about a release, and a file.
pub trait Releases {
    /// The releases API's answer about the newest release of `repository` (`tag` `None`), or the
    /// one tagged `tag`.
    ///
    /// # Errors
    /// A request that fails, in words for a person.
    fn release(&self, repository: &str, tag: Option<&str>) -> Result<String, String>;
    /// The bytes at `url`, at most `limit` of them.
    ///
    /// # Errors
    /// A request that fails, or a file over `limit`.
    fn bytes(&self, url: &str, limit: u64) -> Result<Vec<u8>, String>;
}

/// GitHub, as the launcher reaches it.
#[derive(Debug, Clone, Copy)]
pub struct GitHub;

impl Releases for GitHub {
    fn release(&self, repository: &str, tag: Option<&str>) -> Result<String, String> {
        let api = format!("https://api.github.com/repos/{repository}/releases");
        let url = match tag {
            Some(t) => format!("{api}/tags/{t}"),
            None => format!("{api}/latest"),
        };
        let bytes = crate::components::download(&url, MANIFEST_LIMIT, &mut |_, _| {})?;
        String::from_utf8(bytes).map_err(|_| "GitHub's answer is not text.".to_owned())
    }

    fn bytes(&self, url: &str, limit: u64) -> Result<Vec<u8>, String> {
        crate::components::download(url, limit, &mut |_, _| {})
    }
}

/// How a newer world is got into the world's folder.
pub trait Fetcher {
    /// Download layer `to.layer`'s pack of release `to.release` of `line` into `out`, checked.
    ///
    /// # Errors
    /// A download or a check that fails.
    fn pack(&self, line: &Line, to: &Served, out: &Path) -> Result<(), String>;
    /// Build layer `to.layer` of release `to.release` of `line`, which no release packs, into
    /// `out`, from the release's rows.
    ///
    /// # Errors
    /// A download or a build that fails.
    fn build(&self, line: &Line, to: &Served, out: &Path) -> Result<(), String>;
}

/// The world's own `empyrean-import`, beside its server: it downloads a layer's pack as Get world
/// database does, checking it against the release's manifest and that this Empyrean reads it, and
/// builds a layer from the release's rows.
#[derive(Debug, Clone)]
pub struct Import {
    pub program: PathBuf,
}

impl Import {
    /// The `empyrean-import` beside the server of the world in `dir`.
    ///
    /// # Errors
    /// A world whose definition doesn't read, or no `empyrean-import` beside its server.
    pub fn of(dir: &Path) -> Result<Self, String> {
        let definition = host_runtime::read_definition(dir)?;
        let program = definition
            .program
            .with_file_name(format!("empyrean-import{}", std::env::consts::EXE_SUFFIX));
        if !program.is_file() {
            return Err("empyrean-import is missing beside empyrean-server.".into());
        }
        Ok(Self { program })
    }

    fn run(&self, args: &[&std::ffi::OsStr], dir: &Path) -> Result<(), String> {
        let output = crate::components::command(&self.program)
            .args(args)
            .current_dir(dir)
            .output()
            .map_err(|e| e.to_string())?;
        if output.status.success() {
            Ok(())
        } else {
            Err(host_config::redact(&String::from_utf8_lossy(
                &output.stderr,
            )))
        }
    }
}

impl Fetcher for Import {
    fn pack(&self, line: &Line, to: &Served, out: &Path) -> Result<(), String> {
        let dir = out.parent().unwrap_or(out);
        self.run(
            &[
                "fetch".as_ref(),
                "--world".as_ref(),
                line.line.as_ref(),
                "--version".as_ref(),
                to.release.as_ref(),
                "--layer".as_ref(),
                to.layer.as_ref(),
                "--pack".as_ref(),
                "--out".as_ref(),
                out.as_os_str(),
            ],
            dir,
        )
    }

    fn build(&self, line: &Line, to: &Served, out: &Path) -> Result<(), String> {
        let dir = out.parent().unwrap_or(out);
        let source = dir.join(SOURCE);
        let (owner, repo) = line
            .repository
            .split_once('/')
            .ok_or("The world's repository has no owner.")?;
        let archive = crate::world_repos::Remote::archive(
            &crate::world_repos::GitHub { owner, repo },
            &to.release,
        )?;
        if source.exists() {
            std::fs::remove_dir_all(&source).map_err(|e| e.to_string())?;
        }
        std::fs::create_dir_all(&source).map_err(|e| e.to_string())?;
        let built = crate::world_repos::unpack(&archive, &source).and_then(|_| {
            self.run(
                &[
                    "world".as_ref(),
                    "build".as_ref(),
                    "--world".as_ref(),
                    source.join("world.toml").as_os_str(),
                    "--layer".as_ref(),
                    to.layer.as_ref(),
                    "--out".as_ref(),
                    out.as_os_str(),
                ],
                dir,
            )
        });
        let _ = std::fs::remove_dir_all(&source);
        built
    }
}

/// A release as the releases API answers about it: its tag, its notes, and its manifest's address
/// and the SHA-256 GitHub publishes for it.
struct Answer {
    tag: String,
    notes: String,
    manifest: String,
    digest: Option<String>,
}

fn answer(json: &str) -> Result<Answer, String> {
    let v: serde_json::Value =
        serde_json::from_str(json).map_err(|_| "GitHub's answer about a release is not JSON.")?;
    let tag = v["tag_name"]
        .as_str()
        .filter(|t| release::version(t).is_some())
        .ok_or("GitHub's answer names no release such as v0.1.0.")?
        .to_owned();
    let asset = v["assets"]
        .as_array()
        .and_then(|a| {
            a.iter()
                .find(|a| a["name"].as_str() == Some(release::MANIFEST))
        })
        .ok_or_else(|| format!("Release {tag} has no {}.", release::MANIFEST))?;
    Ok(Answer {
        notes: v["body"].as_str().unwrap_or_default().trim().to_owned(),
        manifest: asset["browser_download_url"]
            .as_str()
            .ok_or("The manifest has no address.")?
            .to_owned(),
        digest: asset["digest"]
            .as_str()
            .map(|d| d.strip_prefix("sha256:").unwrap_or(d).to_ascii_lowercase()),
        tag,
    })
}

fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// The newest release of `line`: its manifest, checked against the SHA-256 GitHub publishes and
/// against the release it is of, and its notes.
fn newest(net: &dyn Releases, line: &Line) -> Result<(Manifest, String), String> {
    let a = answer(&net.release(line.repository, None)?)?;
    let bytes = net.bytes(&a.manifest, MANIFEST_LIMIT)?;
    if a.digest.as_deref().is_some_and(|d| d != sha256_hex(&bytes)) {
        return Err(format!(
            "{}'s {} is not the file GitHub published.",
            a.tag,
            release::MANIFEST
        ));
    }
    let text = String::from_utf8(bytes).map_err(|_| "The manifest is not text.".to_owned())?;
    let manifest = Manifest::parse(&text).map_err(|e| format!("{}: {e}", release::MANIFEST))?;
    if manifest.release != a.tag {
        return Err(format!(
            "{}'s {} is of {}.",
            a.tag,
            release::MANIFEST,
            manifest.release
        ));
    }
    Ok((manifest, a.notes))
}

/// The change log entries of release `tag`: `newest_notes` when it is the newest, `newest_tag`,
/// else its own notes, asked for. Nothing when they can't be read: they are only shown.
fn notes_of(
    net: &dyn Releases,
    line: &Line,
    tag: &str,
    newest_tag: &str,
    newest_notes: &str,
) -> String {
    if tag == newest_tag {
        return newest_notes.to_owned();
    }
    net.release(line.repository, Some(tag))
        .and_then(|j| answer(&j))
        .map(|a| a.notes)
        .unwrap_or_default()
}

/// Why the world configured by `text` in `dir` doesn't follow its releases, when it doesn't: it
/// plays the host's own edits (a published Lyceum world, or a content overlay of changes made in
/// the world), or a world database or a land of its own.
#[must_use]
pub fn hold_of(text: &str, dir: &Path) -> Option<Hold> {
    let plays = host_config::plays(text, dir);
    if plays.database == "lyceum" || plays.content_overlay.is_some() {
        Some(Hold::HostEdits)
    } else if plays.database != "era" || (plays.dat_overlay.is_some() && !plays.data_set) {
        Some(Hold::OwnWorld)
    } else {
        None
    }
}

/// Whether the land the world configured by `text` in `dir` plays can serve the release's `land`
/// (its recipe's digest, and what the release says the recipe builds), so a newer world whose land
/// changed goes in only over its land. `None` when that can't be told: then the update goes ahead,
/// and the land is checked as the world starts. This launcher tells nothing yet, so a land that
/// changed never holds an update back.
#[must_use]
pub fn land_is_built(land: &release::Land, text: &str, dir: &Path) -> Option<bool> {
    let _ = (land, text, dir);
    None
}

/// Check the world in `dir`'s world repository for a newer release, at `now` (seconds since
/// 1970), reading through `net` and downloading or building through `fetch`. A newer world
/// downloads at once when the world updates by itself (`automatic`), or when `take` names its
/// release (the host took it); otherwise it waits for the host. A world whose era plays no world
/// repository is left alone.
///
/// # Errors
/// What a check couldn't do, also kept as the record's message. The world plays what it played.
pub fn check(
    dir: &Path,
    net: &dyn Releases,
    fetch: &dyn Fetcher,
    automatic: bool,
    take: Option<&str>,
    now: u64,
) -> Result<(), String> {
    let _held = host_updates::hold(dir)?;
    let text = std::fs::read_to_string(dir.join("empyrean.toml")).map_err(|e| e.to_string())?;
    let Some(line) = line_of(&host_config::Settings::from_config(&text)?.era) else {
        return Ok(());
    };
    let mut r = record(dir);
    r.checked = Some(now);
    let result = check_held(dir, &text, line, &mut r, net, fetch, automatic, take);
    if let Err(error) = &result {
        r.message = Some(error.clone());
    }
    save(dir, &r)?;
    result
}

#[allow(clippy::too_many_arguments)]
fn check_held(
    dir: &Path,
    text: &str,
    line: &Line,
    r: &mut Record,
    net: &dyn Releases,
    fetch: &dyn Fetcher,
    automatic: bool,
    take: Option<&str>,
) -> Result<(), String> {
    let hold = hold_of(text, dir);
    if let Some(hold) = hold {
        r.offer = None;
        r.message = Some(hold.words(line.name));
        return Ok(());
    }
    let pack = crate::host_publication::pack_path(dir);
    if r.served.is_none() && !pack.is_file() {
        r.message = Some("Get the world database first.".into());
        return Ok(());
    }
    let empyrean = host_runtime::read_definition(dir)?.version;
    let (manifest, newest_notes) = newest(net, line)?;
    // A world fetched before it kept a record is known by its world database's own SHA-256: the
    // newest release's pack when it is that, else another world, to be swapped.
    let served = match r.served.clone() {
        Some(s) => s,
        None => Served {
            world: manifest.world.clone(),
            pack_sha256: Some(file_sha256(&pack)?),
            ..Served::default()
        },
    };
    let step = release::step(
        &manifest,
        &release::Host {
            served: &served,
            wanted: line.layer,
            empyrean: &empyrean,
            hold,
        },
    )?;
    let notes_for = |tag: &str| notes_of(net, line, tag, &manifest.release, &newest_notes);
    let swap = match step {
        Step::Current => {
            if r.notes.is_empty() {
                r.notes = notes_for(&changed_in(&served));
            }
            r.offer = None;
            r.message = Some(format!("{} {} is the newest.", line.name, manifest.release));
            return Ok(());
        }
        Step::Record(to) => {
            r.notes = notes_for(&changed_in(&to));
            r.message = Some(format!(
                "{} {} is the newest, and changes nothing this world plays.",
                line.name, manifest.release
            ));
            r.served = Some(to);
            r.offer = None;
            return Ok(());
        }
        Step::Held(hold) => {
            r.offer = None;
            r.message = Some(hold.words(line.name));
            return Ok(());
        }
        Step::WaitsForServer { release, needs } => {
            r.offer = None;
            r.message = Some(format!(
                "{} {release} needs Empyrean {needs} or newer. It goes in after Empyrean's update.",
                line.name
            ));
            return Ok(());
        }
        Step::Swap(swap) => swap,
    };
    let tag = swap.to.release.clone();
    if r.pending.as_ref().is_some_and(|p| p.to.release == tag) {
        return Ok(());
    }
    if swap.land {
        if let Some(land) = &manifest.land {
            if land_is_built(land, text, dir) == Some(false) {
                r.offer = None;
                r.message = Some(format!(
                    "{} {tag} changes the land. Build the New Dereth data set again in the \
                     Library; the world updates once it plays the new land.",
                    line.name
                ));
                return Ok(());
            }
        }
    }
    let offer = Offer {
        notes: notes_for(&changed_in(&swap.to)),
        build: matches!(swap.fetch, Some(Fetch::Build)),
        land_only: swap.fetch.is_none(),
        to: swap.to,
    };
    let taken = take == Some(tag.as_str());
    if !taken && (!automatic || r.skipped.as_deref() == Some(tag.as_str())) {
        r.message = Some(format!("{} {tag} is out.", line.name));
        r.offer = Some(offer);
        return Ok(());
    }
    r.offer = None;
    let candidate = dir.join(CANDIDATE);
    let _ = std::fs::remove_file(&candidate);
    if !offer.land_only {
        let got = if offer.build {
            fetch.build(line, &offer.to, &candidate)
        } else {
            fetch.pack(line, &offer.to, &candidate).and_then(|()| {
                let sha = file_sha256(&candidate)?;
                if offer
                    .to
                    .pack_sha256
                    .as_deref()
                    .is_some_and(|want| want != sha)
                {
                    return Err("The download is not the pack the release names.".into());
                }
                Ok(())
            })
        };
        if let Err(error) = got {
            let _ = std::fs::remove_file(&candidate);
            r.offer = Some(offer);
            return Err(format!(
                "Could not get {} {tag}: {error} The world plays {} as before.",
                line.name, served.release
            ));
        }
    }
    r.skipped = None;
    r.message = Some(if automatic {
        format!(
            "{} {tag} is downloaded. The world restarts into it after a countdown.",
            line.name
        )
    } else {
        format!(
            "{} {tag} is downloaded. It goes in the next time this world stops or starts.",
            line.name
        )
    });
    r.pending = Some(offer);
    Ok(())
}

fn file_sha256(path: &Path) -> Result<String, String> {
    use std::io::Read as _;
    let mut file = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let mut hash = Sha256::new();
    let mut buf = vec![0; 256 * 1024];
    loop {
        let n = file.read(&mut buf).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        hash.update(&buf[..n]);
    }
    Ok(hash.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

/// The tag of the release the layer `s` serves last changed in, whose notes are its change log
/// entries.
fn changed_in(s: &Served) -> String {
    s.version
        .as_deref()
        .map_or_else(|| s.release.clone(), |v| format!("v{v}"))
}

/// `pack` with `suffix` after its name: the world database Undo puts back is `<pack>.previous`.
fn beside(pack: &Path, suffix: &str) -> PathBuf {
    let mut name = pack.as_os_str().to_owned();
    name.push(suffix);
    PathBuf::from(name)
}

/// Put the world downloaded for the stopped world in `dir` in: the world database it plays is
/// kept beside it for Undo, and the downloaded one takes its place. A world that has come to play
/// its own since the download keeps it. Anything that fails leaves the world database it played.
///
/// # Errors
/// A world database that won't move, said in the record too.
pub fn apply_pending(dir: &Path) -> Result<(), String> {
    let _held = host_updates::hold(dir)?;
    let mut r = record(dir);
    let Some(offer) = r.pending.take() else {
        return Ok(());
    };
    let text = std::fs::read_to_string(dir.join("empyrean.toml")).map_err(|e| e.to_string())?;
    let name =
        line_of(&host_config::Settings::from_config(&text)?.era).map_or("The world", |l| l.name);
    let candidate = dir.join(CANDIDATE);
    let result = (|| {
        if let Some(hold) = hold_of(&text, dir) {
            return Err(hold.words(name));
        }
        if !offer.land_only {
            let pack = crate::host_publication::pack_path(dir);
            let kept = beside(&pack, ".previous");
            if !candidate.is_file() {
                return Err("The downloaded world is gone.".into());
            }
            let _ = std::fs::remove_file(&kept);
            std::fs::rename(&pack, &kept).map_err(|e| e.to_string())?;
            if let Err(error) = std::fs::rename(&candidate, &pack) {
                let _ = std::fs::rename(&kept, &pack);
                return Err(error.to_string());
            }
            // The world database is no ACE release's now.
            let _ = std::fs::remove_file(host_config::base_record(&pack));
        }
        Ok(())
    })();
    match result {
        Ok(()) => {
            r.undo = if offer.land_only {
                r.undo.take()
            } else {
                r.served.take()
            };
            r.message = Some(format!("Updated the world to {name} {}.", offer.to.release));
            r.notes = offer.notes;
            r.served = Some(offer.to);
            save(dir, &r)
        }
        Err(error) => {
            let _ = std::fs::remove_file(&candidate);
            r.skipped = Some(offer.to.release.clone());
            let was = r
                .served
                .as_ref()
                .map_or_else(String::new, |s| format!(" {}", s.release));
            let message =
                format!("The world update did not go in: {error} The world plays{was} as before.");
            r.message = Some(message.clone());
            save(dir, &r)?;
            Err(message)
        }
    }
}

/// Undo the stopped world in `dir`'s last world update: the world database it played before
/// takes its place back, and that release isn't taken by itself again. What it serves now.
///
/// # Errors
/// No update to undo, or a world database that won't move.
pub fn rollback(dir: &Path) -> Result<String, String> {
    let _held = host_updates::hold(dir)?;
    let mut r = record(dir);
    let was = r.undo.clone().ok_or("There is no world update to undo.")?;
    let pack = crate::host_publication::pack_path(dir);
    let kept = beside(&pack, ".previous");
    if !kept.is_file() {
        return Err("The world database it played before is gone.".into());
    }
    let undone = beside(&pack, ".undone");
    let _ = std::fs::remove_file(&undone);
    std::fs::rename(&pack, &undone).map_err(|e| e.to_string())?;
    if let Err(error) = std::fs::rename(&kept, &pack) {
        let _ = std::fs::rename(&undone, &pack);
        return Err(error.to_string());
    }
    let _ = std::fs::remove_file(&undone);
    r.skipped = r.served.as_ref().map(|s| s.release.clone());
    r.served = Some(was.clone());
    r.undo = None;
    r.pending = None;
    r.notes = String::new();
    r.message = Some(format!("Back on {}.", was.release));
    let _ = std::fs::remove_file(dir.join(CANDIDATE));
    save(dir, &r)?;
    Ok(was.release)
}

/// Drop the world update downloaded for the world in `dir`: it waits for the host again, and isn't
/// downloaded by itself.
///
/// # Errors
/// A record that can't be written.
pub fn cancel(dir: &Path) -> Result<(), String> {
    let _held = host_updates::hold(dir)?;
    let mut r = record(dir);
    if let Some(offer) = r.pending.take() {
        r.skipped = Some(offer.to.release.clone());
        r.offer = Some(offer);
    }
    let _ = std::fs::remove_file(dir.join(CANDIDATE));
    r.message = Some("World update canceled.".into());
    save(dir, &r)
}

/// Seconds since 1970, now: when a check made by the launcher or a world's supervisor ran.
#[must_use]
pub fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// Check the world in `dir` for a newer release of its world repository over the network, with
/// its own `empyrean-import`.
///
/// # Errors
/// As [`check`].
pub fn check_now(dir: &Path, take: Option<&str>) -> Result<(), String> {
    let text = std::fs::read_to_string(dir.join("empyrean.toml")).map_err(|e| e.to_string())?;
    if line_of(&host_config::Settings::from_config(&text)?.era).is_none() {
        return Ok(());
    }
    let import = Import::of(dir)?;
    check(
        dir,
        &GitHub,
        &import,
        host_updates::automatic(dir),
        take,
        now(),
    )
}

#[cfg(test)]
mod tests;
