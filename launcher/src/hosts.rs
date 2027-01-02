//! The servers a player runs: each in a folder of its own, `hosts/<id>` in the launcher's data
//! folder, with its configuration, databases, log and its own copy of the server it runs. A world
//! is Empyrean's, of Asheron's Call, or Yalain's, of Asheron's Call 2 ([`crate::host_yalain`]): the
//! two are made, listed, started, stopped and deleted alike, and each realm's page lists its own.
//!
//! Yalain's worlds are in `hosts-auberean/<id>` beside `hosts` ([`AUBEREAN_HOSTS`]), where a
//! launcher from before Auberean's realm (Dereth 0.4.9), which takes every world in `hosts` for
//! Empyrean's, never looks. One made in `hosts` by an earlier build is moved there at start while
//! it is stopped and runs no system service ([`move_yalain_worlds`]).

use crate::host_config::Settings;
use crate::host_months::{Step, Stop, STOPPED, TOO_OLD};
use crate::host_runtime::{self, Definition, Status};
use dereth_launch::world::Game;
use serde::Serialize;
use std::collections::BTreeMap;
use std::fs::{File, TryLockError};
use std::path::{Path, PathBuf};
use std::process::Child;
use std::sync::{Arc, Mutex};
use tauri::State;
use tauri_plugin_dialog::DialogExt;

pub struct Store {
    root: PathBuf,
    /// What each world is busy with, and the lock that keeps other launchers from it ([`hold`]).
    busy: BTreeMap<String, (String, Option<File>)>,
    children: Vec<(String, Child)>,
    messages: BTreeMap<String, String>,
    closing: bool,
    creating: bool,
    /// The world whose month is being made, how far that is, and what stops it. One at a time: it
    /// fills the disk and the processor.
    making: Option<(String, Step, Arc<Stop>)>,
}
pub type Shared = Arc<Mutex<Store>>;
struct CreationGuard(Shared);
impl Drop for CreationGuard {
    fn drop(&mut self) {
        lock(&self.0).creating = false;
    }
}
#[derive(Serialize)]
pub struct View {
    pub id: String,
    /// The game the world is of: Empyrean's, or Yalain's.
    pub game: Game,
    pub settings: Settings,
    pub version: String,
    /// The server runs this checkout's build.
    pub checkout: bool,
    pub status: Status,
    pub busy: Option<String>,
    /// While its month is made ([`crate::host_months`]): how far that is.
    pub making: Option<Step>,
    pub message: Option<String>,
    pub logs: Vec<String>,
    pub prepared: bool,
    pub service: bool,
    pub update: crate::host_updates::View,
    /// It updates by itself while it runs ([`crate::host_updates::automatic`]).
    pub automatic_updates: bool,
    /// For a world whose era plays a world repository, and a Yalain world's world database: the
    /// layer and release it serves, their change log entries, and a newer release found or
    /// downloaded.
    pub world_release: Option<crate::host_world::View>,
    pub publication: Option<crate::host_publication::Publication>,
    /// Its folder, where its configuration, databases and log are.
    pub folder: PathBuf,
    /// Its slug on the Dereth Network, as its configuration gives it (`[federation] slug`).
    pub federation_slug: Option<String>,
    /// That slug is on the Dereth Network's list.
    pub listed: bool,
    /// For a Yalain world, the link that opens the Dereth Network's form to register it, started
    /// with its name, its login port and the rules it is set to
    /// ([`crate::host_yalain::register_link`]).
    pub register_link: Option<String>,
    /// What it plays besides its settings: its world database, overlays and network key.
    pub plays: crate::host_config::Plays,
    /// For a world that plays a published Lyceum world: whether that world's saved sources differ
    /// from the ones it was published from. `None` while that is not known yet.
    pub unpublished_changes: Option<bool>,
    /// The Lyceum world it plays was published from a world file that is gone.
    pub source_gone: bool,
    /// The backups of its players and accounts, newest first; `None` when its server makes none.
    pub backups: Option<Vec<crate::host_backups::Backup>>,
}

/// Whether a world whose configuration names `slug` is on the Dereth Network's list, whose
/// worlds' slugs are `hub`.
#[must_use]
pub fn listed(slug: Option<&str>, hub: &std::collections::HashSet<String>) -> bool {
    slug.map(str::trim)
        .filter(|s| !s.is_empty())
        .is_some_and(|s| hub.iter().any(|h| h.eq_ignore_ascii_case(s)))
}

/// `[federation] slug` in a configuration's text; none when it is not there or is blank.
#[must_use]
pub fn federation_slug(text: &str) -> Option<String> {
    let table: toml::Table = text.parse().ok()?;
    table
        .get("federation")?
        .get("slug")?
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
}
fn lock(shared: &Shared) -> std::sync::MutexGuard<'_, Store> {
    shared
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}
/// The folder of Yalain's worlds in the launcher's data folder, beside `hosts`.
pub const AUBEREAN_HOSTS: &str = "hosts-auberean";

/// The folder of the worlds of `game` whose servers' folder (Empyrean's) is `root`.
fn root_of(root: &Path, game: Game) -> PathBuf {
    match game {
        Game::Dereth => root.to_path_buf(),
        Game::Auberean => root.with_file_name(AUBEREAN_HOSTS),
    }
}

/// The store over the launcher's data folder `root`, Yalain's worlds made by an earlier build in
/// `hosts` moved to their own folder first.
pub fn new(root: PathBuf) -> Shared {
    let hosts = root.join("hosts");
    for said in move_yalain_worlds(&hosts, &root_of(&hosts, Game::Auberean)) {
        eprintln!("dereth-launcher: {said}");
    }
    for game in [Game::Dereth, Game::Auberean] {
        sweep_unmade(&root_of(&hosts, game));
    }
    Arc::new(Mutex::new(Store {
        root: hosts,
        busy: BTreeMap::new(),
        children: Vec::new(),
        messages: BTreeMap::new(),
        closing: false,
        creating: false,
        making: None,
    }))
}
/// Move each Yalain world in `hosts` to `to` (its own folder, [`AUBEREAN_HOSTS`]) while it is
/// stopped and runs no system service, whose registration names its folder: renamed in place,
/// then every path its files name inside its old folder named in the new one ([`relocate`]). What
/// was moved or left, in words for the launcher's log.
pub fn move_yalain_worlds(hosts: &Path, to: &Path) -> Vec<String> {
    let mut said = Vec::new();
    // One moved whose files still name its old folder (a move cut short) has them named again.
    for e in std::fs::read_dir(to).into_iter().flatten().flatten() {
        let Ok(definition) = host_runtime::read_definition(&e.path()) else {
            continue;
        };
        let old = hosts.join(&definition.id);
        if definition.wrapper.starts_with(&old) {
            if let Err(e) = relocate(&e.path(), &old) {
                said.push(format!(
                    "{}'s paths could not be named again: {e}",
                    definition.id
                ));
            }
        }
    }
    let Ok(entries) = std::fs::read_dir(hosts) else {
        return said;
    };
    for e in entries.flatten() {
        let from = e.path();
        let Ok(definition) = host_runtime::read_definition(&from) else {
            continue;
        };
        if definition.game != Game::Auberean {
            continue;
        }
        if host_runtime::active(&from) || crate::host_service::installed(&from) {
            said.push(format!(
                "{} is running or runs as a system service; it stays in {} until it does not",
                definition.id,
                hosts.display()
            ));
            continue;
        }
        let dest = to.join(&definition.id);
        let moved = std::fs::create_dir_all(to)
            .and_then(|()| std::fs::rename(&from, &dest))
            .map_err(|e| e.to_string())
            .and_then(|()| relocate(&dest, &from));
        said.push(match moved {
            Ok(()) => format!("{} moved to {}", definition.id, dest.display()),
            Err(e) => format!(
                "{} could not be moved to {}: {e}",
                definition.id,
                to.display()
            ),
        });
    }
    said
}

/// `value` named in `dir` when it names something in `old`, its old folder: the same place in it.
fn moved_path(value: &str, old: &Path, dir: &Path) -> Option<String> {
    let rest = Path::new(value).strip_prefix(old).ok()?;
    Some(dir.join(rest).to_string_lossy().into_owned())
}

/// Every path the world now in `dir` names inside `old`, its old folder, named in `dir`: in its
/// definition, its settings, its update records and its publications.
fn relocate(dir: &Path, old: &Path) -> Result<(), String> {
    fn json(v: &mut serde_json::Value, old: &Path, dir: &Path) {
        match v {
            serde_json::Value::String(s) => {
                if let Some(p) = moved_path(s, old, dir) {
                    *s = p;
                }
            }
            serde_json::Value::Array(a) => a.iter_mut().for_each(|v| json(v, old, dir)),
            serde_json::Value::Object(o) => o.values_mut().for_each(|v| json(v, old, dir)),
            _ => {}
        }
    }
    fn toml(t: &mut dyn toml_edit::TableLike, old: &Path, dir: &Path) {
        for (_, item) in t.iter_mut() {
            if let Some(t) = item.as_table_like_mut() {
                toml(t, old, dir);
            } else if let Some(v) = item.as_value_mut() {
                if let Some(p) = v.as_str().and_then(|s| moved_path(s, old, dir)) {
                    let decor = v.decor().clone();
                    *v = toml_edit::Value::from(p);
                    *v.decor_mut() = decor;
                }
            }
        }
    }
    let mut files: Vec<PathBuf> = std::fs::read_dir(dir)
        .map_err(|e| e.to_string())?
        .flatten()
        .map(|e| e.path())
        .collect();
    if let Ok(published) = std::fs::read_dir(dir.join("published")) {
        files.extend(
            published
                .flatten()
                .map(|e| e.path().join("publication.json")),
        );
    }
    for file in files.into_iter().filter(|f| f.is_file()) {
        let Some(kind) = file
            .extension()
            .and_then(|e| e.to_str())
            .filter(|k| ["json", "toml"].contains(k))
        else {
            continue;
        };
        let Ok(text) = std::fs::read_to_string(&file) else {
            continue;
        };
        let out = match kind {
            "json" => {
                let Ok(mut v) = serde_json::from_str::<serde_json::Value>(&text) else {
                    continue;
                };
                json(&mut v, old, dir);
                serde_json::to_string(&v).map_err(|e| e.to_string())?
            }
            "toml" => {
                let Ok(mut doc) = text.parse::<toml_edit::DocumentMut>() else {
                    continue;
                };
                toml(doc.as_table_mut(), old, dir);
                doc.to_string()
            }
            _ => continue,
        };
        if out != text {
            std::fs::write(&file, out).map_err(|e| format!("{}: {e}", file.display()))?;
        }
    }
    Ok(())
}

