//! `yalain world`: the world database's commands, and the compile `--world-db` runs at start.
//!
//! ```text
//! yalain world check <folder> [--dats <install>]
//!   reads a database and checks it without an install: the schema, keys, references, the
//!   merge of its packs and every row's provenance; with an install, also the rows that name its
//!   data, and that every step's quest has a definition
//!
//! yalain world release <folder> --tag vX.Y.Z [--since vA.B.C] [--out <folder>] [--package-only]
//!   checks it and writes its release archive, yalain-world-<tag>.zip, the archive's SHA-256
//!   beside it (<archive>.sha256) and, from the folder's CHANGES.md, the release notes
//!   (yalain-world-<tag>.notes.md): the tag's section, or with --since every section after that
//!   release; the same files always make the same bytes. With --package-only it checks only that
//!   the files read (the world file, the lockfile, the pack headers, every pack file as TOML of
//!   rows, each row's provenance), not what the rows say, so a database with rows this build does
//!   not know is packaged as a build that knows them would package it
//!
//! yalain world fetch [--version vX.Y.Z [--sha256 HEX]] [--from <address>] [--dir <folder>]
//!   downloads a release (by default the one this build pins), checks its SHA-256 and unpacks
//!   it into the per-user cache (or --dir), one folder per tag; the address is a URL, a
//!   file:// URL, a file or a folder holding the archive, with {tag} for the tag (default: the
//!   YALAIN_WORLD_URL variable, else the database's release downloads); a release other than the
//!   pin whose manifest, published beside its archive, says it needs a newer Yalain is refused,
//!   and the manifest is kept beside its folder
//!
//! yalain world lacks <folder> --dats <install>
//!   lists what the world shows its players that the install lacks, one line each: the text,
//!   picture, music, voice or room, and the row that names it; a host's players see those blank
//!   or missing, as the host serves only its own install's records
//!
//! yalain world compile --dats <install> [--world-db <folder> | pinned] [--world-base <folder>]
//!                      [--overlay <folder>] --out <folder>
//!   compiles a database against the install into the tables the server reads, written as text
//!   for reading and comparing: content.tsv, spawns.tsv, loot.tsv, stores.tsv, quests.tsv,
//!   talk.tsv; and builds the world's overlay from its rows (its clearings and shops) against the
//!   install, into its `overlay` folder (or --overlay), the next revision of what is there
//! ```
//!
//! A world's overlay is made of the install's own records: one copied or exported with its world
//! is served as it is over the same files, and compiled again over other ones.
//!
//! A world that names a base database (`[base]`, as a world builder's worlds do) is compiled over
//! it: the release its `version` names (else the one this build pins) from the per-user cache, or
//! the folder `--world-base` gives. Its packs replace and remove the base's rows by key.

use std::io::Read as _;
use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::data;
use auberean_dat::overlay::{WorldOverlay, WORLD_FOLDER};
use dereth_world_release::{Manifest, Pack, Server, MANIFEST};
use yalain_content::effect_rules::EffectRules;
use yalain_world_db::compile::{compile, Tables};
use yalain_world_db::install::DatInstall;
use yalain_world_db::release::{self, PINNED_TAG, PINNED_ZIP_SHA256};
use yalain_world_db::{check, lacks, layer, merge, report, rows, Files, Problem};

/// Run `yalain world <command> ...`.
///
/// # Errors
/// What went wrong, for a person to act on.
pub fn main(args: &[String]) -> Result<(), String> {
    let (cmd, rest) = args
        .split_first()
        .ok_or("world takes check, lacks, release, fetch or compile")?;
    match cmd.as_str() {
        "check" => check_cmd(rest),
        "lacks" => lacks_cmd(rest),
        "release" => release_cmd(rest),
        "fetch" => fetch_cmd(rest),
        "compile" => compile_cmd(rest),
        other => Err(format!(
            "world {other}: not a command (check, lacks, release, fetch, compile)"
        )),
    }
}

/// A database's text files, read from its folder: the world file, the lockfile, the licence and
/// readme, and every TOML file of its packs (hidden folders, such as a repository's, left out).
///
/// # Errors
/// The folder or a file does not read, or a file is not UTF-8.
pub fn load(dir: &Path) -> Result<Files, String> {
    let mut out = Files::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        let rd = std::fs::read_dir(&d).map_err(|e| format!("{}: {e}", d.display()))?;
        for e in rd.flatten() {
            let p = e.path();
            let name = e.file_name().to_string_lossy().to_string();
            if name.starts_with('.') {
                continue;
            }
            if p.is_dir() {
                stack.push(p);
                continue;
            }
            let rel = p
                .strip_prefix(dir)
                .map_err(|e| e.to_string())?
                .to_string_lossy()
                .replace('\\', "/");
            let wanted = rel.ends_with(".toml")
                || matches!(rel.as_str(), "world.lock" | "LICENSE" | "README.md");
            if wanted {
                let text =
                    std::fs::read_to_string(&p).map_err(|e| format!("{}: {e}", p.display()))?;
                out.insert(rel, text);
            }
        }
    }
    Ok(out)
}

/// The database folder an argument names: a folder, or `pinned` for this build's release in the
/// cache.
///
/// # Errors
/// `pinned` with no cache folder, or the pinned release not fetched yet.
pub fn database_dir(arg: &str) -> Result<PathBuf, String> {
    if arg != "pinned" {
        return Ok(PathBuf::from(arg));
    }
    let dir = cache_dir()?.join(PINNED_TAG);
    if dir.join("world.toml").is_file() {
        Ok(dir)
    } else {
        Err(format!(
            "the world database {PINNED_TAG} is not in {}: run `yalain world fetch` to download it, or give --world-db <folder> to serve a checkout",
            dir.display()
        ))
    }
}

/// This build's version, which a release's minimum Yalain is held to.
const YALAIN: &str = env!("CARGO_PKG_VERSION");

/// A world database release named by tag (`[server] world_database`), held to its archive's
/// SHA-256 (`world_database_sha256`). It is fetched into the per-user cache as the pin is, and it
/// is not a world of the host's own.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Named {
    pub tag: String,
    /// Lowercase hex.
    pub sha256: String,
}

impl Named {
    /// The release `--world-release` and `--world-release-sha256` name; none for no tag, or
    /// `pinned`. The pin's SHA-256 is known; any other release's must be given.
    ///
    /// # Errors
    /// A tag that is no release's, a SHA-256 that isn't one, a release with none, or a SHA-256
    /// with no release.
    pub fn from_options(
        tag: Option<String>,
        sha256: Option<String>,
    ) -> Result<Option<Self>, String> {
        let Some(given) = tag.filter(|t| !t.is_empty() && t != "pinned") else {
            return match sha256 {
                Some(_) => Err("--world-release-sha256 (world_database_sha256) goes with --world-release (world_database), the release it is the SHA-256 of".into()),
                None => Ok(None),
            };
        };
        let tag = release::parse_tag(&given).ok_or_else(|| {
            format!("--world-release wants a release such as v0.46.0, got {given:?}")
        })?;
        let sha256 = match sha256 {
            Some(s) => {
                let s = s.trim().to_ascii_lowercase();
                if s.len() != 64 || !s.bytes().all(|b| b.is_ascii_hexdigit()) {
                    return Err(format!(
                        "--world-release-sha256 wants the archive's SHA-256, 64 hex digits, got {s:?}"
                    ));
                }
                s
            }
            None => known_sha256(&tag).ok_or_else(|| {
                format!("--world-release {tag} needs --world-release-sha256 (world_database_sha256), its archive's SHA-256")
            })?,
        };
        Ok(Some(Self { tag, sha256 }))
    }

    /// Its folder in the per-user cache, fetched or not.
    ///
    /// # Errors
    /// No cache folder.
    pub fn folder(&self) -> Result<PathBuf, String> {
        Ok(cache_dir()?.join(&self.tag))
    }
}

/// The name a release's manifest is kept under in the cache, beside the release's folder.
fn manifest_name(tag: &str) -> String {
    format!("{tag}.{MANIFEST}")
}

/// Where release `tag`'s manifest is read from: beside its archive.
fn manifest_source(template: &str, tag: &str) -> String {
    let archive = source(template, tag);
    match archive.rfind(['/', '\\']) {
        Some(i) => format!("{}{MANIFEST}", &archive[..=i]),
        None => MANIFEST.to_owned(),
    }
}

/// The pack a release's manifest (`text`) names for the archive with SHA-256 `sha`; none when it
/// doesn't read or names another archive.
fn archive_pack(text: &str, sha: &str) -> Option<Pack> {
    Manifest::parse(text)
        .ok()?
        .layers
        .into_iter()
        .filter_map(|l| l.pack)
        .find(|p| p.sha256.eq_ignore_ascii_case(sha))
}

/// Refuses release `tag`, the archive with SHA-256 `sha`, when its manifest (`text`) says it needs
/// a newer Yalain than this one. A release with no manifest, or one that names another archive,
/// is not checked.
fn serves(tag: &str, text: Option<&str>, sha: &str) -> Result<(), String> {
    let Some(pack) = text.and_then(|t| archive_pack(t, sha)) else {
        return Ok(());
    };
    match Server::Yalain(YALAIN).too_old_for(&pack) {
        Ok(None) => Ok(()),
        Ok(Some(needs)) => Err(format!(
            "This world needs Yalain {needs} or newer: the world database {tag} says so, and this is Yalain {YALAIN}."
        )),
        Err(why) => Err(format!("the world database {tag}'s manifest: {why}")),
    }
}

/// The plain refusal of a release whose rows this build doesn't read: it was checked when it was
/// released, so it needs a newer Yalain.
fn unknown_rows(tag: &str, problems: &[Problem]) -> String {
    format!(
        "The world database {tag} has rows this Yalain ({YALAIN}) doesn't know: this world needs a newer Yalain. ({} problems, the first: {})",
        problems.len(),
        report(&problems[..1]).trim()
    )
}

/// What a server says when the world database it was to serve doesn't compile (`why`): for a
/// release named by tag whose rows this build doesn't read, that it needs a newer Yalain; anything
/// else as it is.
#[must_use]
pub fn refusal(named: Option<&Named>, world_db: &str, why: String) -> String {
    let Some(named) = named else {
        return why;
    };
    let problems = load(Path::new(world_db))
        .map(|files| check::check(&files))
        .unwrap_or_default();
    if problems.is_empty() {
        why
    } else {
        unknown_rows(&named.tag, &problems)
    }
}

