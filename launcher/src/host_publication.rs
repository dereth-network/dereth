//! Local published world snapshots, selected by one atomic configuration replacement.
//!
//! Each publish of a Lyceum world is the revision after the last one ([`publish`]): the server
//! patches every Dereth player to it, and a player who has the last one is sent what changed. The
//! newest [`KEPT_SNAPSHOTS`] snapshots are kept, and the one the world plays always.
//!
//! An Athenaeum world is published to a Yalain world the same way ([`publish_athenaeum`]): a
//! snapshot of its sources (its world file, its ids and its packs, which lie over the world
//! database its `[base]` names), compiled against the world's data set to check it, then named by
//! `yalain.toml`'s `[server] world_database_path`, which Yalain serves. Its rows are the server's
//! alone (people, objects, camps, places, talk, stores and quests), which every client is told of
//! as it plays: nothing is sent to a player's data files.

use crate::{components, host_config, host_runtime};
use dereth_launch::choices;
use dereth_launch::datset::SetKind;
use dereth_launch::world::{Game, Month};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use toml_edit::{value, DocumentMut};

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Publication {
    pub source: PathBuf,
    pub key: String,
    pub packs: Vec<String>,
    pub build: String,
    pub files: BTreeMap<String, String>,
    /// Which publish of the Lyceum world this is, counted from 1 on this world: the one after the
    /// last when what it builds differs, the last's own when it does not. 0 in a publication made
    /// before publishes were counted.
    #[serde(default)]
    pub revision: u32,
    /// The digest of the Lyceum world's sources it was built from
    /// ([`crate::lyceum_world::digest`]); empty in one made before they were kept.
    #[serde(default)]
    pub sources: String,
    /// The file name of the world database dump it was built over, which names the ACE release.
    #[serde(default)]
    pub base: Option<String>,
}

/// The revision a publish of a Lyceum world is, after its last publish on the world `last`: the
/// first is 1; one that builds what the last built is the last's revision, and any other the next.
/// A last publish from before publishes were counted counts as the first.
#[must_use]
pub fn next_revision(last: Option<&Publication>, build: &str) -> u32 {
    match last {
        None => 1,
        Some(last) if last.build == build => last.revision.max(1),
        Some(last) => last.revision.max(1) + 1,
    }
}

fn digest(path: &Path) -> Result<String, String> {
    use std::io::Read;
    let mut input = std::fs::File::open(path).map_err(|e| at(path, &e))?;
    let mut hash = Sha256::new();
    let mut buf = [0; 65536];
    loop {
        let n = input.read(&mut buf).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        hash.update(&buf[..n]);
    }
    Ok(format!("{:x}", hash.finalize()))
}

fn inventory(root: &Path, dir: &Path, files: &mut BTreeMap<String, String>) -> Result<(), String> {
    for entry in std::fs::read_dir(dir).map_err(|e| e.to_string())? {
        let entry = entry.map_err(|e| e.to_string())?;
        let kind = entry.file_type().map_err(|e| e.to_string())?;
        if kind.is_symlink() {
            return Err("Published content must not contain links.".into());
        }
        if kind.is_dir() {
            inventory(root, &entry.path(), files)?;
        } else if kind.is_file() {
            let relative = entry
                .path()
                .strip_prefix(root)
                .map_err(|e| e.to_string())?
                .to_string_lossy()
                .replace('\\', "/");
            files.insert(relative, digest(&entry.path())?);
        } else {
            return Err("Published content must contain ordinary files.".into());
        }
    }
    Ok(())
}

fn resolved(dir: &Path, path: &str) -> PathBuf {
    let path = Path::new(path);
    if path.is_absolute() {
        path.into()
    } else {
        dir.join(path)
    }
}

/// The system's error `e` for `path`, with the path named: its words alone do not say which file
/// is missing.
fn at(path: &Path, e: &std::io::Error) -> String {
    format!("{}: {e}", path.display())
}

/// Why the world in `dir` may not change its world database now: it keeps a content overlay
/// (`world_overlay_path`), changes made in the world over the database it plays. `doing` is what
/// would change it.
fn content_overlay_refusal(doc: &DocumentMut, doing: &str) -> Option<String> {
    doc.get("server")
        .and_then(|s| s.get("world_overlay_path"))
        .and_then(|p| p.as_str())
        .filter(|p| !p.trim().is_empty())
        .map(|_| {
            format!(
                "{doing} would replace the world database this world's content overlay \
                 (world_overlay_path in empyrean.toml) was made over. Remove world_overlay_path, \
                 or build the overlay into the world database with empyrean-import --overlay, \
                 then try again."
            )
        })
}

/// How many published snapshots a world keeps: the newest, and the two before it.
pub const KEPT_SNAPSHOTS: usize = 3;

/// The published snapshots of the world in `dir`, newest first, by their numbers.
fn snapshots(dir: &Path) -> Vec<(u32, PathBuf)> {
    let mut found: Vec<(u32, PathBuf)> = std::fs::read_dir(dir.join("published"))
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .filter_map(|e| {
            let n = e
                .file_name()
                .to_str()?
                .strip_prefix("snapshot-")?
                .parse()
                .ok()?;
            Some((n, e.path()))
        })
        .collect();
    found.sort_by_key(|(n, _)| std::cmp::Reverse(*n));
    found
}

/// The newest snapshot the Lyceum world `key` was published to `dir` as, which its next publish
/// follows: its overlay is the one players were last patched to.
fn last_publication(dir: &Path, key: &str) -> Option<PathBuf> {
    snapshots(dir).into_iter().map(|(_, p)| p).find(|p| {
        std::fs::read(p.join("publication.json"))
            .ok()
            .and_then(|b| serde_json::from_slice::<Publication>(&b).ok())
            .is_some_and(|publication| publication.key == key)
    })
}

/// Remove the published snapshots of the world in `dir` older than the newest
/// [`KEPT_SNAPSHOTS`], never the one it plays. A folder that will not go is left for the next
/// publish. Answers the folders removed.
fn prune(dir: &Path) -> Vec<PathBuf> {
    let in_use = selected(dir)
        .ok()
        .flatten()
        .and_then(|(folder, _)| folder.canonicalize().ok());
    let mut removed = Vec::new();
    for (_, folder) in snapshots(dir).into_iter().skip(KEPT_SNAPSHOTS) {
        if folder.canonicalize().ok() == in_use {
            continue;
        }
        if std::fs::remove_dir_all(&folder).is_ok() {
            removed.push(folder);
        }
    }
    removed
}

pub fn prepared(dir: &Path) -> bool {
    pack_path(dir).is_file()
}

/// The world database the world in `dir` plays: its configuration's `world_pack_path`, else
/// `world.pack` beside it.
#[must_use]
pub fn pack_path(dir: &Path) -> PathBuf {
    std::fs::read_to_string(dir.join("empyrean.toml"))
        .ok()
        .and_then(|s| s.parse::<DocumentMut>().ok())
        .and_then(|d| {
            d.get("server")?
                .get("world_pack_path")?
                .as_str()
                .map(str::to_owned)
        })
        .map_or_else(|| dir.join("world.pack"), |p| resolved(dir, &p))
}

/// The published snapshot the world in `dir` plays, and its publication, when it plays one: a
/// Lyceum world's data overlay, or (a Yalain world) an Athenaeum world's served folder. The New
/// Dereth data set the Library built, which a New Dereth world plays, is no publication, nor are a
/// month's own data files.
///
/// # Errors
/// A configuration that does not read, or an overlay outside the world's published snapshots.
pub fn selected(dir: &Path) -> Result<Option<(PathBuf, Publication)>, String> {
    if dir.join(crate::host_yalain::CONFIG).is_file() {
        return Ok(selected_athenaeum(dir));
    }
    let file = dir.join("empyrean.toml");
    let config = std::fs::read_to_string(&file).map_err(|e| at(&file, &e))?;
    let doc = config.parse::<DocumentMut>().map_err(|e| e.to_string())?;
    let Some(overlay) = doc
        .get("dat_overlay")
        .and_then(|d| d.get("path"))
        .and_then(|p| p.as_str())
        .filter(|p| !p.trim().is_empty())
    else {
        return Ok(None);
    };
    let plays = host_config::plays(&config, dir);
    if plays.data_set || plays.month_files {
        return Ok(None);
    }
    let overlay = resolved(dir, overlay);
    let folder = overlay.parent().ok_or("Invalid published overlay path")?;
    let published = dir.join("published");
    let root = published.canonicalize().map_err(|e| at(&published, &e))?;
    let folder = folder.canonicalize().map_err(|e| at(folder, &e))?;
    if !folder.starts_with(root) {
        return Err("The published Lyceum world is outside this world's folder.".into());
    }
    let file = folder.join("publication.json");
    let publication = serde_json::from_slice(&std::fs::read(&file).map_err(|e| at(&file, &e))?)
        .map_err(|e| e.to_string())?;
    Ok(Some((folder, publication)))
}

/// Why the Lyceum world `world` cannot be published to the world in `dir`, when its world file is
/// gone: said plainly when it is the one the world plays was published from. A Yalain world's is an
/// Athenaeum world.
#[must_use]
pub fn gone(dir: &Path, world: &Path) -> Option<String> {
    let athenaeum = dir.join(crate::host_yalain::CONFIG).is_file();
    let world = if athenaeum {
        athenaeum_world_file(world)
    } else {
        world.to_path_buf()
    };
    if world.is_file() {
        return None;
    }
    let builder = if athenaeum { "Athenaeum" } else { "Lyceum" };
    let source = selected(dir).ok().flatten().map(|(_, p)| p.source);
    Some(if source.is_some_and(|s| s == world) {
        format!("The {builder} world it was published from is gone.")
    } else {
        format!("That {builder} world is gone.")
    })
}

fn run(program: &Path, args: &[&std::ffi::OsStr], dir: &Path) -> Result<(), String> {
    let out = components::command(program)
        .args(args)
        .current_dir(dir)
        .output()
        .map_err(|e| e.to_string())?;
    if out.status.success() {
        Ok(())
    } else {
        Err(host_config::redact(&String::from_utf8_lossy(&out.stderr)))
    }
}

/// A new, empty snapshot folder in the world in `dir`'s `published` folder, numbered after the
/// newest, so the numbers say which is newer.
fn new_snapshot(dir: &Path) -> Result<PathBuf, String> {
    let root = dir.join("published");
    std::fs::create_dir_all(&root).map_err(|e| e.to_string())?;
    let first = snapshots(dir).first().map_or(0, |(n, _)| n + 1);
    (first..first.saturating_add(10_000))
        .find_map(|n| {
            let p = root.join(format!("snapshot-{n}"));
            match std::fs::create_dir(&p) {
                Ok(()) => Some(Ok(p)),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => None,
                Err(e) => Some(Err(e.to_string())),
            }
        })
        .ok_or("Too many retained snapshots.")?
}

/// `lyceum build`'s arguments for world file `world` over the data files `dats` into `out`: the
/// overlay it was last published with (`after`), so players are patched with what changed, and
/// the Asheron's Call 2 files AC2's dungeon kits are made from (`ac2`).
fn build_args<'a>(
    world: &'a Path,
    dats: &'a Path,
    out: &'a Path,
    after: Option<&'a Path>,
    ac2: Option<&'a Path>,
) -> Vec<&'a std::ffi::OsStr> {
    use std::ffi::OsStr;
    let mut args = vec![
        OsStr::new("build"),
        world.as_os_str(),
        OsStr::new("--dats"),
        dats.as_os_str(),
        OsStr::new("--out"),
        out.as_os_str(),
    ];
    for (switch, folder) in [("--after", after), ("--ac2-dats", ac2)] {
        if let Some(folder) = folder {
            args.extend([OsStr::new(switch), folder.as_os_str()]);
        }
    }
    args
}