/// The folder of the world `id`: in Empyrean's worlds' folder `root`, or in Yalain's beside it.
fn host_dir(root: &Path, id: &str) -> Result<PathBuf, String> {
    if id.is_empty() || !id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-') {
        return Err("Invalid world identity.".into());
    }
    let own = root_of(root, Game::Auberean).join(id);
    let dir = if own.join("host.json").is_file() {
        own
    } else {
        root.join(id)
    };
    let definition = host_runtime::read_definition(&dir)?;
    if definition.id != id {
        return Err("The world's identity does not match its folder.".into());
    }
    Ok(dir)
}
pub fn views(shared: &Shared) -> Vec<View> {
    let mut store = lock(shared);
    store
        .children
        .retain_mut(|(_, c)| !matches!(c.try_wait(), Ok(Some(_))));
    let mut views = Vec::new();
    let entries = [Game::Dereth, Game::Auberean]
        .into_iter()
        .filter_map(|game| std::fs::read_dir(root_of(&store.root, game)).ok())
        .flatten();
    for e in entries.flatten() {
        let dir = e.path();
        let Ok(definition) = host_runtime::read_definition(&dir) else {
            continue;
        };
        // Its configuration file: Empyrean's empyrean.toml, or Yalain's yalain.toml in its form.
        let text = std::fs::read_to_string(dir.join(host_runtime::config_file(definition.game)))
            .unwrap_or_default();
        // A configuration that does not read is shown with the defaults, and the page says why.
        let read = host_runtime::read_settings(&dir, definition.game);
        let unread = read.as_ref().err().map(|e| {
            format!(
                "{} could not be read: {e}",
                host_runtime::config_file(definition.game)
            )
        });
        let settings = read.unwrap_or_default();
        let program = definition.program.clone();
        let logs = std::fs::read(dir.join("log.json"))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        let publication = crate::host_publication::selected(&dir)
            .ok()
            .flatten()
            .map(|(_, p)| p);
        let source_gone = publication.as_ref().is_some_and(|p| !p.source.is_file());
        // The world file of a Lyceum world and of an Athenaeum world have the same shape: its
        // sources are it and its packs.
        let unpublished_changes = publication.as_ref().and_then(|p| {
            if p.sources.is_empty() || !p.source.is_file() {
                return None;
            }
            crate::lyceum_world::current_digest(&p.source).map(|now| now != p.sources)
        });
        let register_link = (definition.game == Game::Auberean)
            .then(|| crate::host_yalain::register_link(&settings));
        let backups = (definition.game == Game::Dereth
            && crate::host_backups::made_by(&definition.version, definition.checkout))
        .then(|| crate::host_backups::list(&dir));
        views.push(View {
            backups,
            busy: store.busy.get(&definition.id).map(|b| b.0.clone()),
            making: store
                .making
                .as_ref()
                .filter(|(id, ..)| *id == definition.id)
                .map(|(_, step, _)| step.clone()),
            message: store.messages.get(&definition.id).cloned().or(unread),
            id: definition.id,
            game: definition.game,
            settings,
            version: definition.version,
            checkout: definition.checkout,
            status: host_runtime::status(&dir),
            logs,
            prepared: prepared(&dir, definition.game),
            service: crate::host_service::installed(&dir),
            update: crate::host_updates::view(&dir),
            automatic_updates: crate::host_updates::automatic(&dir),
            world_release: crate::host_world::view(&dir),
            publication,
            unpublished_changes,
            source_gone,
            federation_slug: federation_slug(&text),
            listed: false,
            register_link,
            plays: match definition.game {
                Game::Dereth => crate::host_config::plays(&text, &dir),
                Game::Auberean => crate::host_yalain::plays(&text, &dir, Some(&program)),
            },
            folder: dir,
        });
    }
    views.sort_by(|a, b| a.id.cmp(&b.id));
    views
}
pub(crate) fn copy_tree(from: &Path, to: &Path) -> Result<(), String> {
    std::fs::create_dir_all(to).map_err(|e| e.to_string())?;
    for e in std::fs::read_dir(from).map_err(|e| e.to_string())? {
        let e = e.map_err(|e| e.to_string())?;
        let kind = e.file_type().map_err(|e| e.to_string())?;
        if kind.is_symlink() {
            return Err("Empyrean's folder contains a link.".into());
        }
        if kind.is_dir() {
            copy_tree(&e.path(), &to.join(e.file_name()))?;
        } else if kind.is_file() {
            std::fs::copy(e.path(), to.join(e.file_name())).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}
pub(crate) fn validate_config(program: &Path, dir: &Path, text: &str) -> Result<(), String> {
    crate::host_config::validate_managed(text, dir)?;
    let pending = dir.join("pending.toml");
    let checked = dir.join("checked.toml");
    std::fs::write(&pending, text).map_err(|e| e.to_string())?;
    let result = crate::components::command(program)
        .arg("--write-config")
        .arg("--config")
        .arg(&pending)
        .arg("--out")
        .arg(&checked)
        .current_dir(dir)
        .output()
        .map_err(|e| e.to_string());
    let _ = std::fs::remove_file(checked);
    let result = result?;
    if !result.status.success() {
        let _ = std::fs::remove_file(pending);
        return Err(crate::host_config::redact(&String::from_utf8_lossy(
            &result.stderr,
        )));
    }
    std::fs::OpenOptions::new()
        .write(true)
        .open(&pending)
        .and_then(|f| f.sync_all())
        .map_err(|e| e.to_string())?;
    std::fs::rename(pending, dir.join("empyrean.toml")).map_err(|e| e.to_string())
}
#[tauri::command]
pub async fn choose_host_dats(app: tauri::AppHandle) -> Result<Option<PathBuf>, String> {
    app.dialog()
        .file()
        .set_title("Choose the folder holding your game's data files")
        .blocking_pick_folder()
        .map(|f| f.into_path().map_err(|e| e.to_string()))
        .transpose()
}
/// Whether the world in `dir` has the world database it needs before its first start.
fn prepared(dir: &Path, game: Game) -> bool {
    match game {
        Game::Dereth => crate::host_publication::prepared(dir),
        Game::Auberean => crate::host_yalain::prepared(dir),
    }
}

/// The data files of the New Dereth data set the Library built, when one is.
fn data_set(backend: &crate::backend::Shared) -> Option<PathBuf> {
    crate::backend::lock(backend).newdereth_overlay()
}

/// A New Dereth world plays the data set the Library built: refused before anything is made
/// while none is.
#[tauri::command]
pub async fn create_host(
    shared: State<'_, Shared>,
    components: State<'_, crate::components::Shared>,
    backend: State<'_, crate::backend::Shared>,
    mut settings: Settings,
) -> Result<String, String> {
    settings.validate()?;
    let new_dereth = crate::backend::lock(&backend).offers_new_dereth();
    crate::host_config::check_era_offered(&settings.era, None, new_dereth)?;
    if !settings.dats.is_dir() {
        return Err("The game data folder does not exist.".into());
    }
    crate::host_config::check_game_data(&settings.era, &settings.dats)?;
    let land = data_set(&backend);
    if settings.era == "newdereth" && land.is_none() {
        return Err(crate::host_config::NO_DATA_SET.into());
    }
    settings.status_port = free_status_port(&shared)?;
    let server = crate::components::server(&components)?;
    let write = move |program: &Path, dir: &Path| {
        let text =
            crate::host_config::with_data_set(&settings.update_config("")?, dir, land.as_deref())?;
        validate_config(program, dir, &text)
    };
    create(shared.inner(), server, Game::Dereth, write).await
}

/// The status endpoint the launcher counts a new world's players at, on this computer: a port no
/// other world of either game names and nothing holds now, kept from here on.
pub(crate) fn free_status_port(shared: &Shared) -> Result<u16, String> {
    let taken: Vec<u16> = views(shared)
        .iter()
        .map(|h| h.settings.status_port)
        .collect();
    crate::host_config::free_status_port(&taken, |port| {
        std::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, port)).is_ok()
    })
    .ok_or_else(|| "No port is free on this computer for the world's status.".into())
}

/// Make a Yalain world with `settings`, as an Empyrean world is made: a folder of its own, its own
/// copy of Yalain, its settings.
#[tauri::command]
pub async fn create_yalain_host(
    shared: State<'_, Shared>,
    components: State<'_, crate::components::Shared>,
    mut settings: Settings,
) -> Result<String, String> {
    crate::host_yalain::validate(&settings)?;
    settings.status_port = free_status_port(&shared)?;
    let server =
        crate::components::server_of(&components, dereth_launch::components::Product::Yalain)?;
    let write = move |_: &Path, dir: &Path| crate::host_yalain::write(dir, &settings);
    create(shared.inner(), server, Game::Auberean, write).await
}

/// Make a world of `game` run by `server`: its folder, its copy of the server, the supervisor
/// that runs it, its settings (`write`, given the server's program and the folder), and its
/// definition. The world's identity.
pub(crate) async fn create(
    shared: &Shared,
    server: crate::components::Server,
    game: Game,
    write: impl FnOnce(&Path, &Path) -> Result<(), String> + Send + 'static,
) -> Result<String, String> {
    let root = {
        let mut store = lock(shared);
        if store.closing || store.creating {
            return Err("The launcher is busy. Try again in a moment.".into());
        }
        let root = std::path::absolute(root_of(&store.root, game)).map_err(|e| e.to_string())?;
        store.creating = true;
        root
    };
    let _creating = CreationGuard(shared.clone());
    let id = format!(
        "host-{:x}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_err(|e| e.to_string())?
            .as_nanos()
    );
    let dir = root.join(&id);
    std::fs::create_dir_all(&root).map_err(|e| e.to_string())?;
    std::fs::create_dir(&dir).map_err(|e| e.to_string())?;
    let held = hold(&dir)?;
    let cleanup_dir = dir.clone();
    let create_id = id.clone();
    let result = tauri::async_runtime::spawn_blocking(move || {
        // Until it is finished, another launcher takes it for one that was left.
        let _held = held;
        // A server keeps its own copy of the server it runs, in one folder its updates change in
        // place; this checkout's build is run where it is, so each start runs the newest build.
        let program = if server.checkout {
            server.program.clone()
        } else {
            let runtime = dir.join(host_runtime::SERVER_DIR);
            copy_tree(
                server.program.parent().ok_or("Invalid server path")?,
                &runtime,
            )?;
            runtime.join(
                server
                    .program
                    .file_name()
                    .ok_or("Invalid server filename")?,
            )
        };
        let manager = dir.join("manager");
        std::fs::create_dir(&manager).map_err(|e| e.to_string())?;
        let wrapper = manager.join(if cfg!(windows) {
            "dereth-host.exe"
        } else {
            "dereth-host"
        });
        std::fs::copy(
            std::env::current_exe().map_err(|e| e.to_string())?,
            &wrapper,
        )
        .map_err(|e| e.to_string())?;
        write(&program, &dir)?;
        host_runtime::write_json(
            &dir.join("host.json"),
            &Definition {
                id: create_id,
                version: server.version,
                program,
                wrapper,
                checkout: server.checkout,
                game,
            },
        )
    })
    .await
    .map_err(|e| e.to_string())
    .and_then(|result| result);
    if let Err(error) = result {
        // This folder was created exclusively above and has never hosted a running world.
        let _ = std::fs::remove_dir_all(cleanup_dir);
        return Err(format!("Could not make the world: {error}"));
    }
    Ok(id)
}
/// The lock in a world's folder that a launcher holds while it changes the world.
const BUSY: &str = "busy.lock";

/// What is said of a world that another launcher holds.
const ELSEWHERE: &str = "Another launcher is busy with this world. Try again when it is done.";

/// Holds the world in `dir` for this launcher until what it gives is dropped.
///
/// # Errors
/// Another launcher holds it.
fn hold(dir: &Path) -> Result<File, String> {
    let path = dir.join(BUSY);
    let mut options = File::options();
    let options = options.create(true).truncate(false).write(true);
    let file = options
        .open(&path)
        .map_err(|e| dereth_pack::store::failed(&path, &e))?;
    match file.try_lock() {
        Err(TryLockError::WouldBlock) => Err(ELSEWHERE.into()),
        // A disk that has no locks is used all the same.
        Ok(()) | Err(TryLockError::Error(_)) => Ok(file),
    }
}

/// Whether another launcher holds the world in `dir`.
fn busy_elsewhere(dir: &Path) -> bool {
    let lock = File::options().write(true).open(dir.join(BUSY));
    lock.is_ok_and(|f| matches!(f.try_lock(), Err(TryLockError::WouldBlock)))
}

/// Removes what launchers that were closed while they made a world left of it in `root`: a folder
/// that says nothing of itself yet, which no launcher is making, with nothing in it but what one
/// puts there first. One without the lock's file is left: a launcher from before there was one may
/// be making it.
///
/// So does a world whose import from ACE was cut short: the folder it is written into is gone once
/// it is whole, and it has never been started.
fn sweep_unmade(root: &Path) {
    let first = [
        BUSY,
        host_runtime::SERVER_DIR,
        "manager",
        "pending.toml",
        "checked.toml",
        "empyrean.toml",
        crate::host_yalain::CONFIG,
        crate::host_world::RECORD,
        "world-release.tmp",
        "host.tmp",
    ];
    for e in std::fs::read_dir(root).into_iter().flatten().flatten() {
        let (dir, name) = (e.path(), e.file_name());
        let named = name.to_string_lossy().starts_with("host-");
        let cut_short = || {
            dir.join(crate::ace_import::FOLDER).is_dir()
                && !dir.join("status.json").exists()
                && !dir.join(host_runtime::LOG_FILE).exists()
        };
        let whole = || dir.join("host.json").exists() && !cut_short();
        if !named || whole() || !dir.join(BUSY).exists() {
            continue;
        }
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        let is_ours = |e: std::fs::DirEntry| first.iter().any(|f| e.file_name() == *f);
        if !cut_short() && !entries.flatten().all(is_ours) {
            continue;
        }
        let Ok(held) = hold(&dir) else { continue };
        // It may have been finished just before it was held.
        if whole() {
            continue;
        }
        // A file that is open can't go everywhere.
        drop(held);
        if std::fs::remove_dir_all(&dir).is_ok() {
            eprintln!(
                "dereth-launcher: removed {}, a world that was never finished",
                dir.display()
            );
        }
    }
}