/// The overlay of the world a `--world-db` argument names: the folder `given` (`--dat-overlay`), else
/// `<folder>/overlay`, made for it by `athenaeum build`. A release of the database has none of its
/// own, and neither has a world that changes no record.
///
/// # Errors
/// The folder holds what isn't an overlay, or the overlay of another world.
pub fn overlay_of(world_db: &str, given: Option<&Path>) -> Result<Option<WorldOverlay>, String> {
    let dir = Path::new(world_db);
    let folder = || {
        given
            .map_or_else(|| dir.join(WORLD_FOLDER), Path::to_path_buf)
            .display()
            .to_string()
    };
    let overlay = match given {
        Some(g) => WorldOverlay::open(g).map(Some),
        None if world_db == "pinned" => return Ok(None),
        None => WorldOverlay::of_world(dir),
    }
    .map_err(|e| format!("{}: {e}", folder()))?;
    let Some(overlay) = overlay else {
        return Ok(None);
    };
    if world_db == "pinned" {
        return Ok(Some(overlay));
    }
    if let Some(db) = rows::read_partly(&load(dir)?).0 {
        if db.world.key != overlay.world() {
            return Err(format!(
                "{}: this overlay is world {}'s, and this is world {}: build it again",
                folder(),
                overlay.world(),
                db.world.key
            ));
        }
    }
    Ok(Some(overlay))
}

/// What a world's clearings and shops come to with no overlay: what the land grows stays, a shop
/// window keeps its store's name, and the person who wrote them should know why.
#[must_use]
pub fn clearing_warning(merged: &merge::Merged, has_overlay: bool) -> Option<String> {
    let count = |f: fn(&rows::Row) -> bool| merged.rows.iter().filter(|l| f(&l.row)).count();
    let clearings = count(|r| matches!(r, rows::Row::Clearing(_)));
    let shops = count(|r| matches!(r, rows::Row::Store(_)));
    (clearings + shops > 0 && !has_overlay).then(|| {
        format!(
            "{clearings} clearings, {shops} shops and no overlay: `yalain world compile` makes the world's overlay"
        )
    })
}

/// Does a world served from this argument use the release this build pins? `pinned` does; a folder
/// does when it lies over a base with no version of its own and no `--world-base` in its place. One
/// that does not read counts as using it: the server will refuse it anyway.
#[must_use]
pub fn uses_the_pin(world_db: &str, world_base: Option<&Path>) -> bool {
    if world_db == "pinned" {
        return true;
    }
    if world_base.is_some() {
        return false;
    }
    let Ok(files) = load(Path::new(world_db)) else {
        return true;
    };
    let Some(db) = rows::read_partly(&files).0 else {
        return true;
    };
    db.world.base.is_some_and(|b| b.version.is_none())
}

/// Is a world served from these arguments a world of the host's own, whose world database the
/// updater fetches nothing for? A folder that does not use the pin is; a release named by tag
/// (`named`) is fetched as the pin is, and is not, though its folder holds no base.
#[must_use]
pub fn is_own_world(world_db: &str, world_base: Option<&Path>, named: Option<&Named>) -> bool {
    named.is_none() && !uses_the_pin(world_db, world_base)
}

/// The world database a server serves, as `/status` names it: its key and era from its world file,
/// the release it is (a release's folder holds its tag), the database and release it lies over, and
/// the world whose overlay the install is read through.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Served {
    pub key: String,
    pub era: String,
    /// `None` for a folder that is no release, such as a checkout.
    pub release: Option<String>,
    pub base: Option<ServedBase>,
    pub overlay: Option<String>,
}

/// The base a served world lies over: the database it names and the release its folder is.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ServedBase {
    pub key: String,
    pub release: Option<String>,
}

/// The world a server started with these arguments serves, read from its world file alone; what
/// doesn't read is left empty.
#[must_use]
pub fn served(world_db: &str, world_base: Option<&Path>, dat_overlay: Option<&Path>) -> Served {
    let Ok(dir) = database_dir(world_db) else {
        return Served::default();
    };
    let head: toml::Table = std::fs::read_to_string(dir.join("world.toml"))
        .ok()
        .and_then(|t| t.parse().ok())
        .unwrap_or_default();
    let text = |t: &toml::Table, k: &str| t.get(k).and_then(toml::Value::as_str).map(str::to_owned);
    let base = head
        .get("base")
        .and_then(toml::Value::as_table)
        .map(|b| ServedBase {
            key: text(b, "db").unwrap_or_default(),
            release: world_base
                .map(Path::to_path_buf)
                .or_else(|| release_dir(text(b, "version").as_deref().unwrap_or(PINNED_TAG)).ok())
                .and_then(|d| release_tag(&d)),
        });
    let overlay = match dat_overlay {
        Some(g) => WorldOverlay::open(g).ok(),
        None if world_db == "pinned" => None,
        None => WorldOverlay::of_world(&dir).ok().flatten(),
    };
    Served {
        key: text(&head, "key").unwrap_or_default(),
        era: text(&head, "era").unwrap_or_default(),
        release: release_tag(&dir),
        base,
        overlay: overlay.map(|o| o.world().to_owned()),
    }
}

/// The tag of the release a folder holds, from the manifest its archive carried; `None` for a
/// folder that holds none.
fn release_tag(dir: &Path) -> Option<String> {
    let text = std::fs::read_to_string(dir.join("manifest.json")).ok()?;
    let manifest: serde_json::Value = serde_json::from_str(&text).ok()?;
    manifest["tag"].as_str().map(str::to_owned)
}

/// A release's folder in the cache.
///
/// # Errors
/// No cache folder, or the release not fetched yet.
pub fn release_dir(tag: &str) -> Result<PathBuf, String> {
    if release::parse_tag(tag).as_deref() != Some(tag) {
        return Err(format!("{tag} is not a release of the world database"));
    }
    let dir = cache_dir()?.join(tag);
    if dir.join("world.toml").is_file() {
        Ok(dir)
    } else {
        Err(format!(
            "the world database {tag} is not in {}: run `yalain world fetch{}` to download it, or give --world-base <folder>",
            dir.display(),
            if tag == PINNED_TAG {
                String::new()
            } else {
                format!(" --version {tag}")
            }
        ))
    }
}

fn cache_dir() -> Result<PathBuf, String> {
    release::cache_dir_for(release::Host::current(), |n| std::env::var_os(n)).ok_or_else(|| {
        "no per-user cache folder: set LOCALAPPDATA (Windows) or HOME, or pass --dir".to_string()
    })
}

fn check_cmd(args: &[String]) -> Result<(), String> {
    let (dir, dats) = match args {
        [dir] => (dir, None),
        [dir, flag, dats] if flag == "--dats" => (dir, Some(PathBuf::from(dats))),
        _ => {
            return Err(
                "world check takes the database's folder [--dats <install>] (with an install, the rows that name its data are held to it too, and every step's quest to a definition)"
                    .into(),
            )
        }
    };
    let files = load(Path::new(dir))?;
    let mut problems = check::check(&files);
    if problems.is_empty() {
        if let Some(dats) = dats {
            let db = rows::read(&files).map_err(|p| report(&p))?;
            let portal = data::Portal::open(&dats, None)?;
            problems.extend(install_problems(&portal, &db)?);
            let merged = merge::merge(&db).map_err(|p| report(&p))?;
            problems.extend(check::unrun_steps(&merged, &dat_install(&portal)?));
        }
    }
    if !problems.is_empty() {
        return Err(format!(
            "{}\n{} problems",
            report(&problems),
            problems.len()
        ));
    }
    let db = rows::read(&files).map_err(|p| report(&p))?;
    if let Ok(merged) = yalain_world_db::merge::merge(&db) {
        for w in yalain_world_db::compile::treasure_warnings(&merged) {
            println!("warning: {w}");
        }
    }
    let rows: usize = db.packs.iter().map(|p| p.rows.len()).sum();
    println!(
        "{}: {} packs, {rows} rows, {} files: no problems",
        db.world.key,
        db.packs.len(),
        files.len()
    );
    Ok(())
}

fn lacks_cmd(args: &[String]) -> Result<(), String> {
    let [dir, flag, dats] = args else {
        return Err("world lacks takes the database's folder --dats <install>".into());
    };
    if flag != "--dats" {
        return Err("world lacks takes the database's folder --dats <install>".into());
    }
    let dir = Path::new(dir);
    let files = load(dir)?;
    let db = rows::read(&files).map_err(|p| report(&p))?;
    if db.world.base.is_some() {
        return Err(format!(
            "{}: world lacks reads a database of its own, not one over a base",
            dir.display()
        ));
    }
    let (problems, merged) = check::check_read(&db);
    let Some(merged) = merged.filter(|_| problems.is_empty()) else {
        return Err(format!(
            "{}\n{} problems",
            report(&problems),
            problems.len()
        ));
    };
    let portal = data::Portal::open(Path::new(dats), None)?;
    let tables = compile_merged(&portal, &merged, dir)?;
    let held = Held {
        portal: &portal,
        install: dat_install(&portal)?,
    };
    let found = lacks::lacks(&merged, &files, &tables.quests.quests, &held);
    for l in &found {
        println!("{l}");
    }
    let needs: std::collections::BTreeSet<_> = found.iter().map(|l| l.need).collect();
    eprintln!(
        "{}: {} things players are shown that the install lacks, named {} times",
        db.world.key,
        needs.len(),
        found.len()
    );
    Ok(())
}

/// What an install holds, from its files.
struct Held<'a> {
    portal: &'a data::Portal,
    install: DatInstall<'a>,
}

impl lacks::Holds for Held<'_> {
    fn writes(&self, table: u32, string: u32) -> bool {
        self.install.writes(string, table).unwrap_or(false)
    }

    fn record(&self, id: u32) -> bool {
        let held = &self.portal;
        held.dat.entry(id).is_some()
    }

    fn cell(&self, id: u32) -> bool {
        self.portal.cell().is_some_and(|c| c.entry(id).is_some())
    }
}

