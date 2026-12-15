//! A hosted Yalain world following the world database's releases (`yalain-world`,
//! [`host_world::YALAIN`]), as an Empyrean world follows its world repository: the same record,
//! page, countdown, Undo and setting ([`crate::host_world`]).
//!
//! Each release of the world database is one archive, with a `manifest.json` beside it naming the
//! archive's SHA-256 and the oldest Yalain that serves it. A check reads the newest manifest and
//! compares it with the release the world serves: the one its `yalain.toml` names by tag
//! (`[server] world_database`, with `world_database_sha256`), else the one its Yalain pins. A
//! newer one is fetched by the world's own Yalain into the player's cache (or the world's own
//! folder, for a world that keeps its own), then tried there: that Yalain checks and compiles it
//! against the world's install. One it can't read waits for Yalain's update, and isn't fetched
//! again until Yalain changes. One that passes goes in when the world next stops or starts, which
//! is naming it in `yalain.toml`: nothing is copied, since every release has a folder of its own.
//! Undo names the release before.
//!
//! A world that plays a published Athenaeum world, or a world database of its own, is held and
//! says so: it is never overwritten. A world whose Yalain is too old to name a release by tag
//! waits for Yalain's update.
//!
//! After Yalain itself updates, the world serves the newer of the release it followed and the one
//! the new Yalain pins ([`after_server_update`]). Once a release goes in, the releases this world
//! fetched that no hosted world serves, can go back to or has pending are removed from the cache
//! ([`prune`]).
//!
//! The world's Yalain is behind [`Yalain`], so how a world follows is checked without a server.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use dereth_world_release::{self as release, Hold, Served};

use crate::host_world::{self, Offer, Record, Releases, YALAIN};
use crate::host_yalain::{self, Serving, OWN_DATABASE};
use crate::{host_runtime, host_updates};

/// The folder a release is tried in, in the world's folder, while it is.
const TRIAL: &str = "world-update-trial";

/// What following needs of the world's own Yalain.
pub trait Yalain {
    /// The world database release it pins and that release's archive's SHA-256, as its release
    /// facts say; the SHA-256 is `None` from a Yalain whose facts don't name it, one too old to
    /// serve a release named by tag.
    fn pin(&self) -> Option<(String, Option<String>)>;
    /// Fetch release `tag`, held to its archive's SHA-256 `sha256`, into the player's cache, or
    /// `into`. Its folder.
    ///
    /// # Errors
    /// A fetch that failed, or a release this Yalain refuses, in its words.
    fn fetch(&self, tag: &str, sha256: &str, into: Option<&Path>) -> Result<PathBuf, String>;
    /// Check and compile the release in `folder` against the install `dats`, writing only in
    /// `scratch`.
    ///
    /// # Errors
    /// Why it doesn't, in a line.
    fn trial(&self, folder: &Path, dats: &Path, scratch: &Path) -> Result<(), String>;
}

/// The world's own Yalain, beside it in its server folder.
#[derive(Debug, Clone)]
pub struct Program {
    pub program: PathBuf,
    /// The world's folder, where it runs.
    pub dir: PathBuf,
}

impl Program {
    /// The Yalain the world in `dir` runs.
    ///
    /// # Errors
    /// A world whose definition doesn't read.
    pub fn of(dir: &Path) -> Result<Self, String> {
        Ok(Self {
            program: host_runtime::read_definition(dir)?.program,
            dir: dir.to_path_buf(),
        })
    }

    fn run(&self, args: &[&std::ffi::OsStr]) -> Result<(), String> {
        let out = crate::components::command(&self.program)
            .args(args)
            .current_dir(&self.dir)
            .stdin(std::process::Stdio::null())
            .output()
            .map_err(|e| format!("Could not run Yalain: {e}"))?;
        if out.status.success() {
            return Ok(());
        }
        let said = String::from_utf8_lossy(&out.stderr);
        Err(said
            .lines()
            .rev()
            .find(|l| !l.trim().is_empty())
            .unwrap_or("Yalain did not say why.")
            .trim()
            .trim_start_matches("yalain: ")
            .to_owned())
    }
}

impl Yalain for Program {
    fn pin(&self) -> Option<(String, Option<String>)> {
        host_yalain::program_facts(&self.program)
    }

    fn fetch(&self, tag: &str, sha256: &str, into: Option<&Path>) -> Result<PathBuf, String> {
        host_yalain::fetch_named(&self.program, &self.dir, tag, sha256, into)
    }