fn begin(shared: &Shared, id: &str, message: &str) -> Result<PathBuf, String> {
    let mut store = lock(shared);
    let dir = host_dir(&store.root, id)?;
    if store.closing {
        return Err("The launcher is waiting for your worlds to stop.".into());
    }
    if store.busy.contains_key(id) {
        return Err("This world is busy. Try again in a moment.".into());
    }
    let held = hold(&dir)?;
    store.busy.insert(id.into(), (message.into(), Some(held)));
    store.messages.remove(id);
    Ok(dir)
}
/// What is said while another world is being made.
const ANOTHER_MADE: &str = "Another world is being made. Try again when that is done.";

/// Whether a world's month can be made now: one is made at a time.
///
/// # Errors
/// Another's is being made.
pub(crate) fn may_make_month(shared: &Shared) -> Result<(), String> {
    match lock(shared).making {
        Some(_) => Err(ANOTHER_MADE.into()),
        None => Ok(()),
    }
}
/// The world `id` is busy while its month is made; its folder, and what stops that.
pub(crate) fn begin_month(shared: &Shared, id: &str) -> Result<(PathBuf, Arc<Stop>), String> {
    begin_making(shared, id, "Getting its month ready...", "looking")
}
/// The world `id` is busy, with `message`, while it is made, `step` first; its folder, and what
/// stops that.
pub(crate) fn begin_making(
    shared: &Shared,
    id: &str,
    message: &str,
    step: &str,
) -> Result<(PathBuf, Arc<Stop>), String> {
    let dir = begin(shared, id, message)?;
    let mut store = lock(shared);
    if store.making.is_some() {
        store.busy.remove(id);
        return Err(ANOTHER_MADE.into());
    }
    let stop = Arc::new(Stop::default());
    store.making = Some((id.to_owned(), Step::named(step), stop.clone()));
    Ok((dir, stop))
}
/// Deletes the world `id`, which was made just now and never finished.
pub(crate) fn discard(shared: &Shared, id: &str) {
    let mut store = lock(shared);
    if let Ok(dir) = host_dir(&store.root, id) {
        // A file that is open can't go everywhere.
        drop(store.busy.get_mut(id).and_then(|b| b.1.take()));
        if let Err(e) = std::fs::remove_dir_all(&dir) {
            store.messages.insert(
                id.into(),
                format!("This world was never finished, and couldn't be deleted: {e}"),
            );
        }
    }
    store.busy.remove(id);
    store.making.take_if(|(of, ..)| of == id);
}
/// How far making the world `id`'s month is.
pub(crate) fn at_step(shared: &Shared, id: &str, step: Step) {
    if let Some((of, at, _)) = lock(shared).making.as_mut() {
        if of == id {
            *at = step;
        }
    }
}
/// Stop making the world `id`'s month.
pub(crate) fn stop_month(shared: &Shared, id: &str) -> Result<(), String> {
    let stop = match &lock(shared).making {
        Some((of, _, stop)) if of == id => stop.clone(),
        _ => return Err("This world's month is not being made.".into()),
    };
    stop.stop();
    Ok(())
}
pub(crate) fn finish(shared: &Shared, id: &str, result: Result<(), String>, message: &str) {
    let mut store = lock(shared);
    store.busy.remove(id);
    store.making.take_if(|(of, ..)| of == id);
    match result {
        Err(error) => {
            store.messages.insert(id.into(), error);
        }
        Ok(()) if !message.is_empty() => {
            store.messages.insert(id.into(), message.into());
        }
        Ok(()) => {}
    }
}
/// Get the world's world database: its era's published release, fetched (Launch, Infiltration and
/// the end of retail: `empyrean-world`'s). With `source` `ace`, an Infiltration or end-of-retail
/// world takes ACE's world database instead, the operator's choice. A New Dereth world's is built
/// from the New Dereth world fetched for Lyceum instead when `source` is `checkout`, and when the
/// release cannot be fetched (as while nothing is published); an AC1 era's whose `empyrean-world`
/// release cannot be fetched takes the world database the era played before. A world whose month
/// is still to be made has it made, its data files with it ([`crate::host_months`]).
#[tauri::command]
pub fn prepare_host(
    shared: State<'_, Shared>,
    backend: State<'_, crate::backend::Shared>,
    newest: State<'_, crate::host_months::Shared>,
    components: State<'_, crate::components::Shared>,
    id: String,
    source: Option<String>,
) -> Result<(), String> {
    let dir = dir_of(&shared, &id)?;
    let asked = source.is_none() || crate::host_world::record(&dir).month.is_some();
    if asked && !host_runtime::active(&dir) && crate::host_months::unmade(&backend, &dir) {
        return crate::host_months::ask(&shared, &backend, &newest, &components).start(&id, None);
    }
    let shared = shared.inner().clone();
    let checkout = crate::backend::lock(&backend).newdereth_world();
    let chosen = match source.as_deref() {
        Some("checkout") => Source::Checkout,
        Some("ace") => Source::Ace,
        _ => Source::Release,
    };
    let dir = begin(
        &shared,
        &id,
        if chosen == Source::Checkout {
            "Building the world database..."
        } else {
            "Downloading the world database..."
        },
    )?;
    let game = host_runtime::read_definition(&dir).map_or(Game::Dereth, |d| d.game);
    if game == Game::Auberean {
        if crate::host_yalain::prepared(&dir) {
            finish(&shared, &id, Ok(()), "The world database is ready.");
            return Ok(());
        }
        if host_runtime::active(&dir) {
            finish(
                &shared,
                &id,
                Err("Stop the world before getting its world database.".into()),
                "",
            );
            return Ok(());
        }
        std::thread::spawn(move || {
            let result = host_runtime::read_definition(&dir)
                .and_then(|d| crate::host_yalain::fetch(&d.program, &dir));
            finish(&shared, &id, result, "The world database is ready.");
        });
        return Ok(());
    }
    if chosen != Source::Checkout && crate::host_publication::prepared(&dir) {
        finish(&shared, &id, Ok(()), "The world database is ready.");
        return Ok(());
    }
    if host_runtime::active(&dir) {
        finish(
            &shared,
            &id,
            Err("Stop the world before getting its world database.".into()),
            "",
        );
        return Ok(());
    }
    std::thread::spawn(move || {
        let result =
            get_world_database(&dir, chosen, checkout.as_deref(), &Stop::default(), &|_| {});
        let (result, said) = match result {
            Ok(said) => (Ok(()), said),
            Err(why) => (Err(why), String::new()),
        };
        finish(&shared, &id, result, &said);
    });
    Ok(())
}

/// Get the world database of the world in `dir` from `source` ([`prepare_host`]); `checkout` is the
/// New Dereth world fetched for Lyceum, when there is one. What its page says. A world whose
/// characters played another world's before has them backed up, and its saved houses checked
/// against the new one: a world database they don't fit is not kept. How far its download is goes
/// to `tell`, and `stop` ends it.
pub(crate) fn get_world_database(
    dir: &Path,
    chosen: Source,
    checkout: Option<&Path>,
    stop: &Stop,
    tell: &dyn Fn(Step),
) -> Result<String, String> {
    let definition = host_runtime::read_definition(dir)?;
    let import = definition
        .program
        .with_file_name(format!("empyrean-import{}", std::env::consts::EXE_SUFFIX));
    if !import.is_file() {
        return Err(if definition.checkout {
            "This checkout has no build of empyrean-import beside empyrean-server.".to_owned()
        } else {
            "empyrean-import is missing beside empyrean-server.".to_owned()
        });
    }
    // The era's own world database; the end of retail's is the default.
    let text = std::fs::read_to_string(dir.join("empyrean.toml")).map_err(|e| e.to_string())?;
    let era = Settings::from_config(&text)?.era;
    let pack = crate::host_publication::pack_path(dir);
    let record = crate::host_config::base_record(&pack);
    let lines = has_world_lines(&definition);
    let fetch = |arguments: &[String]| {
        let mut args: Vec<std::ffi::OsString> = vec!["fetch".into()];
        args.extend(arguments.iter().map(Into::into));
        args.extend(["--pack".into(), "--out".into(), pack.clone().into()]);
        let output = fetch_telling(args, tell, |args, line| stop.run(&import, args, dir, line))?;
        // A world repository's layer, as the import tool named it: what the world serves,
        // which its releases are compared with from now on.
        crate::host_world::fetched(dir, &output)?;
        // The release the world database was made from, as the import tool named it,
        // kept beside it for the world's page.
        match crate::host_config::fetched_dump(&output) {
            Some(dump) => {
                std::fs::write(&record, format!("{dump}\n")).map_err(|e| e.to_string())?;
            }
            None => {
                let _ = std::fs::remove_file(&record);
            }
        }
        Ok(())
    };
    let build = |world: &Path| {
        // Never over a published world's database: only the era's own is built.
        if crate::host_config::plays(&text, dir).database != "era" {
            return Err(
                "This world plays a published world: unpublish it to build its world database."
                    .to_owned(),
            );
        }
        let output = crate::components::command(&import)
            .args(checkout_build_arguments(world, &pack))
            .current_dir(dir)
            .output()
            .map_err(|e| e.to_string())?;
        if !output.status.success() {
            return Err(crate::host_config::redact(&String::from_utf8_lossy(
                &output.stderr,
            )));
        }
        let _ = std::fs::remove_file(&record);
        Ok(())
    };
    let said = with_characters_checked(
        dir,
        &era,
        &pack,
        || get_database(&era, chosen, lines, checkout, fetch, build),
        |pack, shard| {
            let import = crate::host_world::Import {
                program: import.clone(),
            };
            import.guard(pack, shard)
        },
    )
    .map_err(|why| if stop.stopped() { STOPPED.into() } else { why })?;
    Ok(said_with_releases(
        said,
        chosen,
        crate::host_world::releases_from(crate::host_world::releases_folder().as_deref()),
    ))
}

/// [`get_world_database`] from the era's own release.
pub(crate) fn get_own_database(
    dir: &Path,
    stop: &Stop,
    tell: &dyn Fn(Step),
) -> Result<String, String> {
    get_world_database(dir, Source::Release, None, stop, tell)
}

/// Fetch a world database with `run`, the world's own import tool given the arguments `args`: what
/// it said, its steps told to `tell`. One from before it told them is asked again without.
fn fetch_telling(
    mut args: Vec<std::ffi::OsString>,
    tell: &dyn Fn(Step),
    run: impl Fn(&[std::ffi::OsString], &mut dyn FnMut(&str)) -> Result<(), String>,
) -> Result<String, String> {
    let ask = |args: &[std::ffi::OsString]| -> Result<String, String> {
        let mut said = String::new();
        run(args, &mut |line| match Step::said(line) {
            Some(step) => tell(step),
            None => said.extend([line, "\n"]),
        })?;
        Ok(said)
    };
    args.push("--progress".into());
    match ask(&args) {
        Err(why) if why == TOO_OLD || why.contains("unknown argument") => {
            args.pop();
            ask(&args)
        }
        done => done,
    }
}

/// Get the world database `pack` of the era `era` for the world in `dir` with `get`. When its
/// characters played another era's world until now, they are backed up first, and `guard` says
/// whether their saved houses keep their places on the new one: if not, it isn't kept, and the
/// world is as it was.
fn with_characters_checked(
    dir: &Path,
    era: &str,
    pack: &Path,
    get: impl FnOnce() -> Result<String, String>,
    guard: impl FnOnce(&Path, &Path) -> Result<(), String>,
) -> Result<String, String> {
    let shard = crate::host_world::shard_path(dir);
    // A world whose own era's database is here already goes on with it.
    if !shard.is_file() || pack.is_file() || !crate::host_months::has_months(era) {
        return get();
    }
    back_up(&shard, &dir.join("backups"), era)?;
    let before = crate::host_world::record(dir);
    let said = get()?;
    if let Err(why) = guard(pack, &shard) {
        let _ = std::fs::remove_file(pack);
        let _ = std::fs::remove_file(crate::host_config::base_record(pack));
        crate::host_world::save(dir, &before)?;
        return Err(format!(
            "{why}\nThe world database was not kept. Set the world back to the era it played in its settings."
        ));
    }
    Ok(said)
}

