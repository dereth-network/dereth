//! What upgrading to a Yalain release involves: the `upgrade` object of its `release.json`, which
//! the server's updater and a launcher hosting a world read before they install the release, as
//! Empyrean's ([`super::declaration`]).
//!
//! Derived from the code, at the release's commit and at the previous release's tag:
//!
//! - the database's schema version (`yalain-store`'s `SCHEMA_VERSION`), and the migration between
//!   the previous release and this one (Yalain backs its database up before it migrates);
//! - the world database release the build serves by default (`yalain-world-db`'s `PINNED_TAG`),
//!   and whether it changed, so that the release must be fetched (`yalain world fetch`) before
//!   the new program starts.
//!
//! The previous release is the last one players got, as Empyrean's is: the newest `yalain-v*`
//! release GitHub lists as published ([`super::declaration::counting`]). The entries of versions
//! tagged after it and never published are carried, and the world database is fetched when it
//! differs from the one that release served.
//!
//! Declared by hand in `yalain/releases.toml`, in the form Empyrean's file has: the oldest version
//! that can upgrade straight to the release, configuration keys removed or newly required, and
//! notes. Every first, minor and major release has an entry; a **patch release has none, and
//! neither migrates the database nor changes the configuration**. A patch may pin a newer world
//! database only when that is a patch of the world database too (`v0.23.0` to `v0.23.1`, fixes to
//! its rows): fetching it is a download, which a launcher does by itself. A newer minor or major
//! world database (new packs, new kinds of rows) needs a minor or major Yalain release, as a
//! changed world pack does Empyrean's.

use std::path::Path;

use serde_json::{json, Value};

use super::declaration::{
    config_json, core_text, counting, folded, folded_notes, kind_of, parse_entries_from, tags_of,
    upgrades_from, Entry,
};
use super::version::{parse_release_version, YALAIN_TAG_PREFIX};
use crate::release::published::Releases;

/// The hand-written declarations.
pub const RELEASES_FILE: &str = "yalain/releases.toml";
/// The database's schema version.
pub const STORE_SOURCE: &str = "yalain/crates/store/src/sqlite.rs";
/// The world database release the build serves.
pub const WORLD_DB_SOURCE: &str = "yalain/crates/world-db/src/release.rs";

/// What an upgrade depends on, as the code of one commit has it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Facts {
    pub store: i64,
    pub world_database: String,
}

/// The facts of a tree whose files `read` returns (by path from the workspace root).
pub fn facts(read: &dyn Fn(&str) -> Result<String, String>) -> Result<Facts, String> {
    let store = read(STORE_SOURCE)?
        .lines()
        .find_map(|l| l.trim().strip_prefix("pub const SCHEMA_VERSION: i64 = "))
        .and_then(|rest| rest.strip_suffix(';'))
        .and_then(|n| n.trim().replace('_', "").parse().ok())
        .ok_or_else(|| {
            format!("{STORE_SOURCE} has no `pub const SCHEMA_VERSION: i64 = <number>;` line")
        })?;
    let world_database = read(WORLD_DB_SOURCE)?
        .lines()
        .find_map(|l| l.trim().strip_prefix("pub const PINNED_TAG: &str = \""))
        .and_then(|rest| rest.strip_suffix("\";"))
        .map(str::to_owned)
        .ok_or_else(|| {
            format!("{WORLD_DB_SOURCE} has no `pub const PINNED_TAG: &str = \"...\";` line")
        })?;
    Ok(Facts {
        store,
        world_database,
    })
}