    fn trial(&self, folder: &Path, dats: &Path, scratch: &Path) -> Result<(), String> {
        let (folder, dats) = (folder.as_os_str(), dats.as_os_str());
        self.run(&[
            "world".as_ref(),
            "check".as_ref(),
            folder,
            "--dats".as_ref(),
            dats,
        ])?;
        self.run(&[
            "world".as_ref(),
            "compile".as_ref(),
            "--dats".as_ref(),
            dats,
            "--world-db".as_ref(),
            folder,
            "--overlay".as_ref(),
            scratch.join("overlay").as_os_str(),
            "--out".as_ref(),
            scratch.join("tables").as_os_str(),
        ])
    }
}

/// What a Yalain world serving release `tag`, whose archive's SHA-256 is `sha256`, records.
#[must_use]
pub fn served_of(tag: &str, sha256: Option<&str>) -> Served {
    let sha = sha256.map(str::to_ascii_lowercase);
    Served {
        world: YALAIN.line.to_owned(),
        release: tag.to_owned(),
        layer: YALAIN.layer.to_owned(),
        // A one-archive world's dataset is its archive's SHA-256's first 32 hex digits.
        dataset_id: sha
            .as_deref()
            .map(|s| s.get(..32).unwrap_or(s).to_owned())
            .unwrap_or_default(),
        pack_sha256: sha,
        ..Served::default()
    }
}

/// A hold, said for the host.
fn held(hold: Hold) -> String {
    match hold {
        Hold::HostEdits => {
            "This world plays your own edits, so it keeps them: world database releases are not \
             put in."
        }
        Hold::OwnWorld => {
            "This world plays a world database of its own, so it keeps it: world database \
             releases are not put in."
        }
    }
    .to_owned()
}

/// Why the Yalain world configured by `text` in `dir` doesn't follow the world database's
/// releases, when it doesn't: it plays a published Athenaeum world, or a world database of its own.
#[must_use]
pub fn hold_of(text: &str, dir: &Path) -> Option<Hold> {
    match host_yalain::plays(text, dir, None).database {
        "athenaeum" => Some(Hold::HostEdits),
        "own" => Some(Hold::OwnWorld),
        _ => None,
    }
}

/// The release the Yalain world configured by `text` in `dir` serves, as its record should say: the
/// one its configuration names, else its Yalain's pin (`pin`), else the one its first fetch
/// found. The record's is kept while it is that release, since it knows more of it. `None` for a
/// world that has no world database yet.
fn serving(
    text: &str,
    dir: &Path,
    r: &Record,
    pin: Option<&(String, Option<String>)>,
) -> Option<Served> {
    let keys = Serving::of(text);
    let (tag, sha) = match (keys.named(), keys.own()) {
        (Some((tag, sha)), _) => (tag, Some(sha)),
        (None, Some(tag)) => (tag, None),
        (None, None) => match pin {
            Some((tag, sha)) => (tag.clone(), sha.clone()),
            None => (host_yalain::pinned_release(dir)?, None),
        },
    };
    if let Some(s) = r.served.as_ref().filter(|s| s.release == tag) {
        if sha.is_none() || s.pack_sha256 == sha {
            return Some(s.clone());
        }
    }
    // A release in the world's own folder is known by its SHA-256 when it is the pin.
    let sha = sha.or_else(|| pin.filter(|(t, _)| *t == tag).and_then(|(_, s)| s.clone()));
    Some(served_of(&tag, sha.as_deref()))
}

/// Check the Yalain world in `dir` for a newer release of the world database, at `now` (seconds
/// since 1970), reading through `net` and fetching and trying it with `yalain`. A newer release is
/// fetched and tried at once when the world updates by itself (`automatic`), or when `take` names
/// it (the host took it); otherwise it waits for the host.
///
/// # Errors
/// What a check couldn't do, also kept as the record's message. The world plays what it played.
pub fn check(
    dir: &Path,
    net: &dyn Releases,
    yalain: &dyn Yalain,
    automatic: bool,
    take: Option<&str>,
    now: u64,
) -> Result<(), String> {
    let _held = host_updates::hold(dir)?;
    let text = std::fs::read_to_string(dir.join(host_yalain::CONFIG)).map_err(|e| e.to_string())?;
    let mut r = host_world::record(dir);
    r.checked = Some(now);
    let result = check_held(dir, &text, &mut r, net, yalain, automatic, take);
    if let Err(error) = &result {
        r.message = Some(error.clone());
    }
    host_world::save(dir, &r)?;
    result
}