/// What a database's rows say of the install that it does not bear out: an `[[effect_name]]` row
/// naming an effect the server already resolves to a saved state, an `[[event]]` naming a game
/// event the install does not have, a `[[points_bonus]]` naming an effect the install holds no
/// saved state of, a `[[popup]]` naming an effect the install holds no saved state of or one
/// whose effect has no description to show, an `[[effect_rule]]` naming an effect, a ward
/// keeping off an effect, an effect an immunity leaves or one it dispels, the install holds no saved
/// state of, or a skill to train the install has not, a `[[treasure_look]]` naming a
/// table the install has not, a `[[treasure_potion]]`, a `[[treasure_family]]` or an
/// `[[item_use]]` naming an effect the install has not, a `[[concealing]]` or a `[[creature]]`'s
/// mark naming an effect the install has not, a `[[creature_effect]]` or a `[[step]]`'s
/// `given_effects` naming an effect the install has not, and an `[[interaction]]`'s `effects_on` or
/// `effects_here` naming an effect the install has not.
///
/// # Errors
/// The install's library does not read.
pub fn install_problems(p: &data::Portal, db: &rows::Database) -> Result<Vec<Problem>, String> {
    let mut out = Vec::new();
    let mut game_events = None;
    let mut skills = None;
    for l in db.rows() {
        if let rows::Row::Popup(r) = &l.row {
            let why = if !data::saved_states(p)?.iter().any(|s| s.id == r.effect) {
                Some("the install holds no such effect")
            } else if !data::effect_table(p, &[r.effect], &EffectRules::default())?
                .descriptions
                .contains_key(&r.effect)
            {
                Some("the effect has no description to show")
            } else {
                None
            };
            if let Some(why) = why {
                out.push(Problem::new(
                    &l.file,
                    l.line,
                    format!("[[popup]] {} effect {:#010x}: {why}", r.on.word(), r.effect),
                ));
            }
        }
        // A rule naming its effect by name has no state to check: the compile checks what it
        // places.
        let rule = match &l.row {
            rows::Row::EffectRule(r) => r.effect.state().map(|e| (r, e)),
            _ => None,
        };
        if let Some((r, rule)) = rule {
            let warded = r.ward.iter().flat_map(|w| w.effects.iter().copied());
            let named: Vec<(&str, u32)> = std::iter::once(("effect", rule))
                .chain(warded.map(|e| ("ward effect", e)))
                .chain(r.then.map(|e| ("then", e)))
                .chain(r.dispels.iter().map(|e| ("dispels", *e)))
                .collect();
            let states: Vec<u32> = named.iter().map(|(_, e)| *e).collect();
            let read = data::effect_table(p, &states, &EffectRules::default())?;
            for &(what, effect) in &named {
                if !read.effects.contains_key(&effect) {
                    out.push(Problem::new(
                        &l.file,
                        l.line,
                        format!(
                            "[[effect_rule]] {:#010x}: {what} {effect:#010x}: the install holds no such effect",
                            rule
                        ),
                    ));
                }
            }
            if let Some(skill) = r.skill {
                if skills.is_none() {
                    skills = Some(data::skill_table(p)?);
                }
                if skills
                    .as_ref()
                    .is_some_and(|t| !t.skills.contains_key(&skill))
                {
                    out.push(Problem::new(
                        &l.file,
                        l.line,
                        format!(
                            "[[effect_rule]] {:#010x}: skill {skill}: the install has no such skill",
                            rule
                        ),
                    ));
                }
            }
        }
        if let rows::Row::TreasureLook(r) = &l.row {
            if p.dat.read(r.look.table).is_err() {
                out.push(Problem::new(
                    &l.file,
                    l.line,
                    format!(
                        "[[treasure_look]] {:#010x}: table {:#010x}: the install holds no such table",
                        r.look.template, r.look.table
                    ),
                ));
            }
        }
        if let rows::Row::TreasureFamily(r) = &l.row {
            let named: Vec<u32> = r
                .family
                .tiers
                .iter()
                .flat_map(|t| [t.state, t.puts_on])
                .filter(|s| *s != 0)
                .collect();
            let read = data::effect_table(p, &named, &EffectRules::default())?;
            for state in named.iter().filter(|s| !read.effects.contains_key(s)) {
                out.push(Problem::new(
                    &l.file,
                    l.line,
                    format!(
                        "[[treasure_family]] {} {}: state {state:#010x}: the install holds no such effect",
                        r.sort.name(),
                        r.order
                    ),
                ));
            }
        }
        if let rows::Row::TreasurePotion(r) = &l.row {
            let read = data::effect_table(p, &r.states, &EffectRules::default())?;
            for state in r.states.iter().filter(|s| !read.effects.contains_key(s)) {
                out.push(Problem::new(
                    &l.file,
                    l.line,
                    format!(
                        "[[treasure_potion]] {}: state {state:#010x}: the install holds no such effect",
                        r.kind
                    ),
                ));
            }
        }
        if let rows::Row::ItemUse(r) = &l.row {
            let states: Vec<u32> = r.effects.iter().map(|(s, _)| *s).collect();
            let read = data::effect_table(
                p,
                &states,
                &yalain_world::effect_defs::EffectRules::default(),
            )?;
            for state in states.iter().filter(|s| !read.effects.contains_key(s)) {
                out.push(Problem::new(
                    &l.file,
                    l.line,
                    format!(
                        "[[item_use]] {:#010x}: effect {state:#010x}: the install holds no such effect",
                        r.template
                    ),
                ));
            }
        }
        if let rows::Row::Concealing(r) = &l.row {
            let read = data::effect_table(p, &[r.effect], &Default::default())?;
            if !read.effects.contains_key(&r.effect) {
                out.push(Problem::new(
                    &l.file,
                    l.line,
                    format!(
                        "[[concealing]] effect {:#010x}: the install holds no such effect",
                        r.effect
                    ),
                ));
            }
        }
        if let rows::Row::Interaction(r) = &l.row {
            let named: Vec<(&str, u32)> = r
                .effects_on
                .iter()
                .flat_map(|(_, e)| e.iter().map(|e| ("effects_on", *e)))
                .chain(r.effects_here.iter().map(|e| ("effects_here", *e)))
                .collect();
            if !named.is_empty() {
                let states: Vec<u32> = named.iter().map(|(_, e)| *e).collect();
                let read = data::effect_table(p, &states, &Default::default())?;
                for (field, e) in named.iter().filter(|(_, e)| !read.effects.contains_key(e)) {
                    out.push(Problem::new(
                        &l.file,
                        l.line,
                        format!(
                            "[[interaction]] {}: {field} {e:#010x}: the install holds no such effect",
                            r.key
                        ),
                    ));
                }
            }
        }
        if let rows::Row::CreatureEffect(r) = &l.row {
            let read = data::effect_table(p, &[r.effect], &Default::default())?;
            if !read.effects.contains_key(&r.effect) {
                out.push(Problem::new(
                    &l.file,
                    l.line,
                    format!(
                        "[[creature_effect]] {}: effect {:#010x}: the install holds no such effect",
                        r.key, r.effect
                    ),
                ));
            }
        }
        if let rows::Row::Step(r) = &l.row {
            if !r.given_effects.is_empty() {
                let read = data::effect_table(p, &r.given_effects, &Default::default())?;
                for e in r
                    .given_effects
                    .iter()
                    .filter(|e| !read.effects.contains_key(e))
                {
                    out.push(Problem::new(
                        &l.file,
                        l.line,
                        format!(
                            "[[step]] {}: given_effects {e:#010x}: the install holds no such effect",
                            r.key
                        ),
                    ));
                }
            }
        }
        if let rows::Row::SafePassage(r) = &l.row {
            if let Some(effect) = r.effect {
                let read = data::effect_table(p, &[effect], &Default::default())?;
                if !read.effects.contains_key(&effect) {
                    out.push(Problem::new(
                        &l.file,
                        l.line,
                        format!(
                            "[[safe_passage]] {}: effect {effect:#010x}: the install holds no such effect",
                            r.key
                        ),
                    ));
                }
            }
        }
        if let rows::Row::Creature(r) = &l.row {
            if let Some(mark) = &r.marks {
                let read = data::effect_table(p, &[mark.effect], &Default::default())?;
                if !read.effects.contains_key(&mark.effect) {
                    out.push(Problem::new(
                        &l.file,
                        l.line,
                        format!(
                            "[[creature]] {:#010x}: marks {:#010x}: the install holds no such effect",
                            r.template, mark.effect
                        ),
                    ));
                }
            }
        }
        if let rows::Row::PointsBonus(r) = &l.row {
            if !data::saved_states(p)?.iter().any(|s| s.id == r.effect) {
                out.push(Problem::new(
                    &l.file,
                    l.line,
                    format!(
                        "[[points_bonus]] effect {:#010x}: the install holds no such effect",
                        r.effect
                    ),
                ));
            }
        }
        if let rows::Row::Event(r) = &l.row {
            if let Some(g) = r.game_event {
                if game_events.is_none() {
                    game_events = Some(data::game_events(p)?);
                }
                if !game_events.as_ref().is_some_and(|all| all.contains(&g)) {
                    out.push(Problem::new(
                        &l.file,
                        l.line,
                        format!(
                            "[[event]] {}: game_event {g:#010x} is not one of the install's game events",
                            r.key
                        ),
                    ));
                }
            }
        }
        if let rows::Row::EffectName(r) = &l.row {
            if let Some(state) = data::effect_of_name(p, &r.name)? {
                out.push(Problem::new(
                    &l.file,
                    l.line,
                    format!(
                        "[[effect_name]] {}: the server already resolves this name, to state {state:#010x}; a row names only effects it cannot resolve",
                        r.name
                    ),
                ));
            }
        }
    }
    Ok(out)
}

/// How `world release` is used.
const RELEASE_USAGE: &str =
    "world release takes <folder> --tag vX.Y.Z [--since vA.B.C] [--out <folder>] [--package-only]";

fn release_cmd(args: &[String]) -> Result<(), String> {
    let (mut dir, mut tag, mut since, mut out) = (None, None, None, PathBuf::from("."));
    let mut package_only = false;
    let mut it = args.iter();
    while let Some(a) = it.next() {
        let mut value = || {
            it.next()
                .cloned()
                .ok_or_else(|| format!("{a} needs a value"))
        };
        match a.as_str() {
            "--tag" => {
                let v = value()?;
                tag =
                    Some(release::parse_tag(&v).ok_or_else(|| {
                        format!("--tag wants a release such as v0.1.0, got {v:?}")
                    })?);
            }
            "--since" => {
                let v = value()?;
                since =
                    Some(release::parse_tag(&v).ok_or_else(|| {
                        format!("--since wants a release such as v0.1.0, got {v:?}")
                    })?);
            }
            "--out" => out = PathBuf::from(value()?),
            "--package-only" => package_only = true,
            other if dir.is_none() && !other.starts_with("--") => dir = Some(PathBuf::from(other)),
            other => return Err(format!("unknown argument {other}")),
        }
    }
    let (Some(dir), Some(tag)) = (dir, tag) else {
        return Err(RELEASE_USAGE.into());
    };
    let files = load(&dir)?;
    let not_released = |problems: Vec<Problem>| {
        format!(
            "{}\nnot released: {} problems",
            report(&problems),
            problems.len()
        )
    };
    // Packaging alone reads the files' layout, not their rows: a database whose rows a later
    // server reads is packaged by this one the same as that server would package it.
    let layout = if package_only {
        rows::read_layout(&files).map_err(not_released)?
    } else {
        let problems = check::check(&files);
        if !problems.is_empty() {
            return Err(not_released(problems));
        }
        rows::read(&files).map_err(|p| report(&p))?.layout()
    };
    let carried = release::release_files(&files, &layout);
    let zip = release::archive(&carried, &release::manifest(&tag, &layout));
    let sha = release::sha256_hex(&zip);
    // The notes come from the change log; a release without its section is not made.
    let changes = dir.join("CHANGES.md");
    let notes = match std::fs::read_to_string(&changes) {
        Ok(text) => Some(release::notes(&text, &tag, since.as_deref(), &sha)?),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound && since.is_none() => None,
        Err(e) => return Err(format!("{}: {e}", changes.display())),
    };
    std::fs::create_dir_all(&out).map_err(|e| format!("{}: {e}", out.display()))?;
    let path = out.join(release::zip_name(&tag));
    std::fs::write(&path, &zip).map_err(|e| format!("{}: {e}", path.display()))?;
    let side = out.join(format!("{}.sha256", release::zip_name(&tag)));
    std::fs::write(&side, format!("{sha}  {}\n", release::zip_name(&tag)))
        .map_err(|e| format!("{}: {e}", side.display()))?;
    println!(
        "{} ({} files, {} bytes)",
        path.display(),
        carried.len() + 1,
        zip.len()
    );
    println!("SHA-256 {sha}");
    if package_only {
        println!("packaged only: its rows were not checked (yalain world check checks them)");
    }
    match notes {
        Some(text) => {
            let p = out.join(release::notes_name(&tag));
            std::fs::write(&p, text).map_err(|e| format!("{}: {e}", p.display()))?;
            println!("{}", p.display());
        }
        None => println!("no CHANGES.md: no release notes written"),
    }
    Ok(())
}

