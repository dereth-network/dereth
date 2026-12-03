//! What upgrading to a release involves: the `upgrade` object of its `release.json`, which the
//! server's updater reads before it installs anything.
//!
//! Derived from the code, at the release's commit and at the previous release's tag:
//!
//! - the shard and authentication schema versions (the migrations `empyrean-store` lists), and
//!   the migrations between the previous release and this one;
//! - the `world.pack` container format and record schema `empyrean-content` reads, and whether the
//!   pack must be rebuilt since the previous release;
//! - the configuration keys renamed since the previous release (`toml_config::RENAMED` entries
//!   whose `since` is a version after it, up to this one).
//!
//! Declared by hand in `empyrean/releases.toml`, for what the code cannot say: the oldest version
//! that can upgrade straight to the release, configuration keys removed or newly required, and
//! notes. Every minor, major and first release has an entry there; a **patch release has none and
//! changes none of the above**: a patch release with an entry, a migration, a pack change or a
//! renamed key is refused.
//!
//! **The previous release is the last one players got:** the newest `empyrean-v*` release GitHub
//! lists as published, not a pre-release, older than this version's `MAJOR.MINOR.PATCH`
//! ([`counting`]); a pre-release carries the declaration of the release it precedes. A version
//! tagged after it whose draft was never published brought players nothing, so the release carries
//! that version's entry too: its configuration changes and notes, oldest first, and its
//! `upgrades_from` when it is the newest entry. The kind, the migrations and the pack rebuild are
//! measured from the previous release. An `upgrades_from` newer than the release published before
//! the entry that declares it is refused: no server on that release could upgrade straight to this
//! one. When GitHub's list can't be read, the previous release is the newest release tag, as though
//! every tagged release had been published, and a note says so.

use std::path::Path;

use serde_json::{json, Value};

use super::version::{is_prerelease, parse_release_version, TAG_PREFIX};
use crate::release::published::{self, Releases};

/// The hand-written declarations.
pub const RELEASES_FILE: &str = "empyrean/releases.toml";
/// The shard schema's migrations.
pub const SHARD_SOURCE: &str = "empyrean/crates/store/src/sqlite_shard.rs";
/// The authentication schema's migrations.
pub const AUTH_SOURCE: &str = "empyrean/crates/store/src/sqlite_auth.rs";
/// The world pack's format and record schema.
pub const PACK_SOURCE: &str = "empyrean/crates/content/src/pack/format.rs";
/// The configuration's renamed keys.
pub const CONFIG_SOURCE: &str = "empyrean/crates/common/src/toml_config.rs";

/// A key renamed in the configuration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Renamed {
    pub old: String,
    pub new: String,
    pub since: String,
}

/// What an upgrade depends on, as the code of one commit has it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Facts {
    pub shard: i64,
    pub auth: i64,
    pub pack_format: u32,
    pub pack_schema: u32,
    pub renamed: Vec<Renamed>,
}

/// How many `include_str!("schema/<prefix>...")` migrations `text` lists.
fn migrations(text: &str, prefix: &str) -> i64 {
    let needle = format!("include_str!(\"schema/{prefix}");
    i64::try_from(text.matches(&needle).count()).unwrap_or(i64::MAX)
}

/// The value of `pub const <name>: u32 = <n>;` in `text`.
fn const_u32(text: &str, name: &str, file: &str) -> Result<u32, String> {
    let head = format!("pub const {name}: u32 = ");
    text.lines()
        .find_map(|l| l.trim().strip_prefix(head.as_str()))
        .and_then(|rest| rest.strip_suffix(';'))
        .and_then(|n| n.trim().replace('_', "").parse().ok())
        .ok_or_else(|| format!("{file} has no `{head}<number>;` line"))
}