#[allow(clippy::too_many_arguments)]
fn check_held(
    dir: &Path,
    text: &str,
    r: &mut Record,
    net: &dyn Releases,
    yalain: &dyn Yalain,
    automatic: bool,
    take: Option<&str>,
) -> Result<(), String> {
    let line = &YALAIN;
    if let Some(hold) = hold_of(text, dir) {
        r.offer = None;
        r.message = Some(held(hold));
        return Ok(());
    }
    if !host_yalain::prepared(dir) {
        r.message = Some("Get the world database first.".into());
        return Ok(());
    }
    let pin = yalain.pin();
    let Some(served) = serving(text, dir, r, pin.as_ref()) else {
        r.message = Some("Get the world database first.".into());
        return Ok(());
    };
    if r.served.as_ref() != Some(&served) {
        r.notes = String::new();
        r.served = Some(served.clone());
    }
    let version = host_runtime::read_definition(dir)?.version;
    let (manifest, newest_notes) = host_world::newest(net, line.repository)?;
    let step = release::step(
        &manifest,
        &release::Host {
            served: &served,
            wanted: line.layer,
            server: release::Server::Yalain(&version),
            hold: None,
        },
    )?;
    let notes_for =
        |tag: &str| host_world::notes_of(net, line, tag, &manifest.release, &newest_notes);
    let Some(swap) = host_world::settle(
        step,
        r,
        line,
        &served,
        &manifest.release,
        "Yalain",
        &notes_for,
    ) else {
        return Ok(());
    };
    let tag = swap.to.release.clone();
    let waits = format!(
        "{} {tag} needs a newer Yalain. It goes in after Yalain's update.",
        line.name
    );
    // A Yalain that can't name a release by tag can't take one.
    if !pin.as_ref().is_some_and(|(_, sha)| sha.is_some()) {
        r.offer = None;
        r.message = Some(waits);
        return Ok(());
    }
    if r.pending.as_ref().is_some_and(|p| p.to.release == tag) {
        return Ok(());
    }
    let tried = format!("{tag} on {version}");
    if r.refused.as_deref() == Some(tried.as_str()) {
        r.offer = None;
        r.message = Some(waits);
        return Ok(());
    }
    let sha = swap
        .to
        .pack_sha256
        .clone()
        .ok_or("The release names no archive.")?;
    let offer = Offer {
        notes: notes_for(&host_world::changed_in(&swap.to)),
        build: false,
        land_only: false,
        land: None,
        restore_changed: false,
        restore: None,
        to: swap.to,
    };
    let taken = take == Some(tag.as_str());
    if !taken && (!automatic || r.skipped.as_deref() == Some(tag.as_str())) {
        r.message = Some(format!("{} {tag} is out.", line.name));
        r.offer = Some(offer);
        return Ok(());
    }
    r.offer = None;
    let own = host_yalain::keeps_own_world_database(dir).then(|| dir.join(OWN_DATABASE));
    let folder = match yalain.fetch(&tag, &sha, own.as_deref()) {
        Ok(folder) => folder,
        Err(error) => {
            r.offer = Some(offer);
            return Err(format!(
                "Could not get {} {tag}: {error} The world plays {} as before.",
                line.name, served.release
            ));
        }
    };
    if !r.cached.contains(&folder) {
        r.cached.push(folder.clone());
    }
    let dats = host_yalain::from_config(text)?.dats;
    let scratch = dir.join(TRIAL);
    let _ = std::fs::remove_dir_all(&scratch);
    let trial = std::fs::create_dir_all(&scratch)
        .map_err(|e| e.to_string())
        .and_then(|()| yalain.trial(&folder, &dats, &scratch));
    let _ = std::fs::remove_dir_all(&scratch);
    if let Err(why) = trial {
        r.refused = Some(tried);
        r.message = Some(format!(
            "{} {tag} doesn't run on Yalain {version} ({why}). It goes in after Yalain's update.",
            line.name
        ));
        return Ok(());
    }
    r.refused = None;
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

/// Name the release `to` in the world in `dir`'s configuration, the world's Yalain pinning `pin`:
/// a world that keeps its own world database serves the release's folder there; any other serves
/// it from the cache by its tag and SHA-256, or, when it is the pin, as the pin, with neither.
fn serve(dir: &Path, to: &Served, pin: Option<&str>) -> Result<(), String> {
    let text = std::fs::read_to_string(dir.join(host_yalain::CONFIG)).map_err(|e| e.to_string())?;
    let mut keys = Serving::of(&text);
    if host_yalain::keeps_own_world_database(dir) {
        keys.world_database_path = Some(format!("{OWN_DATABASE}/{}", to.release));
    } else if pin == Some(to.release.as_str()) {
        keys.world_database = None;
        keys.world_database_sha256 = None;
    } else {
        keys.world_database = Some(to.release.clone());
        keys.world_database_sha256 = Some(
            to.pack_sha256
                .clone()
                .ok_or("The release names no archive.")?,
        );
    }
    host_yalain::keep_serving(dir, &keys)
}

/// Put the release fetched for the stopped Yalain world in `dir` in, with its own Yalain: it is
/// named in the world's configuration, and the one it served is kept for Undo. A world that has
/// come to play its own since is held. Then the releases no hosted world needs leave the cache.
///
/// # Errors
/// A configuration that won't change, said in the record too.
pub fn apply_pending(dir: &Path) -> Result<(), String> {
    if host_world::record(dir).pending.is_none() {
        return Ok(());
    }
    let pin = Program::of(dir).ok().and_then(|p| p.pin());
    apply_pending_with(dir, pin.as_ref().map(|(t, _)| t.as_str()))
}

/// [`apply_pending`], the world's Yalain pinning `pin`.
///
/// # Errors
/// As [`apply_pending`].
pub fn apply_pending_with(dir: &Path, pin: Option<&str>) -> Result<(), String> {
    let _held = host_updates::hold(dir)?;
    let mut r = host_world::record(dir);
    let Some(offer) = r.pending.take() else {
        return Ok(());
    };
    let text = std::fs::read_to_string(dir.join(host_yalain::CONFIG)).map_err(|e| e.to_string())?;
    let result = match hold_of(&text, dir) {
        Some(hold) => Err(held(hold)),
        None => serve(dir, &offer.to, pin),
    };
    match result {
        Ok(()) => {
            r.undo = r.served.take();
            r.message = Some(format!(
                "Updated the world database to {}.",
                offer.to.release
            ));
            r.notes = offer.notes;
            r.served = Some(offer.to);
            prune(dir, &mut r);
            host_world::save(dir, &r)
        }
        Err(error) => {
            r.skipped = Some(offer.to.release.clone());
            let was = r
                .served
                .as_ref()
                .map_or_else(String::new, |s| format!(" {}", s.release));
            let message =
                format!("The world update did not go in: {error} The world plays{was} as before.");
            r.message = Some(message.clone());
            host_world::save(dir, &r)?;
            Err(message)
        }
    }
}

/// Undo the stopped Yalain world in `dir`'s last world update: the release it served before is
/// named again, and the one undone isn't taken by itself again. What it serves now.
///
/// # Errors
/// No update to undo, or a configuration that won't change.
pub fn rollback(dir: &Path) -> Result<String, String> {
    let pin = Program::of(dir).ok().and_then(|p| p.pin());
    rollback_with(dir, pin.as_ref().map(|(t, _)| t.as_str()))
}

/// [`rollback`], the world's Yalain pinning `pin`.
///
/// # Errors
/// As [`rollback`].
pub fn rollback_with(dir: &Path, pin: Option<&str>) -> Result<String, String> {
    let _held = host_updates::hold(dir)?;
    let mut r = host_world::record(dir);
    let was = r.undo.clone().ok_or("There is no world update to undo.")?;
    serve(dir, &was, pin)?;
    r.skipped = r.served.as_ref().map(|s| s.release.clone());
    r.served = Some(was.clone());
    r.undo = None;
    r.pending = None;
    r.notes = String::new();
    r.message = Some(format!("Back on {}.", was.release));
    host_world::save(dir, &r)?;
    Ok(was.release)
}

/// The releases a Yalain world in `dir` needs kept in the cache: the one it serves, the one Undo
/// goes back to, the one pending, the one its configuration names and the one its fetch found
/// (its Yalain's pin).
fn needs(dir: &Path, r: &Record) -> Vec<String> {
    let mut tags: Vec<String> = [&r.served, &r.undo]
        .into_iter()
        .flatten()
        .map(|s| s.release.clone())
        .chain(r.pending.as_ref().map(|o| o.to.release.clone()))
        .collect();
    if let Ok(text) = std::fs::read_to_string(dir.join(host_yalain::CONFIG)) {
        tags.extend(Serving::of(&text).tag());
    }
    tags.extend(host_yalain::pinned_release(dir));
    tags
}

/// Remove from the cache the releases the Yalain world in `dir` fetched (its record `r`'s
/// [`Record::cached`]) that no hosted Yalain world beside it, nor it, needs ([`needs`]): it keeps
/// what it serves and the release before, for Undo.
pub fn prune(dir: &Path, r: &mut Record) {
    let mut kept: BTreeSet<String> = needs(dir, r).into_iter().collect();
    let others = dir
        .parent()
        .and_then(|hosts| std::fs::read_dir(hosts).ok())
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|d| d != dir && d.join(host_yalain::CONFIG).is_file());
    for other in others {
        kept.extend(needs(&other, &host_world::record(&other)));
    }
    r.cached.retain(|folder| {
        let Some(tag) = folder.file_name().and_then(|n| n.to_str()) else {
            return false;
        };
        if kept.contains(tag) {
            return true;
        }
        if folder.exists() && std::fs::remove_dir_all(folder).is_err() {
            return true;
        }
        let _ = std::fs::remove_file(folder.with_file_name(format!("{tag}.manifest.json")));
        false
    });
}