/// Where a fetch reads the archive from.
fn source(template: &str, tag: &str) -> String {
    let s = release::source_url(template, tag);
    let p = Path::new(&s);
    if !s.contains("://") && p.is_dir() {
        return p.join(release::zip_name(tag)).to_string_lossy().to_string();
    }
    s
}

fn read_source(src: &str) -> Result<Vec<u8>, String> {
    if src.starts_with("http://") || src.starts_with("https://") {
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .user_agent(concat!("yalain/", env!("CARGO_PKG_VERSION")))
            .timeout_global(Some(Duration::from_secs(600)))
            .build()
            .into();
        return agent
            .get(src)
            .call()
            .and_then(|mut r| r.body_mut().with_config().limit(1 << 30).read_to_vec())
            .map_err(|e| match e {
                ureq::Error::StatusCode(404) => {
                    format!("{src} was not found (HTTP 404): is there such a release?")
                }
                ureq::Error::StatusCode(c) => format!("{src} answered HTTP {c}"),
                other => format!("could not reach {src}: {other}"),
            });
    }
    let path = src.strip_prefix("file:///").map_or_else(
        || src.strip_prefix("file://").unwrap_or(src).to_string(),
        |p| {
            // file:///C:/x on Windows, file:///home/x elsewhere.
            if p.as_bytes().get(1) == Some(&b':') {
                p.to_string()
            } else {
                format!("/{p}")
            }
        },
    );
    std::fs::read(&path).map_err(|e| format!("{path}: {e}"))
}

/// An archive's files: one made by `world release` directly, any other zip through the zip
/// reader (a single top folder, as a repository's own archive has, is taken off).
fn unpack(zip: &[u8]) -> Result<Files, String> {
    if let Some(f) = release::read_stored(zip) {
        return Ok(f);
    }
    let mut a = zip::ZipArchive::new(std::io::Cursor::new(zip))
        .map_err(|e| format!("the download is not a zip: {e}"))?;
    let mut out = Files::new();
    for i in 0..a.len() {
        let mut e = a.by_index(i).map_err(|e| format!("zip entry {i}: {e}"))?;
        if !e.is_file() {
            continue;
        }
        let name = e.name().replace('\\', "/");
        let mut s = String::new();
        if e.read_to_string(&mut s).is_ok() {
            out.insert(name, s);
        }
    }
    if !out.contains_key("world.toml") {
        let tops: std::collections::BTreeSet<&str> = out
            .keys()
            .filter_map(|k| k.split_once('/').map(|(t, _)| t))
            .collect();
        if let [top] = tops.into_iter().collect::<Vec<_>>()[..] {
            let prefix = format!("{top}/");
            out = out
                .into_iter()
                .filter_map(|(k, v)| k.strip_prefix(&prefix).map(|r| (r.to_string(), v)))
                .collect();
        }
    }
    Ok(out)
}

fn fetch_cmd(args: &[String]) -> Result<(), String> {
    let (mut tag, mut sha, mut from, mut dir) = (None, None, None, None);
    let mut it = args.iter();
    while let Some(a) = it.next() {
        let mut value = || {
            it.next()
                .cloned()
                .ok_or_else(|| format!("{a} needs a value"))
        };
        match a.as_str() {
            "--version" => {
                let v = value()?;
                tag = Some(release::parse_tag(&v).ok_or_else(|| {
                    format!("--version wants a release such as 0.1.0, got {v:?}")
                })?);
            }
            "--sha256" => sha = Some(value()?.to_ascii_lowercase()),
            "--from" => from = Some(value()?),
            "--dir" => dir = Some(PathBuf::from(value()?)),
            other => return Err(format!("unknown argument {other}")),
        }
    }
    let tag = tag.unwrap_or_else(|| PINNED_TAG.to_string());
    let template = from.unwrap_or_else(usual_source);
    let dir = match dir {
        Some(d) => d,
        None => cache_dir()?,
    };
    fetch_release(&tag, sha, &template, &dir)
}

/// Where a release is read from unless told otherwise: the `YALAIN_WORLD_URL` variable, else the
/// database's release downloads.
fn usual_source() -> String {
    std::env::var("YALAIN_WORLD_URL")
        .ok()
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| release::DEFAULT_SOURCE.to_string())
}

/// The SHA-256 this build knows for the release `tag`: its pin's.
fn known_sha256(tag: &str) -> Option<String> {
    (tag == PINNED_TAG).then(|| PINNED_ZIP_SHA256.to_string())
}

/// Whether the folder `dest` holds a release: its world file, and when its SHA-256 is known, the
/// very files of the archive with that SHA-256. A release of any other version is taken on trust.
fn holds_release(dest: &Path, sha: Option<&str>) -> bool {
    dest.join("world.toml").is_file()
        && sha.is_none_or(|sha| {
            release::unpacked(dest)
                .and_then(|files| release::unpacked_sha256(&files))
                .is_some_and(|actual| actual == sha)
        })
}

/// Why a fetch cached nothing.
enum NotFetched {
    /// It could not be done: the source, the hash, the archive.
    Failed(String),
    /// It was done, and the release is not one this build serves.
    Refused(String),
}

impl From<String> for NotFetched {
    fn from(why: String) -> Self {
        Self::Failed(why)
    }
}

/// Put the release `tag` in `dir`, one folder per tag, unless it is there: read from `template`,
/// checked against `sha` (or the pin's, or the `.sha256` beside the archive), checked as a
/// database, and moved into place whole. Nothing already in `dir` changes when any of it fails.
fn fetch_release(tag: &str, sha: Option<String>, template: &str, dir: &Path) -> Result<(), String> {
    fetch_or_refuse(tag, sha, template, dir).map_err(|e| match e {
        NotFetched::Failed(why) | NotFetched::Refused(why) => why,
    })
}

/// [`fetch_release`], telling a release this build doesn't serve from a fetch that failed. A
/// release other than the pin is refused before its archive is read when the manifest beside it
/// names a newer Yalain, and plainly when its rows don't read here; the manifest is kept beside
/// its folder, for a later start to check again.
fn fetch_or_refuse(
    tag: &str,
    sha: Option<String>,
    template: &str,
    dir: &Path,
) -> Result<(), NotFetched> {
    let dest = dir.join(tag);
    let known = sha.or_else(|| known_sha256(tag));
    if holds_release(&dest, known.as_deref()) {
        println!("{tag} is already cached: {}", dest.display());
        return Ok(());
    }
    let src = source(template, tag);
    let expected = match &known {
        Some(s) => s.clone(),
        None => {
            let side = read_source(&format!("{src}.sha256")).map_err(|e| {
                format!("{e}\n  {tag} is not the pinned release: give its SHA-256 with --sha256")
            })?;
            String::from_utf8_lossy(&side)
                .split_whitespace()
                .next()
                .unwrap_or("")
                .to_ascii_lowercase()
        }
    };
    // The pin is the release this build is tested on: its manifest is not read.
    let manifest = (tag != PINNED_TAG)
        .then(|| read_source(&manifest_source(template, tag)).ok())
        .flatten()
        .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
        .filter(|text| archive_pack(text, &expected).is_some());
    serves(tag, manifest.as_deref(), &expected)
        .map_err(|why| NotFetched::Refused(format!("{why} Nothing was cached.")))?;
    println!("fetching {src}");
    let zip = read_source(&src)?;
    let actual = release::sha256_hex(&zip);
    if actual != expected {
        return Err(NotFetched::Failed(format!(
            "{} does not match: expected SHA-256 {expected}, got {actual}. Nothing was cached.",
            release::zip_name(tag)
        )));
    }
    println!("SHA-256 {actual} matches");
    let files = unpack(&zip)?;
    let problems = check::check(&files);
    if !problems.is_empty() {
        if tag != PINNED_TAG {
            return Err(NotFetched::Refused(format!(
                "{} Nothing was cached.",
                unknown_rows(tag, &problems)
            )));
        }
        return Err(NotFetched::Failed(format!(
            "{}\nthe release does not check; nothing was cached",
            report(&problems)
        )));
    }
    if let Some(bad) = files.keys().find(|k| !safe(k)) {
        return Err(NotFetched::Failed(format!(
            "the archive's entry {bad} leaves its folder; nothing was cached"
        )));
    }
    place(&files, tag, known.as_deref(), dir)?;
    if let Some(text) = manifest {
        let kept = dir.join(manifest_name(tag));
        std::fs::write(&kept, text).map_err(|e| format!("{}: {e}", kept.display()))?;
    }
    Ok(())
}

/// Move a release's files into `dir` whole. Worlds starting together may fetch the same release:
/// each writes a folder of its own, and the first to finish is the one kept. A folder under the
/// release's name that is not the release (`sha`, [`holds_release`]) is moved aside, not deleted:
/// `<tag>.replaced`.
fn place(files: &Files, tag: &str, sha: Option<&str>, dir: &Path) -> Result<(), String> {
    let dest = dir.join(tag);
    let partial = dir.join(format!("{tag}.partial-{}", std::process::id()));
    std::fs::remove_dir_all(&partial).ok();
    let written = (|| -> std::io::Result<()> {
        for (k, v) in files {
            let p = partial.join(k);
            if let Some(parent) = p.parent() {
                std::fs::create_dir_all(parent)?;
            }
            std::fs::write(&p, v)?;
        }
        if !dest.exists() || holds_release(&dest, sha) {
            return std::fs::rename(&partial, &dest);
        }
        let aside = dir.join(format!("{tag}.replaced"));
        std::fs::remove_dir_all(&aside).ok();
        std::fs::rename(&dest, &aside)?;
        println!("the folder that was not {tag} is now {}", aside.display());
        std::fs::rename(&partial, &dest).inspect_err(|_| {
            std::fs::rename(&aside, &dest).ok();
        })
    })();
    if let Err(e) = written {
        std::fs::remove_dir_all(&partial).ok();
        if holds_release(&dest, sha) {
            println!("{tag} is already cached: {}", dest.display());
            return Ok(());
        }
        return Err(format!("unpacking into {}: {e}", dest.display()));
    }
    println!("cached {} files in {}", files.len(), dest.display());
    Ok(())
}

