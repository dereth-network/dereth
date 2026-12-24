//! Not ACE: the world database at boot. ACE's `DatabaseManager.World` is a
//! `WorldDatabaseWithEntityCache` over MySQL; here it is [`PackContent`] over `world.pack`, which
//! `empyrean-import` builds from the ACE world-database dump.
//!
//! The pack's path is `server.world_pack_path` in `empyrean.toml`
//! (`GameConfiguration::world_pack_path`), else `./world.pack` ([`DEFAULT_WORLD_PACK_PATH`]). It
//! resolves as every path in `empyrean.toml` does ([`empyrean_common::config_paths`]): `~` is the home
//! directory, a relative path is relative to the configuration file's folder (the working
//! directory without a file). The default value alone is also looked for beside the server
//! executable, so a folder holding the binary and its `world.pack` works however the server is
//! started; a path the operator wrote names one file. No environment variable overrides it.
//!
//! The pack is mapped, its structure checked and its BLAKE3 content hash verified. A pack that is
//! missing or fails a check is logged and gives empty content ([`MemContent`]); the server then
//! refuses to start ([`unusable_pack_message`]). A pack another release wrote (a format or schema
//! version this build does not read) is not rebuilt automatically: the server cannot know which
//! inputs built it (a dump release, patches, JSON content, a published overlay), and rebuilding from
//! the pinned dump alone would silently replace an operator's content. The message names the exact
//! command instead ([`rebuild_command`]), from the dump `empyrean-import fetch` cached when it is
//! there; the importer keeps the old pack as a backup before replacing it.
//! DIVERGE: ACE's `WorldDatabase.Exists(true)` retries the MySQL connection every 5 s until it
//! succeeds; a file either opens or it does not, so there is nothing to wait for.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

use empyrean_common::config_paths::PathBase;
use empyrean_common::master_configuration::MasterConfiguration;
use empyrean_common::world_release;
use empyrean_content::corrections::{
    self,
    report::{CorrectionsReport, EntryState},
};
use empyrean_content::import::patch::{Input, InputKind};
use empyrean_content::overlay::{self, BaseInputs, ContentOverlay};
use empyrean_content::pack::hex;
use empyrean_content::{MemContent, PackContent, PackError, WorldDatabase, WorldDatabaseBase};

/// The pack's path when the configuration names none.
pub use empyrean_common::game_configuration::DEFAULT_WORLD_PACK_PATH;

/// What [`open_world_database`] found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WorldPackStatus {
    /// The pack opened and its hash verified.
    Loaded {
        /// Records in the pack (its index entries).
        records: u64,
        /// The header's BLAKE3 content hash, as hex.
        content_hash: String,
    },
    /// No file at the path.
    Missing,
    /// The file is there but is not a valid pack.
    Invalid(String),
    /// The file is a pack another Empyrean release wrote: its format or schema version is not
    /// this build's.
    WrongVersion {
        /// What differs.
        reason: String,
        /// The command that rebuilds it ([`rebuild_command`]).
        rebuild: String,
    },
}

/// The command that rebuilds the pack at `pack` for this build: from the cached ACE-World dump
/// when `cached_sql` names it (`empyrean-import fetch` put it there), else fetching it first.
#[must_use]
pub fn rebuild_command(pack: &Path, cached_sql: Option<&Path>) -> String {
    match cached_sql {
        Some(sql) => format!(
            "empyrean-import --sql \"{}\" --out \"{}\"",
            sql.display(),
            pack.display()
        ),
        None => format!(
            "empyrean-import fetch --world patches --pack --out \"{}\"",
            pack.display()
        ),
    }
}