/// Copy the stopped world's character database `shard` into `folder`, as it is before the world
/// plays `era`'s world, beside any copy made before.
fn back_up(shard: &Path, folder: &Path, era: &str) -> Result<(), String> {
    std::fs::create_dir_all(folder).map_err(|e| format!("{}: {e}", folder.display()))?;
    let name = shard.file_name().unwrap_or_default().to_string_lossy();
    let copy = (1_u32..)
        .map(|n| match n {
            1 => format!("{name}.before-{era}"),
            n => format!("{name}.before-{era}-{n}"),
        })
        .find(|copy| !folder.join(copy).exists())
        .unwrap_or_default();
    // Beside it, what a server that was cut short had not written into it yet.
    for part in ["", "-wal"] {
        let from = shard.with_file_name(format!("{name}{part}"));
        if from.is_file() {
            let to = folder.join(format!("{copy}{part}"));
            std::fs::copy(&from, &to)
                .map_err(|e| format!("Could not back up the characters: {e}"))?;
        }
    }
    Ok(())
}

/// What Get world database says, `said`, and, for a world's own release (`source`) read from a
/// folder in place of GitHub's, that it was (`from`, [`crate::host_world::releases_from`]): its
/// import tool reads the folder the launcher does. ACE's world databases come from ACE's releases
/// whatever the folder.
fn said_with_releases(said: String, source: Source, from: Option<String>) -> String {
    match from {
        Some(from) if source == Source::Release => format!("{said} {from}"),
        _ => said,
    }
}

/// Where Get world database takes a world's database from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Source {
    /// Its era's published release.
    Release,
    /// ACE's world database for its era, from ACE's own releases: the operator's choice for
    /// Infiltration and the end of retail.
    Ace,
    /// The New Dereth world fetched for Lyceum, built.
    Checkout,
}

/// The first Empyrean whose import tool fetches `empyrean-world`'s layers.
const WORLD_LINES_SINCE: (u64, u64, u64) = (0, 3, 19);

/// Whether the world `definition` runs fetches `empyrean-world`'s layers: a checkout's build, or an
/// Empyrean from [`WORLD_LINES_SINCE`] on.
fn has_world_lines(definition: &host_runtime::Definition) -> bool {
    definition.checkout
        || dereth_world_release::version(&definition.version)
            .is_some_and(|v| v >= WORLD_LINES_SINCE)
}

/// `empyrean-import`'s arguments to build the world database `pack` from the world repository
/// whose world file is `world`, at its newest layer.
fn checkout_build_arguments(world: &Path, pack: &Path) -> Vec<std::ffi::OsString> {
    vec![
        "world".into(),
        "build".into(),
        "--world".into(),
        world.as_os_str().to_owned(),
        "--out".into(),
        pack.as_os_str().to_owned(),
    ]
}

/// Get a world of `era`'s database from `source`, by `fetch` (with `empyrean-import fetch`'s
/// arguments for its release, from [`world_arguments`]; `lines` says whether the world's Empyrean
/// fetches `empyrean-world`'s layers) or `build` (from the world file `checkout`, the New Dereth
/// world fetched for Lyceum, when there is one). A New Dereth world whose release cannot be fetched
/// is built from the checkout; an AC1 era's whose `empyrean-world` release cannot be fetched takes
/// the world database the era played before, saying so. What the world's page says.
fn get_database(
    era: &str,
    source: Source,
    lines: bool,
    checkout: Option<&Path>,
    mut fetch: impl FnMut(&[String]) -> Result<(), String>,
    build: impl FnOnce(&Path) -> Result<(), String>,
) -> Result<String, String> {
    let from = |world: &Path| world.parent().unwrap_or(world).display().to_string();
    let checkout = checkout.filter(|_| era == "newdereth");
    if source == Source::Checkout {
        let world = checkout.ok_or(
            "Only a New Dereth world is built from a world's folder, and New Dereth's world is not fetched for Lyceum yet.",
        )?;
        build(world)?;
        return Ok(format!(
            "Built the world database from New Dereth's world in {}.",
            from(world)
        ));
    }
    if source == Source::Ace {
        let arguments = world_arguments(era, Source::Ace, lines)?;
        fetch(&arguments)?;
        return Ok("ACE's world database is ready.".into());
    }
    let arguments = world_arguments(era, Source::Release, lines)?;
    let before = world_arguments(era, Source::Release, false)
        .ok()
        .filter(|b| *b != arguments && era != "newdereth");
    match (fetch(&arguments), checkout) {
        (Ok(()), _) => Ok("The world database is ready.".into()),
        (Err(why), _) if before.is_some() => {
            fetch(before.as_deref().unwrap_or_default()).map_err(|e| {
                format!("{why} The world database the era played before could not be fetched either: {e}")
            })?;
            Ok(format!(
                "empyrean-world's world could not be fetched ({}), so this world plays the world database its era played before. The world's page offers the move once it can be fetched.",
                why.trim_end_matches('.')
            ))
        }
        (Err(why), Some(world)) => {
            build(world)
                .map_err(|e| format!("{why} Building it from New Dereth's world failed too: {e}"))?;
            Ok(format!(
                "The published world database could not be fetched, so it was built from New Dereth's world in {}.",
                from(world)
            ))
        }
        (Err(why), None) if era == "newdereth" => Err(format!(
            "{why} With New Dereth's world fetched for Lyceum, its world database is built from that instead."
        )),
        (Err(why), None) => Err(why),
    }
}

/// Bring the supervisor of the stopped world in `dir` (`wrapper`, the launcher copied into the
/// world's `manager` folder when it was made) up to the launcher `launcher` when they differ, so a
/// world made by an older launcher runs this one's supervisor. A running world's (its run lock
/// held) is never touched. The launcher is written into the file that is there, which keeps what a
/// system service was granted on it. Whether it was brought up.
///
/// # Errors
/// A file that will not read or write.
fn refresh_supervisor(dir: &Path, wrapper: &Path, launcher: &Path) -> Result<bool, String> {
    if host_runtime::active(dir) {
        return Ok(false);
    }
    let new = std::fs::read(launcher).map_err(|e| format!("{}: {e}", launcher.display()))?;
    if std::fs::read(wrapper).is_ok_and(|old| old == new) {
        return Ok(false);
    }
    std::fs::write(wrapper, new)
        .map_err(|e| format!("Could not bring the world's supervisor up to date: {e}"))?;
    Ok(true)
}

/// Start a world. A New Dereth world plays the data set the Library built, as it is now: it is
/// not started while none is.
#[tauri::command]
pub fn start_host(
    shared: State<'_, Shared>,
    sharing: State<'_, crate::share::Shared>,
    backend: State<'_, crate::backend::Shared>,
    id: String,
) -> Result<(), String> {
    let land = data_set(&backend);
    let mut store = lock(&shared);
    let dir = host_dir(&store.root, &id)?;
    if store.closing || store.busy.contains_key(&id) || host_runtime::active(&dir) {
        return Err("This world is busy or already running.".into());
    }
    if busy_elsewhere(&dir) {
        return Err(ELSEWHERE.into());
    }
    let definition = host_runtime::read_definition(&dir)?;
    if !prepared(&dir, definition.game) {
        return Err("Get the world database first.".into());
    }
    if definition.game == Game::Dereth {
        let config = dir.join("empyrean.toml");
        let text = std::fs::read_to_string(&config).map_err(|e| e.to_string())?;
        let played = crate::host_config::with_data_set(&text, &dir, land.as_deref())?;
        if played != text {
            validate_config(&definition.program, &dir, &played)?;
        }
    }
    // A Yalain world others may join is told the address they reach it at.
    if definition.game == Game::Auberean {
        crate::host_yalain::check_updates_off(
            &std::fs::read_to_string(dir.join(crate::host_yalain::CONFIG)).unwrap_or_default(),
        )?;
        let settings = crate::host_yalain::read(&dir)?;
        let here = crate::share::view(&sharing);
        let address = crate::host_yalain::advertised(
            &settings.bind,
            here.lan,
            here.public,
            here.shared_address,
        )?;
        crate::host_yalain::keep_advertised(&dir, address)?;
    }
    // A world made by an older launcher runs this one's supervisor.
    if let Err(e) = std::env::current_exe()
        .map_err(|e| e.to_string())
        .and_then(|me| refresh_supervisor(&dir, &definition.wrapper, &me))
    {
        eprintln!("dereth-launcher: {e}");
    }
    if crate::host_service::installed(&dir) {
        return crate::host_service::start(&dir);
    }
    let _ = std::fs::remove_file(dir.join("stop.request"));
    let child = supervisor(&definition.wrapper, &dir)
        .spawn()
        .map_err(|e| e.to_string())?;
    store.children.push((id.clone(), child));
    store.messages.remove(&id);
    Ok(())
}

/// The command that runs the world in `dir` under its supervisor `wrapper`, this launcher's own
/// copy, which keeps a maintainer's GitHub token ([`crate::spawn::launcher_as_host`]).
pub fn supervisor(wrapper: &Path, dir: &Path) -> std::process::Command {
    let mut command =
        crate::components::background(crate::spawn::launcher_as_host(wrapper), wrapper);
    command
        .arg("--run-host")
        .arg(dir)
        .arg(std::process::id().to_string())
        .current_dir(dir);
    command
}
#[tauri::command]
pub fn stop_host(shared: State<'_, Shared>, id: String) -> Result<(), String> {
    let store = lock(&shared);
    let dir = host_dir(&store.root, &id)?;
    host_runtime::request_stop(&dir)
}
/// Save a world's settings. A New Dereth world plays the data set the Library built, and is not
/// saved as one while none is; a world moved off New Dereth no longer plays it. A world keeps the
/// era it plays, and is moved only to one the launcher offers.
#[tauri::command]
pub async fn save_host(
    shared: State<'_, Shared>,
    backend: State<'_, crate::backend::Shared>,
    id: String,
    settings: Settings,
) -> Result<(), String> {
    settings.validate()?;
    let land = data_set(&backend);
    let new_dereth = crate::backend::lock(&backend).offers_new_dereth();
    let shared = shared.inner().clone();
    let dir = begin(&shared, &id, "Checking the settings...")?;
    let result = tauri::async_runtime::spawn_blocking(move || {
        let definition = host_runtime::read_definition(&dir)?;
        let text = std::fs::read_to_string(dir.join("empyrean.toml")).map_err(|e| e.to_string())?;
        let before = Settings::from_config(&text)?;
        crate::host_config::check_era_offered(&settings.era, Some(&before.era), new_dereth)?;
        crate::host_months::may_change_era(&dir, &text, &settings.era)?;
        if cfg!(windows) && crate::host_service::installed(&dir) && before.dats != settings.dats {
            return Err(
                "Turn off running in the background before changing the game data folder.".into(),
            );
        }
        let saved = crate::host_config::save_over(&text, &dir, &settings)?;
        let saved = crate::host_config::with_data_set(&saved, &dir, land.as_deref())?;
        validate_config(&definition.program, &dir, &saved)?;
        let month_files = |text: &str| crate::host_config::plays(text, &dir).month_files;
        if month_files(&text) && !month_files(&saved) {
            crate::host_world::without_month_files(&dir)?;
        }
        Ok(())
    })
    .await
    .map_err(|e| e.to_string())
    .and_then(|result| result);
    if result.is_ok() {
        crate::backend::lock(&backend).hosted_eras_changed();
    }
    let running = dir_of(&shared, &id).is_ok_and(|dir| host_runtime::active(&dir));
    finish(
        &shared,
        &id,
        result,
        if running {
            "Saved. Restart the world to use the new settings."
        } else {
            "Saved."
        },
    );
    Ok(())
}
/// Save a Yalain world's settings. A running world takes them at its next start.
#[tauri::command]
pub async fn save_yalain_host(
    shared: State<'_, Shared>,
    id: String,
    settings: Settings,
) -> Result<(), String> {
    crate::host_yalain::validate(&settings)?;
    let shared = shared.inner().clone();
    let dir = begin(&shared, &id, "Saving the settings...")?;
    let text = std::fs::read_to_string(dir.join(crate::host_yalain::CONFIG)).unwrap_or_default();
    let result =
        if settings.federation.enabled && !crate::host_config::plays(&text, &dir).network_key {
            Err("Save the world's key before linking it to the Dereth Network.".to_owned())
        } else {
            crate::host_yalain::write(&dir, &settings)
        };
    let running = host_runtime::active(&dir);
    finish(
        &shared,
        &id,
        result,
        if running {
            "Saved. Restart the world to use the new settings."
        } else {
            "Saved."
        },
    );
    Ok(())
}