/// The entries of `pub const RENAMED: &[Renamed] = &[ ... ];` in `text`.
fn renamed(text: &str) -> Result<Vec<Renamed>, String> {
    let head = "pub const RENAMED: &[Renamed] = &[";
    let start = text
        .find(head)
        .ok_or_else(|| format!("{CONFIG_SOURCE} has no `{head}`"))?
        + head.len();
    let body = &text[start..];
    let end = body
        .find("];")
        .ok_or_else(|| format!("{CONFIG_SOURCE}: RENAMED is not closed"))?;
    let body = &body[..end];
    let field = |name: &str| -> Vec<String> {
        let key = format!("{name}: \"");
        body.match_indices(&key)
            .filter_map(|(i, _)| {
                let rest = &body[i + key.len()..];
                rest.find('"').map(|j| rest[..j].to_owned())
            })
            .collect()
    };
    let (old, new, since) = (field("old"), field("new"), field("since"));
    if old.len() != new.len() || old.len() != since.len() {
        return Err(format!(
            "{CONFIG_SOURCE}: each RENAMED entry needs old, new and since, written as `old: \"...\"`"
        ));
    }
    Ok(old
        .into_iter()
        .zip(new)
        .zip(since)
        .map(|((old, new), since)| Renamed { old, new, since })
        .collect())
}

/// The facts of a tree whose files `read` returns (by path from the workspace root).
pub fn facts(read: &dyn Fn(&str) -> Result<String, String>) -> Result<Facts, String> {
    let pack = read(PACK_SOURCE)?;
    let f = Facts {
        shard: migrations(&read(SHARD_SOURCE)?, "shard_v"),
        auth: migrations(&read(AUTH_SOURCE)?, "auth_v"),
        pack_format: const_u32(&pack, "FORMAT_VERSION", PACK_SOURCE)?,
        pack_schema: const_u32(&pack, "SCHEMA_VERSION", PACK_SOURCE)?,
        renamed: renamed(&read(CONFIG_SOURCE)?)?,
    };
    if f.shard == 0 || f.auth == 0 {
        return Err(format!(
            "no migrations found in {SHARD_SOURCE} or {AUTH_SOURCE} (each lists them as include_str!(\"schema/...\"))"
        ));
    }
    Ok(f)
}

/// A configuration key a release removes or newly requires.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfigEntry {
    pub key: String,
    pub change: String,
    pub note: String,
}

/// One `[[release]]` of `releases.toml`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub version: String,
    pub upgrades_from: String,
    pub config: Vec<ConfigEntry>,
    pub notes: String,
}

/// Reads `releases.toml`.
pub fn parse_entries(text: &str) -> Result<Vec<Entry>, String> {
    parse_entries_from(text, RELEASES_FILE)
}