/// The declaration of `version`, with `previous` the previous release (the last one published)
/// and its facts (`None` for the first), `current` this tree's facts, `entries` the hand-written
/// declarations and `published` the versions players got. Every rule it breaks, when it breaks
/// any.
pub fn declare(
    version: &str,
    previous: Option<(&str, &Facts)>,
    current: &Facts,
    entries: &[Entry],
    published: &[String],
) -> Result<Value, Vec<String>> {
    let core = parse_release_version(version).map_err(|e| vec![e])?;
    let core_s = core_text(core);
    let mut problems = Vec::new();
    let prev = match previous {
        Some((p, f)) => {
            let pc = parse_release_version(p).map_err(|e| vec![e])?;
            if pc >= core {
                return Err(vec![format!(
                    "the previous release {p} is not older than {version}"
                )]);
            }
            Some((pc, f))
        }
        None => None,
    };
    let previous_core = prev.as_ref().map(|(pc, _)| *pc);
    let kind = kind_of(previous_core, core);
    let folded = folded(entries, previous_core, core);
    let mut migrations = Vec::new();
    let mut fetch = false;
    if let Some((pc, pf)) = &prev {
        if current.store < pf.store {
            problems.push(format!(
                "the database schema went back from {} (in {}) to {}: a released migration is never removed",
                pf.store,
                core_text(*pc),
                current.store
            ));
        } else if current.store > pf.store {
            migrations.push(json!({"database": "store", "from": pf.store, "to": current.store}));
        }
        fetch = pf.world_database != current.world_database;
    }
    let config: Vec<Value> = folded
        .iter()
        .flat_map(|e| e.config.iter())
        .map(config_json)
        .collect();
    if let (Some((_, pf)), "patch") = (&prev, kind) {
        if !migrations.is_empty() {
            problems.push(format!(
                "{core_s} is a patch release, but its database migrates ({} -> {})",
                pf.store, current.store
            ));
        }
        if fetch && !world_patch(&pf.world_database, &current.world_database) {
            problems.push(format!(
                "{core_s} is a patch release, but its world database goes from {} to {}, \
                 which is not a patch of the world database: that needs a minor release",
                pf.world_database, current.world_database
            ));
        }
    }
    let upgrades_from = upgrades_from(
        core,
        previous_core,
        entries,
        published,
        RELEASES_FILE,
        &mut problems,
    );
    if !problems.is_empty() {
        return Err(problems);
    }
    Ok(json!({
        "kind": kind,
        "previous": previous_core.map(core_text),
        "upgrades_from": upgrades_from,
        "databases": {"store": current.store},
        "migrations": migrations,
        "world_database": current.world_database,
        "world_database_fetch": fetch,
        "config": config,
        "notes": folded_notes(&folded),
    }))
}

/// Whether the world database `to` is a later patch of `from`: the same major and minor version,
/// a higher patch (`v0.23.0` to `v0.23.1`).
fn world_patch(from: &str, to: &str) -> bool {
    let parse = |t: &str| parse_release_version(t.strip_prefix('v').unwrap_or(t)).ok();
    match (parse(from), parse(to)) {
        (Some(a), Some(b)) => a[0] == b[0] && a[1] == b[1] && b[2] > a[2],
        _ => false,
    }
}

/// The declaration of `version` for the tree at `ws`, as the module documentation describes,
/// `releases` saying which releases were published.
pub fn for_release(ws: &Path, version: &str, releases: &mut dyn Releases) -> Result<Value, String> {
    let tags = tags_of(ws, YALAIN_TAG_PREFIX)?;
    let counting = counting(YALAIN_TAG_PREFIX, &tags, version, releases)?;
    if let Some(note) = &counting.note {
        eprintln!("note: {note}");
    }
    let read_tree =
        |p: &str| std::fs::read_to_string(ws.join(p)).map_err(|e| format!("reading {p}: {e}"));
    let current = facts(&read_tree)?;
    let entries = parse_entries_from(&read_tree(RELEASES_FILE)?, RELEASES_FILE)?;
    let previous = match &counting.previous {
        Some(p) => {
            let tag = format!("{YALAIN_TAG_PREFIX}{p}");
            let read_tag = |path: &str| super::git(ws, &["show", &format!("{tag}:{path}")]);
            Some((p.as_str(), facts(&read_tag)?))
        }
        None => None,
    };
    declare(
        version,
        previous.as_ref().map(|(p, f)| (*p, f)),
        &current,
        &entries,
        &counting.published,
    )
    .map_err(|problems| {
        format!(
            "the upgrade declaration of Yalain {version} is refused:\n  {}",
            problems.join("\n  ")
        )
    })
}
