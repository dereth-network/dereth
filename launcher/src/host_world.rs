//! A hosted world following its world repository's releases: the world's own rows, released with
//! every change to the repository, put in by themselves as the world's server updates are.
//!
//! A world whose era plays a world repository ([`LINES`]: New Dereth's, and `empyrean-world`'s for
//! Launch, Infiltration and the end of retail) serves one layer of it, fetched from a release by Get
//! world database ([`fetched`] records which). Each check reads the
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
//! - a world whose land changed builds its land again first: the land it plays is New Dereth's data
//!   set, and the launcher builds that again with its own converter as the new world goes in
//!   ([`set_land_builder`]); a land it can't build so that it serves the release (its files are
//!   missing, or its converter makes another land format) holds the update, saying why
//!   ([`land_is_built`]).
//! - a layer whose month's data files are restored (its release names a restore) has its month
//!   built as the update downloads, over the Library's base pair with the captures its recipe names
//!   got first ([`crate::release_restore`], by what registered it: [`set_restore_builder`]); the
//!   world then plays that month as its data overlay, over the base pair's folder, and a release
//!   that stops restoring the layer takes the overlay away. A month that can't be built holds the
//!   update, saying why.
//!
//! A Launch, Infiltration or end-of-retail world that plays another world database (ACE's, or
//! the Launch world published before `empyrean-world`) is never moved by itself: it is offered a
//! one-time move ([`move_in`]), which the host takes. The move checks first that the world's saved
//! houses keep their places on the new world (the server's own check, run by its import tool), and
//! refuses with the reason when they wouldn't; it keeps the world database it replaces, so Undo
//! puts it back.
//!
//! The world database replaced is kept beside the new one, so Undo puts it back
//! ([`rollback`]), and an update undone isn't taken by itself again. Anything that fails on the
//! way leaves the world on the one it played. What the world serves, and the change log entries of
//! the release its layer last changed in, are on its page ([`view`]).
//!
//! A maintainer's launcher, given a GitHub token ([`crate::github`]), reads the repository's list
//! of releases instead and takes the newest by version of all of them, a draft or a pre-release
//! among them, its files through the releases API with the token ([`drafts_release`]). The world's
//! pack is still fetched by its own `empyrean-import`, from published releases alone.
//!
//! A world on a month of its own ([`crate::host_months`], [`Record::month`]) serves that layer
//! whatever its era's line names. It never downloads or swaps a world here: a release that changed
//! its month is offered, and taking it makes the month again in its folder.
//!
//! The network is behind [`Releases`] and the download and build behind [`Fetcher`], so how a world
//! follows its releases is checked without either.
//!
//! A Yalain world follows the world database's releases ([`YALAIN`]) with the same record, page,
//! countdown and Undo, its fetch, trial and swap its own ([`crate::host_yalain_world`]): the
//! functions here that take a world's folder serve both.

use std::path::{Path, PathBuf};

use dereth_world_release::{self as release, Fetch, Hold, Manifest, Served, Step};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::{host_config, host_runtime, host_updates, host_yalain_world};
use dereth_launch::releases::Channel;
use dereth_launch::world::{Game, Month};

/// A world repository an era plays: the line `empyrean-import fetch --world` names, the
/// repository its releases are published in, and the layer served (empty: the newest written
/// layer of each release).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Line {
    /// The game whose worlds play it.
    pub game: Game,
    /// The era whose worlds play it; empty for a game whose worlds have none.
    pub era: &'static str,
    pub line: &'static str,
    pub repository: &'static str,
    pub layer: &'static str,
    /// The world's name, as the page says it.
    pub name: &'static str,
    /// A world of the era that plays another world database (one Get world database fetched before
    /// the era played this line, or one an operator chose) moves onto the line only when its host
    /// takes the move ([`move_in`]). Otherwise a world database fetched before the world kept a
    /// record is known by its SHA-256, and swapped when it isn't the release's.
    pub moves_in: bool,
}

/// `empyrean-world`, AC1's world from 1999 to 2017 as monthly layers, whose written layers are the
/// Launch, Infiltration and end-of-retail worlds.
pub const EMPYREAN_WORLD: &str = "dereth-network/empyrean-world";

/// The world database every Yalain world plays: `yalain-world`, released as one archive with its
/// manifest beside it, whose one layer is its base.
pub const YALAIN: Line = Line {
    game: Game::Auberean,
    era: "",
    line: "yalain-world",
    repository: "dereth-network/yalain-world",
    layer: "base",
    // Its releases name no world of their own, only the repository.
    name: "World database",
    moves_in: false,
};

/// Every era that plays a world repository, and its line; and Yalain's world database.
pub const LINES: [Line; 5] = [
    Line {
        game: Game::Dereth,
        era: "newdereth",
        line: "newdereth-emergence",
        repository: "dereth-network/empyrean-world-newdereth",
        layer: "",
        name: "New Dereth",
        moves_in: false,
    },
    Line {
        game: Game::Dereth,
        era: "launch",
        line: "dereth-launch",
        repository: EMPYREAN_WORLD,
        layer: "base",
        name: "Launch",
        moves_in: true,
    },
    Line {
        game: Game::Dereth,
        era: "infiltration",
        line: "dereth-infiltration",
        repository: EMPYREAN_WORLD,
        layer: "2005-02-infiltration",
        name: "Infiltration",
        moves_in: true,
    },
    Line {
        game: Game::Dereth,
        era: "eor",
        line: "dereth-eor",
        repository: EMPYREAN_WORLD,
        layer: "2014-05-may-patch",
        name: "End of Retail",
        moves_in: true,
    },
    YALAIN,
];

/// The line an Empyrean world of era `era` plays, when it plays one.
#[must_use]
pub fn line_of(era: &str) -> Option<&'static Line> {
    LINES
        .iter()
        .find(|l| l.game == Game::Dereth && l.era == era)
}

/// Whether the world in `dir` is a Yalain world: its settings are `yalain.toml`.
fn is_yalain(dir: &Path) -> bool {
    dir.join(crate::host_yalain::CONFIG).is_file()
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
    /// The land the world plays is built again before the world goes in, to the land the release
    /// names (its digest).
    #[serde(default)]
    pub land: Option<String>,
    /// The layer's restore changed: the world goes in playing `restore` (its month built over the
    /// Library's base pair), or the base pair's files alone where it is `None`.
    #[serde(default)]
    pub restore_changed: bool,
    #[serde(default)]
    pub restore: Option<crate::release_restore::Built>,
    #[serde(default)]
    pub notes: String,
}

/// The host's own world, which a hosted world's month is made from in place of the official one.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct MadeOf {
    /// Its world file.
    pub world: PathBuf,
    /// What it is called.
    pub title: String,
}