/// Reads a product's `releases.toml`, `file` naming it in what is refused (Yalain's has the same
/// form).
pub fn parse_entries_from(text: &str, file: &str) -> Result<Vec<Entry>, String> {
    let table: toml::Table = toml::from_str(text).map_err(|e| format!("{file}: {e}"))?;
    let mut out: Vec<Entry> = Vec::new();
    let list = match table.get("release") {
        None => return Ok(out),
        Some(toml::Value::Array(a)) => a,
        Some(_) => return Err(format!("{file}: `release` must be [[release]] tables")),
    };
    for item in list {
        let t = item
            .as_table()
            .ok_or_else(|| format!("{file}: `release` must be [[release]] tables"))?;
        let s = |k: &str| t.get(k).and_then(toml::Value::as_str).map(str::to_owned);
        let version =
            s("version").ok_or_else(|| format!("{file}: a [[release]] has no version"))?;
        let at = |what: &str| format!("{file}, release {version}: {what}");
        for key in t.keys() {
            if !["version", "upgrades_from", "config", "notes"].contains(&key.as_str()) {
                return Err(at(&format!("unknown key `{key}`")));
            }
        }
        let core = parse_release_version(&version).map_err(|e| at(&e))?;
        if version.contains('-') {
            return Err(at(
                "a pre-release carries the declaration of its release: name the release",
            ));
        }
        let upgrades_from = s("upgrades_from").ok_or_else(|| at("no upgrades_from"))?;
        let from = parse_release_version(&upgrades_from).map_err(|e| at(&e))?;
        if upgrades_from.contains('-') || from > core {
            return Err(at(&format!(
                "upgrades_from {upgrades_from} must be a release no newer than {version}"
            )));
        }
        let mut config = Vec::new();
        if let Some(v) = t.get("config") {
            let arr = v.as_array().ok_or_else(|| at("config must be a list"))?;
            for c in arr {
                let ct = c
                    .as_table()
                    .ok_or_else(|| at("each config change is a table"))?;
                let g = |k: &str| ct.get(k).and_then(toml::Value::as_str).map(str::to_owned);
                let key = g("key").ok_or_else(|| at("a config change has no key"))?;
                let change = g("change").unwrap_or_default();
                if change != "removed" && change != "required" {
                    return Err(at(&format!(
                        "config change of {key}: change is \"removed\" or \"required\" (a rename is declared in RENAMED)"
                    )));
                }
                config.push(ConfigEntry {
                    key,
                    change,
                    note: g("note").unwrap_or_default(),
                });
            }
        }
        if out.iter().any(|e| e.version == version) {
            return Err(at("declared twice"));
        }
        out.push(Entry {
            version,
            upgrades_from,
            config,
            notes: s("notes").unwrap_or_default(),
        });
    }
    Ok(out)
}

pub(crate) fn core_text(v: [u64; 3]) -> String {
    format!("{}.{}.{}", v[0], v[1], v[2])
}

/// Whether version `v` counts toward a release `core` counted from `previous`: a version after
/// `previous`, up to `core`; for the first release (`previous` `None`), `core` itself.
fn counts_toward(v: [u64; 3], previous: Option<[u64; 3]>, core: [u64; 3]) -> bool {
    match previous {
        Some(p) => p < v && v <= core,
        None => v == core,
    }
}

/// The entries a release `core` counted from `previous` carries, oldest first: its own, and those
/// of the versions after `previous` that players never got.
pub(crate) fn folded(entries: &[Entry], previous: Option<[u64; 3]>, core: [u64; 3]) -> Vec<&Entry> {
    let mut out: Vec<([u64; 3], &Entry)> = entries
        .iter()
        .filter_map(|e| parse_release_version(&e.version).ok().map(|v| (v, e)))
        .filter(|(v, _)| counts_toward(*v, previous, core))
        .collect();
    out.sort_by_key(|(v, _)| *v);
    out.into_iter().map(|(_, e)| e).collect()
}

/// A configuration change as `release.json` lists it.
pub(crate) fn config_json(c: &ConfigEntry) -> Value {
    let mut v = json!({"key": c.key, "change": c.change});
    if !c.note.is_empty() {
        v["note"] = json!(c.note);
    }
    v
}

/// The notes of `folded`, oldest first, a paragraph each.
pub(crate) fn folded_notes(folded: &[&Entry]) -> String {
    folded
        .iter()
        .map(|e| e.notes.trim())
        .filter(|n| !n.is_empty())
        .collect::<Vec<_>>()
        .join("\n\n")
}

/// The newest of `published` older than `v`.
fn published_before(published: &[String], v: [u64; 3]) -> Option<[u64; 3]> {
    published
        .iter()
        .filter_map(|p| parse_release_version(p).ok())
        .filter(|p| *p < v)
        .max()
}

/// What release `core` is, counted from `previous` (`None`: the first).
pub(crate) fn kind_of(previous: Option<[u64; 3]>, core: [u64; 3]) -> &'static str {
    match previous {
        None => "initial",
        Some(pc) if pc[0] != core[0] => "major",
        Some(pc) if pc[1] != core[1] => "minor",
        Some(_) => "patch",
    }
}