/// After the Yalain world in `dir` updated its Yalain to one pinning `pin` (the release, and its
/// archive's SHA-256 when known), its configuration `before` the update: it serves the newer of
/// the release it followed and the pin. The keys it served by before, when that changed them, for
/// the update's Undo to put back. Called while the world's update work is held
/// ([`host_updates::hold`]).
///
/// # Errors
/// A configuration that won't change.
pub fn after_server_update(
    dir: &Path,
    before: &str,
    pin: &str,
    sha256: Option<&str>,
) -> Result<Option<Serving>, String> {
    let was = Serving::of(before);
    let Some(followed) = was.tag() else {
        return Ok(None);
    };
    let newer = release::version(&followed) > release::version(pin);
    let text = std::fs::read_to_string(dir.join(host_yalain::CONFIG)).map_err(|e| e.to_string())?;
    let mut keys = Serving::of(&text);
    let own = was.own().is_some();
    let serves = if newer { &followed } else { pin };
    if own {
        keys.world_database_path = Some(format!("{OWN_DATABASE}/{serves}"));
    } else if newer {
        keys.world_database.clone_from(&was.world_database);
        keys.world_database_sha256
            .clone_from(&was.world_database_sha256);
    } else {
        keys.world_database = None;
        keys.world_database_sha256 = None;
    }
    if keys == Serving::of(&text) && keys == was {
        return Ok(None);
    }
    host_yalain::keep_serving(dir, &keys)?;
    if !newer {
        let mut r = host_world::record(dir);
        r.served = Some(served_of(pin, sha256));
        r.notes = String::new();
        // Yalain's pin is the oldest release it serves: neither Undo nor an older release pending
        // goes below it.
        r.undo = None;
        if r.pending
            .as_ref()
            .is_some_and(|p| release::version(&p.to.release) <= release::version(pin))
        {
            r.pending = None;
        }
        r.message = Some(format!(
            "Yalain's update moved the world database to {pin}."
        ));
        host_world::save(dir, &r)?;
    }
    Ok((keys != was).then_some(was))
}

/// Put back the keys a Yalain world served by before its Yalain's update ([`after_server_update`]),
/// as that update is undone.
///
/// # Errors
/// A configuration that won't change.
pub fn restore(dir: &Path, keys: &Serving) -> Result<(), String> {
    host_yalain::keep_serving(dir, keys)
}

/// Check the Yalain world in `dir` for a newer world database release over the network (or the
/// folder of releases [`host_world::RELEASES_VAR`] names), with its own Yalain.
///
/// # Errors
/// As [`check`].
pub fn check_now(dir: &Path, take: Option<&str>) -> Result<(), String> {
    let yalain = Program::of(dir)?;
    let automatic = host_updates::automatic(dir);
    let now = host_world::now();
    match std::env::var_os(host_world::RELEASES_VAR).filter(|v| !v.is_empty()) {
        Some(folder) => check(
            dir,
            &host_world::Folder(PathBuf::from(folder)),
            &yalain,
            automatic,
            take,
            now,
        ),
        None => check(dir, &host_world::GitHub, &yalain, automatic, take, now),
    }
}

#[cfg(test)]
mod tests;