/// What a world keeps of its world repository ([`RECORD`]).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Record {
    /// What it serves.
    pub served: Option<Served>,
    /// The month it was made on or moved to ([`crate::host_months`]), which it keeps whatever its
    /// era's line names; `None` for a world that plays that line.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub month: Option<String>,
    /// The host's own world that month is made from, when it isn't the official one: no release
    /// changes it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub made_of: Option<MadeOf>,
    /// For a world imported from ACE: the release of ACE's world its own began as, empty when that
    /// isn't known. The world is the operator's own, so no release changes it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub from_ace: Option<String>,
    /// What the month it serves is called and when it began, once a release has said.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub named: Option<Month>,
    /// The change log entries of the release the layer served last changed in.
    pub notes: String,
    /// A newer world found, which waits for the host to take it.
    pub offer: Option<Offer>,
    /// A newer world downloaded, which goes in when the world next stops or starts.
    pub pending: Option<Offer>,
    /// What it served before its last update, which Undo puts back.
    pub undo: Option<Served>,
    /// The data files it played before its last update, where that changed them: Undo puts them
    /// back too.
    pub undo_files: Option<DataFiles>,
    /// Its last update left the world database as it was, so Undo does too.
    pub undo_keeps_pack: bool,
    /// A release whose update was undone, canceled or did not go in: it is not taken by itself
    /// again.
    pub skipped: Option<String>,
    /// What the last check, update or undo said.
    pub message: Option<String>,
    /// When the world's releases were last checked, in seconds since 1970.
    pub checked: Option<u64>,
    /// For a world playing another world database: the world its line offers to move it to, which
    /// waits for the host ([`move_in`]).
    pub movable: Option<Offer>,
    /// For a world moved onto its line: the world database it played before, which Undo puts
    /// back while no later update has replaced it.
    pub moved_from: Option<Own>,
    /// For a Yalain world: the release its Yalain tried and refused, and that Yalain's version
    /// (`v0.46.0 on 0.9.2`). It isn't fetched or tried again until either changes.
    pub refused: Option<String>,
    /// For a Yalain world: the release folders its follow fetched into the cache, which are
    /// removed once no hosted world serves them or can go back to them.
    pub cached: Vec<PathBuf>,
}

/// The data files a world's configuration plays: its month's restore, when it has one, and the
/// folder of the files under it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct DataFiles {
    pub overlay: Option<String>,
    pub dats: Option<String>,
}

impl DataFiles {
    /// Those the configuration `doc` plays.
    fn of(doc: &toml_edit::DocumentMut) -> Self {
        let read = |table: &str, key: &str| {
            let value = doc.get(table)?.get(key)?.as_str()?;
            Some(value.to_owned())
        };
        Self {
            overlay: read("dat_overlay", "path"),
            dats: read("server", "dat_files_directory"),
        }
    }

    /// The configuration `text` of the world in `dir`, playing these.
    ///
    /// # Errors
    /// A configuration that doesn't read, or a restore that is gone.
    fn put_back(&self, text: &str, dir: &Path) -> Result<String, String> {
        let mut doc = parsed(text)?;
        if self.overlay.as_ref().is_some_and(|o| !dir.join(o).is_dir()) {
            return Err("The data files it played before are gone.".into());
        }
        for (table, key, value) in [
            ("dat_overlay", "path", &self.overlay),
            ("server", "dat_files_directory", &self.dats),
        ] {
            if let Some(value) = value {
                doc[table][key] = toml_edit::value(value);
            } else if let Some(t) = doc
                .get_mut(table)
                .and_then(toml_edit::Item::as_table_like_mut)
            {
                t.remove(key);
            }
        }
        Ok(doc.to_string())
    }
}

/// The world configuration `text`, to change.
fn parsed(text: &str) -> Result<toml_edit::DocumentMut, String> {
    text.parse()
        .map_err(|e: toml_edit::TomlError| e.to_string())
}

/// A world's own world database, kept beside the one it moved to: what it was, in words, and what
/// its `<pack>.base` said of the release it was made from.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Own {
    pub words: String,
    pub base: Option<String>,
}

/// The record of the world in `dir`; empty when it has none.
#[must_use]
pub fn record(dir: &Path) -> Record {
    std::fs::read(dir.join(RECORD))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}

pub(crate) fn save(dir: &Path, record: &Record) -> Result<(), String> {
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
    /// For a world kept on a month: that month's id.
    pub month: Option<String>,
    /// The host's own world its month is made from, when it is.
    pub made_of: Option<MadeOf>,
    /// For a world imported from ACE: the release of ACE's world its own began as, or empty.
    pub from_ace: Option<String>,
    /// The month it serves, by its name and date, once known.
    pub named: Option<Month>,
    /// The change log entries of the release the layer last changed in.
    pub notes: String,
    /// A newer release found, waiting for the host, and its change log entries.
    pub offered: Option<String>,
    pub offered_notes: String,
    /// A newer release downloaded, going in at the next stop or start.
    pub pending: Option<String>,
    /// The release Undo goes back to.
    pub undo: Option<String>,
    /// For a world playing another world database: the release it is offered to move to, and that
    /// release's change log entries.
    pub movable: Option<String>,
    pub movable_notes: String,
    /// For a world moved onto its line: the world database Undo puts back, in words.
    pub moved_from: Option<String>,
    pub message: Option<String>,
    pub checked: Option<u64>,
    /// While [`RELEASES_VAR`] names a folder, that its releases are followed and not GitHub's, in
    /// words ([`releases_from`]).
    pub releases_from: Option<String>,
}

/// What the page shows of the world in `dir`'s world repository; `None` for a world whose era
/// plays none.
#[must_use]
pub fn view(dir: &Path) -> Option<View> {
    let line = line_in(dir)?;
    let r = record(dir);
    let from_ace = from_ace(dir, &r);
    Some(View {
        name: name_of(line, r.month.as_deref()),
        // A world of one layer names none.
        layer: (line.game == Game::Dereth)
            .then(|| r.served.as_ref().map(|s| s.layer.clone()))
            .flatten(),
        release: r.served.as_ref().map(|s| s.release.clone()),
        month: r.month,
        made_of: r.made_of,
        from_ace,
        named: r.named,
        notes: r.notes,
        offered: r.offer.as_ref().map(|o| o.to.release.clone()),
        offered_notes: r.offer.map(|o| o.notes).unwrap_or_default(),
        pending: r.pending.map(|o| o.to.release),
        undo: r.undo.map(|s| s.release),
        movable: r.movable.as_ref().map(|o| o.to.release.clone()),
        movable_notes: r.movable.map(|o| o.notes).unwrap_or_default(),
        moved_from: r.moved_from.map(|o| o.words),
        message: r.message,
        checked: r.checked,
        releases_from: releases_from(releases_folder().as_deref()),
    })
}