/// The oldest version that can upgrade straight to release `core` counted from `previous` (`None`:
/// the first), as `entries` declare it, `published` the versions players got and `file` the
/// declarations' file. What is wrong with it goes to `problems`, and so does an entry the release
/// carries ([`folded`]) of a patch of the previous release.
pub(crate) fn upgrades_from(
    core: [u64; 3],
    previous: Option<[u64; 3]>,
    entries: &[Entry],
    published: &[String],
    file: &str,
    problems: &mut Vec<String>,
) -> String {
    let core_s = core_text(core);
    let kind = kind_of(previous, core);
    let missing = |since: &str| {
        format!(
            "{file} has no [[release]] for {core_s}{since}: a {kind} release declares the oldest version that can upgrade straight to it (and any configuration keys it removes or requires)"
        )
    };
    // A patch of the previous release declares nothing, whether it was published or not.
    let (patches, folded): (Vec<&Entry>, Vec<&Entry>) =
        folded(entries, previous, core).into_iter().partition(|e| {
            previous.is_some_and(|pc| {
                parse_release_version(&e.version).is_ok_and(|v| v[..2] == pc[..2])
            })
        });
    for e in patches {
        problems.push(if e.version == core_s {
            format!(
                "{core_s} is a patch release, which declares nothing: remove its entry from {file}"
            )
        } else {
            format!(
                "{} is a patch of the previous release {}, which declares nothing: remove its entry from {file}",
                e.version,
                core_text(previous.unwrap_or_default())
            )
        });
    }
    match (kind, previous) {
        ("patch", Some(pc)) => {
            // Inherited: whatever could upgrade straight to the previous release still can.
            let Some((v, e)) = entries
                .iter()
                .filter_map(|e| parse_release_version(&e.version).ok().map(|v| (v, e)))
                .filter(|(v, _)| *v <= pc)
                .max_by_key(|(v, _)| *v)
            else {
                return core_text(pc);
            };
            // Unless the entry it inherits shut out the release players had before it.
            if let Some(before) = published_before(published, v) {
                if parse_release_version(&e.upgrades_from).is_ok_and(|f| f > before) {
                    let before = core_text(before);
                    problems.push(format!(
                        "{core_s} inherits upgrades_from {} from {}, newer than {before}, the last release published before {}, which could then never upgrade straight to {core_s}: declare upgrades_from = \"{before}\" or older for {} in {file}",
                        e.upgrades_from, e.version, e.version, e.version
                    ));
                }
            }
            e.upgrades_from.clone()
        }
        (_, None) => match folded.last() {
            None => {
                problems.push(missing(""));
                String::new()
            }
            Some(e) => {
                if e.upgrades_from != core_s {
                    problems.push(format!(
                        "{core_s} is the first release, so nothing earlier upgrades to it: upgrades_from = \"{core_s}\""
                    ));
                }
                e.upgrades_from.clone()
            }
        },
        (_, Some(previous)) => {
            let pc = core_text(previous);
            match folded.last() {
                None => {
                    problems.push(missing(&format!(
                        " or a version after the previous release {pc}"
                    )));
                    String::new()
                }
                Some(e) => {
                    if parse_release_version(&e.upgrades_from).is_ok_and(|f| f > previous) {
                        problems.push(if e.version == core_s {
                            format!(
                                "{core_s}'s upgrades_from {} is newer than the previous release {pc}, which could then not upgrade straight to it: declare upgrades_from = \"{pc}\" or older in {file}",
                                e.upgrades_from
                            )
                        } else {
                            format!(
                                "{core_s} carries upgrades_from {} from {} (never published), newer than the previous release {pc}, which could then not upgrade straight to {core_s}: declare upgrades_from = \"{pc}\" or older for {} in {file}",
                                e.upgrades_from, e.version, e.version
                            )
                        });
                    }
                    e.upgrades_from.clone()
                }
            }
        }
    }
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
    let mut pack_rebuild = false;
    if let Some((pc, pf)) = &prev {
        for (db, from, to) in [
            ("shard", pf.shard, current.shard),
            ("authentication", pf.auth, current.auth),
        ] {
            if to < from {
                problems.push(format!(
                    "the {db} schema went back from {from} (in {}) to {to}: a released migration is never removed",
                    core_text(*pc)
                ));
            } else if to > from {
                migrations.push(json!({"database": db, "from": from, "to": to}));
            }
        }
        pack_rebuild =
            (pf.pack_format, pf.pack_schema) != (current.pack_format, current.pack_schema);
    }
    let mut config: Vec<Value> = current
        .renamed
        .iter()
        .filter(|r| {
            parse_release_version(&r.since)
                .is_ok_and(|since| counts_toward(since, previous_core, core))
        })
        .map(|r| json!({"key": r.old, "change": "renamed", "to": r.new}))
        .collect();
    let renames = config.len();
    config.extend(folded.iter().flat_map(|e| e.config.iter()).map(config_json));

    if kind == "patch" {
        if !migrations.is_empty() {
            problems.push(format!(
                "{core_s} is a patch release, but its databases migrate: {}",
                migrations
                    .iter()
                    .map(|m| format!(
                        "{} {} -> {}",
                        m["database"].as_str().unwrap_or(""),
                        m["from"],
                        m["to"]
                    ))
                    .collect::<Vec<_>>()
                    .join(", ")
            ));
        }
        if pack_rebuild {
            problems.push(format!(
                "{core_s} is a patch release, but world.pack changes (format/schema {}/{} -> {}/{})",
                prev.as_ref().map_or(0, |p| p.1.pack_format),
                prev.as_ref().map_or(0, |p| p.1.pack_schema),
                current.pack_format,
                current.pack_schema
            ));
        }
        if renames > 0 {
            problems.push(format!(
                "{core_s} is a patch release, but it renames configuration keys (RENAMED since {core_s})"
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
        "databases": {"shard": current.shard, "auth": current.auth},
        "world_pack": {"format": current.pack_format, "schema": current.pack_schema},
        "migrations": migrations,
        "world_pack_rebuild": pack_rebuild,
        "config": config,
        "notes": folded_notes(&folded),
    }))
}

/// The newest release tag among `tags` (not a pre-release) older than `version`'s core.
#[cfg(test)]
pub fn previous_tag(tags: &[String], version: &str) -> Result<Option<String>, String> {
    previous_tag_of(TAG_PREFIX, tags, version)
}

/// The version of the newest release tag among `tags` beginning with `prefix` (not a pre-release)
/// older than `version`'s core: the previous release when GitHub's list can't be read.
pub fn previous_tag_of(
    prefix: &str,
    tags: &[String],
    version: &str,
) -> Result<Option<String>, String> {
    let core = parse_release_version(version)?;
    Ok(tags
        .iter()
        .filter_map(|t| {
            let v = t.strip_prefix(prefix)?;
            if v.contains('-') {
                return None;
            }
            let c = parse_release_version(v).ok()?;
            (c < core).then(|| (c, v.to_owned()))
        })
        .max_by_key(|(c, _)| *c)
        .map(|(_, v)| v))
}

/// The release a tree at version `tree` ships as next, as far as `entries` say: `tree` itself, or,
/// once a change that needs a minor release (a newer world database or world pack, a migration)
/// has declared the release that takes it before the release bumps the tree's version, that
/// declared release: the one after `tree` whose `upgrades_from` is `tree`. Either product's
/// entries.
#[cfg(test)]
pub fn shipping_as(tree: &str, entries: &[Entry]) -> Result<String, String> {
    let core = parse_release_version(tree)?;
    Ok(entries
        .iter()
        .filter(|e| e.upgrades_from == core_text(core))
        .filter_map(|e| parse_release_version(&e.version).ok().map(|v| (v, e)))
        .filter(|(v, _)| *v > core)
        .min_by_key(|(v, _)| *v)
        .map_or_else(|| tree.to_owned(), |(_, e)| e.version.clone()))
}

/// Where a release's upgrade declaration counts from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Counting {
    /// The previous release: the last one published before it (`None`: none was).
    pub previous: Option<String>,
    /// The versions players got, oldest first: the published final releases.
    pub published: Vec<String>,
    /// Why it counts from the newest release tag instead, when it does.
    pub note: Option<String>,
}