/// Builds from saved sources into a new folder, leaving the selected world intact on failure.
/// The caller excludes source edits; this operation locks the stopped host. `ac2` is the
/// Asheron's Call 2 files a plain Lyceum world's AC2 dungeon kits are made from, when there are
/// any and the builder takes them.
pub fn publish(
    dir: &Path,
    world: &Path,
    builder: &Path,
    ac2: Option<&Path>,
) -> Result<Publication, String> {
    use std::ffi::OsStr;
    let guard = std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .open(dir.join("run.lock"))
        .map_err(|e| e.to_string())?;
    guard
        .try_lock()
        .map_err(|_| "Stop the world before publishing.")?;
    let definition = host_runtime::read_definition(dir)?;
    if definition
        .program
        .parent()
        .ok_or("Missing runtime folder")?
        .join(".empyrean-update/managed-pending.json")
        .exists()
    {
        return Err("Apply or cancel the waiting Empyrean update before publishing.".into());
    }
    let config = std::fs::read_to_string(dir.join("empyrean.toml")).map_err(|e| e.to_string())?;
    let mut doc = config.parse::<DocumentMut>().map_err(|e| e.to_string())?;
    if crate::host_world::plays_aces_own(dir) {
        return Err(
            "This world keeps the world your ACE server had. Publish to another world.".into(),
        );
    }
    if let Some(why) = content_overlay_refusal(&doc, "Publishing") {
        return Err(why);
    }
    let on_month = host_config::month_made(&pack_path(dir), dir).is_some();
    if on_month || host_config::plays(&config, dir).month_files {
        return Err(
            "This world plays one month of the game, with its own data files. Publish to another world."
                .into(),
        );
    }
    let settings = host_config::Settings::from_config(&config)?;
    if crate::lyceum_world::is_repository(world) {
        let world = components::plain_path(&world.canonicalize().map_err(|e| e.to_string())?);
        let land = if crate::lyceum_world::needs_land(&world) {
            Some(crate::components::repository_land(&world).ok_or(
                "Open the world in Lyceum first: it asks for the land the world is built over, which publishing builds on.",
            )?)
        } else {
            None
        };
        return publish_repository(
            dir,
            &world,
            builder,
            land.as_deref(),
            &settings,
            doc,
            &definition.program,
        );
    }
    let era = doc
        .get("era")
        .and_then(|e| e.get("profile"))
        .and_then(|p| p.as_str())
        .unwrap_or("eor")
        .to_owned();
    let base_world = match era.as_str() {
        "eor" => "patches",
        "infiltration" => "16py",
        _ => {
            return Err(
                "Lyceum worlds publish only to end-of-retail and Infiltration worlds.".into(),
            )
        }
    };
    let prior_sql = selected(dir)?.map(|(folder, _)| folder.join("sql"));
    let inherited: Vec<String> = doc
        .get("server")
        .and_then(|s| s.get("world_base_patches"))
        .and_then(|p| p.as_array())
        .map(|a| {
            a.iter()
                .filter_map(|v| v.as_str())
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default();

    let world = world.canonicalize().map_err(|e| e.to_string())?;
    let source = std::fs::read_to_string(&world).map_err(|e| e.to_string())?;
    let source_doc = source.parse::<DocumentMut>().map_err(|e| e.to_string())?;
    let key = source_doc
        .get("key")
        .and_then(|v| v.as_str())
        .ok_or("The world has no key.")?
        .to_owned();
    let packs = source_doc
        .get("packs")
        .and_then(|v| v.as_array())
        .map(|a| {
            a.iter()
                .filter_map(|v| v.as_str())
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default();
    // Players hold the overlay this world was last published with; the new one is its next
    // revision, so they are patched with what changed.
    let last_folder = last_publication(dir, &key);
    let last_published: Option<Publication> = last_folder
        .as_ref()
        .and_then(|p| std::fs::read(p.join("publication.json")).ok())
        .and_then(|b| serde_json::from_slice(&b).ok());
    let last = last_folder.map(|p| p.join("overlay"));
    let sources = crate::lyceum_world::digest(&world)?;
    let folder = new_snapshot(dir)?;
    // A build that fails part way leaves nothing behind: the snapshot folder was made above
    // for this build alone, and the selected world is untouched until the very end.
    let built = (|| -> Result<Publication, String> {
        let build = build_args(&world, &settings.dats, &folder, last.as_deref(), ac2);
        run(builder, &build, dir)?;
        if std::fs::read_to_string(&world).map_err(|e| e.to_string())? != source
            || crate::lyceum_world::digest(&world)? != sources
        {
            return Err(
                "The world changed during publication. Save and close the editor, then retry."
                    .into(),
            );
        }
        let lock = world
            .parent()
            .ok_or("Missing world folder")?
            .join("world.lock");
        std::fs::copy(lock, folder.join("world.lock")).map_err(|e| e.to_string())?;
        let importer = definition
            .program
            .with_file_name(format!("empyrean-import{}", std::env::consts::EXE_SUFFIX));
        let base = if let Some(path) = doc
            .get("server")
            .and_then(|s| s.get("world_base_sql"))
            .and_then(|s| s.as_str())
            .filter(|s| !s.is_empty())
        {
            resolved(dir, path)
        } else {
            let cache = dir.join("base-sql");
            run(
                &importer,
                &[
                    OsStr::new("fetch"),
                    OsStr::new("--world"),
                    OsStr::new(base_world),
                    OsStr::new("--dir"),
                    cache.as_os_str(),
                ],
                dir,
            )?;
            let mut sql = Vec::new();
            for entry in std::fs::read_dir(&cache).map_err(|e| e.to_string())? {
                let path = entry.map_err(|e| e.to_string())?.path();
                if path.extension().is_some_and(|e| e == "sql") {
                    sql.push(path);
                }
            }
            if sql.len() != 1 {
                return Err("The base SQL cache must hold exactly one dump.".into());
            }
            sql.remove(0)
        };
        let retained = folder.join("base.sql");
        keep(&base, &retained)?;
        let mut retained_patches = Vec::new();
        for (n, input) in inherited.iter().enumerate() {
            let (json, path) = input
                .strip_prefix("json:")
                .map_or((false, input.as_str()), |p| (true, p));
            let path = resolved(dir, path);
            if superseded_patch(&path, prior_sql.as_deref())? {
                continue;
            }
            let mut destination = folder.join("base-patches").join(n.to_string());
            if path.is_dir() {
                crate::hosts::copy_tree(&path, &destination)?;
            } else {
                destination = destination.join(path.file_name().ok_or("Invalid patch filename")?);
                std::fs::create_dir_all(destination.parent().ok_or("Missing patch folder")?)
                    .map_err(|e| e.to_string())?;
                std::fs::copy(path, &destination).map_err(|e| e.to_string())?;
            }
            retained_patches.push((json, destination));
        }
        let pack = folder.join("world.pack");
        let sql = folder.join("sql");
        let mut arguments = vec![
            OsStr::new("--sql"),
            retained.as_os_str(),
            OsStr::new("--era"),
            OsStr::new(&era),
        ];
        for (json, path) in &retained_patches {
            arguments.extend([
                OsStr::new(if *json { "--json" } else { "--patches" }),
                path.as_os_str(),
            ]);
        }
        arguments.extend([
            OsStr::new("--patches"),
            sql.as_os_str(),
            OsStr::new("--out"),
            pack.as_os_str(),
        ]);
        run(&importer, &arguments, dir)?;
        if !pack.is_file() {
            return Err("The importer did not write a world database.".into());
        }
        let mut files = BTreeMap::new();
        inventory(&folder, &folder.join("overlay"), &mut files)?;
        inventory(&folder, &sql, &mut files)?;
        files.insert("world.lock".into(), digest(&folder.join("world.lock"))?);
        files.insert("base.sql".into(), digest(&retained)?);
        if folder.join("base-patches").is_dir() {
            inventory(&folder, &folder.join("base-patches"), &mut files)?;
        }
        let build = format!(
            "{:x}",
            Sha256::digest(serde_json::to_vec(&files).map_err(|e| e.to_string())?)
        );
        let publication = Publication {
            revision: next_revision(last_published.as_ref(), &build),
            source: world,
            key,
            packs,
            build,
            files,
            sources,
            base: base.file_name().map(|n| n.to_string_lossy().into_owned()),
        };
        host_runtime::write_json(&folder.join("publication.json"), &publication)?;
        doc["server"]["world_pack_path"] = value(pack.to_string_lossy().as_ref());
        doc["server"]["world_base_sql"] = value(retained.to_string_lossy().as_ref());
        let mut patches = toml_edit::Array::new();
        for (json, path) in &retained_patches {
            patches.push(format!(
                "{}{}",
                if *json { "json:" } else { "" },
                path.to_string_lossy()
            ));
        }
        patches.push(sql.to_string_lossy().as_ref());
        doc["server"]["world_base_patches"] = value(patches);
        if doc.get("dat_overlay").is_none() {
            doc["dat_overlay"] = toml_edit::Item::Table(toml_edit::Table::new());
        }
        if !doc["dat_overlay"].is_table() {
            return Err("dat_overlay must be a table.".into());
        }
        for name in publication
            .files
            .keys()
            .map(String::as_str)
            .chain(["world.pack", "publication.json"])
        {
            std::fs::OpenOptions::new()
                .write(true)
                .open(folder.join(name))
                .and_then(|f| f.sync_all())
                .map_err(|e| e.to_string())?;
        }
        doc["dat_overlay"]["path"] = value(folder.join("overlay").to_string_lossy().as_ref());
        // Each publish is the revision after the last, so the server patches every Dereth
        // player to it, the local one too.
        doc["dat_overlay"]["patching"] = value(true);
        crate::hosts::validate_config(&definition.program, dir, &doc.to_string())?;
        Ok(publication)
    })();
    match &built {
        Ok(_) => {
            prune(dir);
        }
        Err(_) => {
            let _ = std::fs::remove_dir_all(&folder);
        }
    }
    built
}

/// Publish world repository `world` (its world file) to the stopped world in `dir`, as `lyceum
/// publish` (`builder`) builds it at its newest layer, over `land` when it is built on a converted
/// one: the world pack and the overlay the server streams to every Dereth player, numbered from the
/// repository's ledger. Whoever publishes from Lyceum is the world's author, so content the ledger
/// has no generation for yet is numbered there, a line to commit with the world. The world plays
/// the repository's era and calendar from then on.
///
/// # Errors
/// A build that fails (the world as it was is kept), or a configuration the server refuses.
fn publish_repository(
    dir: &Path,
    world: &Path,
    builder: &Path,
    land: Option<&Path>,
    settings: &host_config::Settings,
    mut doc: DocumentMut,
    server: &Path,
) -> Result<Publication, String> {
    use std::ffi::OsStr;
    let source = std::fs::read_to_string(world).map_err(|e| e.to_string())?;
    let sources = crate::lyceum_world::digest(world)?;
    let header = crate::lyceum_world::header(world);
    let root = world.parent().ok_or("Missing world folder")?;
    let key = header
        .key
        .or_else(|| root.file_name().map(|n| n.to_string_lossy().into_owned()))
        .ok_or("The world has no key.")?;
    let packs = header
        .folders
        .iter()
        .filter_map(|f| f.strip_prefix(root).ok())
        .map(|f| f.to_string_lossy().replace('\\', "/"))
        .collect();
    let last_folder = last_publication(dir, &key);
    let last_published: Option<Publication> = last_folder
        .as_ref()
        .and_then(|p| std::fs::read(p.join("publication.json")).ok())
        .and_then(|b| serde_json::from_slice(&b).ok());
    let tools = server.parent().ok_or("Missing runtime folder")?;
    let folder = new_snapshot(dir)?;
    let built = (|| -> Result<Publication, String> {
        if let Some(last) = &last_folder {
            follow_published(last, &folder)?;
        }
        let mut args = vec![
            OsStr::new("publish"),
            world.as_os_str(),
            OsStr::new("--dats"),
            settings.dats.as_os_str(),
            OsStr::new("--out"),
            folder.as_os_str(),
            OsStr::new("--number"),
            OsStr::new("--empyrean"),
            tools.as_os_str(),
        ];
        if let Some(land) = land {
            args.extend([OsStr::new("--on"), land.as_os_str()]);
        }
        run(builder, &args, dir)?;
        if std::fs::read_to_string(world).map_err(|e| e.to_string())? != source
            || crate::lyceum_world::digest(world)? != sources
        {
            return Err(
                "The world changed during publication. Save and close the editor, then retry."
                    .into(),
            );
        }
        let pack = folder.join("world.pack");
        let mut files = BTreeMap::new();
        inventory(&folder, &folder.join("overlay"), &mut files)?;
        files.insert("world.pack".into(), digest(&pack)?);
        let build = format!(
            "{:x}",
            Sha256::digest(serde_json::to_vec(&files).map_err(|e| e.to_string())?)
        );
        let publication = Publication {
            revision: next_revision(last_published.as_ref(), &build),
            source: world.to_path_buf(),
            key,
            packs,
            build,
            files,
            sources,
            base: None,
        };
        host_runtime::write_json(&folder.join("publication.json"), &publication)?;
        // What lyceum publish says the server reads, the era and its calendar among it.
        let served = std::fs::read_to_string(folder.join("empyrean.toml"))
            .map_err(|e| e.to_string())?
            .parse::<DocumentMut>()
            .map_err(|e| e.to_string())?;
        served_config(&mut doc, dir, &folder, &served)?;
        for name in publication
            .files
            .keys()
            .map(String::as_str)
            .chain(["publication.json"])
        {
            std::fs::OpenOptions::new()
                .write(true)
                .open(folder.join(name))
                .and_then(|f| f.sync_all())
                .map_err(|e| e.to_string())?;
        }
        crate::hosts::validate_config(server, dir, &doc.to_string())?;
        Ok(publication)
    })();
    match &built {
        Ok(_) => {
            prune(dir);
        }
        Err(_) => {
            let _ = std::fs::remove_dir_all(&folder);
        }
    }
    built
}

/// Give the new snapshot `folder` what `lyceum publish` follows of the last one, `last`: the
/// overlay it served, the ledger numbering what this host has served, and the README that marks
/// a publish's folder. The publish is then the next iteration, with what changed alone in it, and
/// a player patched to the last is sent that; a folder with nothing to follow starts the numbers
/// again, and that player would be told there is nothing new. A last publish of another kind,
/// which has no such README, is not followed.
///
/// # Errors
/// A file that will not copy.
fn follow_published(last: &Path, folder: &Path) -> Result<(), String> {
    let readme = last.join("README.txt");
    if !readme.is_file() {
        return Ok(());
    }
    let mut ledgers = Vec::new();
    for entry in std::fs::read_dir(last).map_err(|e| at(last, &e))? {
        let path = entry.map_err(|e| at(last, &e))?.path();
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        if name.starts_with("served-") && name.ends_with(".tsv") {
            ledgers.push(path);
        }
    }
    for file in ledgers.iter().chain([&readme]) {
        let name = file.file_name().ok_or("A published file has no name.")?;
        std::fs::copy(file, folder.join(name)).map_err(|e| at(file, &e))?;
    }
    crate::hosts::copy_tree(&last.join("overlay"), &folder.join("overlay"))
}

/// Configuration `doc` of the world in `dir` made to play the world repository published in
/// snapshot `folder`, whose `lyceum publish` said the server reads `served`: its world pack, its
/// overlay sent to every Dereth player, and its era with its calendar.
fn served_config(
    doc: &mut DocumentMut,
    dir: &Path,
    folder: &Path,
    served: &DocumentMut,
) -> Result<(), String> {
    drop_published_inputs(doc, dir)?;
    doc["server"]["world_pack_path"] = value(folder.join("world.pack").to_string_lossy().as_ref());
    if doc.get("dat_overlay").is_none() {
        doc["dat_overlay"] = toml_edit::Item::Table(toml_edit::Table::new());
    }
    if !doc["dat_overlay"].is_table() {
        return Err("dat_overlay must be a table.".into());
    }
    doc["dat_overlay"]["path"] = value(folder.join("overlay").to_string_lossy().as_ref());
    // The land is streamed to every Dereth player: patching stays on.
    doc["dat_overlay"]["patching"] = value(true);
    if let Some(era) = served.get("era").and_then(toml_edit::Item::as_table) {
        if !doc.get("era").is_some_and(toml_edit::Item::is_table) {
            doc["era"] = toml_edit::Item::Table(toml_edit::Table::new());
        }
        for (k, v) in era {
            doc["era"][k] = v.clone();
        }
    }
    Ok(())
}

/// Take from configuration `doc` of the world in `dir` the inputs of a world database published
/// to it before (`world_base_sql` and `world_base_patches` in its `published` folder), from which a
/// server update would rebuild that world in place of the one it plays.
fn drop_published_inputs(doc: &mut DocumentMut, dir: &Path) -> Result<(), String> {
    let published = dir.join("published");
    let inside = |path: &str| {
        let path = path.strip_prefix("json:").unwrap_or(path);
        resolved(dir, path).starts_with(&published)
    };
    if !doc.contains_key("server") {
        doc["server"] = toml_edit::Item::Table(toml_edit::Table::new());
    }
    let server = doc["server"]
        .as_table_like_mut()
        .ok_or("server must be a table.")?;
    if server
        .get("world_base_sql")
        .and_then(toml_edit::Item::as_str)
        .is_some_and(inside)
    {
        server.remove("world_base_sql");
    }
    if let Some(patches) = server
        .get_mut("world_base_patches")
        .and_then(toml_edit::Item::as_array_mut)
    {
        patches.retain(|p| !p.as_str().is_some_and(inside));
        if patches.is_empty() {
            server.remove("world_base_patches");
        }
    }
    Ok(())
}

// ----- Athenaeum worlds, published to Yalain worlds ----------------------------------------------

/// The folder of a snapshot a published Athenaeum world is served from.
const SERVED: &str = "world";

/// The world file an Athenaeum world `world` names: `world` itself when it is a `world.toml`, else
/// the one in that folder.
#[must_use]
pub fn athenaeum_world_file(world: &Path) -> PathBuf {
    if world.file_name().is_some_and(|n| n == "world.toml") {
        world.to_path_buf()
    } else {
        world.join("world.toml")
    }
}

/// The world database `[server] world_database_path` names in the Yalain configuration `doc`, when
/// it names a folder (empty and `pinned` are Yalain's own release).
fn served_database(doc: &DocumentMut) -> Option<String> {
    doc.get("server")?
        .get("world_database_path")?
        .as_str()
        .map(str::trim)
        .filter(|p| !p.is_empty() && *p != "pinned")
        .map(str::to_owned)
}

/// The snapshot the Yalain world in `dir` serves and its publication, when it serves a published
/// Athenaeum world: one whose world database is a snapshot's served folder in its own `published`
/// folder. A database named anywhere else is the world's own, not a publication.
fn selected_athenaeum(dir: &Path) -> Option<(PathBuf, Publication)> {
    let text = std::fs::read_to_string(dir.join(crate::host_yalain::CONFIG)).ok()?;
    let doc = text.parse::<DocumentMut>().ok()?;
    let served = resolved(dir, &served_database(&doc)?);
    let folder = served.parent()?.canonicalize().ok()?;
    let root = dir.join("published").canonicalize().ok()?;
    if !folder.starts_with(root) {
        return None;
    }
    let publication =
        serde_json::from_slice(&std::fs::read(folder.join("publication.json")).ok()?).ok()?;
    Some((folder, publication))
}

/// The folder of an Athenaeum world that holds its overlay, the data files its clearings and shops
/// change, which Yalain reads in the world's folder.
pub(crate) const ATHENAEUM_OVERLAY: &str = "overlay";

/// Copy the Athenaeum world whose world file is `world` into `to`: its world file, its ids
/// (`world.lock`) and each of its packs' folders, its rows. Its playtest, build and characters stay
/// behind, and so does its overlay ([`ATHENAEUM_OVERLAY`]), which each copy takes as it needs:
/// Publish's is built after the one players were last sent, and Export For takes the world's own.
pub(crate) fn copy_athenaeum_world(world: &Path, to: &Path) -> Result<(), String> {
    std::fs::create_dir_all(to).map_err(|e| e.to_string())?;
    let from = world.parent().ok_or("Missing world folder")?;
    std::fs::copy(world, to.join("world.toml")).map_err(|e| e.to_string())?;
    if from.join("world.lock").is_file() {
        std::fs::copy(from.join("world.lock"), to.join("world.lock")).map_err(|e| e.to_string())?;
    }
    for pack in crate::lyceum_world::header(world).folders {
        let name = pack
            .strip_prefix(from)
            .map_err(|_| "A pack of the world is outside its folder.")?;
        if !pack.is_dir() {
            return Err(format!("The world's pack {} is not there.", name.display()));
        }
        crate::hosts::copy_tree(&pack, &to.join(name))?;
    }
    Ok(())
}

/// The release of the world database an Athenaeum world's file `text` lies over, when it names one
/// (`[base] version`); none for the release Yalain pins.
pub(crate) fn athenaeum_base(text: &str) -> Option<String> {
    let doc = text.parse::<DocumentMut>().ok()?;
    doc.get("base")?
        .get("version")?
        .as_str()
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .map(str::to_owned)
}

/// Run Yalain `program` in `dir` with `args`, saying what it said when it fails.
pub(crate) fn run_yalain(
    program: &Path,
    args: &[&std::ffi::OsStr],
    dir: &Path,
) -> Result<(), String> {
    let out = components::command(program)
        .args(args)
        .current_dir(dir)
        .stdin(std::process::Stdio::null())
        .output()
        .map_err(|e| format!("Could not run Yalain: {e}"))?;
    if out.status.success() {
        return Ok(());
    }
    let said = String::from_utf8_lossy(&out.stderr);
    let said = said
        .lines()
        .rev()
        .find(|l| !l.trim().is_empty())
        .unwrap_or("");
    Err(said.trim().trim_start_matches("yalain: ").to_owned())
}

/// Publish the Athenaeum world `world` (its folder or its `world.toml`) to the stopped Yalain world
/// in `dir`, run by Yalain `yalain`: the revision after its last publish there when its sources
/// changed. Its sources are copied into the next snapshot's served folder, the release of the
/// world database it names fetched when it names one, and the copy compiled against the world's
/// data set as the server will (a world that does not compile is refused, the world untouched);
/// then the world's configuration names it. The newest [`KEPT_SNAPSHOTS`] are kept.
///
/// # Errors
/// A running world, an Athenaeum world that is not there or does not compile, in words for a
/// person.
pub fn publish_athenaeum(dir: &Path, world: &Path, yalain: &Path) -> Result<Publication, String> {
    use std::ffi::OsStr;
    let guard = std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .open(dir.join("run.lock"))
        .map_err(|e| e.to_string())?;
    guard
        .try_lock()
        .map_err(|_| "Stop the world before publishing.")?;
    let settings = crate::host_yalain::read(dir)?;
    let world = athenaeum_world_file(world)
        .canonicalize()
        .map_err(|_| "That Athenaeum world is gone.")?;
    let source = std::fs::read_to_string(&world).map_err(|e| e.to_string())?;
    let source_doc = source.parse::<DocumentMut>().map_err(|e| e.to_string())?;
    let key = source_doc
        .get("key")
        .and_then(|v| v.as_str())
        .ok_or("The world has no key.")?
        .to_owned();
    let packs: Vec<String> = source_doc
        .get("packs")
        .and_then(|v| v.as_array())
        .map(|a| {
            a.iter()
                .filter_map(|v| v.as_str())
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default();
    let base = athenaeum_base(&source);
    // A world that keeps its world database in its own folder has the base fetched there, and
    // names it; any other finds it in the player's cache.
    let own = crate::host_yalain::keeps_own_world_database(dir);
    let own_base = if own {
        let tag = crate::host_yalain::fetch_release(yalain, dir, base.as_deref())
            .map_err(|e| format!("The world database the world lies over: {e}"))?
            .ok_or("Yalain did not say which world database it fetched.")?;
        Some(dir.join(crate::host_yalain::OWN_DATABASE).join(tag))
    } else {
        if let Some(version) = &base {
            run_yalain(
                yalain,
                &[
                    OsStr::new("world"),
                    OsStr::new("fetch"),
                    OsStr::new("--version"),
                    OsStr::new(version),
                ],
                dir,
            )
            .map_err(|e| {
                format!("Could not get the world database {version} the world lies over: {e}")
            })?;
        }
        None
    };
    let sources = crate::lyceum_world::digest(&world)?;
    let last_folder = last_publication(dir, &key);
    let last_published: Option<Publication> = last_folder
        .as_ref()
        .and_then(|p| std::fs::read(p.join("publication.json")).ok())
        .and_then(|b| serde_json::from_slice(&b).ok());
    let root = dir.join("published");
    std::fs::create_dir_all(&root).map_err(|e| e.to_string())?;
    let first = snapshots(dir).first().map_or(0, |(n, _)| n + 1);
    let folder = (first..first.saturating_add(10_000))
        .find_map(|n| {
            let p = root.join(format!("snapshot-{n}"));
            match std::fs::create_dir(&p) {
                Ok(()) => Some(Ok(p)),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => None,
                Err(e) => Some(Err(e.to_string())),
            }
        })
        .ok_or("Too many retained snapshots.")??;
    let built = (|| -> Result<Publication, String> {
        let served = folder.join(SERVED);
        copy_athenaeum_world(&world, &served)?;
        // The overlay players were last sent, which this host built: the compile's is the next
        // revision of it.
        if let Some(last) = last_folder
            .as_ref()
            .map(|p| p.join(SERVED).join(ATHENAEUM_OVERLAY))
            .filter(|p| p.is_dir())
        {
            crate::hosts::copy_tree(&last, &served.join(ATHENAEUM_OVERLAY))?;
        }
        if crate::lyceum_world::digest(&world)? != sources {
            return Err(
                "The world changed during publication. Save in Athenaeum, then retry.".into(),
            );
        }
        // Compiled as the server compiles it at its start, so a world that would not start it is
        // refused here; the tables written for that are not kept. The compile builds the world's
        // overlay in the served folder, over the world's own data set.
        let compiled = folder.join("compiled");
        let mut compile = vec![
            OsStr::new("world"),
            OsStr::new("compile"),
            OsStr::new("--dats"),
            settings.dats.as_os_str(),
            OsStr::new("--world-db"),
            served.as_os_str(),
            OsStr::new("--out"),
            compiled.as_os_str(),
        ];
        if let Some(own) = &own_base {
            compile.extend([OsStr::new("--world-base"), own.as_os_str()]);
        }
        let checked = run_yalain(yalain, &compile, dir);
        let _ = std::fs::remove_dir_all(&compiled);
        checked.map_err(|e| format!("The world does not compile: {e}"))?;
        let mut files = BTreeMap::new();
        inventory(&folder, &served, &mut files)?;
        let build = format!(
            "{:x}",
            Sha256::digest(serde_json::to_vec(&files).map_err(|e| e.to_string())?)
        );
        let publication = Publication {
            revision: next_revision(last_published.as_ref(), &build),
            source: world.clone(),
            key,
            packs,
            build,
            files,
            sources,
            base: base.clone(),
        };
        host_runtime::write_json(&folder.join("publication.json"), &publication)?;
        let config = std::fs::read_to_string(dir.join(crate::host_yalain::CONFIG))
            .map_err(|e| e.to_string())?;
        let mut doc = config.parse::<DocumentMut>().map_err(|e| e.to_string())?;
        if doc.get("server").is_none() {
            doc["server"] = toml_edit::Item::Table(toml_edit::Table::new());
        }
        if !doc["server"].is_table() {
            return Err("server must be a table.".into());
        }
        doc["server"]["world_database_path"] = value(served.to_string_lossy().as_ref());
        // A release the world followed by its tag gives way: Yalain takes one or the other.
        if let Some(server) = doc["server"].as_table_like_mut() {
            server.remove("world_database");
            server.remove("world_database_sha256");
        }
        if let Some(tag) = own_base.as_deref().and_then(Path::file_name) {
            doc["server"]["world_base_path"] = value(format!(
                "{}/{}",
                crate::host_yalain::OWN_DATABASE,
                tag.to_string_lossy()
            ));
        }
        crate::host_yalain::keep_config(dir, &doc.to_string())?;
        Ok(publication)
    })();
    match &built {
        Ok(_) => {
            prune(dir);
        }
        Err(_) => {
            let _ = std::fs::remove_dir_all(&folder);
        }
    }
    built
}

/// Put the stopped Yalain world in `dir` back on the world database its Yalain pins, so it no
/// longer plays the Athenaeum world published to it. The published snapshots stay on disk.
///
/// # Errors
/// A world that is running, or a configuration that does not read.
pub fn unpublish_athenaeum(dir: &Path) -> Result<(), String> {
    let guard = std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .open(dir.join("run.lock"))
        .map_err(|e| e.to_string())?;
    guard
        .try_lock()
        .map_err(|_| "Stop the world before it stops playing the Athenaeum world.")?;
    let config =
        std::fs::read_to_string(dir.join(crate::host_yalain::CONFIG)).map_err(|e| e.to_string())?;
    let mut doc = config.parse::<DocumentMut>().map_err(|e| e.to_string())?;
    if let Some(server) = doc
        .get_mut("server")
        .and_then(toml_edit::Item::as_table_like_mut)
    {
        server.remove("world_database_path");
        server.remove("world_base_path");
    }
    crate::host_yalain::keep_config(dir, &doc.to_string())?;
    // A world that keeps its world database in its own folder serves its pin from there again.
    match crate::host_yalain::pinned_release(dir) {
        Some(tag) if crate::host_yalain::keeps_own_world_database(dir) => {
            crate::host_yalain::serve_own(dir, "world_database_path", &tag)
        }
        _ => Ok(()),
    }
}

/// Puts the stopped world in `dir` back on its era's world database with no data overlay, so it no
/// longer plays the Lyceum world it was published as and its era and game data may change again.
/// The published snapshots stay on disk. This locks the stopped host.
///
/// # Errors
/// A world that is running, or a configuration the server refuses.
pub fn unpublish(dir: &Path) -> Result<(), String> {
    let guard = std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .open(dir.join("run.lock"))
        .map_err(|e| e.to_string())?;
    guard
        .try_lock()
        .map_err(|_| "Stop the world before it stops playing the Lyceum world.")?;
    let definition = host_runtime::read_definition(dir)?;
    let config = std::fs::read_to_string(dir.join("empyrean.toml")).map_err(|e| e.to_string())?;
    let doc = config.parse::<DocumentMut>().map_err(|e| e.to_string())?;
    if let Some(why) = content_overlay_refusal(&doc, "Going back to the standard world") {
        return Err(why);
    }
    crate::hosts::validate_config(&definition.program, dir, &unpublished(&config, dir)?)
}

/// The configuration `config` of the world in `dir` with its publication taken away: its era's
/// world database, no data overlay, and none of the published world database's own inputs.
fn unpublished(config: &str, dir: &Path) -> Result<String, String> {
    let mut doc = config.parse::<DocumentMut>().map_err(|e| e.to_string())?;
    let era = host_config::Settings::from_config(config)?.era;
    drop_published_inputs(&mut doc, dir)?;
    doc["server"]["world_pack_path"] = value(host_config::era_pack(&era));
    if let Some(overlay) = doc
        .get_mut("dat_overlay")
        .and_then(toml_edit::Item::as_table_like_mut)
    {
        overlay.remove("path");
        overlay.remove("patching");
        if overlay.is_empty() {
            doc.remove("dat_overlay");
        }
    }
    Ok(doc.to_string())
}

/// Keep `from` at `to` as a second name for the same file where the file system allows, else as
/// a copy: a snapshot holds its world database dump without another copy of its bytes.
fn keep(from: &Path, to: &Path) -> Result<(), String> {
    std::fs::hard_link(from, to)
        .or_else(|_| std::fs::copy(from, to).map(|_| ()))
        .map_err(|e| e.to_string())
}

fn superseded_patch(path: &Path, previous: Option<&Path>) -> Result<bool, String> {
    let Some(previous) = previous else {
        return Ok(false);
    };
    Ok(path.canonicalize().map_err(|e| e.to_string())?
        == previous.canonicalize().map_err(|e| e.to_string())?)
}

fn player_worlds(root: &Path) -> Result<BTreeMap<String, String>, String> {
    match std::fs::read(root.join("host-worlds.json")) {
        Ok(bytes) => serde_json::from_slice(&bytes)
            .map_err(|e| format!("The list of the worlds you host is damaged: {e}")),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(BTreeMap::new()),
        Err(e) => Err(e.to_string()),
    }
}
pub fn register_player(root: &Path, id: &str, slug: &str) -> Result<(), String> {
    let mut worlds = player_worlds(root)?;
    worlds.insert(slug.into(), id.into());
    host_runtime::write_json(&root.join("host-worlds.json"), &worlds)
}

/// The world in the list named `from` is named `to` now.
///
/// # Errors
/// A list that does not read or cannot be written.
pub fn rename_player(root: &Path, from: &str, to: &str) -> Result<(), String> {
    let mut worlds = player_worlds(root)?;
    if let Some(id) = worlds.remove(from) {
        worlds.insert(to.into(), id);
        host_runtime::write_json(&root.join("host-worlds.json"), &worlds)?;
    }
    Ok(())
}

pub fn forget_player(root: &Path, slug: &str) -> Result<(), String> {
    let mut worlds = player_worlds(root)?;
    if worlds.remove(slug).is_some() {
        host_runtime::write_json(&root.join("host-worlds.json"), &worlds)?;
    }
    Ok(())
}

/// Forget every world in the list that is the server `id`, as the server is deleted.
pub fn forget_host(root: &Path, id: &str) -> Result<(), String> {
    let mut worlds = player_worlds(root)?;
    let before = worlds.len();
    worlds.retain(|_, host| host != id);
    if worlds.len() != before {
        host_runtime::write_json(&root.join("host-worlds.json"), &worlds)?;
    }
    Ok(())
}

fn verify_files(folder: &Path, publication: &Publication) -> Result<(), String> {
    let build = format!(
        "{:x}",
        Sha256::digest(serde_json::to_vec(&publication.files).map_err(|e| e.to_string())?)
    );
    if build != publication.build {
        return Err("The published manifest is damaged.".into());
    }
    for (name, expected) in &publication.files {
        let path = Path::new(name);
        if path
            .components()
            .any(|c| !matches!(c, std::path::Component::Normal(_)))
        {
            return Err("Invalid published content path.".into());
        }
        let file = folder.join(path);
        if !file
            .canonicalize()
            .map_err(|e| at(&file, &e))?
            .starts_with(folder.canonicalize().map_err(|e| at(folder, &e))?)
            || digest(&file)? != *expected
        {
            return Err("The published snapshot changed. Publish it again before playing.".into());
        }
    }
    Ok(())
}

/// The folder the local Dereth client keeps what the world in `dir` patches it with, for the
/// Lyceum world `key` over the data files `dats`: one for each, so another world's overlay, or
/// one over other files, is never in it.
fn patch_folder(dir: &Path, key: &str, dats: &Path) -> PathBuf {
    let name: String = key
        .chars()
        .take(40)
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    let mut hash = Sha256::new();
    hash.update(key.as_bytes());
    hash.update([0]);
    hash.update(dats.to_string_lossy().as_bytes());
    let digest = format!("{:x}", hash.finalize());
    dir.join("client-overlays")
        .join(format!("{name}-{}", &digest[..12]))
}

#[derive(Debug)]
pub struct PlayInputs {
    /// The data files the world plays, and its era.
    pub dats: PathBuf,
    pub era: String,
    pub args: Vec<String>,
    pub host: String,
    pub port: u16,
    /// The published Lyceum world's name, which its data overlay names, when the world plays one.
    pub world_key: Option<String>,
}

impl PlayInputs {
    /// The data folders the Dereth client plays the world with, by the client's own rule
    /// ([`choices::dat_dirs_for`]): the world's own files for the kind its era is drawn from, and
    /// the player's chosen set, `modern` or `classic`, for the other.
    ///
    /// # Errors
    /// A set the era needs that the player has not chosen, in words for a person.
    pub fn client_dats(
        &self,
        modern: Option<&Path>,
        classic: Option<&Path>,
    ) -> Result<choices::DatDirs, String> {
        let world = dereth_launch::World {
            era: Some(self.era.clone()),
            ..dereth_launch::World::default()
        };
        let (modern, classic) = match choices::required_set_for(&world) {
            SetKind::Classic => (modern, Some(self.dats.as_path())),
            SetKind::Modern | SetKind::Auberean => (Some(self.dats.as_path()), classic),
        };
        choices::dat_dirs_for(&world, modern, classic).map_err(|e| e.to_string())
    }
}

/// Set the era of each of the player's worlds that is a Dereth world this launcher hosts to the
/// one its settings give (`[era] profile`): it says it when asked, and says nothing while it is
/// stopped, so the list would not know it then. Whether any changed.
pub fn sync_hosted_eras(root: &Path, state: &mut dereth_launch::state::LauncherState) -> bool {
    let Ok(worlds) = player_worlds(root) else {
        return false;
    };
    let mut changed = false;
    for (slug, id) in worlds {
        if id.is_empty() || !id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-') {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(root.join("hosts").join(&id).join("empyrean.toml"))
        else {
            continue;
        };
        let Ok(settings) = host_config::Settings::from_config(&text) else {
            continue;
        };
        let now = state
            .custom_worlds
            .iter()
            .find(|w| w.slug == slug)
            .and_then(|w| w.era.clone());
        if now.as_deref() != Some(settings.era.as_str())
            && state.set_custom_world_era(&slug, Some(&settings.era))
        {
            changed = true;
        }
    }
    changed
}

/// The folder of the Yalain world this launcher hosts for the player's world `slug`, in the
/// launcher's data folder `root`, when the player's world is one of those.
#[must_use]
pub fn hosted_yalain(root: &Path, slug: &str) -> Option<PathBuf> {
    let worlds = player_worlds(root).ok()?;
    let id = worlds.get(slug)?;
    if id.is_empty() || !id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-') {
        return None;
    }
    let dir = root.join(crate::hosts::AUBEREAN_HOSTS).join(id);
    dir.is_dir().then_some(dir)
}

/// What this launcher knows of a world it hosts, from the world's own folder, while the world
/// itself may say nothing (it is stopped, or does not answer the status ping).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hosted {
    /// How its server is, as its supervisor says ([`host_runtime::status`]).
    pub phase: String,
    /// The players on it, as its supervisor last counted them while it runs.
    pub players: Option<u32>,
    /// The era its settings give (`[era] profile`); `None` for a Yalain world, which has only the
    /// end of retail.
    pub era: Option<String>,
    /// The month of the game it plays, once a release has named it.
    pub month: Option<Month>,
    /// The rules it plays, as the list of worlds names them: a Yalain world's `[server] ruleset`;
    /// `PvE` for an Empyrean world, whose settings never turn player killing on (only an admin
    /// can, in the world).
    pub ruleset: Option<String>,
    /// An Empyrean world updates a retail client's data files (`[ddd] enable_dat_patching`).
    pub patches: bool,
}

/// Each of the player's worlds that is one this launcher hosts, in the launcher's data folder
/// `root`, by its slug in the list: how it is, and its era and rules, from its folder.
#[must_use]
pub fn hosted_worlds(root: &Path) -> BTreeMap<String, Hosted> {
    let Ok(worlds) = player_worlds(root) else {
        return BTreeMap::new();
    };
    let mut hosted = BTreeMap::new();
    for (slug, id) in worlds {
        if id.is_empty() || !id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-') {
            continue;
        }
        let dereth = root.join("hosts").join(&id);
        let (dir, game) = if dereth
            .join(host_runtime::config_file(Game::Dereth))
            .is_file()
        {
            (dereth, Game::Dereth)
        } else {
            (
                root.join(crate::hosts::AUBEREAN_HOSTS).join(&id),
                Game::Auberean,
            )
        };
        let Ok(settings) = host_runtime::read_settings(&dir, game) else {
            continue;
        };
        let status = host_runtime::status(&dir);
        let (era, ruleset) = match game {
            Game::Dereth => (Some(settings.era), Some("PvE")),
            Game::Auberean => (None, crate::host_yalain::listed_ruleset(&settings.ruleset)),
        };
        let month = era.as_deref();
        let month = month.and_then(|era| crate::host_world::month_played(&dir, era));
        hosted.insert(
            slug,
            Hosted {
                players: status
                    .players
                    .filter(|_| status.phase == "running")
                    .and_then(|n| u32::try_from(n).ok()),
                phase: status.phase,
                era,
                month,
                ruleset: ruleset.map(str::to_owned),
                patches: game == Game::Dereth && patches(&dir),
            },
        );
    }
    hosted
}

/// Whether the settings of the Empyrean world in the folder `dir` have it update a retail client's
/// data files.
fn patches(dir: &Path) -> bool {
    let text = std::fs::read_to_string(dir.join(host_runtime::config_file(Game::Dereth)));
    let settings = text.ok().and_then(|t| t.parse::<toml::Table>().ok());
    let says = settings
        .as_ref()
        .and_then(|s| s.get("ddd")?.get("enable_dat_patching"));
    says.and_then(toml::Value::as_bool).unwrap_or(false)
}

pub fn play_inputs(root: &Path, slug: &str) -> Result<Option<PlayInputs>, String> {
    let worlds = player_worlds(root)?;
    let Some(id) = worlds.get(slug) else {
        return Ok(None);
    };
    if id.is_empty() || !id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-') {
        return Err("Invalid world identity.".into());
    }
    let dir = root.join("hosts").join(id);
    let definition = host_runtime::read_definition(&dir)?;
    if definition.id != *id {
        return Err("The world's identity does not match its folder.".into());
    }
    if !host_runtime::active(&dir) || host_runtime::status(&dir).phase != "running" {
        return Err("Start this world and wait until it is running before playing.".into());
    }
    let file = dir.join("empyrean.toml");
    let settings = host_config::Settings::from_config(
        &std::fs::read_to_string(&file).map_err(|e| at(&file, &e))?,
    )?;
    let mut args = Vec::new();
    let mut world_key = None;
    if let Some((folder, publication)) = selected(&dir)? {
        verify_files(&folder, &publication)?;
        // The world patches the client to what it publishes; the client keeps what it is sent in
        // a folder of its own, so a later publish sends only what changed.
        let patches = patch_folder(&dir, &publication.key, &settings.dats);
        std::fs::create_dir_all(&patches).map_err(|e| at(&patches, &e))?;
        // Copies of a published overlay that earlier launchers gave the client instead.
        let _ = std::fs::remove_dir_all(dir.join("player-overlays"));
        args.extend([
            "--overlay-dat-dir".into(),
            patches.to_string_lossy().into_owned(),
        ]);
        world_key = Some(publication.key);
    }
    let host = if settings.bind == "0.0.0.0" {
        "127.0.0.1".into()
    } else {
        settings.bind
    };
    Ok(Some(PlayInputs {
        dats: settings.dats,
        era: settings.era,
        args,
        host,
        port: settings.port,
        world_key,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The copy of an Athenaeum world's rows leaves its overlay to the publish or export making it,
    /// and its playtest behind.
    #[test]
    fn an_athenaeum_world_s_rows_are_copied_without_its_overlay() {
        let root = tempfile::tempdir().unwrap();
        let world = root.path().join("world");
        for (rel, text) in [
            (
                "world.toml",
                "key = \"w\"
packs = [\"town\"]
",
            ),
            (
                "world.lock",
                "ids
",
            ),
            (
                "town/pack.toml",
                "name = \"town\"
",
            ),
            ("overlay/cell.dat", "clearings"),
            (".playtest/yalain.sqlite", "characters"),
        ] {
            let path = world.join(rel);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
        let to = root.path().join("published");
        copy_athenaeum_world(&world.join("world.toml"), &to).unwrap();
        for rel in ["world.toml", "world.lock", "town/pack.toml"] {
            assert!(to.join(rel).is_file(), "{rel}");
        }
        assert!(!to.join("overlay").exists());
        assert!(!to.join(".playtest").exists());
    }

    fn host() -> (tempfile::TempDir, PathBuf) {
        host_of("eor")
    }
    /// A stopped world of `era`, its game data the temporary folder itself.
    fn host_of(era: &str) -> (tempfile::TempDir, PathBuf) {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().join("hosts/host-test");
        std::fs::create_dir_all(&dir).unwrap();
        let settings = host_config::Settings {
            dats: root.path().to_path_buf(),
            era: era.into(),
            ..Default::default()
        };
        std::fs::write(
            dir.join("empyrean.toml"),
            settings.update_config("").unwrap(),
        )
        .unwrap();
        host_runtime::write_json(
            &dir.join("host.json"),
            &host_runtime::Definition {
                id: "host-test".into(),
                version: "1.0.0".into(),
                program: dir.join("runtime/server"),
                wrapper: dir.join("wrapper"),
                checkout: false,
                game: dereth_launch::world::Game::Dereth,
            },
        )
        .unwrap();
        (root, dir)
    }
    fn snapshot(dir: &Path) -> (PathBuf, Publication) {
        let folder = dir.join("published/snapshot-0");
        std::fs::create_dir_all(folder.join("overlay")).unwrap();
        std::fs::write(folder.join("overlay/record"), b"published").unwrap();
        std::fs::write(folder.join("world.pack"), b"pack").unwrap();
        let mut files = BTreeMap::new();
        inventory(&folder, &folder.join("overlay"), &mut files).unwrap();
        let build = format!("{:x}", Sha256::digest(serde_json::to_vec(&files).unwrap()));
        let publication = Publication {
            source: dir.join("source.toml"),
            key: "test".into(),
            build,
            files,
            ..Publication::default()
        };
        host_runtime::write_json(&folder.join("publication.json"), &publication).unwrap();
        let config = std::fs::read_to_string(dir.join("empyrean.toml")).unwrap();
        let mut doc = config.parse::<DocumentMut>().unwrap();
        doc["server"]["world_pack_path"] =
            value(folder.join("world.pack").to_string_lossy().as_ref());
        doc["dat_overlay"] = toml_edit::Item::Table(toml_edit::Table::new());
        doc["dat_overlay"]["path"] = value(folder.join("overlay").to_string_lossy().as_ref());
        std::fs::write(dir.join("empyrean.toml"), doc.to_string()).unwrap();
        (folder, publication)
    }
    /// A world repository publishes to a world of its own era (New Dereth's is no end-of-retail
    /// world) through `lyceum publish`: one built on a converted land only once Lyceum knows that
    /// land, and a failed build leaves the world as it was.
    #[test]
    fn a_world_repository_publishes_to_a_world_of_its_era_over_its_land() {
        let (_root, dir) = host_of("newdereth");
        let config = std::fs::read(dir.join("empyrean.toml")).unwrap();
        let repo = dir.join("repo");
        std::fs::create_dir_all(&repo).unwrap();
        let world = repo.join("world.toml");
        std::fs::write(
            &world,
            "key = 'nd'\nera = 'newdereth'\npacks = []\nlineage = []\n[land]\ncell_overlay_sha256 = '00'\n",
        )
        .unwrap();
        let refused = publish(&dir, &world, &dir.join("missing-builder"), None).unwrap_err();
        assert!(
            refused.starts_with("Open the world in Lyceum first"),
            "{refused}"
        );
        std::fs::write(
            &world,
            "key = 'nd'\nera = 'newdereth'\npacks = []\nlineage = []\n",
        )
        .unwrap();
        let failed = publish(&dir, &world, &dir.join("missing-builder"), None).unwrap_err();
        assert!(!failed.contains("publish only"), "{failed}");
        assert_eq!(std::fs::read(dir.join("empyrean.toml")).unwrap(), config);
        assert!(!dir.join("published/snapshot-0").exists());
    }

    /// The world plays what `lyceum publish` built: its pack, its overlay sent to every Dereth
    /// player, and its era with its calendar; a world database published to it before is no longer
    /// what a server update would rebuild.
    #[test]
    fn a_published_world_repository_is_played_with_its_era_and_overlay_sent_to_players() {
        let (_root, dir) = host();
        let folder = dir.join("published/snapshot-1");
        let mut doc = std::fs::read_to_string(dir.join("empyrean.toml"))
            .unwrap()
            .parse::<DocumentMut>()
            .unwrap();
        let old = dir.join("published/snapshot-0");
        doc["server"]["world_base_sql"] = value(old.join("base.sql").to_string_lossy().as_ref());
        let served =
            "[server]\nworld_pack_path = 'x'\n[dat_overlay]\npath = 'y'\npatching = true\n\
                      [era]\nprofile = 'newdereth'\nlaunched_at = '2026-12-01T00:00:00Z'\n"
                .parse::<DocumentMut>()
                .unwrap();
        served_config(&mut doc, &dir, &folder, &served).unwrap();
        let s = |t: &str, k: &str| doc[t][k].as_str().map(str::to_owned);
        assert_eq!(
            s("server", "world_pack_path"),
            Some(folder.join("world.pack").to_string_lossy().into_owned())
        );
        assert_eq!(
            s("dat_overlay", "path"),
            Some(folder.join("overlay").to_string_lossy().into_owned())
        );
        assert_eq!(doc["dat_overlay"]["patching"].as_bool(), Some(true));
        assert_eq!(s("era", "profile").as_deref(), Some("newdereth"));
        assert_eq!(
            s("era", "launched_at").as_deref(),
            Some("2026-12-01T00:00:00Z")
        );
        assert!(doc["server"].get("world_base_sql").is_none());
    }

    #[test]
    fn a_failed_build_keeps_the_selected_world_and_configuration_and_leaves_no_snapshot() {
        let (_root, dir) = host();
        let (_, old) = snapshot(&dir);
        let config = std::fs::read(dir.join("empyrean.toml")).unwrap();
        let world = dir.join("source.toml");
        std::fs::write(&world, "key = 'new'\npacks = []\n").unwrap();
        assert!(publish(&dir, &world, &dir.join("missing-builder"), None).is_err());
        assert_eq!(std::fs::read(dir.join("empyrean.toml")).unwrap(), config);
        assert_eq!(selected(&dir).unwrap().unwrap().1.build, old.build);
        assert!(!dir.join("published/snapshot-1").exists());
    }
    /// A Lyceum world whose world file is gone is not published, and the reason says so plainly;
    /// when it is the one the world plays was published from, it says that. The world keeps
    /// playing its published copy.
    #[test]
    fn publishing_a_world_that_is_gone_says_so() {
        let (_root, dir) = host();
        let (_, old) = snapshot(&dir);
        assert_eq!(
            gone(&dir, &old.source).as_deref(),
            Some("The Lyceum world it was published from is gone.")
        );
        assert_eq!(
            gone(&dir, &dir.join("other/world.toml")).as_deref(),
            Some("That Lyceum world is gone.")
        );
        std::fs::write(&old.source, "key = 'test'\n").unwrap();
        assert_eq!(gone(&dir, &old.source), None);
        assert_eq!(selected(&dir).unwrap().unwrap().1.build, old.build);
    }
    #[test]
    fn a_deleted_server_is_forgotten_by_the_worlds_that_played_it() {
        let (root, _dir) = host();
        register_player(root.path(), "host-test", "custom-1").unwrap();
        register_player(root.path(), "host-other", "custom-2").unwrap();
        forget_host(root.path(), "host-test").unwrap();
        assert!(play_inputs(root.path(), "custom-1").unwrap().is_none());
        assert_eq!(
            player_worlds(root.path())
                .unwrap()
                .get("custom-2")
                .map(String::as_str),
            Some("host-other")
        );
    }
    #[test]
    fn changed_content_and_manifest_paths_are_refused() {
        let (_root, dir) = host();
        let (folder, mut publication) = snapshot(&dir);
        verify_files(&folder, &publication).unwrap();
        std::fs::write(folder.join("overlay/record"), b"changed").unwrap();
        assert!(verify_files(&folder, &publication)
            .unwrap_err()
            .contains("snapshot changed"));
        publication.files.insert("../outside".into(), "hash".into());
        publication.build = format!(
            "{:x}",
            Sha256::digest(serde_json::to_vec(&publication.files).unwrap())
        );
        assert!(verify_files(&folder, &publication).is_err());
    }
    fn running(root: &Path, dir: &Path) -> std::fs::File {
        register_player(root, "host-test", "custom-1").unwrap();
        let guard = std::fs::File::create(dir.join("run.lock")).unwrap();
        guard.lock().unwrap();
        host_runtime::write_json(
            &dir.join("status.json"),
            &host_runtime::Status {
                phase: "running".into(),
                ..Default::default()
            },
        )
        .unwrap();
        guard
    }
    #[test]
    fn play_gives_the_client_a_folder_of_its_own_to_be_patched_in_and_no_copy_of_the_world() {
        let (root, dir) = host();
        let (folder, _) = snapshot(&dir);
        let _guard = running(root.path(), &dir);
        let old_copy = dir.join("player-overlays/0123");
        std::fs::create_dir_all(&old_copy).unwrap();
        let inputs = play_inputs(root.path(), "custom-1").unwrap().unwrap();
        assert_eq!(inputs.dats, root.path());
        let args = inputs.args;
        assert_eq!(args[0], "--overlay-dat-dir");
        let patches = PathBuf::from(&args[1]);
        assert!(patches.is_dir(), "made for the client");
        assert_eq!(
            std::fs::read_dir(&patches).unwrap().count(),
            0,
            "nothing copied into it"
        );
        assert!(patches.starts_with(dir.join("client-overlays")));
        assert!(!patches.starts_with(&folder), "not the published snapshot");
        assert!(!dir.join("player-overlays").exists(), "earlier copies go");
        // What the client was patched with is kept for the next play.
        std::fs::write(patches.join("overlay_portal.dat"), b"patched").unwrap();
        let again = play_inputs(root.path(), "custom-1").unwrap().unwrap();
        assert_eq!(again.args, ["--overlay-dat-dir", patches.to_str().unwrap()]);
        assert!(patches.join("overlay_portal.dat").is_file());
        // Another world, or the same world over other files, has a folder of its own.
        let other = patch_folder(&dir, "another-world", root.path());
        let elsewhere = patch_folder(&dir, "test", &root.path().join("other"));
        assert_ne!(other, patches);
        assert_ne!(elsewhere, patches);
        assert_eq!(patch_folder(&dir, "test", root.path()), patches);
    }
    /// A New Dereth world that plays the Library's New Dereth data set has published nothing: Play
    /// gives the client no folder of the world's, and the server patches it with the land as it
    /// joins. A published overlay whose files are gone is refused naming the folder it looked for.
    #[test]
    fn a_new_dereth_world_playing_the_data_set_plays_without_a_publication() {
        let (root, dir) = host_of("newdereth");
        let set = root
            .path()
            .join("library")
            .join(dereth_launch::newdereth::FOLDER);
        let land = set.join(dereth_launch::newdereth::OVERLAY);
        std::fs::create_dir_all(&land).unwrap();
        std::fs::write(set.join(dereth_launch::newdereth::MARKER), "{}").unwrap();
        let config = std::fs::read_to_string(dir.join("empyrean.toml")).unwrap();
        let config = host_config::with_data_set(&config, &dir, Some(&land)).unwrap();
        std::fs::write(dir.join("empyrean.toml"), &config).unwrap();
        let _guard = running(root.path(), &dir);
        assert!(!dir.join("published").exists(), "never published");
        assert!(selected(&dir).unwrap().is_none());
        let inputs = play_inputs(root.path(), "custom-1").unwrap().unwrap();
        assert_eq!(inputs.era, "newdereth");
        assert!(inputs.args.is_empty(), "{:?}", inputs.args);
        assert_eq!(inputs.world_key, None);
        // An overlay under `published/` that is not there names what is missing.
        let mut doc = config.parse::<DocumentMut>().unwrap();
        doc["dat_overlay"]["path"] = value("published/snapshot-0/overlay");
        std::fs::write(dir.join("empyrean.toml"), doc.to_string()).unwrap();
        let refused = play_inputs(root.path(), "custom-1").unwrap_err();
        let looked_for = root
            .path()
            .join("hosts")
            .join("host-test")
            .join("published");
        assert!(
            refused.starts_with(&format!("{}: ", looked_for.display())),
            "{refused}"
        );
    }
    /// An empty snapshot folder `n`, published as the world `key`.
    fn numbered(dir: &Path, n: u32, key: &str) -> PathBuf {
        let folder = dir.join(format!("published/snapshot-{n}"));
        std::fs::create_dir_all(folder.join("overlay")).unwrap();
        host_runtime::write_json(
            &folder.join("publication.json"),
            &Publication {
                source: dir.join("source.toml"),
                key: key.into(),
                ..Publication::default()
            },
        )
        .unwrap();
        folder
    }
    /// Point the world in `dir` at the snapshot `folder`.
    fn select(dir: &Path, folder: &Path) {
        let config = std::fs::read_to_string(dir.join("empyrean.toml")).unwrap();
        let mut doc = config.parse::<DocumentMut>().unwrap();
        doc["dat_overlay"] = toml_edit::Item::Table(toml_edit::Table::new());
        doc["dat_overlay"]["path"] = value(folder.join("overlay").to_string_lossy().as_ref());
        std::fs::write(dir.join("empyrean.toml"), doc.to_string()).unwrap();
    }
    #[test]
    fn publishing_keeps_the_three_newest_snapshots_and_never_the_one_the_world_plays() {
        let (_root, dir) = host();
        let folders: Vec<PathBuf> = (0..6).map(|n| numbered(&dir, n, "test")).collect();
        // An old snapshot is the one played: it stays with the newest three.
        select(&dir, &folders[1]);
        let removed = prune(&dir);
        assert_eq!(removed, [folders[2].clone(), folders[0].clone()]);
        let left: Vec<u32> = snapshots(&dir).into_iter().map(|(n, _)| n).collect();
        assert_eq!(left, [5, 4, 3, 1]);
        // The newest is played: the rest go.
        select(&dir, &folders[5]);
        assert_eq!(prune(&dir), [folders[1].clone()]);
        let left: Vec<u32> = snapshots(&dir).into_iter().map(|(n, _)| n).collect();
        assert_eq!(left, [5, 4, 3]);
        assert_eq!(prune(&dir), Vec::<PathBuf>::new(), "three are kept");
    }
    /// Each publish of a Lyceum world on a world is numbered: the first 1, and each after it the
    /// next when it builds something else, or the same number when it builds what the last did. A
    /// publish counted before publishes were counted is the first.
    #[test]
    fn each_publish_that_builds_something_new_is_the_next_revision() {
        assert_eq!(next_revision(None, "a"), 1);
        let last = Publication {
            build: "a".into(),
            revision: 4,
            ..Publication::default()
        };
        assert_eq!(next_revision(Some(&last), "b"), 5);
        assert_eq!(next_revision(Some(&last), "a"), 4, "nothing new");
        let uncounted = Publication {
            build: "a".into(),
            ..Publication::default()
        };
        assert_eq!(next_revision(Some(&uncounted), "b"), 2);
        assert_eq!(next_revision(Some(&uncounted), "a"), 1);
        // What a publication made before these were kept reads as such.
        let old: Publication = serde_json::from_str(
            r#"{"source":"w.toml","key":"k","packs":[],"build":"a","files":{}}"#,
        )
        .unwrap();
        assert_eq!(
            (old.revision, old.sources.as_str(), old.base),
            (0, "", None)
        );
    }
    #[test]
    fn a_world_published_again_follows_its_own_newest_snapshot() {
        let (_root, dir) = host();
        assert_eq!(last_publication(&dir, "test"), None, "never published");
        let older = numbered(&dir, 3, "test");
        numbered(&dir, 2, "test");
        assert_eq!(last_publication(&dir, "test"), Some(older.clone()));
        // Another Lyceum world published since is not followed.
        numbered(&dir, 4, "another-world");
        assert_eq!(last_publication(&dir, "test"), Some(older));
        let newest = numbered(&dir, 10, "test");
        assert_eq!(last_publication(&dir, "test"), Some(newest));
        assert_eq!(snapshots(&dir)[0].0, 10, "numbered newest first");
    }
    /// A `lyceum` that lists its output folder as it is given it, in `given.txt` beside itself,
    /// and fails.
    fn listing_builder(dir: &Path) -> PathBuf {
        if cfg!(windows) {
            let p = dir.join("lyceum.cmd");
            std::fs::write(&p, "@dir /b \"%~6\" > \"%~dp0given.txt\"\r\n@exit /b 1\r\n").unwrap();
            return p;
        }
        let p = dir.join("lyceum");
        std::fs::write(
            &p,
            "#!/bin/sh\nls \"$6\" > \"$(dirname \"$0\")/given.txt\"\nexit 1\n",
        )
        .unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        p
    }

    /// A world repository's next publish has the last one's overlay and ledger to follow, so its
    /// changed records are the next iteration and reach the players patched to the last. One
    /// published before by something else has nothing to follow.
    #[test]
    fn a_world_repository_published_again_is_given_the_last_overlay_and_its_numbers() {
        let (_root, dir) = host_of("newdereth");
        let repo = dir.join("repo");
        std::fs::create_dir_all(&repo).unwrap();
        let world = repo.join("world.toml");
        std::fs::write(
            &world,
            "key = 'test'\nera = 'newdereth'\npacks = []\nlineage = []\n",
        )
        .unwrap();
        let builder = listing_builder(&dir);
        let given = || {
            publish(&dir, &world, &builder, None).unwrap_err();
            let text = std::fs::read_to_string(dir.join("given.txt")).unwrap();
            let mut names: Vec<String> = text.split_whitespace().map(str::to_owned).collect();
            names.sort();
            names
        };
        let last = numbered(&dir, 0, "test");
        std::fs::write(last.join("served-nd-land-1.tsv"), b"digest\tgeneration\n").unwrap();
        std::fs::write(last.join("world.pack"), b"pack").unwrap();
        assert_eq!(given(), Vec::<String>::new());
        std::fs::write(last.join("README.txt"), b"A world repository published").unwrap();
        assert_eq!(given(), ["README.txt", "overlay", "served-nd-land-1.tsv"]);
        assert_eq!(snapshots(&dir).len(), 1, "a failed publish leaves nothing");
    }
    #[test]
    fn a_world_with_a_content_overlay_neither_publishes_nor_goes_back_and_says_why() {
        let (_root, dir) = host();
        let (folder, _) = snapshot(&dir);
        let config = std::fs::read_to_string(dir.join("empyrean.toml")).unwrap();
        let mut doc = config.parse::<DocumentMut>().unwrap();
        doc["server"]["world_overlay_path"] = value("content.overlay");
        std::fs::write(dir.join("empyrean.toml"), doc.to_string()).unwrap();
        let config = std::fs::read(dir.join("empyrean.toml")).unwrap();
        let world = dir.join("source.toml");
        std::fs::write(&world, "key = 'test'\npacks = []\n").unwrap();
        let e = publish(&dir, &world, &dir.join("missing-builder"), None).unwrap_err();
        assert!(
            e.starts_with("Publishing would replace the world database")
                && e.contains("world_overlay_path")
                && e.contains("empyrean-import --overlay"),
            "{e}"
        );
        let e = unpublish(&dir).unwrap_err();
        assert!(
            e.starts_with("Going back to the standard world would replace")
                && e.contains("Remove world_overlay_path"),
            "{e}"
        );
        // Nothing changed: the configuration, the world it plays, and no new snapshot.
        assert_eq!(std::fs::read(dir.join("empyrean.toml")).unwrap(), config);
        assert_eq!(
            selected(&dir).unwrap().unwrap().0,
            folder.canonicalize().unwrap()
        );
        assert_eq!(snapshots(&dir).len(), 1);
        // An empty path is no content overlay.
        let mut doc = String::from_utf8(config)
            .unwrap()
            .parse::<DocumentMut>()
            .unwrap();
        doc["server"]["world_overlay_path"] = value("");
        assert_eq!(content_overlay_refusal(&doc, "Publishing"), None);
    }
    /// A world imported from an ACE server keeps the world that came with it: a Lyceum world is
    /// published to another, which is said before anything is built.
    #[test]
    fn a_world_imported_from_ace_takes_no_lyceum_world() {
        let (_root, dir) = host();
        let config = "[server]\nworld_pack_path = \"world.pack\"\nworld_overlay_path = \"./overlay.sqlite\"\n";
        std::fs::write(dir.join("empyrean.toml"), config).unwrap();
        let imported = crate::host_world::Record {
            from_ace: Some("ACE-World v0.9.281".into()),
            ..Default::default()
        };
        crate::host_world::save(&dir, &imported).unwrap();
        let world = dir.join("source.toml");
        std::fs::write(&world, "key = 'test'\npacks = []\n").unwrap();
        let why = publish(&dir, &world, &dir.join("missing-builder"), None).unwrap_err();
        assert_eq!(
            why,
            "This world keeps the world your ACE server had. Publish to another world."
        );
        assert_eq!(
            std::fs::read_to_string(dir.join("empyrean.toml")).unwrap(),
            config
        );
    }
    #[test]
    fn an_infiltration_world_is_played_over_its_classic_files_and_patched_in_a_folder_of_its_own() {
        let (root, dir) = host_of("infiltration");
        snapshot(&dir);
        let _guard = running(root.path(), &dir);
        let inputs = play_inputs(root.path(), "custom-1").unwrap().unwrap();
        assert_eq!(inputs.era, "infiltration");
        assert_eq!(inputs.args.len(), 2);
        assert_eq!(inputs.args[0], "--overlay-dat-dir");
        assert_eq!(
            Path::new(&inputs.args[1]),
            patch_folder(&dir, "test", root.path())
        );
        // The world's own Classic files, under the player's Modern set.
        let dirs = inputs
            .client_dats(Some(Path::new("lib/eor")), None)
            .unwrap();
        assert_eq!(dirs.dat_dir, Path::new("lib/eor"));
        assert_eq!(dirs.classic_dat_dir.as_deref(), Some(root.path()));
    }
    #[test]
    fn a_stopped_host_is_not_launched_as_an_unmanaged_world() {
        let (root, _dir) = host();
        register_player(root.path(), "host-test", "custom-1").unwrap();
        assert!(play_inputs(root.path(), "custom-1")
            .unwrap_err()
            .contains("Start this world"));
        assert!(play_inputs(root.path(), "unrelated").unwrap().is_none());
    }
    #[test]
    fn a_queued_server_update_blocks_publication_before_building() {
        let (_root, dir) = host();
        let pending = dir.join("runtime/.empyrean-update");
        std::fs::create_dir_all(&pending).unwrap();
        std::fs::write(pending.join("managed-pending.json"), b"queued").unwrap();
        assert!(publish(
            &dir,
            &dir.join("missing-world"),
            &dir.join("missing-builder"),
            None
        )
        .unwrap_err()
        .contains("waiting Empyrean update"));
        assert!(!dir.join("published").exists());
    }
    /// `lyceum build` is given the Asheron's Call 2 files when there are any, so a world's AC2
    /// dungeon kits build, and the overlay last published, so players get only what changed.
    #[test]
    fn a_build_is_given_the_ac2_files_and_the_last_overlay_when_there_are_any() {
        let (world, dats, out, last, ac2) = (
            Path::new("w/world.toml"),
            Path::new("dats"),
            Path::new("out"),
            Path::new("last/overlay"),
            Path::new("ac2"),
        );
        let s = |args: Vec<&std::ffi::OsStr>| {
            args.iter()
                .map(|a| a.to_string_lossy().into_owned())
                .collect::<Vec<_>>()
        };
        assert_eq!(
            s(build_args(world, dats, out, None, None)),
            ["build", "w/world.toml", "--dats", "dats", "--out", "out"]
        );
        assert_eq!(
            s(build_args(world, dats, out, Some(last), Some(ac2))),
            [
                "build",
                "w/world.toml",
                "--dats",
                "dats",
                "--out",
                "out",
                "--after",
                "last/overlay",
                "--ac2-dats",
                "ac2"
            ]
        );
    }
    #[test]
    fn a_selected_snapshot_is_prepared_without_a_stock_pack_at_the_host_root() {
        let (_root, dir) = host();
        assert!(!prepared(&dir));
        snapshot(&dir);
        assert!(prepared(&dir));
        assert!(!dir.join("world.pack").exists());
    }
    #[test]
    fn a_world_that_stops_playing_its_lyceum_world_plays_its_eras_database_without_an_overlay() {
        let (_root, dir) = host();
        snapshot(&dir);
        let config = std::fs::read_to_string(dir.join("empyrean.toml")).unwrap();
        let mut doc = config.parse::<DocumentMut>().unwrap();
        let published = dir.join("published/snapshot-0");
        let own = dir.join("mine.sql");
        doc["server"]["world_base_sql"] =
            value(published.join("base.sql").to_string_lossy().as_ref());
        let mut patches = toml_edit::Array::new();
        patches.push(format!(
            "json:{}",
            published.join("base-patches/0").display()
        ));
        patches.push(own.to_string_lossy().as_ref());
        patches.push(published.join("sql").to_string_lossy().as_ref());
        doc["server"]["world_base_patches"] = value(patches);
        doc["dat_overlay"]["patching"] = value(false);
        doc["dat_overlay"]["records_per_minute"] = value(100);
        let text = unpublished(&doc.to_string(), &dir).unwrap();
        std::fs::write(dir.join("empyrean.toml"), &text).unwrap();
        assert!(selected(&dir).unwrap().is_none());
        assert_eq!(pack_path(&dir), dir.join("world.pack"));
        let doc = text.parse::<DocumentMut>().unwrap();
        assert!(doc["server"].get("world_base_sql").is_none());
        let kept: Vec<&str> = doc["server"]["world_base_patches"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|v| v.as_str())
            .collect();
        assert_eq!(kept, [own.to_string_lossy().as_ref()]);
        let overlay = doc["dat_overlay"].as_table().unwrap();
        assert!(overlay.get("path").is_none() && overlay.get("patching").is_none());
        assert_eq!(overlay["records_per_minute"].as_integer(), Some(100));
        assert!(
            published.join("publication.json").is_file(),
            "the snapshot stays"
        );
    }
    #[test]
    fn a_running_world_does_not_stop_playing_its_lyceum_world() {
        let (_root, dir) = host();
        snapshot(&dir);
        let config = std::fs::read(dir.join("empyrean.toml")).unwrap();
        let guard = std::fs::File::create(dir.join("run.lock")).unwrap();
        guard.lock().unwrap();
        assert!(unpublish(&dir).unwrap_err().contains("Stop the world"));
        assert_eq!(std::fs::read(dir.join("empyrean.toml")).unwrap(), config);
    }
    #[test]
    fn a_hosted_world_plays_its_own_files_beside_the_players_set_of_the_other_kind() {
        let inputs = |dats: &str, era: &str| PlayInputs {
            dats: PathBuf::from(dats),
            era: era.into(),
            args: Vec::new(),
            host: "127.0.0.1".into(),
            port: 9000,
            world_key: None,
        };
        let (modern, classic) = (Path::new("lib/eor"), Path::new("lib/feb2005"));
        // Before Throne of Destiny: the world's Classic files, with the player's Modern set.
        let old = inputs("host/classic", "infiltration");
        let dirs = old.client_dats(Some(modern), None).unwrap();
        assert_eq!(dirs.dat_dir, modern);
        assert_eq!(
            dirs.classic_dat_dir.as_deref(),
            Some(Path::new("host/classic"))
        );
        assert!(old
            .client_dats(None, Some(classic))
            .unwrap_err()
            .contains("Modern"));
        // The end of retail: the world's own Modern files, with the player's Classic set.
        let dirs = inputs("host/modern", "eor")
            .client_dats(Some(modern), Some(classic))
            .unwrap();
        assert_eq!(dirs.dat_dir, Path::new("host/modern"));
        assert_eq!(dirs.classic_dat_dir.as_deref(), Some(classic));
    }
    #[test]
    fn a_snapshot_keeps_its_world_database_dump_without_another_copy_of_its_bytes() {
        let (_root, dir) = host();
        let dump = dir.join("dump.sql");
        std::fs::write(&dump, b"-- the world database").unwrap();
        let kept = dir.join("base.sql");
        keep(&dump, &kept).unwrap();
        assert_eq!(std::fs::read(&kept).unwrap(), b"-- the world database");
        // One file under two names: a change made through one name shows through the other.
        std::fs::write(&dump, b"-- changed").unwrap();
        assert_eq!(std::fs::read(&kept).unwrap(), b"-- changed");
    }

    #[test]
    fn republishing_removes_the_previous_world_patch_even_when_paths_use_different_spellings() {
        let (_root, dir) = host();
        let old = dir.join("published/old/sql");
        std::fs::create_dir_all(old.join("nested")).unwrap();
        let stored = old.join("nested/..");
        assert!(superseded_patch(&stored, Some(&old.canonicalize().unwrap())).unwrap());
        let base = dir.join("base-patches");
        std::fs::create_dir(&base).unwrap();
        assert!(!superseded_patch(&base, Some(&old)).unwrap());
    }

    // ----- Athenaeum worlds published to Yalain worlds -------------------------------------------

    /// A stopped Yalain world, its game data the temporary folder itself.
    fn yalain_host() -> (tempfile::TempDir, PathBuf) {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().join("hosts/host-test");
        std::fs::create_dir_all(&dir).unwrap();
        let settings = host_config::Settings {
            dats: root.path().to_path_buf(),
            ..Default::default()
        };
        crate::host_yalain::write(&dir, &settings).unwrap();
        host_runtime::write_json(
            &dir.join("host.json"),
            &host_runtime::Definition {
                id: "host-test".into(),
                version: "0.1.0".into(),
                program: dir.join("runtime/yalain"),
                wrapper: dir.join("wrapper"),
                checkout: false,
                game: dereth_launch::world::Game::Auberean,
            },
        )
        .unwrap();
        (root, dir)
    }

    /// An Athenaeum world in the folder `dir`, keyed `key`, over the release `version` (else the one
    /// Yalain pins): its world file, its ids, a pack with a row, and what playing and building it
    /// leave beside them.
    fn athenaeum_world(dir: &Path, key: &str, version: Option<&str>) -> PathBuf {
        let pack = format!("fill-{key}");
        std::fs::create_dir_all(dir.join(&pack).join("server")).unwrap();
        let base = version.map_or(String::new(), |v| format!("version = \"{v}\"\n"));
        std::fs::write(
            dir.join("world.toml"),
            format!("key = \"{key}\"\ngame = \"ac2\"\npacks = [\"{pack}\"]\n[base]\ndb = \"yalain-world\"\n{base}"),
        )
        .unwrap();
        std::fs::write(dir.join("world.lock"), "# ids\n").unwrap();
        std::fs::write(dir.join(&pack).join("pack.toml"), "name = \"fill\"\n").unwrap();
        std::fs::write(dir.join(&pack).join("server/people.toml"), "[[person]]\n").unwrap();
        for left in [".playtest", "build", "characters"] {
            std::fs::create_dir_all(dir.join(left)).unwrap();
            std::fs::write(dir.join(left).join("kept.txt"), "not the world's").unwrap();
        }
        dir.to_path_buf()
    }

    /// A Yalain that answers every command as `ok` says, keeping each command line it was given in
    /// `said.txt` beside it.
    fn fake_yalain(dir: &Path, ok: bool) -> PathBuf {
        std::fs::create_dir_all(dir).unwrap();
        if cfg!(windows) {
            let p = dir.join("yalain.cmd");
            let end = if ok {
                "@echo cached 3 files in C:\\cache\\v0.21.0\r\n@exit /b 0"
            } else {
                "@echo yalain: the world does not compile: a row names nothing 1>&2\r\n@exit /b 1"
            };
            std::fs::write(&p, format!("@echo %* >> \"%~dp0said.txt\"\r\n{end}\r\n")).unwrap();
            p
        } else {
            let p = dir.join("yalain");
            let end = if ok {
                "echo 'cached 3 files in /cache/v0.21.0'; exit 0"
            } else {
                "echo 'yalain: the world does not compile: a row names nothing' >&2; exit 1"
            };
            std::fs::write(
                &p,
                format!("#!/bin/sh\necho \"$@\" >> \"$(dirname \"$0\")/said.txt\"\n{end}\n"),
            )
            .unwrap();
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
            }
            p
        }
    }

    fn served_path(dir: &Path) -> Option<String> {
        let text = std::fs::read_to_string(dir.join(crate::host_yalain::CONFIG)).unwrap();
        served_database(&text.parse::<DocumentMut>().unwrap())
    }

    /// A world following the world database's releases by tag serves the Athenaeum world published
    /// to it in their place: Yalain takes a release by tag or a folder, not both.
    #[test]
    fn publishing_to_a_world_that_follows_releases_drops_the_release_it_named() {
        let (root, dir) = yalain_host();
        let text = std::fs::read_to_string(dir.join(crate::host_yalain::CONFIG)).unwrap();
        crate::host_yalain::keep_config(
            &dir,
            &text.replace(
                "[server]\n",
                &format!(
                    "[server]\nworld_database = \"v0.46.0\"\nworld_database_sha256 = \"{}\"\n",
                    "ab".repeat(32)
                ),
            ),
        )
        .unwrap();
        let before = std::fs::read_to_string(dir.join(crate::host_yalain::CONFIG)).unwrap();
        assert!(before.contains("world_database = \"v0.46.0\""), "{before}");
        let world = athenaeum_world(&root.path().join("Athenaeum/frontier"), "frontier", None);
        let yalain = fake_yalain(&root.path().join("bin"), true);
        publish_athenaeum(&dir, &world, &yalain).unwrap();
        let after = std::fs::read_to_string(dir.join(crate::host_yalain::CONFIG)).unwrap();
        assert!(!after.contains("world_database ="), "{after}");
        assert!(!after.contains("world_database_sha256"), "{after}");
        assert!(served_path(&dir).is_some());
    }

    /// An Athenaeum world is published to a Yalain world as Lyceum's are to Empyrean's: a
    /// snapshot of its world file, its ids and its packs (not what playing and building it leave),
    /// compiled against the world's data set, then served; each publish that changes something is
    /// the next version, the world's page knows what it plays, and Restore World Base puts the
    /// world back on the release its Yalain pins, the snapshots kept.
    #[test]
    fn an_athenaeum_world_is_published_to_a_yalain_world_as_a_snapshot_it_serves() {
        let (root, dir) = yalain_host();
        let world = athenaeum_world(&root.path().join("Athenaeum/frontier"), "frontier", None);
        let yalain = fake_yalain(&root.path().join("bin"), true);

        let first = publish_athenaeum(&dir, &world, &yalain).unwrap();
        assert_eq!((first.key.as_str(), first.revision), ("frontier", 1));
        assert_eq!(first.packs, ["fill-frontier"]);
        assert_eq!(first.base, None, "the release Yalain pins");
        let served = dir.join("published/snapshot-0/world");
        assert_eq!(served_path(&dir).map(PathBuf::from), Some(served.clone()));
        for kept in [
            "world.toml",
            "world.lock",
            "fill-frontier/pack.toml",
            "fill-frontier/server/people.toml",
        ] {
            assert!(served.join(kept).is_file(), "{kept}");
        }
        for left in [".playtest", "build", "characters"] {
            assert!(!served.join(left).exists(), "{left}");
        }
        let said = std::fs::read_to_string(root.path().join("bin/said.txt")).unwrap();
        assert!(said.contains("world compile --dats"), "{said}");
        let compiled = said.split("--world-db").nth(1).unwrap_or("");
        assert!(
            compiled.contains("snapshot-0") && compiled.contains("world"),
            "{said}"
        );
        assert!(
            !dir.join("published/snapshot-0/compiled").exists(),
            "the check's tables go"
        );
        let (folder, playing) = selected(&dir).unwrap().unwrap();
        assert_eq!(
            folder,
            dir.join("published/snapshot-0").canonicalize().unwrap()
        );
        assert_eq!(playing.build, first.build);
        assert_eq!(gone(&dir, &world), None);
        let plays = crate::host_yalain::plays(
            &std::fs::read_to_string(dir.join(crate::host_yalain::CONFIG)).unwrap(),
            &dir,
            None,
        );
        assert_eq!(plays.database, "athenaeum");
        assert!(plays.published.is_some());

        // Published again unchanged it is the same version; changed, the next.
        assert_eq!(
            publish_athenaeum(&dir, &world, &yalain).unwrap().revision,
            1
        );
        std::fs::write(
            world.join("fill-frontier/server/people.toml"),
            "[[person]]\n# moved\n",
        )
        .unwrap();
        let next = publish_athenaeum(&dir, &world.join("world.toml"), &yalain).unwrap();
        assert_eq!(next.revision, 2);
        assert_ne!(next.sources, first.sources);
        assert!(served_path(&dir).unwrap().contains("snapshot-2"));

        unpublish_athenaeum(&dir).unwrap();
        assert_eq!(served_path(&dir), None);
        assert!(selected(&dir).unwrap().is_none());
        assert!(
            dir.join("published/snapshot-2/world/world.toml").is_file(),
            "snapshots stay"
        );
        // A world whose source is gone says so as Lyceum's do.
        std::fs::remove_dir_all(&world).unwrap();
        assert_eq!(
            gone(&dir, &world).as_deref(),
            Some("That Athenaeum world is gone.")
        );
    }

    /// An Athenaeum world that does not compile is refused in Yalain's words, and the Yalain world
    /// keeps playing what it played, with no snapshot left behind; a running world is not
    /// published to at all.
    #[test]
    fn an_athenaeum_world_that_does_not_compile_is_refused_and_the_world_keeps_what_it_played() {
        let (root, dir) = yalain_host();
        let world = athenaeum_world(&root.path().join("Athenaeum/broken"), "broken", None);
        let config = std::fs::read(dir.join(crate::host_yalain::CONFIG)).unwrap();
        let why = publish_athenaeum(&dir, &world, &fake_yalain(&root.path().join("bad"), false))
            .unwrap_err();
        assert_eq!(
            why,
            "The world does not compile: the world does not compile: a row names nothing"
        );
        assert_eq!(
            std::fs::read(dir.join(crate::host_yalain::CONFIG)).unwrap(),
            config
        );
        assert!(!dir.join("published/snapshot-0").exists());

        let held = std::fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(false)
            .open(dir.join("run.lock"))
            .unwrap();
        held.try_lock().unwrap();
        let ok = fake_yalain(&root.path().join("good"), true);
        assert_eq!(
            publish_athenaeum(&dir, &world, &ok).unwrap_err(),
            "Stop the world before publishing."
        );
    }

    /// A world that names the release of the world database it lies over has that release fetched
    /// before it is compiled, and its publication names it.
    #[test]
    fn an_athenaeum_world_over_a_named_release_has_it_fetched_first() {
        let (root, dir) = yalain_host();
        let world = athenaeum_world(&root.path().join("Athenaeum/old"), "old", Some("v0.20.0"));
        let yalain = fake_yalain(&root.path().join("bin"), true);
        let published = publish_athenaeum(&dir, &world, &yalain).unwrap();
        assert_eq!(published.base.as_deref(), Some("v0.20.0"));
        let said = std::fs::read_to_string(root.path().join("bin/said.txt")).unwrap();
        let fetch = said.find("world fetch --version v0.20.0").expect("fetched");
        assert!(fetch < said.find("world compile").unwrap(), "{said}");
    }

    /// A world kept to run as a Windows service keeps its world database in its own folder: the pin
    /// fetched there and served from there; an Athenaeum world published to it lies over a base
    /// fetched there, compiled over it; Restore World Base serves the pin from there again.
    #[test]
    fn a_world_kept_as_a_service_serves_its_world_database_from_its_own_folder() {
        let (root, dir) = yalain_host();
        let yalain = fake_yalain(&root.path().join("bin"), true);
        let key = |key: &str| -> Option<String> {
            let text = std::fs::read_to_string(dir.join(crate::host_yalain::CONFIG)).unwrap();
            let doc = text.parse::<DocumentMut>().unwrap();
            doc["server"].get(key)?.as_str().map(str::to_owned)
        };
        crate::host_yalain::keep_own_world_database(&yalain, &dir).unwrap();
        assert!(dir.join(crate::host_yalain::OWN_DATABASE).is_dir());
        assert_eq!(
            key("world_database_path").as_deref(),
            Some("world-database/v0.21.0")
        );
        assert_eq!(
            crate::host_yalain::pinned_release(&dir).as_deref(),
            Some("v0.21.0")
        );
        let text = std::fs::read_to_string(dir.join(crate::host_yalain::CONFIG)).unwrap();
        assert_eq!(
            crate::host_yalain::plays(&text, &dir, None).database,
            "era",
            "its pin, kept here"
        );
        let said = std::fs::read_to_string(root.path().join("bin/said.txt")).unwrap();
        assert!(said.contains("world fetch --dir"), "{said}");

        let world = athenaeum_world(&root.path().join("Athenaeum/kept"), "kept", None);
        publish_athenaeum(&dir, &world, &yalain).unwrap();
        assert!(key("world_database_path").unwrap().contains("snapshot-0"));
        assert_eq!(
            key("world_base_path").as_deref(),
            Some("world-database/v0.21.0")
        );
        let said = std::fs::read_to_string(root.path().join("bin/said.txt")).unwrap();
        assert!(said.contains("--world-base"), "{said}");

        unpublish_athenaeum(&dir).unwrap();
        assert_eq!(
            key("world_database_path").as_deref(),
            Some("world-database/v0.21.0")
        );
        assert_eq!(key("world_base_path"), None);
    }

    /// A world database named anywhere but the world's own published snapshots is the world's own:
    /// no publication, and the page says it plays its own.
    #[test]
    fn a_world_database_named_elsewhere_is_the_world_s_own() {
        let (root, dir) = yalain_host();
        let text = std::fs::read_to_string(dir.join(crate::host_yalain::CONFIG)).unwrap();
        let mut doc = text.parse::<DocumentMut>().unwrap();
        let elsewhere = athenaeum_world(&root.path().join("checkout"), "mine", None);
        doc["server"]["world_database_path"] = value(elsewhere.to_string_lossy().as_ref());
        crate::host_yalain::keep_config(&dir, &doc.to_string()).unwrap();
        assert!(selected(&dir).unwrap().is_none());
        let plays = crate::host_yalain::plays(&doc.to_string(), &dir, None);
        assert_eq!(
            (plays.database, plays.pack.as_str()),
            ("own", elsewhere.to_str().unwrap())
        );
        doc["server"]["world_database_path"] = value("pinned");
        assert_eq!(
            crate::host_yalain::plays(&doc.to_string(), &dir, None).database,
            "era"
        );
    }
}