/// Why the server cannot start on the pack at `path`, and what to do about it; `None` when it
/// loaded.
#[must_use]
pub fn unusable_pack_message(path: &Path, status: &WorldPackStatus) -> Option<String> {
    match status {
        WorldPackStatus::Loaded { .. } => None,
        WorldPackStatus::WrongVersion { reason, rebuild } => Some(format!(
            "{} was built for another Empyrean release ({reason}). Rebuild it for this one with:\n    {rebuild}\nThe importer keeps the old pack beside it as {}.backup-<UTC timestamp>. If the old pack was built with --patches or --json inputs, add the same ones. Empyrean will now abort startup.",
            path.display(),
            path.file_name().map_or_else(String::new, |n| n.to_string_lossy().into_owned()),
        )),
        WorldPackStatus::Missing | WorldPackStatus::Invalid(_) => Some(format!(
            "No usable world database at {}. Build one with `empyrean-import fetch --pack` (it downloads Dereth's own end-of-retail world, `--era` another era's, and writes world.pack in the current folder; SETUP.md section 2), then put world.pack beside empyrean.toml or beside the server executable, or point server.world_pack_path in empyrean.toml at it. Empyrean will now abort startup.",
            path.display()
        )),
    }
}

/// The pack's path as configured: `config_key` (`server.world_pack_path`), else
/// [`DEFAULT_WORLD_PACK_PATH`] when it is blank.
#[must_use]
pub fn world_pack_path(config_key: &str) -> PathBuf {
    let key = config_key.trim();
    PathBuf::from(if key.is_empty() {
        DEFAULT_WORLD_PACK_PATH
    } else {
        key
    })
}

/// The pack's file for `config_key` under `base`: the default value (or a blank key) is looked for
/// in the base folder, then beside the executable (`exists` stands for the file system); any other
/// value is resolved by [`PathBase::resolve`] alone.
#[must_use]
pub fn resolve_world_pack_path(
    config_key: &str,
    base: &PathBase,
    exists: &dyn Fn(&Path) -> bool,
) -> PathBuf {
    let key = config_key.trim();
    if key.is_empty() || key == DEFAULT_WORLD_PACK_PATH {
        base.search(DEFAULT_WORLD_PACK_PATH, exists)
    } else {
        base.resolve(key)
    }
}

/// [`resolve_world_pack_path`] for this process: the loaded configuration under `base`, checked on
/// disk.
#[must_use]
pub fn configured_world_pack_path(config: &MasterConfiguration, base: &PathBase) -> PathBuf {
    resolve_world_pack_path(&config.server.world_pack_path, base, &|p| p.exists())
}

/// Opens the world database over the pack at `path`, logging the outcome. A missing or invalid
/// pack gives empty content.
#[must_use]
pub fn open_world_database(path: &Path) -> (Arc<dyn WorldDatabase>, WorldPackStatus) {
    let (content, status, _) = open_world_database_with_overlay(path, None);
    (content, status)
}

/// Not ACE: the content overlay the configuration names (`Server.WorldOverlayPath`),
/// with the base inputs it writes over (`Server.WorldBaseSql`, `Server.WorldBasePatches`), each
/// resolved under `base` ([`PathBase::resolve`]; a `json:` patch entry resolves the path after the
/// marker). `None` when no overlay is configured.
#[must_use]
pub fn configured_overlay(
    config: &MasterConfiguration,
    base: &PathBase,
) -> Option<(PathBuf, BaseInputs)> {
    let s = &config.server;
    if s.world_overlay_path.trim().is_empty() {
        return None;
    }
    let patches = s
        .world_base_patches
        .iter()
        .map(|e| match e.trim().strip_prefix("json:") {
            Some(p) => Input {
                kind: InputKind::Json,
                path: base.resolve(p),
            },
            None => Input {
                kind: InputKind::Sql,
                path: base.resolve(e),
            },
        })
        .collect();
    Some((
        base.resolve(&s.world_overlay_path),
        BaseInputs {
            sql: base.resolve(&s.world_base_sql),
            patches,
            era: config.era.profile,
        },
    ))
}