/// Where release `version` of the product whose tags begin with `prefix` counts from, `tags` its
/// tags here and `releases` GitHub's list: the newest published final release older than it. When
/// that list can't be read, or names no release of the product older than it while one is tagged
/// here (not the product's repository), the newest release tag older than it, every release tag
/// taken as published, with a note saying so.
///
/// # Errors
/// When `version` is not a release version.
pub fn counting(
    prefix: &str,
    tags: &[String],
    version: &str,
    releases: &mut dyn Releases,
) -> Result<Counting, String> {
    let tagged = previous_tag_of(prefix, tags, version)?;
    let by_tags = |why: String| {
        let mut published: Vec<String> = tags
            .iter()
            .filter_map(|t| published::version_of(t, prefix))
            .filter(|v| !is_prerelease(v))
            .map(str::to_owned)
            .collect();
        published.sort_by_key(|v| parse_release_version(v).unwrap_or_default());
        published.dedup();
        let from = tagged.as_ref().map_or_else(
            || "nothing, as no release is tagged here before it".to_owned(),
            |p| format!("{prefix}{p}, the newest release tagged here"),
        );
        Counting {
            previous: tagged.clone(),
            published,
            note: Some(format!(
                "{why}\nThe upgrade declaration of {prefix}{version} counts from {from}, as though every tagged release had been published."
            )),
        }
    };
    let list = match releases.list() {
        Ok(list) => list,
        Err(e) => return Ok(by_tags(e)),
    };
    let previous = published::last_published(&list, prefix, Some(version));
    if previous.is_none() {
        if let Some(t) = &tagged {
            return Ok(by_tags(format!(
                "GitHub lists no published {prefix} release older than {version}, but {prefix}{t} is tagged here: is it the right repository?"
            )));
        }
    }
    let mut published: Vec<String> = list
        .iter()
        .filter(|r| r.published_final())
        .filter_map(|r| published::version_of(&r.tag, prefix))
        .filter(|v| !is_prerelease(v))
        .map(str::to_owned)
        .collect();
    published.sort_by_key(|v| parse_release_version(v).unwrap_or_default());
    published.dedup();
    Ok(Counting {
        previous,
        published,
        note: None,
    })
}