/// Keep the world's Dereth Network key, pasted from the network's registration, in its folder,
/// and name that file in its configuration ([`crate::host_config::save_network_key`]). A paste
/// that is not a key is refused in plain words. The key is never logged or put in a message.
#[tauri::command]
pub async fn save_host_key(
    shared: State<'_, Shared>,
    id: String,
    key: String,
) -> Result<(), String> {
    crate::host_config::network_key(&key)?;
    let shared = shared.inner().clone();
    let dir = begin(&shared, &id, "Saving the key...")?;
    let result = tauri::async_runtime::spawn_blocking(move || {
        let definition = host_runtime::read_definition(&dir)?;
        let config = host_runtime::config_file(definition.game);
        let text = std::fs::read_to_string(dir.join(config)).map_err(|e| e.to_string())?;
        let next = crate::host_config::save_network_key(&dir, &text, &key)?;
        if next == text {
            Ok(())
        } else if definition.game == Game::Auberean {
            crate::host_yalain::keep_config(&dir, &next)
        } else {
            validate_config(&definition.program, &dir, &next)
        }
    })
    .await
    .map_err(|e| e.to_string())
    .and_then(|result| result);
    finish(&shared, &id, Ok(()), "");
    result
}
pub(crate) fn dir_of(shared: &Shared, id: &str) -> Result<PathBuf, String> {
    host_dir(&lock(shared).root, id)
}
#[tauri::command]
pub fn open_host_config(shared: State<'_, Shared>, id: String) -> Result<(), String> {
    let dir = dir_of(&shared, &id)?;
    let config = host_runtime::config_file(host_runtime::read_definition(&dir)?.game);
    let editor = if cfg!(windows) {
        "notepad.exe"
    } else if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    };
    let mut command = crate::spawn::command(editor);
    if cfg!(target_os = "macos") {
        // A .toml file has no application of its own on a Mac: open it as text.
        command.arg("-t");
    }
    command
        .arg(dir.join(config))
        .spawn()
        .map_err(|e| e.to_string())?;
    Ok(())
}
/// Show the server's folder: its configuration, databases, log and backups.
#[tauri::command]
pub fn open_host_folder(shared: State<'_, Shared>, id: String) -> Result<(), String> {
    crate::components::open_folder(&dir_of(&shared, &id)?)
}

/// Show one of a world's files in the system's file browser: its `config` (`empyrean.toml` or
/// `yalain.toml`), its `log`, or its `folder`.
#[tauri::command]
pub fn reveal_host(shared: State<'_, Shared>, id: String, place: String) -> Result<(), String> {
    let dir = dir_of(&shared, &id)?;
    let path = match place.as_str() {
        "config" => dir.join(host_runtime::config_file(
            host_runtime::read_definition(&dir)?.game,
        )),
        "log" => dir.join(host_runtime::LOG_FILE),
        "folder" => dir,
        _ => return Err("The launcher does not know where that is.".into()),
    };
    crate::local::reveal(&path)
}

/// Pass a line to a running world's console. Its answer comes back in the world's log.
#[tauri::command]
pub fn host_command(shared: State<'_, Shared>, id: String, line: String) -> Result<(), String> {
    host_runtime::queue_command(&dir_of(&shared, &id)?, &line)
}
#[tauri::command]
pub async fn export_host_logs(
    app: tauri::AppHandle,
    shared: State<'_, Shared>,
    id: String,
) -> Result<(), String> {
    let dir = dir_of(&shared, &id)?;
    let log = std::fs::read_to_string(dir.join(host_runtime::LOG_FILE)).unwrap_or_else(|_| {
        views(&shared)
            .into_iter()
            .find(|h| h.id == id)
            .map(|h| h.logs.join("\n"))
            .unwrap_or_default()
    });
    let Some(file) = app
        .dialog()
        .file()
        .set_file_name("server.log")
        .blocking_save_file()
    else {
        return Ok(());
    };
    std::fs::write(file.into_path().map_err(|e| e.to_string())?, log).map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn set_host_service(
    shared: State<'_, Shared>,
    id: String,
    enabled: bool,
) -> Result<(), String> {
    let shared = shared.inner().clone();
    let dir = begin(
        &shared,
        &id,
        if enabled {
            "Setting the world up to run in the background..."
        } else {
            "Stopping it running in the background..."
        },
    )?;
    let result = tauri::async_runtime::spawn_blocking(move || {
        if enabled {
            let definition = host_runtime::read_definition(&dir)?;
            let game = definition.game;
            if !prepared(&dir, game) {
                return Err("Get the world database first.".into());
            }
            if definition.checkout {
                return Err(
                    "A world on this checkout's build runs only while the launcher is open.".into(),
                );
            }
            // A Windows service runs as an account of its own, which cannot read the world
            // database Yalain keeps in the player's own cache: the world keeps it in its folder.
            if cfg!(windows) && game == Game::Auberean {
                crate::host_yalain::keep_own_world_database(&definition.program, &dir)?;
            }
            crate::host_service::install(&dir)
        } else {
            crate::host_service::remove(&dir)
        }
    })
    .await
    .map_err(|e| e.to_string())
    .and_then(|result| result);
    finish(
        &shared,
        &id,
        result,
        if enabled {
            "Runs in the background from now on."
        } else {
            "Runs only while the launcher is open from now on."
        },
    );
    Ok(())
}

/// Delete a stopped server, its databases and everything else in its folder. The page has the
/// person confirm it in place first.
#[tauri::command]
pub async fn remove_host(shared: State<'_, Shared>, id: String) -> Result<(), String> {
    let dir = dir_of(&shared, &id)?;
    if host_runtime::active(&dir) {
        return Err("Stop the world before deleting it.".into());
    }
    if crate::host_service::installed(&dir) {
        return Err("Turn off running in the background before deleting the world.".into());
    }
    let dir = begin(&shared, &id, "Deleting...")?;
    // The servers' folder is `hosts` in the launcher's data folder, which keeps which worlds in
    // the list are which servers.
    let data = lock(&shared).root.parent().map(Path::to_path_buf);
    let result = data
        .ok_or_else(|| "Invalid worlds folder".to_owned())
        .and_then(|data| crate::host_publication::forget_host(&data, &id))
        .and_then(|()| {
            // A file that is open can't go everywhere.
            let held = lock(&shared).busy.get_mut(&id).and_then(|b| b.1.take());
            drop(held);
            std::fs::remove_dir_all(&dir).map_err(|e| format!("Could not delete the world: {e}"))
        });
    let mut store = lock(&shared);
    store.busy.remove(&id);
    if let Err(error) = &result {
        store.messages.insert(id, error.clone());
    }
    result
}

/// Before the window closes: the worlds the launcher runs (its own, and any it started from a
/// folder it knows) are asked to stop, once the person agrees, and the launcher quits when they
/// have. True while the window must stay open.
pub fn confirm_close(
    app: &tauri::AppHandle,
    shared: &Shared,
    local: &crate::local::Shared,
) -> bool {
    let directories = {
        let mut store = lock(shared);
        if store.closing {
            return true;
        }
        if store.creating || !store.busy.is_empty() {
            app.dialog()
                .message("A world is still busy. Wait for it to finish before quitting.")
                .show(|_| {});
            return true;
        }
        store
            .children
            .retain_mut(|(_, child)| !matches!(child.try_wait(), Ok(Some(_))));
        if store.children.is_empty() && !crate::local::any_started(local) {
            return false;
        }
        store.closing = true;
        store
            .children
            .iter()
            .filter_map(|(id, _)| host_dir(&store.root, id).ok())
            .collect::<Vec<_>>()
    };
    let app = app.clone();
    let shared = shared.clone();
    let local = local.clone();
    app.dialog()
        .message("Stop the worlds you are hosting and quit? Saving may take a moment.")
        .title("Your worlds are running")
        .buttons(tauri_plugin_dialog::MessageDialogButtons::OkCancel)
        .show(move |confirmed| {
            if !confirmed {
                lock(&shared).closing = false;
                return;
            }
            for dir in &directories {
                if host_runtime::request_stop(dir).is_err() {
                    lock(&shared).closing = false;
                    return;
                }
            }
            crate::local::stop_all(&local);
            std::thread::spawn(move || loop {
                let done = {
                    let mut store = lock(&shared);
                    store
                        .children
                        .retain_mut(|(_, child)| !matches!(child.try_wait(), Ok(Some(_))));
                    store.children.is_empty() && !crate::local::any_started(&local)
                };
                if done {
                    app.exit(0);
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(200));
            });
        });
    true
}

/// Look for an update for one server. What it found, or why it could not look, is the update's
/// own message; the server's line is left alone.
/// Whether the world `id` is an Empyrean world: the only kind the launcher updates from a release
/// (a Yalain world runs the Yalain it was made with).
/// The server a world of `game` runs, by name.
fn server_name(game: Game) -> &'static str {
    match game {
        Game::Dereth => "Empyrean",
        Game::Auberean => "Yalain",
    }
}

/// Whether the world `id` is one whose server takes updates: every world the launcher keeps,
/// Empyrean's and Yalain's (a local build's says so when asked).
fn updatable(shared: &Shared, id: &str) -> bool {
    dir_of(shared, id)
        .and_then(|dir| host_runtime::read_definition(&dir))
        .is_ok()
}

fn check_update(shared: &Shared, id: &str) -> Result<(), String> {
    if !updatable(shared, id) {
        return Ok(());
    }
    let dir = begin(shared, id, "Checking for updates...")?;
    let result = crate::host_updates::check(&dir);
    // The world's own releases too: a world whose era plays a world repository, and a Yalain
    // world's world database.
    let world = crate::host_world::check_now(&dir, None);
    finish(shared, id, Ok(()), "");
    result.and(world)
}

/// While the launcher is open, look for server updates once an hour.
pub fn watch(shared: Shared) {
    std::thread::spawn(move || loop {
        for host in views(&shared) {
            let _ = check_update(&shared, &host.id);
        }
        std::thread::sleep(std::time::Duration::from_secs(3600));
    });
}

#[tauri::command]
pub fn check_host_update(shared: State<'_, Shared>, id: String) -> Result<(), String> {
    let shared = shared.inner().clone();
    std::thread::spawn(move || {
        let _ = check_update(&shared, &id);
    });
    Ok(())
}

/// Whether the world `id` updates by itself while it runs.
#[tauri::command]
pub fn set_host_automatic_updates(
    shared: State<'_, Shared>,
    id: String,
    on: bool,
) -> Result<(), String> {
    if !updatable(&shared, &id) {
        return Err("No such world.".into());
    }
    let dir = dir_of(&shared, &id)?;
    crate::host_updates::set_automatic(&dir, on)
}

#[tauri::command]
pub async fn cancel_host_update(shared: State<'_, Shared>, id: String) -> Result<(), String> {
    let shared = shared.inner().clone();
    let dir = begin(&shared, &id, "Canceling the update...")?;
    let result = tauri::async_runtime::spawn_blocking(move || crate::host_updates::cancel(&dir))
        .await
        .map_err(|e| e.to_string())
        .and_then(|r| r);
    finish(&shared, &id, result, "");
    Ok(())
}

#[tauri::command]
pub async fn approve_host_update(
    shared: State<'_, Shared>,
    id: String,
    version: String,
) -> Result<(), String> {
    let shared = shared.inner().clone();
    if !updatable(&shared, &id) {
        return Err("No such world.".into());
    }
    let server = server_name(host_runtime::read_definition(&dir_of(&shared, &id)?)?.game);
    let dir = begin(&shared, &id, &format!("Downloading {server} {version}..."))?;
    let result = tauri::async_runtime::spawn_blocking(move || {
        crate::host_updates::stage(&dir, Some(&version))
    })
    .await
    .map_err(|e| e.to_string())
    .and_then(|r| r);
    finish(&shared, &id, result, "");
    Ok(())
}