/// [`open_world_database`], then, when `overlay` names one and the pack loaded, the content
/// overlay opened (created when new) and put in front of the pack. The third value is `None`
/// without an overlay, else the overlay's outcome: the number of records it holds, or why it
/// could not be opened (the server then refuses to start rather than lose edits).
#[must_use]
pub fn open_world_database_with_overlay(
    path: &Path,
    overlay: Option<(PathBuf, BaseInputs)>,
) -> (
    Arc<dyn WorldDatabase>,
    WorldPackStatus,
    Option<Result<usize, String>>,
) {
    if !path.exists() {
        log::warn!(
            "World database: {} not found (set server.world_pack_path in empyrean.toml); the world has no content",
            path.display()
        );
        return (Arc::new(MemContent::new()), WorldPackStatus::Missing, None);
    }

    let start = Instant::now();
    match open_verified(path) {
        Ok(content) => {
            let header = content.base().pack().header();
            let records = header.index_count;
            let tables = header.table_count;
            let content_hash = hex(&header.content_hash);
            log::info!(
                "World database: opened {} ({records} records in {tables} tables) in {:.2}s",
                path.display(),
                start.elapsed().as_secs_f64()
            );
            // The pack's hash covers the data as stored; the corrections digest, what this build
            // changes as it reads it. The two together name the world the game sees.
            log::info!(
                "World database: content hash {content_hash} (verified), corrections {}",
                corrections::digest()
            );
            let overlay = overlay.map(|(file, base)| attach_overlay(&content, &file, base));
            let content = Arc::new(content);
            report_corrections(Arc::clone(&content));
            (
                content,
                WorldPackStatus::Loaded {
                    records,
                    content_hash,
                },
                overlay,
            )
        }
        Err(e @ (PackError::FormatVersion { .. } | PackError::SchemaVersion { .. })) => {
            let reason = e.to_string();
            log::error!(
                "World database: {} was built for another Empyrean release: {reason}; the world has no content",
                path.display()
            );
            let cached = world_release::cached_sql(world_release::PINNED_TAG);
            (
                Arc::new(MemContent::new()),
                WorldPackStatus::WrongVersion {
                    reason,
                    rebuild: rebuild_command(path, cached.as_deref()),
                },
                None,
            )
        }
        Err(e) => {
            let message = e.to_string();
            log::error!(
                "World database: {} is not a usable world.pack: {message}; the world has no content",
                path.display()
            );
            (
                Arc::new(MemContent::new()),
                WorldPackStatus::Invalid(message),
                None,
            )
        }
    }
}

/// Not ACE: open the overlay at `file` over `content`'s pack and attach it.
fn attach_overlay(content: &PackContent, file: &Path, base: BaseInputs) -> Result<usize, String> {
    let header = content.base().pack().header();
    let overlay =
        ContentOverlay::open(file, base, header, overlay::default_now()).map_err(|e| {
            log::error!(
                "World database: overlay {} could not be opened: {e}",
                file.display()
            );
            e.to_string()
        })?;
    let records = overlay.layer().len();
    let journal = overlay.journal().map(|j| j.len()).unwrap_or(0);
    log::info!(
        "World database: overlay {} ({journal} content file(s) applied, {records} record(s) over world.pack)",
        file.display()
    );
    if overlay.base().sql.as_os_str().is_empty() || !overlay.base().sql.exists() {
        log::warn!(
            "World database: the overlay has no base dump (Server.WorldBaseSql = {}); content commands that write will fail",
            overlay.base().sql.display()
        );
    }
    content
        .base()
        .attach_overlay(Arc::new(overlay))
        .map_err(|_| "an overlay is already attached".to_owned())?;
    Ok(records)
}

/// Not ACE: logs what the corrections do to the loaded content (overlay included), on a thread of
/// its own since it reads every weenie: how many entries apply, and how many values each rule
/// changes (info), and each entry that is stale or absent (the content no longer holds the value the
/// entry corrects, see `empyrean-import --corrections`), at [`corrections_detail_level`].
fn report_corrections(content: Arc<PackContent>) {
    let spawned = std::thread::Builder::new()
        .name("corrections-report".to_owned())
        .spawn(move || {
            let r = CorrectionsReport::of(content.base());
            log::info!("World database: {}", corrections_summary(&r));
            let level = corrections_detail_level(content.base());
            for line in corrections_details(&r) {
                log::log!(level, "World database: {line}");
            }
        });
    if let Err(e) = spawned {
        log::warn!("World database: the corrections report could not start: {e}");
    }
}