/// The tags here that begin with `prefix`.
pub(crate) fn tags_of(ws: &Path, prefix: &str) -> Result<Vec<String>, String> {
    Ok(super::git(ws, &["tag", "--list", &format!("{prefix}*")])?
        .lines()
        .map(|l| l.trim().to_owned())
        .filter(|l| !l.is_empty())
        .collect())
}

/// The declaration of `version` for the tree at `ws`, as the module documentation describes,
/// `releases` saying which releases were published.
pub fn for_release(ws: &Path, version: &str, releases: &mut dyn Releases) -> Result<Value, String> {
    let tags = tags_of(ws, TAG_PREFIX)?;
    let counting = counting(TAG_PREFIX, &tags, version, releases)?;
    if let Some(note) = &counting.note {
        eprintln!("note: {note}");
    }
    let read_tree =
        |p: &str| std::fs::read_to_string(ws.join(p)).map_err(|e| format!("reading {p}: {e}"));
    let current = facts(&read_tree)?;
    let entries = parse_entries(&read_tree(RELEASES_FILE)?)?;
    let previous = match &counting.previous {
        Some(p) => {
            let tag = format!("{TAG_PREFIX}{p}");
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
            "the upgrade declaration of {version} is refused:\n  {}",
            problems.join("\n  ")
        )
    })
}