#[tauri::command]
pub async fn rollback_host_update(
    app: tauri::AppHandle,
    shared: State<'_, Shared>,
    id: String,
) -> Result<(), String> {
    let server = server_name(host_runtime::read_definition(&dir_of(&shared, &id)?)?.game);
    if !app
        .dialog()
        .message(format!("Go back to the previous {server} and the databases from before the update? Anything played since the update is lost."))
        .title("Undo update")
        .buttons(tauri_plugin_dialog::MessageDialogButtons::OkCancel)
        .blocking_show()
    {
        return Ok(());
    }
    let shared = shared.inner().clone();
    let dir = begin(&shared, &id, "Undoing the update...")?;
    let result = tauri::async_runtime::spawn_blocking(move || {
        let guard = std::fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(false)
            .open(dir.join("run.lock"))
            .map_err(|e| e.to_string())?;
        guard
            .try_lock()
            .map_err(|_| "Stop the world before undoing its update.")?;
        crate::host_updates::rollback(&dir)
    })
    .await
    .map_err(|e| e.to_string())
    .and_then(|r| r);
    finish(&shared, &id, result, "");
    Ok(())
}

/// Take the newer world `release` found for the world `id`'s world repository: it downloads now,
/// and goes in the next time the world stops or starts. A stopped world on a month of its own has
/// that month made again from it.
#[tauri::command]
pub async fn take_world_update(
    shared: State<'_, Shared>,
    backend: State<'_, crate::backend::Shared>,
    newest: State<'_, crate::host_months::Shared>,
    components: State<'_, crate::components::Shared>,
    id: String,
    release: String,
) -> Result<(), String> {
    let on_month = crate::host_world::record(&dir_of(&shared, &id)?).month;
    if on_month.is_some() {
        return crate::host_months::ask(&shared, &backend, &newest, &components).start(&id, None);
    }
    let shared = shared.inner().clone();
    let dir = begin(
        &shared,
        &id,
        &format!("Downloading the world's {release}..."),
    )?;
    let result = tauri::async_runtime::spawn_blocking(move || {
        crate::host_world::check_now(&dir, Some(&release))
    })
    .await
    .map_err(|e| e.to_string())
    .and_then(|r| r);
    finish(&shared, &id, result, "");
    Ok(())
}

/// Drop the newer world downloaded for the world `id`.
#[tauri::command]
pub async fn cancel_world_update(shared: State<'_, Shared>, id: String) -> Result<(), String> {
    let shared = shared.inner().clone();
    let dir = begin(&shared, &id, "Canceling the world update...")?;
    let result = tauri::async_runtime::spawn_blocking(move || crate::host_world::cancel(&dir))
        .await
        .map_err(|e| e.to_string())
        .and_then(|r| r);
    finish(&shared, &id, result, "");
    Ok(())
}

/// Move the stopped world `id`, which plays another world database, onto the world its era's line
/// offers (`empyrean-world`'s), once its saved houses are checked against it.
#[tauri::command]
pub async fn move_world(
    app: tauri::AppHandle,
    shared: State<'_, Shared>,
    id: String,
) -> Result<(), String> {
    let dir = dir_of(&shared, &id)?;
    let words = crate::host_world::view(&dir)
        .and_then(|v| v.movable.map(|r| format!("{} {r}", v.name)))
        .ok_or("There is no world to move to.")?;
    if !app
        .dialog()
        .message(format!("Move this world to {words}? Its characters and houses come with it, and Undo puts the world database it plays now back."))
        .title("Move world")
        .buttons(tauri_plugin_dialog::MessageDialogButtons::OkCancel)
        .blocking_show()
    {
        return Ok(());
    }
    let shared = shared.inner().clone();
    let dir = begin(&shared, &id, &format!("Moving the world to {words}..."))?;
    let result = tauri::async_runtime::spawn_blocking(move || {
        let guard = std::fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(false)
            .open(dir.join("run.lock"))
            .map_err(|e| e.to_string())?;
        guard
            .try_lock()
            .map_err(|_| "Stop the world before moving it.")?;
        crate::host_world::move_now(&dir).map(|_| ())
    })
    .await
    .map_err(|e| e.to_string())
    .and_then(|r| r);
    finish(&shared, &id, result, "");
    Ok(())
}

/// Undo the stopped world `id`'s last world update: the world it played before goes back in.
#[tauri::command]
pub async fn undo_world_update(
    app: tauri::AppHandle,
    shared: State<'_, Shared>,
    id: String,
) -> Result<(), String> {
    if !app
        .dialog()
        .message("Go back to the world this world played before its last world update? Characters keep what they did since.")
        .title("Undo world update")
        .buttons(tauri_plugin_dialog::MessageDialogButtons::OkCancel)
        .blocking_show()
    {
        return Ok(());
    }
    let shared = shared.inner().clone();
    let dir = begin(&shared, &id, "Undoing the world update...")?;
    let result = tauri::async_runtime::spawn_blocking(move || {
        let guard = std::fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(false)
            .open(dir.join("run.lock"))
            .map_err(|e| e.to_string())?;
        guard
            .try_lock()
            .map_err(|_| "Stop the world before undoing its world update.")?;
        crate::host_world::rollback(&dir).map(|_| ())
    })
    .await
    .map_err(|e| e.to_string())
    .and_then(|r| r);
    finish(&shared, &id, result, "");
    Ok(())
}

/// Restore the backup `backup` of the stopped world `id`, which the page has asked about.
#[tauri::command]
pub async fn restore_host_backup(
    shared: State<'_, Shared>,
    id: String,
    backup: String,
) -> Result<(), String> {
    let shared = shared.inner().clone();
    let dir = begin(&shared, &id, "Restoring the backup...")?;
    let result = tauri::async_runtime::spawn_blocking(move || {
        let guard = std::fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(false)
            .open(dir.join("run.lock"))
            .map_err(|e| e.to_string())?;
        guard
            .try_lock()
            .map_err(|_| "Stop the world before restoring a backup.")?;
        crate::host_backups::restore(&dir, &backup)
    })
    .await
    .map_err(|e| e.to_string())
    .and_then(|r| r);
    finish(&shared, &id, result, "Restored the backup.");
    Ok(())
}

#[tauri::command]
pub async fn publish_host_world(
    app: tauri::AppHandle,
    shared: State<'_, Shared>,
    components: State<'_, crate::components::Shared>,
    backend: State<'_, crate::backend::Shared>,
    id: String,
    world: Option<PathBuf>,
) -> Result<(), String> {
    let game = host_runtime::read_definition(&dir_of(&shared, &id)?)?.game;
    if game == Game::Auberean {
        return publish_athenaeum_world(app, shared, id, world).await;
    }
    let world = match world {
        Some(world) => world,
        None => match app
            .dialog()
            .file()
            .set_title("Choose the Lyceum world to publish")
            .add_filter("Lyceum world", &["toml"])
            .blocking_pick_file()
        {
            Some(file) => file.into_path().map_err(|e| e.to_string())?,
            None => return Ok(()),
        },
    };
    if let Some(why) = crate::host_publication::gone(&dir_of(&shared, &id)?, &world) {
        return Err(why);
    }
    let builder = crate::components::begin_build(&components)?;
    let dir = match begin(&shared, &id, "Publishing the world...") {
        Ok(dir) => dir,
        Err(error) => {
            crate::components::finish_build(&components);
            return Err(error);
        }
    };
    let ac2 = crate::components::lyceum_ac2(&components, &backend);
    let result = tauri::async_runtime::spawn_blocking(move || {
        crate::host_publication::publish(&dir, &world, &builder, ac2.as_deref()).map(|_| ())
    })
    .await
    .map_err(|e| e.to_string())
    .and_then(|r| r);
    crate::components::finish_build(&components);
    // What the world plays now is on its page; only a failure is said.
    finish(&shared, &id, result, "");
    Ok(())
}

/// Publish the Athenaeum world `world` (its folder; asked for when `None`) to the Yalain world
/// `id`, with the world's own Yalain.
async fn publish_athenaeum_world(
    app: tauri::AppHandle,
    shared: State<'_, Shared>,
    id: String,
    world: Option<PathBuf>,
) -> Result<(), String> {
    let world = match world {
        Some(world) => world,
        None => match app
            .dialog()
            .file()
            .set_title("Choose the Athenaeum world to publish (its folder)")
            .blocking_pick_folder()
        {
            Some(folder) => folder.into_path().map_err(|e| e.to_string())?,
            None => return Ok(()),
        },
    };
    let dir = dir_of(&shared, &id)?;
    if let Some(why) = crate::host_publication::gone(&dir, &world) {
        return Err(why);
    }
    let yalain = host_runtime::read_definition(&dir)?.program;
    let shared = shared.inner().clone();
    let dir = begin(&shared, &id, "Publishing the world...")?;
    let result = tauri::async_runtime::spawn_blocking(move || {
        crate::host_publication::publish_athenaeum(&dir, &world, &yalain).map(|_| ())
    })
    .await
    .map_err(|e| e.to_string())
    .and_then(|r| r);
    finish(&shared, &id, result, "");
    Ok(())
}

/// Put the world back on its era's world database (a Yalain world, on the one its Yalain pins), so
/// it no longer plays the Lyceum or Athenaeum world published to it.
#[tauri::command]
pub async fn unpublish_host_world(shared: State<'_, Shared>, id: String) -> Result<(), String> {
    let game = host_runtime::read_definition(&dir_of(&shared, &id)?)?.game;
    let shared = shared.inner().clone();
    let dir = begin(&shared, &id, "Restoring the world base...")?;
    let result = tauri::async_runtime::spawn_blocking(move || match game {
        Game::Dereth => crate::host_publication::unpublish(&dir),
        Game::Auberean => crate::host_publication::unpublish_athenaeum(&dir),
    })
    .await
    .map_err(|e| e.to_string())
    .and_then(|r| r);
    finish(&shared, &id, result, "");
    Ok(())
}

#[tauri::command]
pub fn open_host_world(
    shared: State<'_, Shared>,
    backend: State<'_, crate::backend::Shared>,
    id: String,
) -> Result<String, String> {
    let dir = dir_of(&shared, &id)?;
    let slug = crate::backend::lock(&backend).open_host_world(&dir)?;
    // Each answers the status ping on its login port, Yalain as Empyrean.
    crate::backend::Backend::probe(&backend, vec![slug.clone()]);
    Ok(slug)
}