/// How loud each stale or absent entry is: a warning, but `debug` for a world built from layers.
/// The entries are for ACE's end-of-retail data, and an earlier month rightly lacks what came
/// later or already holds the right value.
#[must_use]
pub fn corrections_detail_level(world: &WorldDatabaseBase) -> log::Level {
    if world.get_world_migrations().is_empty() {
        log::Level::Warn
    } else {
        log::Level::Debug
    }
}

/// A line for each entry that is stale or absent.
#[must_use]
pub fn corrections_details(r: &CorrectionsReport) -> Vec<String> {
    let left_out = |s: &EntryState| !matches!(s, EntryState::Applies | EntryState::OtherEra);
    let weenies = r
        .weenie_entries
        .iter()
        .filter(|e| left_out(&e.state))
        .map(|e| {
            let c = e.correction;
            format!(
                "correction {} for weenie {} ({}) is {}: {}",
                c.divergence,
                c.weenie_class_id,
                corrections::report::property_text(c.stored),
                e.state.label(),
                match &e.state {
                    EntryState::Stale(found) => format!("the content stores {found}"),
                    _ => "the content has no such weenie".to_owned(),
                }
            )
        });
    let spells = r
        .spell_entries
        .iter()
        .filter(|e| left_out(&e.state))
        .map(|e| {
            format!(
                "correction {} for spell {} is {}",
                e.correction.divergence,
                e.correction.spell_id,
                e.state.label()
            )
        });
    weenies.chain(spells).collect()
}

/// One line: the digest, the entries that apply, and what each rule changes; and, for content
/// built for an era the entries are not for, that none applies.
#[must_use]
pub fn corrections_summary(r: &CorrectionsReport) -> String {
    let s = r.summary();
    let mut line = format!(
        "corrections {}: {} of {} entries apply ({} stale, {} absent); the rules change {} default scripts and {} emote motions",
        r.digest, s.applies, s.entries, s.stale, s.absent, s.play_script_shifts, s.emote_motion_shifts
    );
    if s.other_era > 0 {
        line += &format!(
            "; the pack is for era {}, and {} entries are for other eras",
            r.era, s.other_era
        );
    }
    line
}

fn open_verified(path: &Path) -> Result<PackContent, PackError> {
    let content = PackContent::open(path)?;
    content.base().pack().verify_hash()?;
    Ok(content)
}

/// Not ACE (V574): the world's rules: its era's table (`[era] profile`), the rules its pack carries over
/// it ([`empyrean_common::world_rules`]), then the operator's `[era]` keys, which win.
///
/// # Errors
/// A name in the pack's rules the server doesn't know.
pub fn world_era(
    era: &empyrean_common::era::EraConfiguration,
    content: &dyn WorldDatabase,
) -> Result<&'static empyrean_common::era::EraRules, String> {
    era.rules_over(content.get_world_rules().as_deref())
}

/// Not ACE (V568): the world's launch, for an era whose calendar starts at it: the operator's
/// `[era] launched_at`, else the calendar start the world's pack carries
/// ([`empyrean_common::calendar::WorldCalendar`]); `None` for an era whose calendar does not.
///
/// # Errors
/// An era whose calendar starts at the world's launch with neither, said with what to add and
/// where, or a start that is not a moment in UTC.
pub fn world_launch(
    era: &empyrean_common::era::EraConfiguration,
    content: &dyn WorldDatabase,
) -> Result<Option<empyrean_common::dotnet::datetime::DotNetDateTime>, String> {
    era.launch(content.get_world_calendar().as_deref())
}