/// The release a world served from this argument reads from the cache: `pinned` reads this build's;
/// a folder reads the one its base names, else this build's, unless `--world-base` stands in for
/// it. A folder alone, or one that does not read, reads none.
fn release_it_reads(world_db: &str, world_base: Option<&Path>) -> Option<String> {
    if world_db == "pinned" {
        return Some(PINNED_TAG.to_string());
    }
    if world_base.is_some() {
        return None;
    }
    let files = load(Path::new(world_db)).ok()?;
    let base = rows::read_partly(&files).0?.world.base?;
    match base.version {
        // A version that is not a tag names no folder of the cache: the compile refuses it.
        Some(version) => release::parse_tag(&version).filter(|tag| *tag == version),
        None => Some(PINNED_TAG.to_string()),
    }
}

/// Before a world starts: fetch the release it reads from the cache, when that is not there, as
/// after a rebuild that moved this build's pin, or when a folder under this build's pin is not that
/// release. A world on a folder or a version of its own stays on it. A world on a release named by
/// tag (`named`) fetches that one, held to its SHA-256, and is refused when it needs a newer Yalain.
///
/// # Errors
/// The release could not be fetched, or this build doesn't serve it, in words for the operator.
pub fn fetch_for_start(
    world_db: &str,
    world_base: Option<&Path>,
    named: Option<&Named>,
) -> Result<(), String> {
    if let Some(named) = named {
        return start_on(named, &usual_source(), &cache_dir()?);
    }
    let Some(tag) = release_it_reads(world_db, world_base) else {
        return Ok(());
    };
    fetch_missing(&tag, known_sha256(&tag), &usual_source(), &cache_dir()?)
}

/// Before a world starts on the release `named`: fetch it into `dir` unless it is there, held to
/// its SHA-256, and refuse it when its manifest, kept beside it, says it needs a newer Yalain. A
/// release whose manifest isn't kept is not checked.
fn start_on(named: &Named, template: &str, dir: &Path) -> Result<(), String> {
    fetch_missing(&named.tag, Some(named.sha256.clone()), template, dir)?;
    let kept = std::fs::read_to_string(dir.join(manifest_name(&named.tag))).ok();
    serves(&named.tag, kept.as_deref(), &named.sha256)
}

/// Fetch the release `tag` into `dir` for a world about to start, unless it is there, held to `sha`
/// when known.
fn fetch_missing(tag: &str, sha: Option<String>, template: &str, dir: &Path) -> Result<(), String> {
    let dest = dir.join(tag);
    if holds_release(&dest, sha.as_deref()) {
        return Ok(());
    }
    if dest.exists() {
        println!(
            "The world database in {} is not {tag}: downloading it.",
            dest.display()
        );
    } else {
        println!("This world needs the world database {tag}: downloading it.");
    }
    fetch_or_refuse(tag, sha, template, dir).map_err(|e| {
        let why = match e {
            NotFetched::Refused(why) => return why,
            NotFetched::Failed(why) => why,
        };
        let version = if tag == PINNED_TAG {
            String::new()
        } else {
            format!(" --version {tag}")
        };
        format!(
            "could not download {tag}, which this world needs: {why}\n  Nothing was changed. Run `yalain world fetch{version}` when you can reach it, or give --world-db <folder>."
        )
    })
}

/// A relative path that stays inside the folder it is joined to.
fn safe(path: &str) -> bool {
    !path.is_empty()
        && !path.starts_with('/')
        && !path.contains(':')
        && !path.contains('\\')
        && path
            .split('/')
            .all(|p| !p.is_empty() && p != "." && p != "..")
}

/// Compile a database folder against an install.
///
/// # Errors
/// The database does not read, check or merge, the install does not open, or a row names what
/// the install lacks.
pub fn compile_dir(
    p: &data::Portal,
    db_dir: &Path,
    base_dir: Option<&Path>,
) -> Result<Tables, String> {
    let (_, merged) = merge_dir(p, db_dir, base_dir)?;
    compile_merged(p, &merged, db_dir)
}

/// A database folder read, checked against the install and merged (over its base, when it names
/// one): its key and its rows.
///
/// # Errors
/// As [`compile_dir`].
fn merge_dir(
    p: &data::Portal,
    db_dir: &Path,
    base_dir: Option<&Path>,
) -> Result<(String, merge::Merged), String> {
    let files = load(db_dir)?;
    let (read, read_problems) = rows::read_partly(&files);
    if let Some(db) = &read {
        let problems = install_problems(p, db)?;
        if !problems.is_empty() {
            return Err(format!(
                "{}\n{} problems in {}",
                report(&problems),
                problems.len(),
                db_dir.display()
            ));
        }
    }
    let named = read.as_ref().and_then(|db| db.world.base.clone());
    let (problems, base, checked) = match &named {
        None => match (&read, read_problems.is_empty()) {
            (Some(db), true) => {
                let (problems, merged) = check::check_read(db);
                (problems, None, merged)
            }
            _ => (read_problems.clone(), None, None),
        },
        Some(b) => {
            let dir = match base_dir {
                Some(d) => d.to_path_buf(),
                None => release_dir(b.version.as_deref().unwrap_or(PINNED_TAG))?,
            };
            let base = layer::Base::new(&load(&dir)?)
                .map_err(|p| format!("{}\nthe base {}", report(&p), dir.display()))?;
            (layer::check(&base, &files), Some(base), None)
        }
    };
    if !problems.is_empty() {
        return Err(format!(
            "{}\n{} problems in {}",
            report(&problems),
            problems.len(),
            db_dir.display()
        ));
    }
    let key = read
        .as_ref()
        .map(|db| db.world.key.clone())
        .unwrap_or_default();
    let merged = match checked {
        Some(merged) => merged,
        None => {
            let db = match (read, read_problems) {
                (Some(db), p) if p.is_empty() => db,
                (_, p) => return Err(report(&p)),
            };
            match &base {
                None => merge::merge(&db),
                Some(base) => layer::merge_over(base, &db),
            }
            .map_err(|p| report(&p))?
        }
    };
    Ok((key, merged))
}

/// A merged database compiled against an install.
fn compile_merged(
    p: &data::Portal,
    merged: &merge::Merged,
    db_dir: &Path,
) -> Result<Tables, String> {
    let install = dat_install(p)?;
    let mut tables = compile(merged, &install).map_err(|p| {
        format!(
            "{}\n{} problems compiling {}",
            report(&p),
            p.len(),
            db_dir.display()
        )
    })?;
    if let Some(w) = clearing_warning(merged, p.has_overlay()) {
        tables.warnings.push(Problem::new("world.toml", 0, w));
    }
    Ok(tables)
}

/// The install a compile reads: its records, its script library, its quests' saved states and,
/// where it has them, its English texts.
///
/// # Errors
/// The install's library does not read.
fn dat_install(p: &data::Portal) -> Result<DatInstall<'_>, String> {
    let mut install = DatInstall::new(
        Box::new(|id| p.dat.read(id).ok()),
        p.ctx.clone(),
        data::library(p)?,
        Vec::new(),
    )?
    .with_quest_states(Box::new(|| {
        data::saved_states(p).map_or_else(
            |_| Vec::new(),
            |states| {
                states
                    .iter()
                    .filter_map(|s| Some((s.id, s.quest?)))
                    .collect()
            },
        )
    }));
    if let Some(local) = p.english() {
        install = install.with_text(Box::new(move |id| local.read(id).ok()));
    }
    Ok(install)
}