/// The release of ACE's world that the world database the world in `dir` plays began as, when it is
/// the one imported from ACE with the world, which its record `r` says. After its era is changed it
/// plays another.
fn from_ace(dir: &Path, r: &Record) -> Option<String> {
    let imported = crate::host_publication::pack_path(dir) == dir.join("world.pack");
    r.from_ace.clone().filter(|_| imported)
}

/// Whether the world in `dir` plays the world that came with it from an ACE server.
pub(crate) fn plays_aces_own(dir: &Path) -> bool {
    from_ace(dir, &record(dir)).is_some()
}

/// What a world of `line` is called: the month it is kept on (`June 2001`), else its line's name.
fn name_of(line: &Line, month: Option<&str>) -> String {
    month.map_or_else(|| line.name.to_owned(), crate::host_months::called)
}

/// The release a world's next stop or start puts in, when one is downloaded.
#[must_use]
pub fn pending_release(dir: &Path) -> Option<String> {
    record(dir).pending.map(|o| o.to.release)
}

/// The words the world's countdown gives for its pending world: `New Dereth v0.2.0`.
#[must_use]
pub fn pending_words(dir: &Path) -> Option<String> {
    let line = line_in(dir)?;
    pending_release(dir).map(|r| format!("{} {r}", line.name))
}