/// Not ACE (V585): the shard at `shard` checked against the keys the world's newest checkpoint gives its
/// dump's placements, when the world's pack carries them
/// ([`empyrean_store::saved_placements::take_world_keys`]). A shard with a saved house, hook,
/// storage or house permission under a guid the keys move or give to another placement was saved
/// under the dump's own numbering: on this world each would follow its guid onto another placement
/// or onto none, so the server refuses to start, listing them. A shard that passes is marked
/// numbered by the world's keys, and its later saves are the world's own guids.
///
/// A world whose pack carries no keys checks a shard numbered by a world's keys the other way
/// ([`empyrean_store::saved_placements::leave_world_keys`]): such a shard, put back on the world
/// database it played before or moved to another, is refused while a saved house, hook, storage or
/// house permission is under a guid this world doesn't place, or places as another weenie. One that
/// passes is numbered as this world's again.
///
/// `Ok` carries a line to log; `Err` the message the server aborts with.
///
/// # Errors
/// The rows that refuse the shard, and a shard that doesn't read.
pub fn shard_against_world_keys(
    content: &dyn WorldDatabase,
    shard: &Path,
) -> Result<Option<String>, String> {
    let Some(keys) = content.get_world_keys() else {
        return shard_against_unkeyed_world(content, shard);
    };
    let db = empyrean_store::SqliteShard::open(shard)
        .map_err(|e| format!("The shard database at {}: {e}", shard.display()))?;
    let refused = empyrean_store::saved_placements::take_world_keys(db.connection(), &keys)
        .map_err(|e| format!("The shard database at {}: {e}", shard.display()))?;
    if refused.is_empty() {
        return Ok(Some(format!(
            "The shard database is numbered by the world's keys ({}'s keys.toml moves {} placement guid(s))",
            keys.checkpoint,
            keys.moved.len()
        )));
    }
    let mut message = format!(
        "This world numbers some placements otherwise than the world database the shard database at {} was saved with ({}'s keys.toml), and {} of its rows would follow a guid onto another placement or onto none:",
        shard.display(),
        keys.checkpoint,
        refused.len()
    );
    for line in &refused {
        message.push_str("\n  ");
        message.push_str(line);
    }
    message.push_str("\nKeep the server on the world database those rows were saved with; `empyrean-import world cutover` lists the same rows. Empyrean will now abort startup.");
    Err(message)
}

/// [`shard_against_world_keys`] for a world whose pack carries no keys. A shard that isn't there yet
/// has nothing saved, and one never numbered by a world's keys is not checked.
fn shard_against_unkeyed_world(
    content: &dyn WorldDatabase,
    shard: &Path,
) -> Result<Option<String>, String> {
    // Read first, changing nothing: almost every shard was never numbered by a world's keys.
    if !shard.is_file()
        || empyrean_store::saved_placements::read(shard)
            .map_err(|e| format!("The shard database at {}: {e}", shard.display()))?
            .numbered_by
            .is_none()
    {
        return Ok(None);
    }
    let db = empyrean_store::SqliteShard::open(shard)
        .map_err(|e| format!("The shard database at {}: {e}", shard.display()))?;
    let placement = |guid: u32| {
        content
            .get_landblock_instance_by_guid(guid)
            .map(|i| i.weenie_class_id)
    };
    let (refused, was) =
        empyrean_store::saved_placements::leave_world_keys(db.connection(), &placement)
            .map_err(|e| format!("The shard database at {}: {e}", shard.display()))?;
    let Some(checkpoint) = was else {
        return Ok(None);
    };
    if refused.is_empty() {
        return Ok(Some(format!(
            "The shard database was numbered by {checkpoint}'s keys, and every placement it saved is this world's: it is numbered as this world's now"
        )));
    }
    let mut message = format!(
        "The shard database at {} was saved under another world's numbering ({checkpoint}'s keys.toml), and {} of its rows would follow a guid onto another placement or onto none on this world:",
        shard.display(),
        refused.len()
    );
    for line in &refused {
        message.push_str("\n  ");
        message.push_str(line);
    }
    message.push_str("\nKeep the server on the world those rows were saved with; `empyrean-import world cutover --pack` lists the same rows. Empyrean will now abort startup.");
    Err(message)
}