/// What `empyrean-import fetch` is told to get a world of `era`'s database from `source`. Launch,
/// Infiltration and the end of retail play `empyrean-world`'s layers when the world's Empyrean
/// fetches them (`lines`); ACE's world databases (`Source::Ace`) stay for Infiltration and the end
/// of retail, the end of retail's being the import tool's default. New Dereth's is its world
/// repository's line. A world made before Empyrean 0.3.9 keeps its own Empyrean, whose import tool
/// has no `--era`, and of the later eras only Infiltration could be played on one: that tool knows
/// its world by name.
///
/// # Errors
/// ACE's world database for an era that has none.
fn world_arguments(era: &str, source: Source, lines: bool) -> Result<Vec<String>, String> {
    let world = |w: &str| Ok(vec!["--world".to_owned(), w.to_owned()]);
    match (era, source) {
        ("newdereth", _) => world("newdereth-emergence"),
        ("launch", Source::Release) if lines => world("dereth-launch"),
        ("infiltration", Source::Release) if lines => world("dereth-infiltration"),
        ("eor", Source::Release) if lines => world("dereth-eor"),
        // Each by its name, which every Empyrean that plays the era reads: a plain fetch, or one
        // by era, takes empyrean-world's layer on an Empyrean that has them.
        ("eor", _) => world("patches"),
        ("infiltration", _) => world("16py"),
        (era, Source::Ace) => Err(format!(
            "ACE has no world database for {}.",
            dereth_launch::eras::label(Some(era))
        )),
        // Launch is empyrean-world's base; only an Empyrean from before its lines, whose import
        // tool still has it, knows the Launch world by its old name.
        ("launch", _) if lines => world("dereth-launch"),
        ("launch", _) => world("ac1999"),
        (era, _) => Ok(vec!["--era".to_owned(), era.to_owned()]),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A world of `game` in `dir`, made as the launcher makes one: its definition naming its own
    /// copy of the server and its supervisor inside it.
    fn world_in(dir: &Path, game: Game) {
        std::fs::create_dir_all(dir.join("runtime/0.1.0")).unwrap();
        std::fs::create_dir_all(dir.join("manager")).unwrap();
        let id = dir.file_name().unwrap().to_string_lossy().into_owned();
        host_runtime::write_json(
            &dir.join("host.json"),
            &Definition {
                id,
                version: "0.1.0".into(),
                program: dir.join("runtime/0.1.0/server.exe"),
                wrapper: dir.join("manager/dereth-host.exe"),
                checkout: false,
                game,
            },
        )
        .unwrap();
    }

    /// Launch, Infiltration and the end of retail get `empyrean-world`'s layer on an Empyrean that
    /// fetches them; on an older one, the world database each played before. ACE's stays the
    /// operator's choice for Infiltration and the end of retail, and Launch has none. ACE's and the
    /// worlds played before are asked for by name, which every Empyrean that plays the era reads:
    /// a plain fetch, or one by era, takes empyrean-world's layer on an Empyrean that has them.
    #[test]
    fn launch_infiltration_and_the_end_of_retail_get_empyrean_worlds_layers() {
        let args = |era, source, lines| world_arguments(era, source, lines).unwrap();
        assert_eq!(
            args("launch", Source::Release, true),
            ["--world", "dereth-launch"]
        );
        assert_eq!(
            args("infiltration", Source::Release, true),
            ["--world", "dereth-infiltration"]
        );
        assert_eq!(
            args("eor", Source::Release, true),
            ["--world", "dereth-eor"]
        );
        // ACE's, the operator's choice.
        assert_eq!(args("eor", Source::Ace, true), ["--world", "patches"]);
        assert_eq!(args("infiltration", Source::Ace, true), ["--world", "16py"]);
        assert!(world_arguments("launch", Source::Ace, true)
            .unwrap_err()
            .contains("Launch"));
        // Launch is never asked for by the old name of an Empyrean that has the lines.
        assert_eq!(
            args("launch", Source::Checkout, true),
            ["--world", "dereth-launch"]
        );
        // An older Empyrean.
        assert_eq!(args("eor", Source::Release, false), ["--world", "patches"]);
        assert_eq!(
            args("infiltration", Source::Release, false),
            ["--world", "16py"]
        );
        assert_eq!(
            args("launch", Source::Release, false),
            ["--world", "ac1999"]
        );
        for lines in [true, false] {
            assert_eq!(
                args("newdereth", Source::Release, lines),
                ["--world", "newdereth-emergence"]
            );
        }
        let definition = |version: &str, checkout| host_runtime::Definition {
            id: "w".into(),
            version: version.into(),
            program: PathBuf::from("server.exe"),
            wrapper: PathBuf::from("host.exe"),
            checkout,
            game: Game::Dereth,
        };
        assert!(has_world_lines(&definition("0.3.19", false)));
        assert!(has_world_lines(&definition("0.4.0", false)));
        assert!(!has_world_lines(&definition("0.3.18", false)));
        assert!(has_world_lines(&definition("0.3.18", true)));
    }

    /// A world set to a later era gets that era's world database with its characters backed up and
    /// checked against it. One they don't fit isn't kept, and the world serves what it did.
    #[test]
    fn a_later_eras_world_is_kept_only_when_the_characters_fit_it() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path();
        let (pack, shard) = (dir.join("world.pack.infiltration"), dir.join("shard.db"));
        let served = crate::host_world::Record {
            notes: "- Launch.".into(),
            ..Default::default()
        };
        crate::host_world::save(dir, &served).unwrap();
        let get = || {
            std::fs::write(&pack, "infiltration").unwrap();
            crate::host_world::save(dir, &crate::host_world::Record::default()).unwrap();
            Ok("Ready.".to_owned())
        };
        // Nobody has played: there is nothing to check.
        let ready = with_characters_checked(dir, "infiltration", &pack, get, |_, _| {
            panic!("no characters")
        });
        assert_eq!(ready.unwrap(), "Ready.");
        assert!(!dir.join("backups").exists());
        std::fs::remove_file(&pack).unwrap();
        crate::host_world::save(dir, &served).unwrap();
        std::fs::write(&shard, "the characters").unwrap();
        let refused = with_characters_checked(dir, "infiltration", &pack, get, |p, s| {
            assert_eq!((p, s), (pack.as_path(), shard.as_path()));
            Err("A house would move.".into())
        });
        assert!(refused.unwrap_err().starts_with("A house would move."));
        assert!(!pack.exists());
        assert_eq!(crate::host_world::record(dir), served);
        let backup = |name: &str| std::fs::read(dir.join("backups").join(name));
        let first = backup("shard.db.before-infiltration").unwrap();
        assert_eq!(first, b"the characters");
        // Tried again, it fits; the backup made before stays.
        std::fs::write(&shard, "the characters, later").unwrap();
        with_characters_checked(dir, "infiltration", &pack, get, |_, _| Ok(())).unwrap();
        assert!(pack.is_file());
        assert_eq!(backup("shard.db.before-infiltration").unwrap(), first);
        assert_eq!(
            backup("shard.db.before-infiltration-2").unwrap(),
            b"the characters, later"
        );
        // Its own era's database is here: getting it again checks nothing.
        with_characters_checked(dir, "infiltration", &pack, get, |_, _| {
            panic!("the characters play this one")
        })
        .unwrap();
    }

    /// A download's bytes are told apart from what the import tool says of it; one that doesn't
    /// tell them yet still fetches.
    #[test]
    fn a_world_databases_download_is_told_when_the_import_tool_tells_it() {
        let step = r#"{"step":"downloading","what":"base.pack","done":1,"total":2}"#;
        let told = std::cell::RefCell::new(Vec::new());
        let tell = |s: Step| told.borrow_mut().push((s.done, s.total));
        let fetch = |knows: bool| {
            let args = vec!["fetch".into(), "--pack".into()];
            fetch_telling(args, &tell, |args, line| {
                let asked = args.last().is_some_and(|a| a == "--progress");
                if asked && !knows {
                    return Err("unknown argument \"--progress\"".into());
                }
                if asked {
                    line(step);
                }
                line("wrote world.pack");
                Ok(())
            })
        };
        assert_eq!(fetch(true).unwrap(), "wrote world.pack\n");
        assert_eq!(told.take(), [(Some(1), Some(2))]);
        assert_eq!(fetch(false).unwrap(), "wrote world.pack\n");
        assert!(told.take().is_empty());
        let fails = fetch_telling(Vec::new(), &tell, |_, _| Err("No network.".into()));
        assert_eq!(fails.unwrap_err(), "No network.");
    }

    /// One month is made at a time, and its world says how far that is until it is made.
    #[test]
    fn one_worlds_month_is_made_at_a_time() {
        let temp = tempfile::tempdir().unwrap();
        let shared = new(temp.path().to_path_buf());
        let (one, two) = ("host-1", "host-2");
        for id in [one, two] {
            world_in(&temp.path().join("hosts").join(id), Game::Dereth);
        }
        let making = |id: &str| {
            let views = views(&shared);
            views.into_iter().find(|v| v.id == id).unwrap().making
        };
        assert!(stop_month(&shared, one).is_err());
        let (_, stop) = begin_month(&shared, one).unwrap();
        assert_eq!(making(one), Some(Step::named("looking")));
        let step = Step::named("building");
        at_step(&shared, one, step.clone());
        assert_eq!(making(one), Some(step));
        assert_eq!(making(two), None);
        assert!(begin_month(&shared, two).unwrap_err().contains("Another"));
        assert!(may_make_month(&shared).is_err());
        assert!(begin_month(&shared, one).unwrap_err().contains("busy"));
        stop_month(&shared, one).unwrap();
        assert!(stop.stopped());
        finish(&shared, one, Err("Stopped.".into()), "");
        assert_eq!(making(one), None);
        may_make_month(&shared).unwrap();
        begin_month(&shared, two).unwrap();
    }

    /// What one launcher is doing to a world keeps another from changing, starting or deleting it,
    /// until it is done or that launcher is gone.
    #[test]
    fn a_world_another_launcher_is_busy_with_is_left_to_it() {
        let temp = tempfile::tempdir().unwrap();
        let (one, two) = ("host-1", "host-2");
        for id in [one, two] {
            world_in(&temp.path().join("hosts").join(id), Game::Dereth);
        }
        let (first, second) = (new(temp.path().into()), new(temp.path().into()));
        let (dir, _) = begin_month(&first, one).unwrap();
        let why = begin(&second, one, "Checking the settings...").unwrap_err();
        assert!(why.contains("Another launcher"), "{why}");
        assert!(busy_elsewhere(&dir));
        begin(&second, two, "Checking the settings...").unwrap();
        finish(&first, one, Ok(()), "");
        assert!(!busy_elsewhere(&dir));
        begin(&second, one, "Checking the settings...").unwrap();
        drop(second);
        begin_month(&first, one).unwrap();
    }

    /// A launcher that was closed while it made a world left a folder nobody sees: it goes, and
    /// one that another launcher is making, or that has anything of a person's in it, stays.
    #[test]
    fn a_world_that_was_never_finished_goes_when_the_launcher_starts() {
        let temp = tempfile::tempdir().unwrap();
        let hosts = temp.path().join("hosts");
        world_in(&hosts.join("host-1"), Game::Dereth);
        let half = |id: &str| {
            let dir = hosts.join(id);
            std::fs::create_dir_all(dir.join(host_runtime::SERVER_DIR)).unwrap();
            std::fs::create_dir_all(dir.join("manager")).unwrap();
            std::fs::write(dir.join("empyrean.toml"), "").unwrap();
            drop(hold(&dir).unwrap());
            dir
        };
        let (left, making, played) = (half("host-2"), half("host-3"), half("host-4"));
        let earlier = half("host-5");
        std::fs::remove_file(earlier.join(BUSY)).unwrap();
        let named = half("mine");
        std::fs::write(played.join("shard.db"), "the characters").unwrap();
        let held = hold(&making).unwrap();
        new(temp.path().into());
        assert!(!left.exists());
        for dir in [&making, &played, &earlier, &named, &hosts.join("host-1")] {
            assert!(dir.is_dir(), "{}", dir.display());
        }
        drop(held);
        new(temp.path().into());
        assert!(!making.exists());
    }

    /// An import from ACE that was cut short by the launcher's end left a world that isn't whole: it
    /// goes too. One that has been started is a person's, whatever is in its folder.
    #[test]
    fn an_import_from_ace_that_was_cut_short_goes_when_the_launcher_starts() {
        let temp = tempfile::tempdir().unwrap();
        let hosts = temp.path().join("hosts");
        let importing = |id: &str| {
            let dir = hosts.join(id);
            world_in(&dir, Game::Dereth);
            std::fs::create_dir(dir.join(crate::ace_import::FOLDER)).unwrap();
            std::fs::write(dir.join("shard.db"), "the characters").unwrap();
            drop(hold(&dir).unwrap());
            dir
        };
        let (left, started, making) = (
            importing("host-1"),
            importing("host-2"),
            importing("host-3"),
        );
        std::fs::write(started.join("status.json"), "{}").unwrap();
        let held = hold(&making).unwrap();
        let shared = new(temp.path().into());
        assert!(!left.exists());
        assert!(started.is_dir() && making.is_dir());
        drop(held);

        // One that fails or is canceled goes at once, and another can be made.
        begin_making(&shared, "host-3", "Importing from ACE...", "starting").unwrap();
        discard(&shared, "host-3");
        assert!(!making.exists());
        begin_making(&shared, "host-2", "Importing from ACE...", "starting").unwrap();
    }

    /// Get world database says when a world's own release came from a folder of releases in place
    /// of GitHub's; ACE's world databases and a world built from a checkout don't read it.
    #[test]
    fn get_world_database_says_when_it_read_a_folder_of_releases() {
        let from = || {
            Some("World releases are read from f (DERETH_WORLD_RELEASES), not GitHub.".to_owned())
        };
        assert_eq!(
            said_with_releases("The world database is ready.".into(), Source::Release, from()),
            "The world database is ready. World releases are read from f (DERETH_WORLD_RELEASES), not GitHub."
        );
        for source in [Source::Ace, Source::Checkout] {
            assert_eq!(
                said_with_releases("Ready.".into(), source, from()),
                "Ready."
            );
        }
        assert_eq!(
            said_with_releases("Ready.".into(), Source::Release, None),
            "Ready."
        );
    }

    /// Get world database takes `empyrean-world`'s layer for an AC1 era, or ACE's when the operator
    /// chooses it; while `empyrean-world`'s can't be fetched (nothing published yet), the world
    /// database the era played before, said plainly. A failure of both says both.
    #[test]
    fn an_ac1_world_gets_empyrean_worlds_layer_or_aces_by_choice() {
        use std::cell::RefCell;
        let ran = RefCell::new(Vec::new());
        let get = |era: &str, source, published: bool| {
            ran.borrow_mut().clear();
            get_database(
                era,
                source,
                true,
                None,
                |a: &[String]| {
                    ran.borrow_mut().push(a.join(" "));
                    if published || !a.iter().any(|w| w.starts_with("dereth-")) {
                        Ok(())
                    } else {
                        Err("Nothing is published yet.".to_owned())
                    }
                },
                |_: &Path| Ok(()),
            )
        };
        assert_eq!(
            get("eor", Source::Release, true),
            Ok("The world database is ready.".into())
        );
        assert_eq!(*ran.borrow(), ["--world dereth-eor"]);
        assert_eq!(
            get("infiltration", Source::Ace, true),
            Ok("ACE's world database is ready.".into())
        );
        assert_eq!(*ran.borrow(), ["--world 16py"]);
        let said = get("infiltration", Source::Release, false).unwrap();
        assert!(
            said.starts_with(
                "empyrean-world's world could not be fetched (Nothing is published yet)"
            ),
            "{said}"
        );
        assert_eq!(
            *ran.borrow(),
            ["--world dereth-infiltration", "--world 16py"]
        );
        let said = get("launch", Source::Release, false).unwrap();
        assert!(said.contains("offers the move"), "{said}");
        assert_eq!(*ran.borrow(), ["--world dereth-launch", "--world ac1999"]);
        let both = get_database(
            "eor",
            Source::Release,
            true,
            None,
            |_: &[String]| Err("offline.".to_owned()),
            |_: &Path| Ok(()),
        )
        .unwrap_err();
        assert!(
            both.starts_with("offline. The world database the era played before"),
            "{both}"
        );
    }

    /// A New Dereth world's database is built from New Dereth's world fetched for Lyceum when the
    /// player chooses it, and when its release cannot be fetched (as while nothing is published);
    /// a fetched release stays the default, and no other era is ever built from that folder.
    #[test]
    fn a_new_dereth_world_builds_its_database_from_the_fetched_world_when_none_is_published() {
        use std::cell::RefCell;
        let world = Path::new("Lyceum/New Dereth/world.toml");
        let ran = RefCell::new(Vec::new());
        let get = |era: &str, source, checkout, published: bool| {
            ran.borrow_mut().clear();
            get_database(
                era,
                source,
                true,
                checkout,
                |_: &[String]| {
                    ran.borrow_mut().push("fetch".to_owned());
                    if published {
                        Ok(())
                    } else {
                        Err("Nothing is published yet.".to_owned())
                    }
                },
                |w: &Path| {
                    ran.borrow_mut().push(format!("build {}", w.display()));
                    Ok(())
                },
            )
        };
        // Published: the release, as for every era.
        assert_eq!(
            get("newdereth", Source::Release, Some(world), true),
            Ok("The world database is ready.".into())
        );
        assert_eq!(*ran.borrow(), ["fetch"]);
        // Nothing published: built from the fetched world, and said so.
        let said = get("newdereth", Source::Release, Some(world), false).unwrap();
        assert!(said.contains("built from New Dereth's world in"), "{said}");
        assert_eq!(
            *ran.borrow(),
            ["fetch", &format!("build {}", world.display())]
        );
        // Chosen: built without fetching.
        let said = get("newdereth", Source::Checkout, Some(world), true).unwrap();
        assert!(said.starts_with("Built the world database"), "{said}");
        assert_eq!(*ran.borrow(), [format!("build {}", world.display())]);
        // No world fetched for Lyceum: the fetch's error, and the way to build one.
        let refused = get("newdereth", Source::Release, None, false).unwrap_err();
        assert!(
            refused.starts_with("Nothing is published yet.")
                && refused.contains("fetched for Lyceum"),
            "{refused}"
        );
        assert!(get("newdereth", Source::Checkout, None, true).is_err());
        assert!(ran.borrow().is_empty());
        // Another era is never built from New Dereth's world.
        assert!(get("eor", Source::Release, Some(world), false)
            .unwrap_err()
            .starts_with("Nothing is published yet."));
        assert!(!ran.borrow().iter().any(|r| r.starts_with("build")));
        assert!(get("eor", Source::Checkout, Some(world), true).is_err());
        assert_eq!(
            checkout_build_arguments(world, Path::new("world.pack.newdereth")),
            [
                "world",
                "build",
                "--world",
                "Lyceum/New Dereth/world.toml",
                "--out",
                "world.pack.newdereth"
            ]
        );
    }

    /// A Yalain world an earlier build made in `hosts` is moved at start to Yalain's own folder,
    /// where a launcher from before Auberean's realm never looks, every path its files name inside
    /// its old folder following it; a running one, one run as a system service, and Empyrean's
    /// stay where they are. Both folders are listed, and each world is found by its identity.
    #[test]
    fn yalain_worlds_move_to_a_folder_of_their_own_while_stopped() {
        let root = tempfile::tempdir().unwrap();
        let hosts = root.path().join("hosts");
        let (yalain, empyrean) = (hosts.join("host-a"), hosts.join("host-b"));
        world_in(&yalain, Game::Auberean);
        world_in(&empyrean, Game::Dereth);
        // Its store, which is no text.
        std::fs::write(yalain.join("yalain.sqlite"), [0xFF_u8, 0xFE, 0x00, 0x9F]).unwrap();
        let served = yalain.join("published/snapshot-0/world");
        std::fs::create_dir_all(&served).unwrap();
        let elsewhere = root.path().join("ac2");
        let mut doc = toml_edit::DocumentMut::new();
        doc["server"] = toml_edit::Item::Table(toml_edit::Table::new());
        doc["server"]["world_database_path"] = toml_edit::value(served.to_string_lossy().as_ref());
        doc["server"]["world_base_path"] = toml_edit::value("world-database/v0.23.0");
        doc["server"]["dat_files_directory"] =
            toml_edit::value(elsewhere.to_string_lossy().as_ref());
        std::fs::write(yalain.join("yalain.toml"), doc.to_string()).unwrap();
        std::fs::write(
            yalain.join("update-rollback.json"),
            serde_json::json!({
                "program": yalain.join("runtime/0.0.9/yalain.exe"),
                "version": "0.0.9",
                "backup": yalain.join("yalain.sqlite.backup"),
                "fetched": "v0.23.0",
            })
            .to_string(),
        )
        .unwrap();
        // One running, and one run as a system service.
        let (running, service) = (hosts.join("host-c"), hosts.join("host-d"));
        world_in(&running, Game::Auberean);
        world_in(&service, Game::Auberean);
        let lock = std::fs::OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(running.join("run.lock"))
            .unwrap();
        lock.try_lock().unwrap();
        std::fs::write(service.join("service.json"), "\"unit\"").unwrap();

        let own = root.path().join(AUBEREAN_HOSTS);
        // One whose move was cut short: in its new folder, its files naming the old.
        world_in(&hosts.join("host-e"), Game::Auberean);
        std::fs::create_dir_all(&own).unwrap();
        std::fs::rename(hosts.join("host-e"), own.join("host-e")).unwrap();
        let said = move_yalain_worlds(&hosts, &own);
        assert_eq!(said.len(), 3, "{said:?}");
        assert!(said.iter().all(|s| !s.contains("could not")), "{said:?}");
        assert_eq!(
            host_runtime::read_definition(&own.join("host-e"))
                .unwrap()
                .wrapper,
            own.join("host-e/manager/dereth-host.exe")
        );
        assert_eq!(
            std::fs::read(own.join("host-a/yalain.sqlite")).unwrap(),
            [0xFF, 0xFE, 0x00, 0x9F]
        );
        let moved = own.join("host-a");
        assert!(!yalain.exists() && moved.join("host.json").is_file());
        assert!(empyrean.join("host.json").is_file() && !own.join("host-b").exists());
        assert!(running.is_dir() && service.is_dir(), "left where they are");
        let definition = host_runtime::read_definition(&moved).unwrap();
        assert_eq!(definition.program, moved.join("runtime/0.1.0/server.exe"));
        assert_eq!(definition.wrapper, moved.join("manager/dereth-host.exe"));
        let doc: toml_edit::DocumentMut = std::fs::read_to_string(moved.join("yalain.toml"))
            .unwrap()
            .parse()
            .unwrap();
        let path = |k: &str| PathBuf::from(doc["server"][k].as_str().unwrap());
        assert_eq!(
            path("world_database_path"),
            moved.join("published/snapshot-0/world")
        );
        assert_eq!(
            path("world_base_path"),
            PathBuf::from("world-database/v0.23.0")
        );
        assert_eq!(path("dat_files_directory"), elsewhere);
        let undo: serde_json::Value =
            serde_json::from_slice(&std::fs::read(moved.join("update-rollback.json")).unwrap())
                .unwrap();
        assert_eq!(
            PathBuf::from(undo["program"].as_str().unwrap()),
            moved.join("runtime/0.0.9/yalain.exe")
        );
        assert_eq!(undo["version"], "0.0.9");

        // Both folders listed; each world found by its identity.
        drop(lock);
        let store = new(root.path().to_path_buf());
        let ids: Vec<String> = views(&store).into_iter().map(|v| v.id).collect();
        assert_eq!(ids, ["host-a", "host-b", "host-c", "host-d", "host-e"]);
        assert_eq!(dir_of(&store, "host-a").unwrap(), moved);
        assert_eq!(dir_of(&store, "host-b").unwrap(), empyrean);
        assert_eq!(
            dir_of(&store, "host-c").unwrap(),
            own.join("host-c"),
            "moved once stopped"
        );
        assert_eq!(
            dir_of(&store, "host-d").unwrap(),
            service,
            "still a service"
        );
    }

    /// A world made by an older launcher has its supervisor brought up to this launcher when it
    /// starts, once; a running world's supervisor is left as it is.
    #[test]
    fn a_stopped_worlds_old_supervisor_is_replaced_at_start_and_a_running_ones_is_not() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path();
        let wrapper = dir.join("manager").join("dereth-host.exe");
        std::fs::create_dir_all(wrapper.parent().unwrap()).unwrap();
        std::fs::write(&wrapper, b"an older launcher").unwrap();
        let launcher = dir.join("dereth.exe");
        std::fs::write(&launcher, b"this launcher").unwrap();

        // Running: its supervisor holds the run lock.
        let held = std::fs::OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(dir.join("run.lock"))
            .unwrap();
        held.try_lock().unwrap();
        assert!(!refresh_supervisor(dir, &wrapper, &launcher).unwrap());
        assert_eq!(std::fs::read(&wrapper).unwrap(), b"an older launcher");
        drop(held);

        // Stopped: brought up, then left alone while it is the same.
        assert!(refresh_supervisor(dir, &wrapper, &launcher).unwrap());
        assert_eq!(std::fs::read(&wrapper).unwrap(), b"this launcher");
        assert!(!refresh_supervisor(dir, &wrapper, &launcher).unwrap());
    }

    /// A world is listed on the Dereth Network when the slug its configuration names is on the
    /// hub's list, read here from a stand-in hub's page; a world with no slug, or one the hub does
    /// not list, keeps its List button.
    #[test]
    fn a_world_is_listed_when_its_slug_is_on_the_hubs_list() {
        let page = serde_json::json!({
            "data": [
                { "slug": "coldeve", "name": "Coldeve", "endpoint": { "address": "203.0.113.9", "port": 9000 } },
                { "slug": "frostfell", "name": "Frostfell", "endpoint": { "address": "frost.example", "port": 9050 } },
            ],
            "nextOffset": null,
        })
        .to_string();
        let hub: std::collections::HashSet<String> =
            dereth_launch::serverlist::parse_hub_pages(&[page])
                .unwrap()
                .into_iter()
                .filter_map(|w| w.hub_slug)
                .collect();
        let slug = |text: &str| federation_slug(text);
        let coldeve = slug("[server]\nworld_name = 'Mine'\n[federation]\nslug = 'coldeve'\n");
        assert_eq!(coldeve.as_deref(), Some("coldeve"));
        assert!(listed(coldeve.as_deref(), &hub));
        assert!(
            listed(Some("Coldeve"), &hub),
            "a slug is matched whatever its case"
        );
        assert!(!listed(
            slug("[federation]\nslug = 'elsewhere'\n").as_deref(),
            &hub
        ));
        assert_eq!(slug("[server]\nworld_name = 'Mine'\n"), None);
        assert_eq!(slug("[federation]\nslug = '  '\n"), None);
        assert!(!listed(None, &hub));
        assert!(
            !listed(Some("coldeve"), &std::collections::HashSet::new()),
            "no hub list"
        );
    }
}