fn compile_cmd(args: &[String]) -> Result<(), String> {
    let (mut dats, mut db, mut out, mut base, mut overlay) = (None, None, None, None, None);
    let mut it = args.iter();
    while let Some(a) = it.next() {
        let mut value = || {
            it.next()
                .cloned()
                .ok_or_else(|| format!("{a} needs a value"))
        };
        match a.as_str() {
            "--dats" => dats = Some(PathBuf::from(value()?)),
            "--world-db" => db = Some(value()?),
            "--world-base" => base = Some(PathBuf::from(value()?)),
            "--out" => out = Some(PathBuf::from(value()?)),
            "--overlay" => overlay = Some(PathBuf::from(value()?)),
            other => return Err(format!("unknown argument {other}")),
        }
    }
    let (Some(dats), Some(out)) = (dats, out) else {
        return Err(
            "world compile takes --dats <install> [--world-db <folder> | pinned] [--world-base <folder>] [--overlay <folder>] --out <folder>"
                .into(),
        );
    };
    let db = db.unwrap_or_else(|| "pinned".to_owned());
    let dir = database_dir(&db)?;
    // The world's overlay first, from its rows over the install as it is: the tables are then
    // compiled through it, as the server reads them.
    let built = if db == "pinned" {
        None
    } else {
        let plain = data::Portal::open(&dats, None)?;
        let (key, merged) = merge_dir(&plain, &dir, base.as_deref())?;
        let folder = overlay.clone().unwrap_or_else(|| dir.join(WORLD_FOLDER));
        let built = yalain_world_db::overlay::write(&merged, &key, &dats, &folder)?;
        Some((folder, built))
    };
    let given = built
        .as_ref()
        .map(|(f, _)| f.as_path())
        .filter(|f| f.exists());
    let portal = data::Portal::open(&dats, overlay_of(&db, given)?)?;
    let t = compile_dir(&portal, &dir, base.as_deref())?;
    if let Some((folder, b)) = &built {
        if b.blocks > 0 || b.shops > 0 {
            println!(
                "overlay: {} landblocks, {} vertices, {} shops -> {}",
                b.blocks,
                b.vertices,
                b.shops,
                folder.display()
            );
        }
    }
    std::fs::create_dir_all(&out).map_err(|e| format!("{}: {e}", out.display()))?;
    for (name, text) in [
        ("content.tsv", t.content.to_text()),
        ("spawns.tsv", t.spawns.to_text()),
        ("loot.tsv", t.loot.to_text()),
        ("stores.tsv", t.stores.to_text()),
        ("quests.tsv", t.quests.to_text()),
        ("talk.tsv", t.talk.to_text()),
    ] {
        let p = out.join(name);
        std::fs::write(&p, text).map_err(|e| format!("{}: {e}", p.display()))?;
    }
    for w in &t.warnings {
        println!("  {w}");
    }
    println!(
        "{} -> {}",
        t.counts()
            .iter()
            .map(|(k, n)| format!("{k} {n}"))
            .collect::<Vec<_>>()
            .join(", "),
        out.display()
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    //! Behaviour: none (checks the world database's fetch: its sources, archives and paths, without the network)
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("yalain-world-{name}-{}", std::process::id()));
        std::fs::remove_dir_all(&d).ok();
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn an_archive_entry_stays_inside_the_folder_it_is_unpacked_into() {
        for good in ["world.toml", "seed-2017/server/loot.toml", "a/b-c/d.toml"] {
            assert!(safe(good), "{good}");
        }
        for bad in [
            "",
            "/etc/x",
            "../x",
            "a/../../x",
            "a//b",
            "./x",
            "C:/x",
            "c:x",
            r"a\b",
        ] {
            assert!(!safe(bad), "{bad}");
        }
    }

    #[test]
    fn a_release_archive_unpacks_to_its_files() {
        let mut files = Files::new();
        files.insert("world.toml".into(), "key = \"w\"\n".into());
        files.insert("p/pack.toml".into(), "name = \"p\"\n".into());
        let zip = release::archive(&files, "{}\n");
        let out = unpack(&zip).unwrap();
        assert_eq!(out.len(), 3);
        assert_eq!(out["p/pack.toml"], files["p/pack.toml"]);
        assert!(unpack(b"not a zip").is_err());
    }

    #[test]
    fn a_source_is_a_file_a_file_url_or_a_folder_holding_the_archive() {
        let d = scratch("source");
        let zip = d.join(release::zip_name("v0.1.0"));
        std::fs::write(&zip, b"bytes").unwrap();
        let folder = d.to_string_lossy().replace('\\', "/");
        // A folder: the archive named for the tag inside it.
        assert_eq!(read_source(&source(&folder, "v0.1.0")).unwrap(), b"bytes");
        assert!(source(&folder, "v0.1.0").ends_with("yalain-world-v0.1.0.zip"));
        // A template with the tag put in, read as a path or a file URL.
        let template = format!("{folder}/yalain-world-{{tag}}.zip");
        assert_eq!(read_source(&source(&template, "v0.1.0")).unwrap(), b"bytes");
        let url = if folder.starts_with('/') {
            format!("file://{folder}/yalain-world-{{tag}}.zip")
        } else {
            format!("file:///{folder}/yalain-world-{{tag}}.zip")
        };
        assert_eq!(read_source(&source(&url, "v0.1.0")).unwrap(), b"bytes");
        assert!(read_source(&source(&template, "v9.9.9")).is_err());
        std::fs::remove_dir_all(&d).ok();
    }

    /// The test kit's world, copied into `dir` with a change log.
    fn fixture_world(dir: &Path) {
        let from = Path::new(env!("CARGO_MANIFEST_DIR")).join("../testkit/fixtures/world");
        for (rel, text) in load(&from).unwrap() {
            let p = dir.join(&rel);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, text).unwrap();
        }
        std::fs::write(
            dir.join("CHANGES.md"),
            "# Changes\n\n## v0.3.0\n\n- Doors open.\n\n## v0.2.0\n\n- Camps fill.\n\n## v0.1.0\n\n- The first release.\n",
        )
        .unwrap();
    }

    fn strings(args: &[&str]) -> Vec<String> {
        args.iter().map(|s| (*s).to_string()).collect()
    }

    #[test]
    fn a_release_is_written_the_same_twice_with_its_notes_and_fetches_back_from_its_file() {
        let d = scratch("release");
        let world = d.join("world");
        fixture_world(&world);
        let w = world.to_string_lossy().to_string();
        for out in ["a", "b"] {
            let o = d.join(out).to_string_lossy().to_string();
            let args = [
                "release", &w, "--tag", "v0.3.0", "--since", "v0.1.0", "--out", &o,
            ];
            main(&strings(&args)).unwrap();
        }
        for name in [
            release::zip_name("v0.3.0"),
            format!("{}.sha256", release::zip_name("v0.3.0")),
            release::notes_name("v0.3.0"),
        ] {
            let a = std::fs::read(d.join("a").join(&name)).unwrap();
            assert_eq!(a, std::fs::read(d.join("b").join(&name)).unwrap(), "{name}");
        }
        let notes =
            std::fs::read_to_string(d.join("a").join(release::notes_name("v0.3.0"))).unwrap();
        assert!(notes.contains("- Doors open.") && notes.contains("- Camps fill."));
        assert!(!notes.contains("The first release"), "{notes}");
        // A tag the change log does not name is not released.
        let o = d.join("c").to_string_lossy().to_string();
        let e = main(&strings(&["release", &w, "--tag", "v0.4.0", "--out", &o])).unwrap_err();
        assert!(e.contains("no section for v0.4.0"), "{e}");
        assert!(!d.join("c").exists());
        // A tag other than the pinned one is checked against the .sha256 beside its archive.
        let zip = d.join("a").join(release::zip_name("v0.3.0"));
        let cache = d.join("cache").to_string_lossy().to_string();
        let args = [
            "fetch",
            "--version",
            "v0.3.0",
            "--from",
            &zip.to_string_lossy(),
            "--dir",
            &cache,
        ];
        main(&strings(&args)).unwrap();
        let cached = load(&d.join("cache").join("v0.3.0")).unwrap();
        assert_eq!(cached["world.toml"], load(&world).unwrap()["world.toml"]);
        std::fs::remove_dir_all(&d).ok();
    }

    /// `--package-only` writes the very files a full release writes for a database this build
    /// reads, and packages one with a field and a kind it does not know, which a full release
    /// refuses; files that do not read are refused either way.
    /// Behaviour: server.world-db.release-packaged-from-its-layout
    #[test]
    fn a_release_packaged_only_carries_rows_this_build_does_not_know_and_is_otherwise_the_full_release(
    ) {
        let d = scratch("package-only");
        let world = d.join("world");
        fixture_world(&world);
        let w = world.to_string_lossy().to_string();
        let release_into = |out: &str, more: &[&str]| {
            let o = d.join(out).to_string_lossy().to_string();
            let mut args = vec![
                "release", &w, "--tag", "v0.3.0", "--since", "v0.1.0", "--out", &o,
            ];
            args.extend_from_slice(more);
            main(&strings(&args))
        };
        release_into("full", &[]).unwrap();
        release_into("packaged", &["--package-only"]).unwrap();
        for name in [
            release::zip_name("v0.3.0"),
            format!("{}.sha256", release::zip_name("v0.3.0")),
            release::notes_name("v0.3.0"),
        ] {
            let full = std::fs::read(d.join("full").join(&name)).unwrap();
            let packaged = std::fs::read(d.join("packaged").join(&name)).unwrap();
            assert_eq!(full, packaged, "{name}");
        }
        // Rows of a later server: a field and a kind this build does not know.
        let loot = world.join("town/server/loot.toml");
        let text = std::fs::read_to_string(&loot).unwrap();
        let later = text.replacen("profile = 0x19B\n", "profile = 0x19B\nglow = 3\n", 1)
            + "\n[[lantern]]\nkey = \"hall\"\nprov = { from = \"authored\" }\n";
        assert_ne!(later, text);
        std::fs::write(&loot, &later).unwrap();
        let e = release_into("later-full", &[]).unwrap_err();
        assert!(e.contains("not released"), "{e}");
        assert!(!d.join("later-full").exists());
        release_into("later", &["--package-only"]).unwrap();
        let zip = std::fs::read(d.join("later").join(release::zip_name("v0.3.0"))).unwrap();
        let files = release::read_stored(&zip).expect("its files");
        assert_eq!(files["town/server/loot.toml"], later);
        assert!(
            files["manifest.json"].contains("\"lantern\": 1"),
            "{}",
            files["manifest.json"]
        );
        // A pack file that is not TOML is not packaged.
        std::fs::write(&loot, "[[loot]\n").unwrap();
        let e = release_into("broken", &["--package-only"]).unwrap_err();
        assert!(e.contains("not TOML") && e.contains("not released"), "{e}");
        assert!(!d.join("broken").exists());
        std::fs::remove_dir_all(&d).ok();
    }

    /// A folder holding release `tag`'s archive and the `.sha256` beside it, as a source to fetch from.
    fn source_holding(d: &Path, tag: &str) -> String {
        let world = d.join("world");
        fixture_world(&world);
        let (w, o) = (world.to_string_lossy(), d.join("source"));
        let args = ["release", &w, "--tag", tag, "--out", &o.to_string_lossy()];
        main(&strings(&args)).unwrap();
        o.to_string_lossy().to_string()
    }

    /// Everything under a folder, for seeing that a failure left it as it was.
    fn tree(dir: &Path) -> std::collections::BTreeSet<PathBuf> {
        let mut out = std::collections::BTreeSet::new();
        let mut stack = vec![dir.to_path_buf()];
        while let Some(d) = stack.pop() {
            for e in std::fs::read_dir(&d).into_iter().flatten().flatten() {
                if e.path().is_dir() {
                    stack.push(e.path());
                }
                out.insert(e.path());
            }
        }
        out
    }

    /// A world about to start on a release the cache lacks gets it from the source, beside the
    /// releases already there; one the cache has is not read from the source at all.
    /// Behaviour: server.world.a-missing-release-is-fetched-at-start
    #[test]
    fn a_world_starting_on_a_release_not_in_the_cache_fetches_it() {
        let d = scratch("start-fetch");
        let source = source_holding(&d, "v0.3.0");
        let cache = d.join("cache");
        std::fs::create_dir_all(cache.join("v0.2.0")).unwrap();
        std::fs::write(cache.join("v0.2.0").join("world.toml"), "old").unwrap();
        fetch_missing("v0.3.0", None, &source, &cache).unwrap();
        assert_eq!(
            load(&cache.join("v0.3.0")).unwrap()["world.toml"],
            load(&d.join("world")).unwrap()["world.toml"],
        );
        assert_eq!(
            std::fs::read_to_string(cache.join("v0.2.0").join("world.toml")).unwrap(),
            "old",
            "another release stays as it was"
        );
        let after = tree(&cache);
        assert!(
            after
                .iter()
                .all(|p| !p.to_string_lossy().contains("partial")),
            "{after:?}"
        );
        // Now in the cache, the source is not read: it could not be.
        fetch_missing("v0.3.0", None, &d.join("gone").to_string_lossy(), &cache).unwrap();
        assert_eq!(tree(&cache), after);
        std::fs::remove_dir_all(&d).ok();
    }

    /// With no source to reach, or an archive whose hash is wrong, a world about to start is told
    /// so in plain words, what to do next among them, and the cache stays exactly as it was. This
    /// build's pin is held to the hash built into it.
    /// Behaviour: server.world.a-release-not-fetched-at-start-changes-nothing
    #[test]
    fn a_fetch_at_start_that_fails_says_so_and_changes_nothing() {
        let d = scratch("start-fetch-fails");
        let cache = d.join("cache");
        std::fs::create_dir_all(cache.join("v0.2.0")).unwrap();
        std::fs::write(cache.join("v0.2.0").join("world.toml"), "old").unwrap();
        let before = tree(&cache);

        // Nothing at the source.
        let gone = d.join("gone");
        let e = fetch_missing("v0.3.0", None, &gone.to_string_lossy(), &cache).unwrap_err();
        assert!(
            e.contains("could not download v0.3.0")
                && e.contains("Nothing was changed")
                && e.contains("yalain world fetch --version v0.3.0"),
            "{e}"
        );
        assert_eq!(tree(&cache), before);

        // An archive at the source that is not the pin's.
        let mut files = Files::new();
        files.insert("world.toml".into(), "key = \"w\"\n".into());
        let source = d.join("source");
        std::fs::create_dir_all(&source).unwrap();
        std::fs::write(
            source.join(release::zip_name(PINNED_TAG)),
            release::archive(&files, "{}\n"),
        )
        .unwrap();
        let pin = known_sha256(PINNED_TAG);
        let e = fetch_missing(PINNED_TAG, pin, &source.to_string_lossy(), &cache).unwrap_err();
        assert!(
            e.contains("does not match") && e.contains(PINNED_ZIP_SHA256),
            "{e}"
        );
        assert!(
            e.contains("Run `yalain world fetch` when you can reach it"),
            "{e}"
        );
        assert_eq!(tree(&cache), before);
        std::fs::remove_dir_all(&d).ok();
    }

    /// A folder under a release's name holding something else, a candidate of the same name or a
    /// release gone wrong on disk, is not trusted where the hash is known: it is fetched again, and
    /// the folder that was there stays beside it. With the fetch failing, it stays where it was
    /// and the world does not start on it. The real release is left alone, and read from no source.
    /// A world's base names a release: anything else, a way out of the cache among them, is none.
    /// Behaviour: server.world.a-folder-that-is-not-the-pin-is-fetched-again
    #[test]
    fn a_base_that_names_no_release_is_refused() {
        for tag in [
            "../v0.1.0",
            "v0.1.0/..",
            "..",
            "v1",
            "/tmp/x",
            "v0.1.0/../../x",
        ] {
            let why = release_dir(tag).expect_err(tag);
            assert!(why.contains("is not a release"), "{why}");
        }
    }

    /// Behaviour: server.world.a-folder-that-is-not-the-pin-is-fetched-again
    #[test]
    fn a_cached_folder_that_is_not_the_release_it_is_named_for_is_fetched_again() {
        let d = scratch("start-fetch-wrong");
        let source = source_holding(&d, "v0.3.0");
        let side = std::fs::read_to_string(
            Path::new(&source).join(format!("{}.sha256", release::zip_name("v0.3.0"))),
        )
        .unwrap();
        let sha = side.split_whitespace().next().unwrap().to_string();
        let cache = d.join("cache");
        std::fs::create_dir_all(cache.join("v0.3.0")).unwrap();
        std::fs::write(cache.join("v0.3.0").join("world.toml"), "a candidate").unwrap();
        let world = || std::fs::read_to_string(cache.join("v0.3.0").join("world.toml")).unwrap();

        // No source: refused, and what was there is still there.
        let gone = d.join("gone").to_string_lossy().to_string();
        let e = fetch_missing("v0.3.0", Some(sha.clone()), &gone, &cache).unwrap_err();
        assert!(e.contains("Nothing was changed"), "{e}");
        assert_eq!(world(), "a candidate");
        assert!(!cache.join("v0.3.0.replaced").exists());

        // With no hash known, the folder is taken as it is.
        fetch_missing("v0.3.0", None, &gone, &cache).unwrap();
        assert_eq!(world(), "a candidate");

        // The real release takes its place; the other is kept beside it.
        fetch_missing("v0.3.0", Some(sha.clone()), &source, &cache).unwrap();
        assert_eq!(world(), load(&d.join("world")).unwrap()["world.toml"]);
        assert_eq!(
            std::fs::read_to_string(cache.join("v0.3.0.replaced").join("world.toml")).unwrap(),
            "a candidate"
        );

        // The real release is taken as it is, its hash known, with no source to read.
        let after = tree(&cache);
        fetch_missing("v0.3.0", Some(sha.clone()), &gone, &cache).unwrap();
        assert_eq!(tree(&cache), after);

        // One file changed on disk is not the release.
        let pack = after
            .iter()
            .find(|p| {
                p.extension().is_some_and(|e| e == "toml")
                    && p.starts_with(cache.join("v0.3.0"))
                    && !p.ends_with("world.toml")
            })
            .unwrap();
        std::fs::write(pack, "changed").unwrap();
        fetch_missing("v0.3.0", Some(sha), &source, &cache).unwrap();
        assert_ne!(std::fs::read_to_string(pack).unwrap(), "changed");
        std::fs::remove_dir_all(&d).ok();
    }

    /// `pinned` follows the build's pin; a world with a version of its own keeps it, a folder of its
    /// own reads nothing from the cache, and `--world-base` stands in for the cache.
    /// Behaviour: server.world.a-world-keeps-the-release-it-names
    #[test]
    fn the_release_fetched_at_start_is_the_one_the_world_reads() {
        let d = scratch("start-fetch-which");
        let world = |base: &str| {
            std::fs::write(
                d.join("world.toml"),
                format!(
                    "format_version = 1\nkey = \"w\"\ngame = \"ac2\"\nera = \"eor\"\npacks = []\n{base}"
                ),
            )
            .unwrap();
        };
        let text = d.to_string_lossy().to_string();
        let pin = Some(PINNED_TAG.to_string());
        assert_eq!(release_it_reads("pinned", None), pin);
        assert_eq!(
            release_it_reads(&format!("{text}/nothing-here"), None),
            None
        );
        world("");
        assert_eq!(release_it_reads(&text, None), None, "a folder alone");
        world("[base]\ndb = \"db\"\n");
        assert_eq!(release_it_reads(&text, None), pin, "over no named version");
        assert_eq!(
            release_it_reads(&text, Some(Path::new("/some/base"))),
            None,
            "over a folder of its own"
        );
        world("[base]\ndb = \"db\"\nversion = \"v0.1.0\"\n");
        assert_eq!(
            release_it_reads(&text, None).as_deref(),
            Some("v0.1.0"),
            "over the release it names"
        );
        world("[base]\ndb = \"db\"\nversion = \"../elsewhere\"\n");
        assert_eq!(release_it_reads(&text, None), None, "not a release's name");
        std::fs::remove_dir_all(&d).ok();
    }

    /// Two worlds starting together may fetch one release: the one that finishes second takes the
    /// first's, rather than failing or replacing it, and neither sees the other's unfinished folder.
    /// Behaviour: server.world.a-release-fetched-twice-at-once-is-kept-whole
    #[test]
    fn a_release_that_appears_during_a_fetch_is_kept_and_the_fetch_succeeds() {
        let d = scratch("start-fetch-twice");
        let cache = d.join("cache");
        let mut files = Files::new();
        files.insert("world.toml".into(), "new".into());
        std::fs::create_dir_all(cache.join("v0.3.0")).unwrap();
        std::fs::write(cache.join("v0.3.0").join("world.toml"), "first").unwrap();
        std::fs::create_dir_all(cache.join("v0.3.0.partial-1")).unwrap();
        std::fs::write(cache.join("v0.3.0.partial-1").join("world.toml"), "other").unwrap();
        place(&files, "v0.3.0", None, &cache).unwrap();
        assert_eq!(
            std::fs::read_to_string(cache.join("v0.3.0").join("world.toml")).unwrap(),
            "first"
        );
        assert_eq!(
            std::fs::read_to_string(cache.join("v0.3.0.partial-1").join("world.toml")).unwrap(),
            "other",
            "another program's unfinished folder is left to it"
        );
        std::fs::remove_dir_all(&d).ok();
    }

    #[test]
    fn a_fetch_whose_sha256_differs_caches_nothing() {
        let d = scratch("fetch");
        let mut files = Files::new();
        files.insert("world.toml".into(), "key = \"w\"\n".into());
        let zip = release::archive(&files, "{}\n");
        std::fs::write(d.join(release::zip_name("v0.9.0")), &zip).unwrap();
        let folder = d.to_string_lossy().to_string();
        let cache = d.join("cache");
        let args: Vec<String> = [
            "--version",
            "v0.9.0",
            "--sha256",
            &"0".repeat(64),
            "--from",
            &folder,
            "--dir",
            &cache.to_string_lossy(),
        ]
        .iter()
        .map(|s| (*s).to_string())
        .collect();
        let e = fetch_cmd(&args).unwrap_err();
        assert!(
            e.contains("does not match") && e.contains("Nothing was cached"),
            "{e}"
        );
        assert!(!cache.join("v0.9.0").exists());
        std::fs::remove_dir_all(&d).ok();
    }

    /// The SHA-256 of release `tag`'s archive in the source folder `source`, from the file beside it.
    fn sidecar(source: &str, tag: &str) -> String {
        let side = std::fs::read_to_string(
            Path::new(source).join(format!("{}.sha256", release::zip_name(tag))),
        )
        .unwrap();
        side.split_whitespace().next().unwrap().to_string()
    }

    /// A release's manifest, as published beside its archive: one layer whose pack is the archive
    /// with SHA-256 `sha`, needing Yalain `min`.
    fn manifest_for(tag: &str, sha: &str, min: &str) -> String {
        serde_json::json!({
            "format": 2, "world": "yalain-world", "release": tag, "land": null,
            "layers": [{ "id": "base", "dataset_id": &sha[..32], "era": "eor", "written": true,
                         "pack": { "release": tag, "asset": release::zip_name(tag), "sha256": sha,
                                   "size": 1, "min_yalain": min } }],
        })
        .to_string()
    }

    fn named(tag: &str, sha: &str) -> Named {
        Named::from_options(Some(tag.into()), Some(sha.into()))
            .unwrap()
            .unwrap()
    }

    /// A world named onto a release by tag starts on it from the cache: fetched from the source
    /// when the cache lacks it, then read from no source at all, and held to the SHA-256 it was
    /// named with: an archive that isn't that one is refused, and the cache stays as it was.
    #[test]
    fn a_world_on_a_release_named_by_tag_is_served_from_the_cache_and_held_to_its_hash() {
        let d = scratch("named");
        let source = source_holding(&d, "v0.3.0");
        let sha = sidecar(&source, "v0.3.0");
        let cache = d.join("cache");
        start_on(&named("v0.3.0", &sha), &source, &cache).unwrap();
        assert_eq!(
            load(&cache.join("v0.3.0")).unwrap()["world.toml"],
            load(&d.join("world")).unwrap()["world.toml"],
        );
        // In the cache, no source is read.
        let gone = d.join("gone").to_string_lossy().to_string();
        let after = tree(&cache);
        start_on(&named("v0.3.0", &sha), &gone, &cache).unwrap();
        assert_eq!(tree(&cache), after);
        // Its folder, holding a world of no base, is still not the host's own world.
        let folder = cache.join("v0.3.0").to_string_lossy().to_string();
        assert!(!is_own_world(&folder, None, Some(&named("v0.3.0", &sha))));
        assert!(is_own_world(&folder, None, None));
        // Named with another SHA-256, the cached folder is not it, and the source's archive isn't
        // either: refused, and nothing changes.
        let other = "0".repeat(64);
        let e = start_on(&named("v0.3.0", &other), &source, &cache).unwrap_err();
        assert!(e.contains("does not match") && e.contains(&other), "{e}");
        assert_eq!(tree(&cache), after);
        std::fs::remove_dir_all(&d).ok();
    }

    /// A release whose manifest, beside its archive, names a newer Yalain is refused in plain words
    /// before its archive is read, and nothing is cached. One this Yalain serves is fetched, and
    /// its manifest kept beside it, so a start on it later checks it again with no source to read.
    /// A manifest of another archive, or none, is not checked.
    #[test]
    fn a_release_that_needs_a_newer_yalain_is_refused_and_its_minimum_checked_at_every_start() {
        assert_eq!(
            manifest_source(release::DEFAULT_SOURCE, "v0.46.0"),
            "https://github.com/dereth-network/yalain-world/releases/download/v0.46.0/manifest.json"
        );
        let d = scratch("named-min");
        let source = source_holding(&d, "v0.3.0");
        let sha = sidecar(&source, "v0.3.0");
        let at = |name: &str| Path::new(&source).join(name);
        let cache = d.join("cache");
        let zip = at(&release::zip_name("v0.3.0"));
        let aside = d.join("zip-aside");
        // Too new, with the archive gone from the source: refused by the manifest alone.
        std::fs::write(at(MANIFEST), manifest_for("v0.3.0", &sha, "999.0.0")).unwrap();
        std::fs::rename(&zip, &aside).unwrap();
        let e = start_on(&named("v0.3.0", &sha), &source, &cache).unwrap_err();
        assert!(
            e.starts_with("This world needs Yalain 999.0.0 or newer")
                && e.contains(YALAIN)
                && e.contains("Nothing was cached"),
            "{e}"
        );
        assert!(!e.contains("could not download"), "{e}");
        std::fs::rename(&aside, &zip).unwrap();
        assert!(!cache.join("v0.3.0").exists());
        // `yalain world fetch` refuses it too.
        let dir = d.join("by-hand").to_string_lossy().to_string();
        let args = [
            "fetch",
            "--version",
            "v0.3.0",
            "--from",
            &source,
            "--dir",
            &dir,
        ];
        let e = main(&strings(&args)).unwrap_err();
        assert!(
            e.contains("This world needs Yalain 999.0.0 or newer"),
            "{e}"
        );
        // This Yalain: fetched, its manifest kept beside it.
        std::fs::write(at(MANIFEST), manifest_for("v0.3.0", &sha, YALAIN)).unwrap();
        start_on(&named("v0.3.0", &sha), &source, &cache).unwrap();
        assert!(cache.join("v0.3.0").join("world.toml").is_file());
        let kept = cache.join(manifest_name("v0.3.0"));
        assert_eq!(
            std::fs::read_to_string(&kept).unwrap(),
            manifest_for("v0.3.0", &sha, YALAIN)
        );
        // A newer Yalain's manifest kept in a cache this one shares: refused at the start, with
        // no source to read.
        std::fs::write(&kept, manifest_for("v0.3.0", &sha, "999.0.0")).unwrap();
        let gone = d.join("gone").to_string_lossy().to_string();
        let e = start_on(&named("v0.3.0", &sha), &gone, &cache).unwrap_err();
        assert!(
            e.starts_with("This world needs Yalain 999.0.0 or newer"),
            "{e}"
        );
        // A manifest of another archive says nothing of this one, and isn't kept.
        let fresh = d.join("fresh");
        let another = "1".repeat(64);
        std::fs::write(at(MANIFEST), manifest_for("v0.3.0", &another, "999.0.0")).unwrap();
        start_on(&named("v0.3.0", &sha), &source, &fresh).unwrap();
        assert!(!fresh.join(manifest_name("v0.3.0")).exists());
        // No manifest at all: not checked.
        std::fs::remove_file(at(MANIFEST)).unwrap();
        std::fs::remove_dir_all(&fresh).unwrap();
        start_on(&named("v0.3.0", &sha), &source, &fresh).unwrap();
        assert!(fresh.join("v0.3.0").join("world.toml").is_file());
        std::fs::remove_dir_all(&d).ok();
    }

    /// A release with rows this build doesn't know (one packaged for a later Yalain) is refused in
    /// one plain sentence that says it needs a newer Yalain, and nothing is cached; at the start's
    /// compile, the same. Any other failure to compile is said as it is.
    #[test]
    fn a_release_whose_rows_this_yalain_does_not_know_is_refused_plainly() {
        let d = scratch("named-later");
        let world = d.join("world");
        fixture_world(&world);
        let loot = world.join("town/server/loot.toml");
        let later = std::fs::read_to_string(&loot).unwrap()
            + "\n[[lantern]]\nkey = \"hall\"\nprov = { from = \"authored\" }\n";
        std::fs::write(&loot, later).unwrap();
        let (w, o) = (world.to_string_lossy(), d.join("source"));
        let args = [
            "release",
            &w,
            "--tag",
            "v0.3.0",
            "--out",
            &o.to_string_lossy(),
            "--package-only",
        ];
        main(&strings(&args)).unwrap();
        let source = o.to_string_lossy().to_string();
        let sha = sidecar(&source, "v0.3.0");
        let cache = d.join("cache");
        let e = start_on(&named("v0.3.0", &sha), &source, &cache).unwrap_err();
        assert!(
            e.starts_with("The world database v0.3.0 has rows this Yalain")
                && e.contains("this world needs a newer Yalain")
                && e.contains("lantern")
                && e.contains("Nothing was cached"),
            "{e}"
        );
        assert!(
            !e.contains("could not download") && e.lines().count() == 1,
            "{e}"
        );
        assert!(!cache.join("v0.3.0").exists());
        // At the start's compile: a named release that doesn't read here says so plainly.
        let folder = world.to_string_lossy().to_string();
        let n = named("v0.3.0", &sha);
        let e = refusal(Some(&n), &folder, "17 problems".into());
        assert!(e.contains("this world needs a newer Yalain"), "{e}");
        // A folder, or a release that reads, keeps its own words.
        assert_eq!(refusal(None, &folder, "17 problems".into()), "17 problems");
        let good = d.join("good");
        fixture_world(&good);
        assert_eq!(
            refusal(Some(&n), &good.to_string_lossy(), "no install".into()),
            "no install"
        );
        std::fs::remove_dir_all(&d).ok();
    }

    /// A release is named by its tag and its archive's SHA-256; the pin's is known, and nothing
    /// named, or `pinned`, is the pin as before.
    #[test]
    fn a_release_is_named_by_its_tag_and_its_hash() {
        let sha = "AB".repeat(32);
        assert_eq!(
            Named::from_options(Some("0.46.0".into()), Some(sha.clone())),
            Ok(Some(Named {
                tag: "v0.46.0".into(),
                sha256: sha.to_ascii_lowercase(),
            }))
        );
        assert_eq!(Named::from_options(None, None), Ok(None));
        assert_eq!(Named::from_options(Some("pinned".into()), None), Ok(None));
        assert_eq!(Named::from_options(Some(String::new()), None), Ok(None));
        assert_eq!(
            Named::from_options(Some(PINNED_TAG.into()), None),
            Ok(Some(Named {
                tag: PINNED_TAG.into(),
                sha256: PINNED_ZIP_SHA256.into(),
            }))
        );
        for (tag, sha, says) in [
            (Some("v0.46.0"), None, "needs --world-release-sha256"),
            (None, Some(sha.as_str()), "goes with --world-release"),
            (Some("../v0.46.0"), Some(sha.as_str()), "wants a release"),
            (Some("v0.46.0"), Some("abc"), "64 hex digits"),
            (Some("v0.46.0"), Some(&"g".repeat(64)), "64 hex digits"),
        ] {
            let e = Named::from_options(tag.map(Into::into), sha.map(Into::into)).unwrap_err();
            assert!(e.contains(says), "{tag:?} {sha:?}: {e}");
        }
    }

    /// `/status` names the world database a server serves from its world file: a release's folder
    /// by the tag its archive carried, a checkout by none, and the base a checkout lies over by the
    /// release its folder holds.
    /// Behaviour: server.operator.status-names-the-world-database
    #[test]
    fn a_served_world_is_named_by_its_key_era_release_and_base() {
        let d = scratch("served");
        let release = d.join("v0.9.0");
        let checkout = d.join("mine");
        for dir in [&release, &checkout] {
            std::fs::create_dir_all(dir).unwrap();
        }
        std::fs::write(
            release.join("world.toml"),
            "format_version = 1\nkey = \"yalain-world\"\ngame = \"ac2\"\nera = \"eor\"\npacks = []\n",
        )
        .unwrap();
        std::fs::write(release.join("manifest.json"), r#"{"tag": "v0.9.0"}"#).unwrap();
        std::fs::write(
            checkout.join("world.toml"),
            "format_version = 1\nkey = \"mine\"\ngame = \"ac2\"\nera = \"eor\"\npacks = []\n\n[base]\ndb = \"yalain-world\"\nversion = \"v0.9.0\"\n",
        )
        .unwrap();
        let path = |p: &Path| p.display().to_string();
        assert_eq!(
            served(&path(&release), None, None),
            Served {
                key: "yalain-world".into(),
                era: "eor".into(),
                release: Some("v0.9.0".into()),
                base: None,
                overlay: None,
            }
        );
        assert_eq!(
            served(&path(&checkout), Some(&release), None),
            Served {
                key: "mine".into(),
                era: "eor".into(),
                release: None,
                base: Some(ServedBase {
                    key: "yalain-world".into(),
                    release: Some("v0.9.0".into()),
                }),
                overlay: None,
            }
        );
        assert_eq!(
            served(&path(&d.join("none")), None, None),
            Served::default()
        );
        std::fs::remove_dir_all(&d).ok();
    }
}