/// The line the world in `dir` plays: Yalain's world database for a Yalain world, else its era's,
/// when it plays one.
fn line_in(dir: &Path) -> Option<&'static Line> {
    if is_yalain(dir) {
        return Some(&YALAIN);
    }
    let text = std::fs::read_to_string(dir.join("empyrean.toml")).ok()?;
    line_of(&host_config::Settings::from_config(&text).ok()?.era)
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
/// world database they were made against is gone. A world database that is no line's (ACE's)
/// leaves the world serving nothing of its line.
///
/// # Errors
/// A record that can't be written.
pub fn fetched(dir: &Path, said: &str) -> Result<(), String> {
    let Some(served) = fetched_layer(said) else {
        if dir.join(RECORD).is_file() {
            let _ = std::fs::remove_file(dir.join(CANDIDATE));
            save(dir, &Record::default())?;
        }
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

/// The world in `dir` was put on a month: it serves `served` now, whose change log entries are
/// `notes`, a month called `named`. What an update waiting or Undo would have put in is dropped:
/// the world they were made against is gone.
///
/// # Errors
/// A record that can't be written.
pub fn on_month(
    dir: &Path,
    served: Served,
    named: Option<Month>,
    notes: String,
) -> Result<(), String> {
    let _held = host_updates::hold(dir)?;
    let _ = std::fs::remove_file(dir.join(CANDIDATE));
    let was = record(dir);
    let record = Record {
        month: Some(served.layer.clone()),
        made_of: was.made_of,
        named,
        served: Some(served),
        notes,
        checked: was.checked,
        ..Record::default()
    };
    save(dir, &record)
}

/// What the month `layer` is called and when it began, when its release says both.
#[must_use]
pub fn named(layer: &release::Layer) -> Option<Month> {
    Month::of(&layer.id, layer.title.as_deref()?, layer.date.as_deref()?)
}

/// The world in `dir` was given its era's own world, the month `layer`, whose data files are built
/// as `files` when its release restores them: it is called that, and plays them as it does once an
/// update brings them.
///
/// # Errors
/// A configuration or a record that can't be written.
pub fn own_month(
    dir: &Path,
    layer: &release::Layer,
    files: Option<&crate::release_restore::Built>,
) -> Result<(), String> {
    let _held = host_updates::hold(dir)?;
    let mut r = record(dir);
    let served = r.served.as_mut().filter(|s| s.layer == layer.id);
    r.named = served.as_ref().and_then(|_| named(layer));
    if let Some((served, files)) = served.zip(files) {
        let config = dir.join("empyrean.toml");
        let text = std::fs::read_to_string(&config).map_err(|e| e.to_string())?;
        host_config::write(&config, &with_restore(&text, Some(files))?)?;
        served.restore = Some(files.digest.clone());
    }
    save(dir, &r)
}

/// The month the world in `dir`, set to the era `era`, plays, when that is known: the one made in
/// its folder, or its era's own while it plays that world database.
#[must_use]
pub fn month_played(dir: &Path, era: &str) -> Option<Month> {
    let named = record(dir).named?;
    let pack = crate::host_publication::pack_path(dir);
    let own = |line: &Line| line.layer == named.id && pack == dir.join(host_config::era_pack(era));
    let made = host_config::month_made(&pack, dir).is_some_and(|m| m.layer == named.id);
    (made || line_of(era).is_some_and(own)).then_some(named)
}

/// The world in `dir` no longer plays its month's data files (its host chose other game data): the
/// next check offers or builds them again.
///
/// # Errors
/// A record that can't be written.
pub fn without_month_files(dir: &Path) -> Result<(), String> {
    let _held = host_updates::hold(dir)?;
    let mut r = record(dir);
    match r.served.as_mut().and_then(|s| s.restore.take()) {
        Some(_) => save(dir, &r),
        None => Ok(()),
    }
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
    /// The file named `name` among release `tag`'s files, at most `limit` bytes.
    ///
    /// # Errors
    /// A request that fails, or a file over `limit`; a source that holds no files but manifests.
    fn asset(
        &self,
        repository: &str,
        tag: &str,
        name: &str,
        limit: u64,
    ) -> Result<Vec<u8>, String> {
        let _ = (repository, limit);
        Err(format!("Release {tag} has no {name} here."))
    }
}

/// GitHub, as the launcher reaches it.
#[derive(Debug, Clone, Copy)]
pub struct GitHub;

impl Releases for GitHub {
    fn release(&self, repository: &str, tag: Option<&str>) -> Result<String, String> {
        let api = format!("https://api.github.com/repos/{repository}/releases");
        if crate::github::channel() == Channel::Drafts {
            let list = crate::components::download(
                &format!("{api}?per_page=100"),
                MANIFEST_LIMIT,
                &mut |_, _| {},
            )?;
            return drafts_release(&list, tag);
        }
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

    fn asset(
        &self,
        repository: &str,
        tag: &str,
        name: &str,
        limit: u64,
    ) -> Result<Vec<u8>, String> {
        if crate::github::channel() == Channel::Drafts {
            let release: serde_json::Value =
                serde_json::from_str(&self.release(repository, Some(tag))?)
                    .map_err(|_| "GitHub's answer about a release is not JSON.")?;
            let address = release["assets"]
                .as_array()
                .and_then(|a| a.iter().find(|a| a["name"].as_str() == Some(name)))
                .and_then(|a| a["browser_download_url"].as_str())
                .ok_or_else(|| format!("Release {tag} has no {name}."))?
                .to_owned();
            return self.bytes(&address, limit);
        }
        self.bytes(
            &format!("https://github.com/{repository}/releases/download/{tag}/{name}"),
            limit,
        )
    }
}

/// From the releases API's list of a world repository's releases, read with a maintainer's
/// token: release `tag`, or with none the newest by version of all, a draft or a pre-release among
/// them, as the API answers about one release, but with each file's download address the API's
/// ([`Channel::Drafts`]), which serves a draft's files to the token.
///
/// # Errors
/// The answer is not a list of releases, or holds no such release.
pub(crate) fn drafts_release(list: &[u8], tag: Option<&str>) -> Result<String, String> {
    let releases: Vec<serde_json::Value> = serde_json::from_slice(list)
        .map_err(|_| "GitHub's list of releases could not be read. Try again later.".to_owned())?;
    let mut chosen: Option<((u64, u64, u64), serde_json::Value)> = None;
    for r in releases {
        let name = r["tag_name"].as_str().unwrap_or_default();
        let Some(version) = release::version(name) else {
            continue;
        };
        let take = match tag {
            Some(t) => name == t,
            // The newest by version; the first listed, the newer, of two the same.
            None => chosen.as_ref().is_none_or(|(v, _)| version > *v),
        };
        if take {
            chosen = Some((version, r));
            if tag.is_some() {
                break;
            }
        }
    }
    let Some((_, mut chosen)) = chosen else {
        return Err(match tag {
            Some(t) => format!("Release {t} is not on GitHub."),
            None => "The repository has no release yet.".to_owned(),
        });
    };
    if let Some(files) = chosen["assets"].as_array_mut() {
        for file in files {
            let api = file["url"].as_str().unwrap_or_default().to_owned();
            file["browser_download_url"] = serde_json::Value::String(
                Channel::Drafts.file_address("", &api).unwrap_or_default(),
            );
        }
    }
    serde_json::to_string(&chosen).map_err(|e| e.to_string())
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
    /// Whether the land the world plays can be built again here, before a world whose land
    /// changed goes in.
    fn builds_land(&self) -> bool {
        false
    }
    /// Build the month the layer's `restore` names, its captures got first.
    ///
    /// # Errors
    /// Why it couldn't be, in words for the host.
    fn restore(&self, restore: &release::Restore) -> Result<crate::release_restore::Built, String> {
        let _ = restore;
        Err("This launcher can't build a world's month here.".into())
    }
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
        Self::beside(&host_runtime::read_definition(dir)?.program)
    }

    /// The `empyrean-import` beside the server `program`.
    ///
    /// # Errors
    /// There is none.
    pub fn beside(program: &Path) -> Result<Self, String> {
        let program =
            program.with_file_name(format!("empyrean-import{}", std::env::consts::EXE_SUFFIX));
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

impl Import {
    /// Whether the world's saved houses keep their places on the world database `pack`, as the
    /// server starting on it checks (`world cutover --pack`): every saved house, hook, storage and
    /// house permission of the shard database `shard` under a guid `pack` numbers as the world
    /// database it was saved with did. A world that has saved nothing passes.
    ///
    /// # Errors
    /// The rows that would follow a guid elsewhere, one a line, or a check that couldn't run (an
    /// `empyrean-import` too old to know it says so).
    pub fn guard(&self, pack: &Path, shard: &Path) -> Result<(), String> {
        if !shard.is_file() {
            return Ok(());
        }
        let dir = pack.parent().unwrap_or(pack);
        let output = crate::components::command(&self.program)
            .args([
                "world".as_ref(),
                "cutover".as_ref(),
                "--pack".as_ref(),
                pack.as_os_str(),
            ])
            .args(["--shard".as_ref(), shard.as_os_str()])
            .current_dir(dir)
            .output()
            .map_err(|e| e.to_string())?;
        let said = String::from_utf8_lossy(&output.stdout);
        if output.status.success() {
            return Ok(());
        }
        let refused: Vec<&str> = said
            .lines()
            .filter(|l| l.starts_with("saved static") || l.starts_with("house permission"))
            .collect();
        if refused.is_empty() {
            let why = host_config::redact(&String::from_utf8_lossy(&output.stderr));
            return Err(if why.contains("usage:") {
                "This world's Empyrean can't check its saved houses against another world: update \
                 Empyrean first."
                    .into()
            } else {
                format!("Its saved houses could not be checked: {}", why.trim())
            });
        }
        Err(format!(
            "{} of its saved houses would land on other places in the new world:\n{}",
            refused.len(),
            refused.join("\n")
        ))
    }
}

/// The folder a layer's pack bound for `out` is fetched into: beside it, emptied first and removed
/// afterwards. The world's own `empyrean-import` caches a pack under its world's dataset id, and
/// every one through Empyrean 0.4.2 reuses a cached pack of that id though a later release's pack
/// of the same world differs (its table rows, say); a folder of its own never holds one.
///
/// # Errors
/// A folder that can't be emptied or made.
fn fresh_fetch_folder(out: &Path) -> Result<PathBuf, String> {
    let folder = out.parent().unwrap_or(out).join("pack-fetch");
    if folder.exists() {
        std::fs::remove_dir_all(&folder).map_err(|e| format!("{}: {e}", folder.display()))?;
    }
    std::fs::create_dir_all(&folder).map_err(|e| format!("{}: {e}", folder.display()))?;
    Ok(folder)
}

/// `empyrean-import fetch`'s arguments for layer `to` of `line`'s world, its pack written to `out`
/// and fetched into `folder` ([`fresh_fetch_folder`]).
fn pack_arguments(line: &Line, to: &Served, out: &Path, folder: &Path) -> Vec<std::ffi::OsString> {
    vec![
        "fetch".into(),
        "--world".into(),
        line.line.into(),
        "--version".into(),
        to.release.clone().into(),
        "--layer".into(),
        to.layer.clone().into(),
        "--dir".into(),
        folder.as_os_str().to_owned(),
        "--pack".into(),
        "--out".into(),
        out.as_os_str().to_owned(),
    ]
}

impl Fetcher for Import {
    fn pack(&self, line: &Line, to: &Served, out: &Path) -> Result<(), String> {
        let dir = out.parent().unwrap_or(out);
        let folder = fresh_fetch_folder(out)?;
        let arguments = pack_arguments(line, to, out, &folder);
        let args: Vec<&std::ffi::OsStr> = arguments
            .iter()
            .map(std::ffi::OsString::as_os_str)
            .collect();
        let fetched = self.run(&args, dir);
        let _ = std::fs::remove_dir_all(&folder);
        fetched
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

/// The world's own `empyrean-import`, with the land built again by what registered it
/// ([`set_land_builder`]).
struct WithLand(Import);

impl Fetcher for WithLand {
    fn pack(&self, line: &Line, to: &Served, out: &Path) -> Result<(), String> {
        self.0.pack(line, to, out)
    }

    fn build(&self, line: &Line, to: &Served, out: &Path) -> Result<(), String> {
        self.0.build(line, to, out)
    }

    fn builds_land(&self) -> bool {
        LAND_BUILDER.get().is_some()
    }

    fn restore(&self, restore: &release::Restore) -> Result<crate::release_restore::Built, String> {
        let build = RESTORE_BUILDER
            .get()
            .ok_or("This launcher can't build a world's month here.")?;
        build(restore)
    }
}

/// The variable naming a folder of a world repository's releases to follow in place of GitHub's:
/// one folder a release, named by its tag (`v0.2.0`), holding what `empyrean-import world release`
/// wrote (its `manifest.json` and packs) and, optionally, its notes as `NOTES.md`. For a release
/// tried out before it is published.
pub const RELEASES_VAR: &str = "DERETH_WORLD_RELEASES";

/// The folder [`RELEASES_VAR`] names, when it names one.
#[must_use]
pub fn releases_folder() -> Option<PathBuf> {
    std::env::var_os(RELEASES_VAR)
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
}

/// What a host is told while `folder` ([`releases_folder`]) is followed in place of GitHub's
/// releases: by a world's page, Get world database and the launcher's log. `None` without one.
#[must_use]
pub fn releases_from(folder: Option<&Path>) -> Option<String> {
    folder.map(|f| {
        format!(
            "World releases are read from {} ({RELEASES_VAR}), not GitHub.",
            f.display()
        )
    })
}

/// A folder of a world repository's releases ([`RELEASES_VAR`]), answering as GitHub's releases
/// API does, and getting a layer's pack from it.
#[derive(Debug, Clone)]
pub struct Folder(pub PathBuf);

impl Folder {
    /// The folder of `repository`'s releases: its world's own folder in this one, when it has one.
    fn root(&self, repository: &str) -> PathBuf {
        let key = repository.rsplit('/').next().unwrap_or(repository);
        let own = self.0.join(key);
        if own.is_dir() {
            own
        } else {
            self.0.clone()
        }
    }

    fn tag_dir(&self, repository: &str, tag: Option<&str>) -> Result<(String, PathBuf), String> {
        let root = self.root(repository);
        let tags: Vec<String> = std::fs::read_dir(&root)
            .map_err(|e| format!("{}: {e}", root.display()))?
            .filter_map(Result::ok)
            .filter(|e| e.path().join(release::MANIFEST).is_file())
            .filter_map(|e| e.file_name().to_str().map(str::to_owned))
            .filter(|t| release::version(t).is_some())
            .collect();
        let tag = match tag {
            Some(t) => tags.iter().find(|x| *x == t).cloned(),
            None => tags.iter().max_by_key(|t| release::version(t)).cloned(),
        }
        .ok_or("not found (HTTP 404)")?;
        let dir = root.join(&tag);
        Ok((tag, dir))
    }
}

impl Releases for Folder {
    fn release(&self, repository: &str, tag: Option<&str>) -> Result<String, String> {
        let (tag, dir) = self.tag_dir(repository, tag)?;
        let manifest = std::fs::read(dir.join(release::MANIFEST)).map_err(|e| e.to_string())?;
        let at = dir
            .strip_prefix(&self.0)
            .map_or_else(|_| tag.clone(), |p| p.to_string_lossy().replace('\\', "/"));
        Ok(serde_json::json!({
            "tag_name": tag,
            "body": std::fs::read_to_string(dir.join("NOTES.md")).unwrap_or_default(),
            "assets": [{
                "name": release::MANIFEST,
                "browser_download_url": format!("folder:{at}/{}", release::MANIFEST),
                "digest": format!("sha256:{}", sha256_hex(&manifest)),
            }],
        })
        .to_string())
    }

    fn bytes(&self, url: &str, limit: u64) -> Result<Vec<u8>, String> {
        let rest = url.strip_prefix("folder:").ok_or("not this folder's")?;
        let bytes = std::fs::read(self.0.join(rest)).map_err(|e| e.to_string())?;
        if bytes.len() as u64 > limit {
            return Err("The file is too large.".into());
        }
        Ok(bytes)
    }

    fn asset(
        &self,
        repository: &str,
        tag: &str,
        name: &str,
        limit: u64,
    ) -> Result<Vec<u8>, String> {
        let (_, dir) = self.tag_dir(repository, Some(tag))?;
        let path = dir.join(name);
        let bytes = std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        if bytes.len() as u64 > limit {
            return Err("The file is too large.".into());
        }
        Ok(bytes)
    }
}

impl Fetcher for Folder {
    fn pack(&self, line: &Line, to: &Served, out: &Path) -> Result<(), String> {
        let (_, dir) = self.tag_dir(line.repository, Some(&to.release))?;
        let text =
            std::fs::read_to_string(dir.join(release::MANIFEST)).map_err(|e| e.to_string())?;
        let manifest = Manifest::parse(&text)?;
        let pack = manifest
            .layer(&to.layer)?
            .pack
            .clone()
            .ok_or("The release packs no world for that layer.")?;
        let (_, holder) = self.tag_dir(line.repository, Some(&pack.release))?;
        std::fs::copy(holder.join(&pack.asset), out).map_err(|e| e.to_string())?;
        Ok(())
    }

    fn build(&self, _line: &Line, _to: &Served, _out: &Path) -> Result<(), String> {
        Err("A layer no release packs is built only from GitHub's releases.".into())
    }

    fn builds_land(&self) -> bool {
        LAND_BUILDER.get().is_some()
    }

    fn restore(&self, restore: &release::Restore) -> Result<crate::release_restore::Built, String> {
        let build = RESTORE_BUILDER
            .get()
            .ok_or("This launcher can't build a world's month here.")?;
        build(restore)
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

pub(crate) fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// The newest release of `repository`: its manifest, checked against the SHA-256 GitHub publishes
/// and against the release it is of, and its notes.
pub(crate) fn newest(net: &dyn Releases, repository: &str) -> Result<(Manifest, String), String> {
    published(net, repository, None)
}

/// The release of `repository` tagged `tag`, or the newest, read as [`newest`] reads it.
pub(crate) fn published(
    net: &dyn Releases,
    repository: &str,
    tag: Option<&str>,
) -> Result<(Manifest, String), String> {
    let a = answer(&net.release(repository, tag)?)?;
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
pub(crate) fn notes_of(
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
    } else if plays.database != "era"
        || (plays.dat_overlay.is_some() && !plays.data_set && !plays.month_files)
    {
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
    let built = played_land(text, dir)?;
    Some(built.release_digest() == land.digest)
}

/// The land the world configured by `text` in `dir` plays, as its overlay says; `None` for a
/// world on no land, or one that says nothing (a land made before lands were named by format).
fn played_land(text: &str, dir: &Path) -> Option<dereth_pack::land::BuiltLand> {
    let folder = PathBuf::from(host_config::plays(text, dir).dat_overlay?);
    let folder = if folder.is_absolute() {
        folder
    } else {
        dir.join(folder)
    };
    dereth_pack::land::BuiltLand::read(&folder).ok().flatten()
}

/// What builds the land a hosted world plays again (the launcher's New Dereth data set, with its
/// own converter): whatever registered it ([`set_land_builder`]).
pub type LandBuilder = dyn Fn() -> Result<(), String> + Send + Sync;

static LAND_BUILDER: std::sync::OnceLock<Box<LandBuilder>> = std::sync::OnceLock::new();

/// Register what builds a hosted world's land again: the launcher's New Dereth data set build.
/// The first registration stands.
pub fn set_land_builder(build: Box<LandBuilder>) {
    let _ = LAND_BUILDER.set(build);
}

/// What builds a hosted world's month from its release's restore, in the Library: whatever
/// registered it ([`set_restore_builder`]).
pub type RestoreBuilder =
    dyn Fn(&release::Restore) -> Result<crate::release_restore::Built, String> + Send + Sync;

static RESTORE_BUILDER: std::sync::OnceLock<Box<RestoreBuilder>> = std::sync::OnceLock::new();

/// Register what builds a hosted world's month: the launcher's, over its Library. The first
/// registration stands.
pub fn set_restore_builder(build: Box<RestoreBuilder>) {
    let _ = RESTORE_BUILDER.set(build);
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
    // The host's own world changes when they change it, and is made again when they say so. One
    // that came from their ACE server stays as it came.
    if r.made_of.is_some() || from_ace(dir, r).is_some() {
        r.offer = None;
        r.message = None;
        return Ok(());
    }
    let hold = hold_of(text, dir);
    if let Some(hold) = hold {
        r.offer = None;
        r.movable = None;
        r.message = Some(hold.words(line.name));
        return Ok(());
    }
    let pack = crate::host_publication::pack_path(dir);
    if r.served.is_none() && (r.month.is_some() || !pack.is_file()) {
        r.message = Some("Get the world database first.".into());
        return Ok(());
    }
    let empyrean = host_runtime::read_definition(dir)?.version;
    let (manifest, newest_notes) = match newest(net, line.repository) {
        Ok(found) => found,
        // A world on another world database waits for its line's first release quietly.
        Err(error) if line.moves_in && r.served.is_none() => {
            r.movable = None;
            r.message = Some(format!(
                "{} has no release to move this world to yet: {error}",
                line.name
            ));
            return Ok(());
        }
        Err(error) => return Err(error),
    };
    // What it serves is called as the newest release calls it.
    let serves = r.served.as_ref().map(|s| s.layer.as_str());
    let layer = serves.and_then(|s| manifest.layer(s).ok());
    if let Some(month) = layer
        .and_then(named)
        .filter(|_| line.repository == EMPYREAN_WORLD)
    {
        r.named = Some(month);
    }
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
            wanted: r.month.as_deref().unwrap_or(line.layer),
            server: release::Server::Empyrean(&empyrean),
            hold,
        },
    )?;
    let notes_for = |tag: &str| notes_of(net, line, tag, &manifest.release, &newest_notes);
    // A world playing another world database moves onto its line only when its host takes the
    // move: it is offered, and nothing is downloaded. One that plays the release's own pack serves
    // it from now on.
    let step = match step {
        Step::Swap(swap) if line.moves_in && r.served.is_none() => {
            r.offer = None;
            r.message = Some(format!(
                "This world plays {}, so {}'s releases are not put in. Move it to {} {} to follow them.",
                own_words(dir),
                line.name,
                line.name,
                swap.to.release
            ));
            r.movable = Some(Offer {
                notes: notes_for(&changed_in(&swap.to)),
                build: matches!(swap.fetch, Some(Fetch::Build)),
                land_only: false,
                land: None,
                restore_changed: false,
                restore: None,
                to: swap.to,
            });
            return Ok(());
        }
        Step::Current if line.moves_in && r.served.is_none() => {
            let layer = manifest.layer(line.layer)?;
            Step::Record(Served::of(&manifest, layer))
        }
        step => step,
    };
    r.movable = None;
    let server = release::Server::Empyrean(&empyrean).name();
    let Some(swap) = settle(
        step,
        r,
        line,
        &served,
        &manifest.release,
        server,
        &notes_for,
    ) else {
        return Ok(());
    };
    let tag = swap.to.release.clone();
    if r.pending.as_ref().is_some_and(|p| p.to.release == tag) {
        return Ok(());
    }
    // A month is made again in the world's folder, by its host's word.
    if r.month.is_some() {
        r.message = Some(format!("{tag} changes the month this world plays."));
        r.offer = Some(Offer {
            notes: notes_for(&changed_in(&swap.to)),
            build: true,
            land_only: false,
            land: None,
            restore_changed: false,
            restore: None,
            to: swap.to,
        });
        return Ok(());
    }
    // A land that changed is built again before the world goes in, when it can be here; else the
    // world waits for the host to build it.
    let mut rebuild = None;
    if swap.land {
        if let Some(land) = &manifest.land {
            if land_is_built(land, text, dir) == Some(false) {
                if !fetch.builds_land() {
                    r.offer = None;
                    r.message = Some(format!(
                        "{} {tag} changes the land. Build the New Dereth data set again in the \
                         Library; the world updates once it plays the new land.",
                        line.name
                    ));
                    return Ok(());
                }
                rebuild = Some(land.digest.clone());
            }
        }
    }
    let recipe = swap.recipe.clone();
    let mut offer = Offer {
        notes: notes_for(&changed_in(&swap.to)),
        build: matches!(swap.fetch, Some(Fetch::Build)),
        land_only: swap.fetch.is_none(),
        land: rebuild,
        restore_changed: swap.restore,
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
    // The month first: its captures got and built over the Library's base pair, or nothing goes in.
    if offer.restore_changed {
        if let Some(recipe) = &recipe {
            match fetch.restore(recipe) {
                Ok(built) => offer.restore = Some(built),
                Err(error) => {
                    r.offer = Some(offer);
                    return Err(format!(
                        "Could not build {} {tag}'s month: {error} The world plays {} as before.",
                        line.name, served.release
                    ));
                }
            }
        }
    }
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

/// Settle what the newest release, `newest`, asks of a world of `line` serving `served` on its
/// `server` (`step`), in its record `r`: it serves the newest, the newest is recorded, the world is
/// held, or it waits for its server's update, and there is nothing more to do (`None`); or the
/// swap to make. `notes_for` gives a release's change log entries.
pub(crate) fn settle(
    step: Step,
    r: &mut Record,
    line: &Line,
    served: &Served,
    newest: &str,
    server: &str,
    notes_for: &dyn Fn(&str) -> String,
) -> Option<release::Swap> {
    let name = name_of(line, r.month.as_deref());
    match step {
        Step::Current => {
            if r.notes.is_empty() {
                r.notes = notes_for(&changed_in(served));
            }
            r.offer = None;
            r.message = Some(format!("{name} {newest} is the newest."));
            None
        }
        Step::Record(to) => {
            r.notes = notes_for(&changed_in(&to));
            r.message = Some(format!(
                "{name} {newest} is the newest, and changes nothing this world plays."
            ));
            r.served = Some(to);
            r.offer = None;
            None
        }
        Step::Held(hold) => {
            r.offer = None;
            r.message = Some(hold.words(&name));
            None
        }
        Step::WaitsForServer { release, needs } => {
            r.offer = None;
            r.message = Some(format!(
                "{name} {release} needs {server} {needs} or newer. It goes in after {server}'s update.",
            ));
            None
        }
        Step::Swap(swap) => Some(swap),
    }
}

pub(crate) fn file_sha256(path: &Path) -> Result<String, String> {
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
pub(crate) fn changed_in(s: &Served) -> String {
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
    if is_yalain(dir) {
        return host_yalain_world::apply_pending(dir);
    }
    apply_pending_with(dir, LAND_BUILDER.get().map(|b| &**b))
}

/// [`apply_pending`], the land built again (when the world's update asks for it) by `land`.
///
/// # Errors
/// As [`apply_pending`]; and a land that won't build, or built isn't the one the release names.
pub fn apply_pending_with(dir: &Path, land: Option<&LandBuilder>) -> Result<(), String> {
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
        // The land first, while the world is stopped: the release's land, or nothing goes in.
        if let Some(want) = &offer.land {
            let build = land.ok_or("This launcher can't build the land here.")?;
            build().map_err(|e| format!("The land could not be built: {e}"))?;
            let built = played_land(&text, dir).map(|l| l.release_digest());
            if built.as_deref() != Some(want.as_str()) {
                return Err(format!(
                    "The land built isn't the one {name} {} needs: update Dereth, and build \
                     the New Dereth data set again in the Library.",
                    offer.to.release
                ));
            }
        }
        // The month: the world plays its restore over the base pair, or the base pair alone.
        let month = if offer.restore_changed {
            let before = DataFiles::of(&parsed(&text)?);
            Some((before, with_restore(&text, offer.restore.as_ref())?))
        } else {
            None
        };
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
        let Some((before, next)) = month else {
            return Ok(None);
        };
        let config = dir.join("empyrean.toml");
        if let Err(error) = host_config::write(&config, &next) {
            if !offer.land_only {
                previous_pack_back(dir)?;
            }
            return Err(error);
        }
        Ok(Some(before))
    })();
    match result {
        Ok(before) => {
            if !offer.land_only {
                // The world database a move replaced is gone now: Undo puts back this one.
                r.moved_from = None;
            }
            r.message = Some(format!("Updated the world to {name} {}.", offer.to.release));
            // A land is built over the one before it, so an update that only brings one has no
            // Undo, and the update before it keeps its own.
            if offer.land_only && before.is_none() {
                r.message = Some(format!(
                    "Updated the world to {name} {}. A new land can't be undone.",
                    offer.to.release
                ));
            } else {
                r.undo = r.served.take();
                r.undo_files = before;
                r.undo_keeps_pack = offer.land_only;
            }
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

/// The world configuration `text` playing the month `built` (its restore over the Library's base
/// pair, which it reads its data files from), or playing no restore where it is `None`.
///
/// # Errors
/// A configuration that doesn't read.
pub fn with_restore(
    text: &str,
    built: Option<&crate::release_restore::Built>,
) -> Result<String, String> {
    let mut doc = parsed(text)?;
    match built {
        Some(b) => {
            doc["dat_overlay"]["path"] = toml_edit::value(b.folder.to_string_lossy().as_ref());
            doc["server"]["dat_files_directory"] =
                toml_edit::value(b.dats.to_string_lossy().as_ref());
        }
        None => {
            if let Some(t) = doc
                .get_mut("dat_overlay")
                .and_then(toml_edit::Item::as_table_like_mut)
            {
                t.remove("path");
            }
        }
    }
    Ok(doc.to_string())
}

/// Undo the stopped world in `dir`'s last world update: the world database and the data files it
/// played before take their place back, and that release isn't taken by itself again. A world that
/// has come to play data files of its own since keeps those. What it serves now.
///
/// # Errors
/// No update to undo, a world database that won't move, or data files that are gone.
pub fn rollback(dir: &Path) -> Result<String, String> {
    if is_yalain(dir) {
        return host_yalain_world::rollback(dir);
    }
    let _held = host_updates::hold(dir)?;
    let mut r = record(dir);
    if r.undo.is_none() {
        if let Some(own) = r.moved_from.clone() {
            return undo_move(dir, &mut r, &own);
        }
    }
    let was = r.undo.clone().ok_or("There is no world update to undo.")?;
    let config = dir.join("empyrean.toml");
    let text = std::fs::read_to_string(&config).map_err(|e| e.to_string())?;
    let next = match &r.undo_files {
        Some(files) if hold_of(&text, dir).is_none() => Some(files.put_back(&text, dir)?),
        _ => None,
    };
    let write = |text: &str| host_config::write(&config, text);
    if let Some(next) = &next {
        write(next)?;
    }
    if !r.undo_keeps_pack {
        if let Err(error) = previous_pack_back(dir) {
            if next.is_some() {
                write(&text)?;
            }
            return Err(error);
        }
    }
    r.skipped = r.served.as_ref().map(|s| s.release.clone());
    r.served = Some(was.clone());
    r.undo = None;
    r.undo_files = None;
    r.undo_keeps_pack = false;
    r.pending = None;
    r.notes = String::new();
    r.message = Some(format!("Back on {}.", was.release));
    let _ = std::fs::remove_file(dir.join(CANDIDATE));
    save(dir, &r)?;
    Ok(was.release)
}

/// Put the world database kept beside the one the world in `dir` plays back in its place.
fn previous_pack_back(dir: &Path) -> Result<(), String> {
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
    Ok(())
}

/// The world database the world in `dir` plays, in words: the ACE (or Launch) world release it was
/// made from, as its `<pack>.base` says, else its own world database.
fn own_words(dir: &Path) -> String {
    let pack = crate::host_publication::pack_path(dir);
    match host_config::recorded_base(&pack) {
        Some(b) => {
            let world = match b.era {
                "eor" => "ACE's end-of-retail world database",
                "infiltration" => "ACE's Infiltration world database",
                "launch" => "the Launch world database",
                _ => "a world database",
            };
            format!("{world} {}", b.version)
        }
        None => "a world database of its own".into(),
    }
}

/// Move the stopped world in `dir`, which plays another world database, onto the world its line
/// offers ([`Record::movable`]), getting it through `fetch`. First `guard` checks the new world
/// against the world's saved houses (the server's own check: none may be left under a guid the new
/// world numbers otherwise), and the move is refused, saying why, when it doesn't pass. The world
/// database it played is kept beside the new one, so Undo puts it back; anything that fails on the
/// way leaves the world on the one it played. What it serves now.
///
/// # Errors
/// No move offered, a world that plays the host's own edits, a download or check that fails, and a
/// world database that won't move; said in the record too.
pub fn move_in(
    dir: &Path,
    fetch: &dyn Fetcher,
    guard: &dyn Fn(&Path) -> Result<(), String>,
) -> Result<String, String> {
    let _held = host_updates::hold(dir)?;
    let text = std::fs::read_to_string(dir.join("empyrean.toml")).map_err(|e| e.to_string())?;
    let line = line_of(&host_config::Settings::from_config(&text)?.era)
        .filter(|l| l.moves_in)
        .ok_or("This world's era has no world to move to.")?;
    let mut r = record(dir);
    let offer = r
        .movable
        .clone()
        .ok_or("There is no move offered: check the world for updates first.")?;
    let candidate = dir.join(CANDIDATE);
    let result = (|| {
        if let Some(hold) = hold_of(&text, dir) {
            return Err(hold.words(line.name));
        }
        let _ = std::fs::remove_file(&candidate);
        if offer.build {
            fetch.build(line, &offer.to, &candidate)?;
        } else {
            fetch.pack(line, &offer.to, &candidate)?;
            let sha = file_sha256(&candidate)?;
            if offer
                .to
                .pack_sha256
                .as_deref()
                .is_some_and(|want| want != sha)
            {
                return Err("The download is not the pack the release names.".into());
            }
        }
        guard(&candidate)?;
        let pack = crate::host_publication::pack_path(dir);
        let kept = beside(&pack, ".previous");
        let base = std::fs::read_to_string(host_config::base_record(&pack)).ok();
        let words = own_words(dir);
        let _ = std::fs::remove_file(&kept);
        std::fs::rename(&pack, &kept).map_err(|e| e.to_string())?;
        if let Err(error) = std::fs::rename(&candidate, &pack) {
            let _ = std::fs::rename(&kept, &pack);
            return Err(error.to_string());
        }
        let _ = std::fs::remove_file(host_config::base_record(&pack));
        Ok(Own { words, base })
    })();
    match result {
        Ok(own) => {
            r.message = Some(format!(
                "Moved the world to {} {}. Undo puts {} back.",
                line.name, offer.to.release, own.words
            ));
            r.moved_from = Some(own);
            r.notes = offer.notes;
            r.served = Some(offer.to.clone());
            r.movable = None;
            r.offer = None;
            r.pending = None;
            r.undo = None;
            r.undo_files = None;
            r.undo_keeps_pack = false;
            r.skipped = None;
            save(dir, &r)?;
            Ok(offer.to.release)
        }
        Err(error) => {
            let _ = std::fs::remove_file(&candidate);
            let message = format!(
                "The world was not moved to {} {}: {error} It plays {} as before.",
                line.name,
                offer.to.release,
                own_words(dir)
            );
            r.message = Some(message.clone());
            save(dir, &r)?;
            Err(message)
        }
    }
}

/// Undo a move ([`move_in`]): the world database the world played before goes back in, and it is
/// offered the move again at its next check.
fn undo_move(dir: &Path, r: &mut Record, own: &Own) -> Result<String, String> {
    previous_pack_back(dir)?;
    if let Some(base) = &own.base {
        let pack = crate::host_publication::pack_path(dir);
        std::fs::write(host_config::base_record(&pack), base).map_err(|e| e.to_string())?;
    }
    let _ = std::fs::remove_file(dir.join(CANDIDATE));
    *r = Record {
        message: Some(format!("Back on {}.", own.words)),
        checked: r.checked,
        ..Record::default()
    };
    save(dir, r)?;
    Ok(own.words.clone())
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

/// Move the stopped world in `dir` onto the world its line offers ([`move_in`]), over the network
/// (or the folder of releases [`RELEASES_VAR`] names), checked first against its saved houses by its
/// own `empyrean-import` ([`Import::guard`]).
///
/// # Errors
/// As [`move_in`], and a world without its `empyrean-import`.
pub fn move_now(dir: &Path) -> Result<String, String> {
    let import = Import::of(dir)?;
    let guard = |pack: &Path| import.guard(pack, &shard_path(dir));
    if let Some(folder) = releases_folder() {
        return move_in(dir, &Folder(folder), &guard);
    }
    move_in(dir, &import, &guard)
}

/// The shard database of the world in `dir`: its configuration's `[database] shard_db_path`, else
/// `shard.db` beside it.
#[must_use]
pub fn shard_path(dir: &Path) -> PathBuf {
    database_path(dir, "shard_db_path", "shard.db")
}

/// The accounts' database of the world in `dir`: its configuration's `[database] auth_db_path`,
/// else `auth.db` beside it.
#[must_use]
pub fn accounts_path(dir: &Path) -> PathBuf {
    database_path(dir, "auth_db_path", "auth.db")
}

/// The database that `[database] key` of the configuration in `dir` names, else `default`.
fn database_path(dir: &Path, key: &str, default: &str) -> PathBuf {
    let named = std::fs::read_to_string(dir.join("empyrean.toml"))
        .ok()
        .and_then(|t| t.parse::<toml_edit::DocumentMut>().ok())
        .and_then(|d| {
            d.get("database")?
                .get(key)?
                .as_str()
                .map(str::trim)
                .filter(|p| !p.is_empty())
                .map(str::to_owned)
        })
        .unwrap_or_else(|| default.into());
    let path = Path::new(&named);
    if path.is_absolute() {
        path.to_path_buf()
    } else {
        dir.join(path)
    }
}

/// Check the world in `dir` for a newer release of its world repository over the network, with
/// its own `empyrean-import`.
///
/// # Errors
/// As [`check`].
pub fn check_now(dir: &Path, take: Option<&str>) -> Result<(), String> {
    if is_yalain(dir) {
        return host_yalain_world::check_now(dir, take);
    }
    let text = std::fs::read_to_string(dir.join("empyrean.toml")).map_err(|e| e.to_string())?;
    if line_of(&host_config::Settings::from_config(&text)?.era).is_none() {
        return Ok(());
    }
    // A folder of releases to try out, when the variable names one; else GitHub's.
    if let Some(folder) = releases_folder() {
        let folder = Folder(folder);
        return check(
            dir,
            &folder,
            &folder,
            host_updates::automatic(dir),
            take,
            now(),
        );
    }
    let import = WithLand(Import::of(dir)?);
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
