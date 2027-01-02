//! Dereth, the launcher, as a Tauri web app.
//!
//! The page (`ui/`) is the interface; [`backend`] is everything behind it, and `dereth_launch` is
//! what the launcher knows. Each command below is one thing the page can ask.
//!
//! Before the window opens, the launcher finds its folders ([`dereth_launch::folders`]) and removes
//! what its last update set aside. Started with a join link while another launcher is open, it
//! hands the link to that one and ends ([`join`]). On Windows it first makes sure the WebView2
//! runtime is there to draw the page with, and says where to get it when it is not; on Linux it
//! registers its desktop entry and icon ([`registration`]); a release registers the `dereth://`
//! scheme. Once it runs, [`discord`] keeps the Discord app told of the game it started.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod ac2_look;
mod ace_import;
mod art;
mod auberean;
mod backend;
mod client_bundle;
mod component_archive;
mod components;
mod discord;
mod downloads;
mod github;
mod host_backups;
mod host_config;
mod host_months;
mod host_publication;
mod host_runtime;
mod host_service;
mod host_updates;
mod host_world;
mod host_yalain;
mod host_yalain_world;
mod hosts;
mod join;
mod local;
mod lyceum_world;
mod newdereth;
mod pad;
mod places;
// Only Linux registers a desktop entry; elsewhere the module is its tests and a no-op.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
mod registration;
mod relayed;
mod release_land;
mod release_restore;
mod retail_host;
mod services;
mod sessions;
mod share;
mod shortcut;
mod spawn;
mod update;
#[cfg(any(windows, target_os = "macos", target_os = "linux"))]
mod vault_keyring;
mod world_repos;

use std::path::{Path, PathBuf};
use std::time::Duration;

use backend::{lock, Backend, Choice, LaunchOutcome, Shared, Snapshot, WorldView};
use dereth_launch::folders::{self, Folders, System};
use dereth_launch::library::FolderFind;
use dereth_launch::serverlist;
use dereth_launch::state::{Favourite, Realm};
use dereth_launch::world::Game;
use tauri::{Manager, State};
use tauri_plugin_dialog::DialogExt;

type Cmd<T> = Result<T, String>;

/// What the page draws: the backend's snapshot, where a launcher update stands, and what the
/// footnote under the rail says about the launcher itself.
#[derive(serde::Serialize)]
struct PageSnapshot {
    #[serde(flatten)]
    snapshot: Snapshot,
    update: update::UpdateView,
    components: Vec<components::View>,
    hosts: Vec<hosts::View>,
    /// The worlds already running on this computer that the launcher did not make, and those it
    /// remembers.
    local: Vec<local::View>,
    /// This computer's address and what its router says, for sharing a world.
    sharing: share::View,
    /// A join link came in, for the page to take ([`join::take_join`]).
    join_waiting: bool,
    version: &'static str,
    /// Whether drafts are on: a maintainer's GitHub token was given ([`github`]). Only that it is
    /// is shown, never the token.
    drafts: bool,
    /// Whether "Create desktop shortcut" is offered on this system.
    shortcut: bool,
    /// Whether this launcher uses its checkout's own server and editor: a development build not
    /// started with `--downloads`.
    development: bool,
    /// Whether the web view's developer tools are on, which is [`DEVTOOLS`]. The page leaves the
    /// web view's own right-click menu (Reload, Inspect) alone only when they are; a text box keeps its
    /// own either way.
    devtools: bool,
    /// Auberean's realm, which the page offers beside Dereth's: a pair of portals above the rail
    /// picks which it shows.
    auberean: auberean::View,
    /// The Dereth clients running here.
    sessions: sessions::Sessions,
    /// The newest Dereth kept in the Library, for Lyceum's page to open.
    dereth_here: Option<world_repos::Kept>,
    /// Imports from ACE.
    ace: ace_import::View,
}

/// The web view's developer tools, and with them its right-click menu, exist only in a debug
/// build. A release build turns them off at the web view as well: Tauri's `devtools` feature is not
/// enabled, and the window is built with them off.
const DEVTOOLS: bool = cfg!(debug_assertions);

// A command is given each piece of the launcher's state it reads, one argument each. It reads files,
// once a second, so it is not run on the thread that answers the mouse.
#[allow(clippy::too_many_arguments)]
#[tauri::command(async)]
fn snapshot(
    b: State<'_, Shared>,
    u: State<'_, update::Updates>,
    c: State<'_, components::Shared>,
    h: State<'_, hosts::Shared>,
    l: State<'_, local::Shared>,
    s: State<'_, share::Shared>,
    j: State<'_, join::Pending>,
    a: State<'_, auberean::Shared>,
    ace: State<'_, ace_import::Shared>,
) -> PageSnapshot {
    let update = u
        .view
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .clone();
    let library;
    let (snapshot, hub) = {
        let mut backend = lock(&b);
        backend.add_others_downloads(backend::catalogue());
        library = backend.library_folder();
        (backend.snapshot(), backend.hub_slugs())
    };
    let mut hosts = hosts::views(&h);
    for v in &mut hosts {
        v.listed = hosts::listed(v.federation_slug.as_deref(), &hub);
    }
    let mut local = local::views(&l);
    for v in &mut local {
        v.listed = hosts::listed(v.federation_slug.as_deref(), &hub);
    }
    let components = components::views(&c);
    let mut snapshot = snapshot;
    newdereth::note_newer_land(&mut snapshot.newdereth, &components);
    PageSnapshot {
        snapshot,
        components,
        hosts,
        local,
        sharing: share::view(&s),
        join_waiting: j
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .is_some(),
        update,
        version: env!("CARGO_PKG_VERSION"),
        drafts: github::access().drafts(),
        shortcut: shortcut::OFFERED,
        development: components::checkout_builds(&c),
        devtools: DEVTOOLS,
        auberean: auberean::view(&a, &b, &c),
        sessions: sessions::sessions_now(),
        dereth_here: host_months::kept_dereth(&library),
        ace: ace_import::view(&ace),
    }
}

/// Make a desktop shortcut to the launcher. Returns where it was made.
#[tauri::command]
fn create_desktop_shortcut(app: tauri::AppHandle) -> Cmd<String> {
    let desktop = app
        .path()
        .desktop_dir()
        .map_err(|e| format!("There is no desktop folder: {e}"))?;
    shortcut::create(&desktop).map(|p| p.display().to_string())
}

/// Install the downloaded launcher update and start again.
#[tauri::command]
fn restart_to_update(app: tauri::AppHandle) -> Cmd<()> {
    update::install_and_restart(&app)
}

/// Refresh: read every plugin source's list again and apply the updates the setting allows.
#[tauri::command]
async fn refresh_plugins(b: State<'_, Shared>) -> Cmd<String> {
    let shared = b.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        Backend::refresh_plugins(&shared, &backend::fetch_plugin_file)
    })
    .await
    .map_err(|e| e.to_string())
}

/// Add a plugin source by its list's address, and read it.
#[tauri::command]
async fn add_plugin_source(b: State<'_, Shared>, url: String) -> Cmd<String> {
    let shared = b.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        Backend::add_plugin_source(&shared, &backend::fetch_plugin_file, &url)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
fn remove_plugin_source(b: State<'_, Shared>, url: String) -> Cmd<()> {
    lock(&b).remove_plugin_source(&url)
}

/// Install a plugin from the source that lists it.
#[tauri::command]
async fn install_plugin(b: State<'_, Shared>, source: String, id: String) -> Cmd<String> {
    let shared = b.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        Backend::install_plugin(&shared, &backend::fetch_plugin_file, &source, &id)
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Update an installed plugin from its own source.
#[tauri::command]
async fn update_plugin(b: State<'_, Shared>, id: String) -> Cmd<String> {
    let shared = b.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        Backend::update_plugin(&shared, &backend::fetch_plugin_file, &id)
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Import the player's files a plugin declares into its data folder.
#[tauri::command]
async fn import_plugin_files(
    b: State<'_, Shared>,
    id: String,
    folder: Option<String>,
    index: usize,
) -> Cmd<String> {
    let shared = b.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        Backend::import_plugin_files(&shared, &id, folder.as_deref(), index)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
fn remove_plugin(b: State<'_, Shared>, id: String) -> Cmd<()> {
    lock(&b).remove_plugin(&id)
}

#[tauri::command]
fn set_plugin_updates(b: State<'_, Shared>, setting: String) -> Cmd<()> {
    lock(&b).set_plugin_updates(&setting)
}

/// Refresh the art packs: read every source's list again, and update what the setting allows.
#[tauri::command]
async fn refresh_art(b: State<'_, Shared>) -> Cmd<String> {
    let shared = b.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        Backend::refresh_art(
            &shared,
            &backend::fetch_plugin_file,
            &art::ask_github,
            &art::fetch_pack,
        )
    })
    .await
    .map_err(|e| e.to_string())
}

/// Add an art pack source by its list's address, and read it.
#[tauri::command]
async fn add_art_source(b: State<'_, Shared>, url: String) -> Cmd<String> {
    let shared = b.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        Backend::add_art_source(&shared, &backend::fetch_plugin_file, &art::ask_github, &url)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
fn remove_art_source(b: State<'_, Shared>, url: String) -> Cmd<()> {
    lock(&b).remove_art_source(&url)
}

/// Install an art pack from the source that lists it.
#[tauri::command]
async fn install_art_pack(b: State<'_, Shared>, source: String, id: String) -> Cmd<String> {
    let shared = b.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        Backend::install_art_pack(&shared, &art::fetch_pack, &source, &id)
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Update an installed art pack from its own source.
#[tauri::command]
async fn update_art_pack(b: State<'_, Shared>, id: String) -> Cmd<String> {
    let shared = b.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        Backend::update_art_pack(&shared, &art::fetch_pack, &id)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
fn remove_art_pack(b: State<'_, Shared>, id: String) -> Cmd<()> {
    lock(&b).remove_art_pack(&id)
}

#[tauri::command]
fn set_art_pack_on(b: State<'_, Shared>, id: String, on: bool) -> Cmd<()> {
    lock(&b).set_art_pack_on(&id, on)
}

/// Move an art pack up (it wins over one more) or down.
#[tauri::command]
fn move_art_pack(b: State<'_, Shared>, id: String, up: bool) -> Cmd<()> {
    lock(&b).move_art_pack(&id, up)
}

/// Choose a packed art pack's file on this computer for the Library's Add a pack file, which adds
/// it at once. `None` when the player cancels.
#[tauri::command]
async fn pick_art_file(app: tauri::AppHandle) -> Cmd<Option<PathBuf>> {
    let picked = app
        .dialog()
        .file()
        .set_title("Choose an art pack file")
        .add_filter("Art pack", &["dat"])
        .blocking_pick_file();
    Ok(picked.and_then(|p| p.into_path().ok()))
}

/// Add an art pack file on this computer to the stack; the file stays where it is.
#[tauri::command]
fn add_art_file(b: State<'_, Shared>, file: PathBuf) -> Cmd<String> {
    lock(&b).add_art_file(&file)
}

/// Build the AC2 look from the player's own Asheron's Call 2 files, with the parts ticked.
#[tauri::command]
async fn build_ac2_look(b: State<'_, Shared>) -> Cmd<String> {
    let shared = b.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        Backend::build_ac2_look(&shared, &ac2_look::run_tool)
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Build the New Dereth data set from the player's own Asheron's Call and Asheron's Call 2
/// files, for the land recipe of New Dereth's newest release. Refused while a hosted world playing
/// the set runs: it has its files open, and takes the new set when it next starts.
#[tauri::command]
async fn build_newdereth(b: State<'_, Shared>, h: State<'_, hosts::Shared>) -> Cmd<String> {
    if let Some(running) = hosts::views(&h)
        .iter()
        .find(|v| v.plays.data_set && host_runtime::active(&v.folder))
    {
        return Err(format!(
            "Stop {} first: it is playing the New Dereth data set.",
            running.settings.name
        ));
    }
    let shared = b.inner().clone();
    // Everything the build says, kept for after its notice has gone.
    let log = backend::lock(&shared)
        .folders()
        .data
        .join(dereth_launch::newdereth::BUILD_LOG);
    tauri::async_runtime::spawn_blocking(move || {
        let remote = release_land::remote();
        Backend::build_newdereth_from_release(
            &shared,
            &|program, args, line| newdereth::run_tool(program, args, line, &log),
            remote.as_ref(),
            &components::remember_repository_land,
        )
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Build the New Dereth data set again for its converter's new land revision, as a hosted
/// world's row offers: each hosted world playing the set that runs is stopped first (a build is
/// refused while one does) and started again afterwards, on the new set when it was built and on
/// the one it had when it failed.
#[tauri::command]
async fn rebuild_newdereth_for_hosts(
    b: State<'_, Shared>,
    h: State<'_, hosts::Shared>,
    sharing: State<'_, share::Shared>,
) -> Cmd<String> {
    let running: Vec<(String, PathBuf)> = hosts::views(&h)
        .into_iter()
        .filter(|v| v.plays.data_set && host_runtime::active(&v.folder))
        .map(|v| (v.id, v.folder))
        .collect();
    for (_, dir) in &running {
        host_runtime::request_stop(dir)?;
    }
    let dirs: Vec<PathBuf> = running.iter().map(|(_, dir)| dir.clone()).collect();
    let stopped = tauri::async_runtime::spawn_blocking(move || {
        // A world stops once its players are saved; two minutes is far more than that takes.
        let until = std::time::Instant::now() + Duration::from_secs(120);
        while dirs.iter().any(|d| host_runtime::active(d)) {
            if std::time::Instant::now() > until {
                return false;
            }
            std::thread::sleep(Duration::from_millis(500));
        }
        true
    })
    .await
    .map_err(|e| e.to_string())?;
    if !stopped {
        return Err(
            "A world playing the New Dereth data set did not stop. Stop it, then Rebuild.".into(),
        );
    }
    let built = build_newdereth(b.clone(), h.clone()).await;
    for (id, _) in running {
        if let Err(e) = hosts::start_host(h.clone(), sharing.clone(), b.clone(), id) {
            eprintln!("dereth-launcher: a world stopped for the rebuild did not start again: {e}");
        }
    }
    built
}

/// Put off building the New Dereth data set again for the land revision a hosted world's row
/// asks about, until a later one.
#[tauri::command]
fn put_off_newdereth_rebuild(b: State<'_, Shared>) {
    lock(&b).put_off_newdereth_rebuild();
}

/// Tick or untick a part of the AC2 look for the next build.
#[tauri::command]
fn set_ac2_look_part(b: State<'_, Shared>, part: String, on: bool) -> Cmd<()> {
    lock(&b).set_ac2_look_part(&part, on)
}

/// Tick or untick a creature of the AC2 look for the next build.
#[tauri::command]
fn set_ac2_look_creature(b: State<'_, Shared>, creature: String, on: bool) -> Cmd<()> {
    lock(&b).set_ac2_look_creature(&creature, on)
}

/// Choose the Asheron's Call 2 install the AC2 look is built from. `None` when the player
/// cancels.
#[tauri::command]
async fn pick_ac2_look_folder(app: tauri::AppHandle, b: State<'_, Shared>) -> Cmd<Option<String>> {
    let picked = app
        .dialog()
        .file()
        .set_title("Choose your Asheron's Call 2 folder")
        .blocking_pick_folder();
    let Some(dir) = picked.and_then(|p| p.into_path().ok()) else {
        return Ok(None);
    };
    lock(&b).set_ac2_look_folder(&dir).map(Some)
}

/// Build a new plugin: the name and the repository are checked, then the player chooses an empty
/// folder, where the template is written, or a plugin repository, which gets the new plugin's
/// folder. `None` when the player cancels.
#[tauri::command]
async fn create_plugin(
    app: tauri::AppHandle,
    b: State<'_, Shared>,
    name: String,
    github: Option<String>,
) -> Cmd<Option<backend::MadePlugin>> {
    backend::check_new_plugin(&name, github.as_deref())?;
    let picked = app
        .dialog()
        .file()
        .set_title("Choose an empty folder, or a plugin repository to add the plugin to")
        .blocking_pick_folder();
    let Some(dir) = picked.and_then(|p| p.into_path().ok()) else {
        return Ok(None);
    };
    lock(&b)
        .make_plugin(&dir, &name, github.as_deref())
        .map(Some)
}

/// Choose a folder on this computer for the Plugins page's Add Plugin Folder, which adds it at
/// once: one plugin's folder or a plugin repository. `None` when the player cancels.
#[tauri::command]
async fn pick_plugin_folder(app: tauri::AppHandle) -> Cmd<Option<PathBuf>> {
    let picked = app
        .dialog()
        .file()
        .set_title("Choose a plugin's folder, or a repository of plugins")
        .blocking_pick_folder();
    Ok(picked.and_then(|p| p.into_path().ok()))
}

/// Add a folder on this computer, whose plugins the client is offered as they are on disk.
#[tauri::command]
fn add_plugin_folder(b: State<'_, Shared>, folder: PathBuf) -> Cmd<String> {
    lock(&b).add_plugin_folder(&folder)
}

/// Take a folder off the folders on this computer; nothing in it is deleted.
#[tauri::command]
fn remove_plugin_folder(b: State<'_, Shared>, folder: PathBuf) -> Cmd<()> {
    lock(&b).remove_plugin_folder(&folder)
}

/// Show a plugin's folder, or a plugin repository the Plugins page made, in the system's file
/// manager.
#[tauri::command]
fn open_plugin_folder(folder: PathBuf) -> Cmd<()> {
    if !folder.is_dir() {
        return Err(format!("{} is not there any more.", folder.display()));
    }
    components::open_folder(&folder)
}

/// Fetch the world list again, whatever its copy's age.
#[tauri::command]
fn refresh(b: State<'_, Shared>) {
    Backend::refresh(&b);
}

#[tauri::command]
fn world_view(b: State<'_, Shared>, slug: String) -> Cmd<WorldView> {
    lock(&b).world_view(&slug)
}

#[tauri::command]
fn has_password(b: State<'_, Shared>, slug: String, username: String) -> bool {
    lock(&b).has_password(&slug, &username)
}

/// The password kept for an account, for the player to read when they ask to see it.
#[tauri::command]
fn kept_password(b: State<'_, Shared>, slug: String, username: String) -> Option<String> {
    lock(&b).kept_password(&slug, &username)
}

/// Start the client a choice names: an Asheron's Call 2 world's through Auberean's realm
/// ([`auberean::launch`]), which asks the world for its friends service first, every other
/// through the backend.
#[tauri::command]
async fn launch(
    b: State<'_, Shared>,
    a: State<'_, auberean::Shared>,
    c: State<'_, components::Shared>,
    choice: Choice,
) -> Cmd<LaunchOutcome> {
    let world = lock(&b).world(&choice.world_slug);
    // The place package of the world's era, built the first time a world of it is joined; a
    // world joined without one still starts.
    if let Some((w, era)) = world
        .as_ref()
        .and_then(|w| dereth_launch::places::era_of(w).map(|e| (w.slug.clone(), e)))
    {
        let root = dereth_launch::places::root(&lock(&b).folders().data);
        let prepared = tauri::async_runtime::spawn_blocking(move || {
            let databases = dereth_places::cache_dir().unwrap_or_else(|| root.join("databases"));
            dereth_launch::places::prepare(
                &root,
                &databases,
                era,
                &places::Http::new(),
                std::time::SystemTime::now(),
                &mut |line| eprintln!("dereth-launcher: places: {line}"),
            )
        })
        .await;
        match prepared {
            Ok(Ok(package)) => lock(&b).set_place_package(&w, package),
            Ok(Err(e)) => eprintln!("dereth-launcher: no places for {}: {e}", era.name()),
            Err(e) => eprintln!("dereth-launcher: no places for {}: {e}", era.name()),
        }
    }
    if world.as_ref().is_some_and(|w| w.relayed) {
        let (c, b) = (c.inner().clone(), b.inner().clone());
        return tauri::async_runtime::spawn_blocking(move || relayed::launch(&b, &c, choice))
            .await
            .map_err(|e| e.to_string());
    }
    let ac2 = world.is_some_and(|w| w.game == dereth_launch::world::Game::Auberean);
    if !ac2 {
        let b = b.inner().clone();
        return tauri::async_runtime::spawn_blocking(move || Backend::play(&b, choice))
            .await
            .map_err(|e| e.to_string());
    }
    let (a, c, b) = (a.inner().clone(), c.inner().clone(), b.inner().clone());
    tauri::async_runtime::spawn_blocking(move || auberean::launch(&a, &c, &b, choice))
        .await
        .map_err(|e| e.to_string())
}

/// Ask for a folder and read it for `game`'s library (Asheron's Call's when none is named). `None`
/// when the player cancels.
#[tauri::command]
async fn pick_folder(
    app: tauri::AppHandle,
    b: State<'_, Shared>,
    title: String,
    game: Option<Game>,
) -> Cmd<Option<FolderFind>> {
    let picked = app.dialog().file().set_title(title).blocking_pick_folder();
    let Some(path) = picked.and_then(|p| p.into_path().ok()) else {
        return Ok(None);
    };
    Ok(Some(lock(&b).read_folder(&path, game.unwrap_or_default())))
}

#[tauri::command]
fn add_folder(b: State<'_, Shared>, find: FolderFind) {
    lock(&b).add_folder(find);
}

/// Download a data set from the community's archive into the library.
#[tauri::command]
fn get_dats(b: State<'_, Shared>, id: String) -> Cmd<()> {
    Backend::get_dats(b.inner(), std::sync::Arc::new(downloads::Https::new()), &id)
}

/// Download the single data files a hosted world's past month is built from into the library.
#[tauri::command]
fn get_captures(b: State<'_, Shared>, ids: Vec<String>) -> Cmd<()> {
    Backend::get_captures(
        b.inner(),
        std::sync::Arc::new(downloads::Https::new()),
        &ids,
    )
}

#[tauri::command]
fn cancel_get_dats(b: State<'_, Shared>) {
    lock(&b).cancel_get_dats();
}

/// Stop the job the page shows, when it may be cancelled: a world's copy of the retail client
/// being made as it is played.
#[tauri::command]
fn cancel_job(b: State<'_, Shared>) {
    lock(&b).cancel_job();
}

#[tauri::command]
fn clear_get_dats(b: State<'_, Shared>) {
    lock(&b).clear_get_dats();
}

#[tauri::command]
fn set_default_set(b: State<'_, Shared>, id: String) -> Cmd<()> {
    lock(&b).set_default_set(&id)
}

#[tauri::command]
async fn add_custom_dats(app: tauri::AppHandle, b: State<'_, Shared>, slug: String) -> Cmd<bool> {
    let picked = app
        .dialog()
        .file()
        .set_title("Choose the folder holding this world's data files")
        .blocking_pick_folder();
    let Some(path) = picked.and_then(|p| p.into_path().ok()) else {
        return Ok(false);
    };
    lock(&b).add_custom_dats(&slug, &path).map(|()| true)
}

#[tauri::command]
fn create_private_copy(b: State<'_, Shared>, slug: String) {
    Backend::create_private_copy(&b, &slug);
}

#[tauri::command]
fn reset_set(b: State<'_, Shared>, id: String) {
    Backend::reset_set(&b, &id);
}

#[tauri::command]
fn delete_set(b: State<'_, Shared>, id: String) -> Cmd<()> {
    lock(&b).delete_set(&id)
}

/// Remove a retail client: one the launcher downloaded is deleted, once `delete` says the player
/// confirmed it; one the player chose is forgotten.
#[tauri::command]
fn forget_retail(b: State<'_, Shared>, game: Option<Game>, delete: Option<bool>) -> Cmd<()> {
    lock(&b).remove_retail(game.unwrap_or_default(), delete.unwrap_or(false))
}

/// What deleting the downloaded retail client frees, in bytes; none for one the player chose.
#[tauri::command]
fn retail_frees(b: State<'_, Shared>, game: Option<Game>) -> Option<u64> {
    lock(&b).retail_frees(game.unwrap_or_default())
}

/// A client fix of the retail client's, on or off.
#[tauri::command]
fn set_retail_fix(b: State<'_, Shared>, name: String, on: bool) -> Cmd<()> {
    lock(&b).set_retail_fix(&name, on)
}

#[tauri::command]
fn verify_retail(b: State<'_, Shared>, game: Option<Game>) {
    Backend::verify_retail(&b, game.unwrap_or_default());
}

#[tauri::command]
fn save_favourite(b: State<'_, Shared>, favourite: Favourite) {
    lock(&b).save_favourite(favourite);
}

#[tauri::command]
fn remove_favourite(b: State<'_, Shared>, id: String) {
    lock(&b).remove_favourite(&id);
}

/// Star a world in the world list, or take its star away.
#[tauri::command]
fn set_world_favorite(b: State<'_, Shared>, slug: String, favorite: bool) {
    lock(&b).set_world_favorite(&slug, favorite);
}

#[tauri::command]
fn forget_account(b: State<'_, Shared>, slug: String, username: String) {
    lock(&b).forget_account(&slug, &username);
}

#[tauri::command]
fn set_remember(b: State<'_, Shared>, slug: String, username: String, remember: bool) {
    lock(&b).set_remember(&slug, &username, remember);
}

#[tauri::command]
fn add_custom_world(b: State<'_, Shared>, server: backend::NewServer) -> Cmd<String> {
    let slug = lock(&b).add_custom_world(&server)?;
    // The status probe asks as Asheron's Call's login does, which an Auberean world does not
    // answer.
    if server.game == dereth_launch::world::Game::Dereth {
        Backend::probe(&b, vec![slug.clone()]);
    }
    Ok(slug)
}

/// Play on a world already running on this computer: it joins the player's own worlds, at this
/// computer's address.
#[tauri::command]
fn open_local_world(b: State<'_, Shared>, l: State<'_, local::Shared>, key: String) -> Cmd<String> {
    let view = local::views(&l)
        .into_iter()
        .find(|v| v.key == key)
        .ok_or("That world is no longer here.")?;
    let port = view
        .port
        .ok_or("The launcher does not know this world's port.")?;
    let slug = lock(&b).add_custom_world(&backend::NewServer {
        name: view.name,
        host: dereth_launch::local::ask_at(view.host.as_deref()).to_string(),
        port: port.to_string(),
        ruleset: None,
        emulator: match view.software {
            Some(dereth_launch::local::Software::Empyrean) => {
                dereth_launch::world::Emulator::Empyrean
            }
            Some(dereth_launch::local::Software::Ace) => dereth_launch::world::Emulator::Ace,
            Some(dereth_launch::local::Software::Gdle) => dereth_launch::world::Emulator::Gdle,
            None => dereth_launch::world::Emulator::Unknown,
        },
        game: dereth_launch::world::Game::Dereth,
        // A world on this computer says its own era when asked.
        era: None,
    })?;
    Backend::probe(&b, vec![slug.clone()]);
    Ok(slug)
}

/// Ask one world whether it is up, as its page opens.
#[tauri::command]
fn probe_world(b: State<'_, Shared>, slug: String) {
    Backend::probe(&b, vec![slug]);
}

/// The page shows the worlds, or no longer does: the worlds are asked again only while it does.
#[tauri::command]
fn worlds_shown(b: State<'_, Shared>, shown: bool) {
    lock(&b).set_worlds_shown(shown);
}

/// Say which era a world the player added plays, or `None` for not said.
#[tauri::command]
fn set_custom_world_era(b: State<'_, Shared>, slug: String, era: Option<String>) -> Cmd<()> {
    lock(&b).set_custom_world_era(&slug, era.as_deref())
}

#[tauri::command]
fn remove_custom_world(b: State<'_, Shared>, slug: String) {
    lock(&b).remove_custom_world(&slug);
}

#[tauri::command]
fn forget_all_accounts(b: State<'_, Shared>) {
    lock(&b).forget_all_accounts();
}

#[tauri::command]
fn forget_all_passwords(b: State<'_, Shared>) {
    lock(&b).forget_all_passwords();
}

/// Start every world the player has not changed in game in this interface from now on.
#[tauri::command]
fn set_interface(b: State<'_, Shared>, name: String) -> Cmd<()> {
    lock(&b).set_interface(&name)
}

/// "Show what I'm playing on Discord", on or off.
#[tauri::command]
fn set_discord_presence(b: State<'_, Shared>, on: bool) {
    lock(&b).set_discord_presence(on);
}

/// "Automatically update components", on or off. Turned on, the programs the player
/// fetched are looked over at once.
#[tauri::command]
fn set_update_components(b: State<'_, Shared>, c: State<'_, components::Shared>, on: bool) {
    lock(&b).set_update_components(on);
    if on {
        components::look_again(&c);
    }
}

/// Whether one of the Library's sections is open, kept so it opens as it was left.
#[tauri::command]
fn set_library_open(b: State<'_, Shared>, key: String, open: bool) {
    lock(&b).set_library_open(&key, open);
}

/// The game the page shows, kept so the launcher opens in it again.
#[tauri::command]
fn set_realm(b: State<'_, Shared>, realm: Realm) {
    lock(&b).set_realm(realm);
}

#[tauri::command]
fn dismiss_message(b: State<'_, Shared>) {
    lock(&b).dismiss_message();
}

#[tauri::command]
fn open_url(url: String) -> Cmd<()> {
    backend::open_url(&url)
}

/// The Dereth client's file name, as a release ships it and as cargo builds it.
const CLIENT_NAMES: [&str; 2] = ["dereth-client.exe", "dereth-client"];

/// The Dereth client beside the launcher in `here`, which is where a release puts it (in
/// `Dereth.app`, both are in `Contents/MacOS`).
fn client_beside(here: &Path) -> Option<PathBuf> {
    CLIENT_NAMES
        .iter()
        .map(|n| here.join(n))
        .find(|p| p.is_file())
}

/// The Dereth client: `named` by `DERETH_CLIENT` if set, else `installed`, the copy in the components
/// folder, else the one beside the launcher. A launcher built from the repository has none beside it, so it
/// falls back to the workspace's own build, `target/release/dereth-client` (then the debug one), in
/// the workspace that holds it.
fn find_client(named: Option<PathBuf>, here: &Path, installed: Option<PathBuf>) -> Option<PathBuf> {
    if let Some(p) = named {
        return p.is_file().then_some(p);
    }
    if installed.is_some() {
        return installed;
    }
    if let Some(p) = client_beside(here) {
        return Some(p);
    }
    let workspace = here
        .ancestors()
        .find(|a| a.join("Cargo.toml").is_file() && a.join("dereth/client/Cargo.toml").is_file())?;
    ["release", "test-release", "debug"]
        .iter()
        .flat_map(|profile| {
            CLIENT_NAMES
                .iter()
                .map(move |n| workspace.join("target").join(profile).join(n))
        })
        .find(|p| p.is_file())
}

/// The plugin author's tool this launcher ships with: the one beside it, where a release puts it
/// (`dereth-plugin.exe` beside `dereth.exe`; in `Dereth.app`, in `Contents/MacOS`; in the AppImage,
/// in its `usr/bin`, read from the running image). A launcher built from the repository has none
/// beside it, and takes the one beside the Dereth client it found, when that build made one.
fn find_tool(here: &Path, client: Option<&Path>) -> Option<PathBuf> {
    [Some(here), client.and_then(Path::parent)]
        .into_iter()
        .flatten()
        .map(|dir| dir.join(dereth_launch::plugins::TOOL_FILE))
        .find(|p| p.is_file())
}

/// The launcher's folders. Falls back to a folder beside the launcher only when the environment
/// names no home folder at all.
fn find_folders(here: &Path) -> Folders {
    folders::resolve(System::HOST, &|name| std::env::var_os(name))
        .unwrap_or_else(|| Folders::single(here.join("launcher-data")))
}

/// Where the WebView2 runtime is downloaded from.
#[cfg(windows)]
const WEBVIEW2_URL: &str = "https://developer.microsoft.com/microsoft-edge/webview2/";

/// On Windows the page is drawn by the WebView2 runtime, which Windows 11 has and Windows 10
/// almost always has. Without it the window cannot open at all, so say so, with where to get it,
/// rather than fail silently. True when the launcher can go on.
fn webview_present() -> bool {
    #[cfg(windows)]
    if tauri::webview_version().is_err() {
        let open = rfd::MessageDialog::new()
            .set_level(rfd::MessageLevel::Error)
            .set_title("Dereth Network")
            .set_description(
                "Dereth needs the Microsoft Edge WebView2 Runtime to show its window, and it is not \
                 installed on this computer.\n\nInstall the Evergreen runtime from Microsoft, then \
                 start Dereth again. Open the download page now?",
            )
            .set_buttons(rfd::MessageButtons::YesNo)
            .show();
        if open == rfd::MessageDialogResult::Yes {
            let _ = backend::open_url(WEBVIEW2_URL);
        }
        return false;
    }
    true
}

fn vault() -> (Box<dyn dereth_launch::vault::Vault + Send>, &'static str) {
    #[cfg(target_os = "macos")]
    {
        (Box::new(vault_keyring::SystemVault), "the macOS Keychain")
    }
    #[cfg(windows)]
    {
        (
            Box::new(vault_keyring::SystemVault),
            "Windows Credential Manager",
        )
    }
    #[cfg(target_os = "linux")]
    {
        (Box::new(vault_keyring::SystemVault), "the desktop keyring")
    }
    #[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
    {
        (
            Box::new(dereth_launch::vault::MemoryVault::default()),
            "memory only",
        )
    }
}

/// What `dereth --version` prints: the version, and the commit and target a release build was
/// made from (`unknown` in a build that did not say).
fn version_text() -> String {
    format!(
        "dereth {}\ncommit: {}\ntarget: {}\n",
        env!("CARGO_PKG_VERSION"),
        option_env!("DERETH_BUILD_COMMIT").unwrap_or("unknown"),
        option_env!("DERETH_BUILD_TARGET").unwrap_or("unknown"),
    )
}

fn main() {
    // `--version` alone: what this build is, with no window and nothing read or written.
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args == ["--version"] {
        print!("{}", version_text());
        return;
    }
    // `--hosted-world <check|take <tag>|apply|undo|move> <world folder>`: what the hosts page does
    // for a hosted world following its releases, with no window (DERETH_WORLD_RELEASES names a
    // folder of releases to follow in place of GitHub's). The world's record says what happened.
    if args.first().map(String::as_str) == Some("--hosted-world") {
        let result = match args.get(1..).unwrap_or_default() {
            [what, dir] if what == "check" => host_world::check_now(Path::new(dir), None),
            [what, tag, dir] if what == "take" => host_world::check_now(Path::new(dir), Some(tag)),
            [what, dir] if what == "apply" => host_world::apply_pending(Path::new(dir)),
            [what, dir] if what == "undo" => host_world::rollback(Path::new(dir)).map(|_| ()),
            [what, dir] if what == "move" => host_world::move_now(Path::new(dir)).map(|_| ()),
            _ => Err(
                "usage: dereth --hosted-world check|take <tag>|apply|undo|move <world folder>"
                    .into(),
            ),
        };
        if let Some(dir) = args.last() {
            let r = host_world::record(Path::new(dir));
            println!(
                "{}",
                serde_json::json!({
                    "served": r.served.as_ref().map(|s| &s.release),
                    "pending": r.pending.as_ref().map(|o| &o.to.release),
                    "offer": r.offer.as_ref().map(|o| &o.to.release),
                    "undo": r.undo.as_ref().map(|s| &s.release),
                    "movable": r.movable.as_ref().map(|o| &o.to.release),
                    "moved_from": r.moved_from.as_ref().map(|o| &o.words),
                    "message": r.message,
                })
            );
        }
        if let Err(error) = result {
            eprintln!("{error}");
            std::process::exit(1);
        }
        return;
    }
    #[cfg(windows)]
    if args.len() == 3 && args[0] == "--grant-service" {
        // The elevated half of "Let the launcher start and stop this service".
        if let Err(error) = services::grant_elevated(&args[1], &args[2]) {
            eprintln!("{error}");
            std::process::exit(1);
        }
        return;
    }
    #[cfg(windows)]
    if args.len() == 2
        && [
            "--host-service",
            "--install-host-service",
            "--remove-host-service",
        ]
        .contains(&args[0].as_str())
    {
        let dir = PathBuf::from(&args[1]);
        let result = if args[0] == "--host-service" {
            host_service::dispatch(dir.clone())
        } else {
            host_service::install_elevated(&dir, args[0] == "--remove-host-service")
        };
        if let Err(error) = result {
            let _ = std::fs::write(dir.join("service-error.txt"), error);
            std::process::exit(1);
        }
        return;
    }
    if (args.len() == 2 || args.len() == 3) && args[0] == "--run-host" {
        let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let signal = stop.clone();
        if let Err(error) =
            ctrlc::set_handler(move || signal.store(true, std::sync::atomic::Ordering::SeqCst))
        {
            eprintln!("Could not install the host stop handler: {error}");
            std::process::exit(1);
        }
        match host_runtime::run(
            Path::new(&args[1]),
            &stop,
            args.get(2).and_then(|s| s.parse().ok()),
        ) {
            Ok(()) => return,
            Err(error) => {
                eprintln!("{error}");
                std::process::exit(1);
            }
        }
    }
    if args.first().is_some_and(|a| a == "--publish-host") {
        if args.len() != 4 {
            eprintln!("usage: dereth --publish-host <host-folder> <world.toml> <lyceum-program>");
            std::process::exit(2);
        }
        match host_publication::publish(
            Path::new(&args[1]),
            Path::new(&args[2]),
            Path::new(&args[3]),
            None,
        ) {
            Ok(publication) => println!(
                "{}",
                serde_json::to_string(&publication).expect("publication JSON")
            ),
            Err(error) => {
                eprintln!("{error}");
                std::process::exit(1);
            }
        }
        return;
    }
    let exe = std::env::current_exe().unwrap_or_default();
    let here = exe.parent().map(Path::to_path_buf).unwrap_or_default();
    let folders = find_folders(&here);
    // A join link for a launcher already open goes to that one.
    let link = dereth_launch::join::from_args(&args).map(str::to_owned);
    if link
        .as_deref()
        .is_some_and(|l| join::hand_off(&folders.data, l))
    {
        return;
    }
    // `--hosted-month <what> ...`: the months a hosted world can play, for scripts, with no window
    // ([`host_months::USAGE`]).
    if args.first().is_some_and(|a| a == "--hosted-month") {
        let backend = Backend::new(
            folders.clone(),
            Vec::new(),
            None,
            Box::new(dereth_launch::vault::MemoryVault::default()),
            "memory",
            None,
        );
        let checkout = components::uses_checkout(components::DEVELOPMENT, &args);
        let components = components::new(folders.data.clone(), &here, checkout, false);
        let ask = host_months::Ask {
            hosts: hosts::new(folders.data.clone()),
            backend: std::sync::Arc::new(std::sync::Mutex::new(backend)),
            newest: host_months::Shared::default(),
            components: components.clone(),
        };
        match host_months::command(&ask, &components, &args[1..]) {
            Ok(said) => println!("{said}"),
            Err(why) => {
                eprintln!("{why}");
                std::process::exit(1);
            }
        }
        return;
    }
    if !webview_present() {
        std::process::exit(1);
    }
    // On Linux, the window's application id and the desktop entry that gives it its icon.
    registration::on_start(!components::DEVELOPMENT);
    join::register(!components::DEVELOPMENT);
    // What the last update set aside is no longer held open by anything.
    dereth_launch::swap::clean_up(&here);
    let pending: join::Pending = std::sync::Arc::default();
    if let Some(l) = &link {
        join::offer(&pending, l);
    }
    let running = std::sync::Mutex::new(Some(join::Running::mark(&folders.data)));
    // What the package says: the realm a first run opens in, and the releases it updates from.
    let packaged_client =
        client_beside(&here).is_some() || !components::bundled_clients(&here).is_empty();
    let is_release = components::is_release(components::DEVELOPMENT, packaged_client);
    let checkout = components::uses_checkout(components::DEVELOPMENT, &args);
    // A folder of world releases followed in place of GitHub's, said once.
    if let Some(from) = host_world::releases_from(host_world::releases_folder().as_deref()) {
        eprintln!("dereth-launcher: {from}");
    }
    // New Dereth is offered unless the launcher is started with it hidden.
    let new_dereth = dereth_launch::eras::offers_new_dereth(
        std::env::var(dereth_launch::eras::NEW_DERETH_VARIABLE)
            .ok()
            .as_deref(),
    );
    if !checkout {
        // Before anything looks for a client: an update would delete the one in the bundle.
        components::adopt_packaged_client(&folders.data, &here);
        dereth_launch::defaults::Defaults::keep(&here, &folders.data, packaged_client);
    }
    let defaults = dereth_launch::defaults::Defaults::read(&here, &folders.data);
    let installed =
        components::downloaded(&folders.data, dereth_launch::components::Product::Dereth);
    // A checkout plays its own build first; a release, the copy in the components folder.
    let named = std::env::var_os("DERETH_CLIENT").map(PathBuf::from);
    let client = if checkout {
        find_client(named, &here, None).or(installed)
    } else {
        find_client(named, &here, installed)
    };
    let tool = find_tool(&here, client.as_deref());
    // The preferences file the Dereth client reads when it is started from its own folder, where
    // an earlier launcher wrote the interface it starts in.
    let client_preferences = dereth_launch::interface::preferences_file(
        System::HOST,
        &|name| std::env::var_os(name),
        client.as_deref().and_then(Path::parent),
    );
    // The folder the Dereth client keeps its plugins in, which the retail host shares.
    let client_settings = dereth_launch::interface::settings_folder(
        System::HOST,
        &|name| std::env::var_os(name),
        client.as_deref().and_then(Path::parent),
    );

    // The retail client's friends library, which this launcher carries beside it.
    let friends_dll = auberean::friends_dll(&here, checkout);
    // Asheron's Call's retail host library, which it carries beside it too.
    let retail_host = retail_host::host_library(&here, checkout);
    if let Some(library) = &retail_host {
        eprintln!("dereth-launcher: {}", retail_host::describe(library));
    }
    // A development build's warning when that library isn't its checkout's own build.
    let retail_host_stale = retail_host
        .as_deref()
        .filter(|_| checkout)
        .zip(components::checkout_of(&here).and_then(retail_host::head_of))
        .and_then(|(library, head)| retail_host::stale(library, &head));
    if let Some(why) = &retail_host_stale {
        eprintln!("dereth-launcher: {why}");
    }

    let app = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_deep_link::init())
        .manage(pending)
        .manage(update::Updates::default())
        .manage(components::new(
            folders.data.clone(),
            &here,
            checkout,
            new_dereth,
        ))
        .manage(hosts::new(folders.data.clone()))
        .manage(host_months::Shared::default())
        .manage(ace_import::Shared::default())
        .manage(local::new(folders.data.clone()))
        .manage(share::Shared::default())
        .manage(auberean::new(folders.data.clone(), friends_dll))
        .setup(move |app| {
            // The window is made here rather than from the configuration so that the web view keeps
            // its cache in the launcher's data folder, not in one named after the app's identifier.
            let config = app
                .config()
                .app
                .windows
                .first()
                .cloned()
                .ok_or("no window in the configuration")?;
            tauri::WebviewWindowBuilder::from_config(app.handle(), &config)?
                .data_directory(folders.webview())
                .devtools(DEVTOOLS)
                .build()?;

            // The hub's list (another hub's when `DERETH_HUB_LIST` names it), then the community's
            // own when the hub does not answer with one; a list named by `DERETH_SERVERS_LIST` is
            // read alone.
            let list_sources = serverlist::sources_from(
                std::env::var("DERETH_SERVERS_LIST").ok().as_deref(),
                std::env::var("DERETH_HUB_LIST").ok().as_deref(),
            );
            let (vault, name) = vault();
            let shared: Shared = std::sync::Arc::new(std::sync::Mutex::new(
                Backend::new(
                    folders.clone(),
                    list_sources,
                    client.clone(),
                    vault,
                    name,
                    client_preferences.clone(),
                )
                .with_tool(tool.clone())
                .with_retail_host(retail_host.clone(), retail_host_stale.clone())
                .with_client_settings(client_settings.clone())
                .with_new_dereth(new_dereth)
                .with_first_realm(defaults),
            ));
            Backend::load_list(&shared);
            // A hosted world whose release changed its land builds the New Dereth data set again
            // before it goes in, from the newest release's land recipe.
            let building = shared.clone();
            host_world::set_land_builder(Box::new(move || {
                let log = backend::lock(&building)
                    .folders()
                    .data
                    .join(dereth_launch::newdereth::BUILD_LOG);
                let remote = release_land::remote();
                Backend::build_newdereth_from_release(
                    &building,
                    &|program, args, line| newdereth::run_tool(program, args, line, &log),
                    remote.as_ref(),
                    &components::remember_repository_land,
                )
                .map(|_| ())
            }));
            // A hosted world whose release restores its month builds it over the Library's base
            // pair, the captures its recipe names got first.
            let restoring = shared.clone();
            host_world::set_restore_builder(Box::new(move |restore| {
                let (library, sets) = {
                    let b = backend::lock(&restoring);
                    (b.library_folder(), b.dereth_set_folders())
                };
                let never = std::sync::atomic::AtomicBool::new(false);
                release_restore::get(&library, &sets, restore, &never, &|_, _| {})
            }));
            // New Dereth's newest release's land recipe, read at start, so the Library says when
            // the data set is to be built again.
            if new_dereth {
                let library = backend::lock(&shared).library_folder();
                std::thread::spawn(move || {
                    let _ =
                        release_land::bring_up_to_date(release_land::remote().as_ref(), &library);
                });
            }
            // Every plugin source's list is read at start, and the updates the setting allows are
            // applied.
            let checking = shared.clone();
            std::thread::spawn(move || {
                Backend::refresh_plugins_at_start(&checking, &backend::fetch_plugin_file);
            });
            // And every art pack source's, with the installed packs brought up to date while the
            // Library's setting says so.
            let art = shared.clone();
            std::thread::spawn(move || {
                Backend::refresh_art_at_start(
                    &art,
                    &backend::fetch_plugin_file,
                    &art::ask_github,
                    &art::fetch_pack,
                );
            });
            // The AC2 look is built again when the art tool came with a newer table than one it
            // was built from.
            let look = shared.clone();
            std::thread::spawn(move || {
                if let Some(Err(e)) = Backend::rebuild_stale_ac2_look(&look, &ac2_look::run_tool) {
                    eprintln!("dereth-launcher: {e}");
                }
            });
            // The author's tool's copy in each folder Make Your Own wrote in is this launcher's
            // tool again: after an update, the new release's.
            let keeping = shared.clone();
            std::thread::spawn(move || Backend::keep_tools_current(&keeping));
            let ticker = shared.clone();
            std::thread::spawn(move || loop {
                Backend::tick(&ticker);
                std::thread::sleep(Duration::from_secs(1));
            });
            // What a game it started is showing on Discord, when Discord runs here.
            discord::watch(shared.clone(), discord::Presence::from_env());
            // A pad moving about the page.
            pad::watch(app.handle().clone());
            app.manage(shared);
            // Lyceum's worlds go in a Lyceum folder in the person's Documents unless they choose
            // another, or the variable Lyceum reads names one; the editor's New world starts there
            // too. Athenaeum's go in its own folder, or the one its variable names.
            let documents = app.path().document_dir().ok().or_else(|| {
                app.path()
                    .home_dir()
                    .ok()
                    .map(|home| home.join("Documents"))
            });
            let lyceum_home = dereth_launch::folders::worlds_home(
                &|name| std::env::var_os(name),
                dereth_launch::folders::LYCEUM_WORLDS_VAR,
                documents.as_deref(),
                components::WORLDS_FOLDER,
            );
            lock(app.state::<Shared>().inner()).set_worlds_home(lyceum_home.clone());
            components::set_worlds_home(app.state::<components::Shared>().inner(), lyceum_home);
            auberean::set_worlds_home(
                app.state::<auberean::Shared>().inner(),
                dereth_launch::folders::worlds_home(
                    &|name| std::env::var_os(name),
                    dereth_launch::folders::ATHENAEUM_WORLDS_VAR,
                    documents.as_deref(),
                    auberean::WORLDS_FOLDER,
                ),
            );
            update::check(app.handle(), is_release, defaults.updates);
            hosts::watch(app.state::<hosts::Shared>().inner().clone());
            // Join links: one a second launcher leaves, and on macOS one the system hands over.
            join::watch(app.handle().clone(), folders.data.clone());
            {
                use tauri_plugin_deep_link::DeepLinkExt;
                let pending = app.state::<join::Pending>().inner().clone();
                let handle = app.handle().clone();
                app.deep_link().on_open_url(move |event| {
                    for url in event.urls() {
                        join::offer(&pending, url.as_str());
                    }
                    if let Some(window) = handle.get_webview_window("main") {
                        let _ = window.unminimize();
                        let _ = window.set_focus();
                    }
                });
                if let Ok(Some(urls)) = app.deep_link().get_current() {
                    let pending = app.state::<join::Pending>();
                    for url in urls {
                        join::offer(pending.inner(), url.as_str());
                    }
                }
            }
            Ok(())
        })
        // The window is never maximized. `maximizable: false` in the configuration removes the
        // button on Windows and macOS (and with it the title bar's double-click there), but GTK
        // has no such setting, so on Linux the window manager's button and double-click, and on
        // any system a snap to the top edge, are undone here. Resizing by the edges is untouched.
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                if hosts::confirm_close(
                    window.app_handle(),
                    &window.state::<hosts::Shared>(),
                    &window.state::<local::Shared>(),
                ) {
                    api.prevent_close();
                }
            }
            if matches!(event, tauri::WindowEvent::Resized(_))
                && window.is_maximized().unwrap_or(false)
            {
                let _ = window.unmaximize();
            }
        })
        .invoke_handler(tauri::generate_handler![
            snapshot,
            sessions::session_ask,
            sessions::session_say,
            sessions::session_chat,
            sessions::sessions_now,
            sessions::forget_last_seen,
            auberean::choose_auberean_install,
            auberean::set_auberean_client,
            auberean::open_athenaeum,
            auberean::choose_athenaeum_world,
            auberean::new_athenaeum_world,
            auberean::open_athenaeum_folder,
            auberean::delete_athenaeum_world,
            auberean::export_athenaeum_world,
            auberean::choose_athenaeum_parent,
            worlds_shown,
            restart_to_update,
            refresh,
            world_view,
            has_password,
            kept_password,
            launch,
            pick_folder,
            add_folder,
            set_default_set,
            add_custom_dats,
            create_private_copy,
            reset_set,
            delete_set,
            forget_retail,
            retail_frees,
            set_retail_fix,
            verify_retail,
            save_favourite,
            remove_favourite,
            set_world_favorite,
            forget_account,
            set_remember,
            forget_all_passwords,
            forget_all_accounts,
            add_custom_world,
            probe_world,
            remove_custom_world,
            set_custom_world_era,
            set_interface,
            set_discord_presence,
            set_update_components,
            set_library_open,
            components::dismiss_component_update,
            set_realm,
            dismiss_message,
            open_url,
            create_desktop_shortcut,
            pad::pad_target,
            components::check_components,
            components::get_component,
            components::remove_component,
            components::open_lyceum,
            components::fetch_dereth,
            host_months::dereth_months,
            components::open_worlds_folder,
            components::choose_lyceum_world,
            components::choose_lyceum_parent,
            components::new_lyceum_world,
            components::upgrade_lyceum_world,
            components::delete_lyceum_world,
            components::export_lyceum_world,
            components::fetch_world_repository,
            components::update_world_repository,
            hosts::check_host_update,
            hosts::set_host_automatic_updates,
            hosts::publish_host_world,
            hosts::unpublish_host_world,
            hosts::open_host_world,
            hosts::cancel_host_update,
            hosts::approve_host_update,
            hosts::rollback_host_update,
            hosts::take_world_update,
            hosts::cancel_world_update,
            hosts::undo_world_update,
            hosts::move_world,
            hosts::restore_host_backup,
            host_months::world_months,
            host_months::month_needs,
            host_months::create_month_host,
            host_months::host_moves,
            host_months::move_host_month,
            host_months::cancel_host_month,
            host_months::remake_host_month,
            hosts::choose_host_dats,
            hosts::create_host,
            ace_import::choose_ace,
            ace_import::check_ace,
            ace_import::cancel_ace_check,
            ace_import::import_ace,
            ace_import::save_ace_report,
            hosts::create_yalain_host,
            hosts::save_yalain_host,
            hosts::prepare_host,
            hosts::start_host,
            hosts::stop_host,
            hosts::save_host,
            hosts::save_host_key,
            hosts::open_host_config,
            hosts::export_host_logs,
            hosts::open_host_folder,
            hosts::remove_host,
            hosts::set_host_service,
            hosts::host_command,
            hosts::reveal_host,
            local::scan_local_worlds,
            local::start_local_world,
            local::stop_local_world,
            local::local_command,
            local::forget_local_world,
            local::reveal_local_world,
            open_local_world,
            local::allow_service_control,
            share::check_sharing,
            share::check_from_outside,
            join::take_join,
            refresh_plugins,
            add_plugin_source,
            remove_plugin_source,
            install_plugin,
            import_plugin_files,
            update_plugin,
            remove_plugin,
            set_plugin_updates,
            refresh_art,
            add_art_source,
            remove_art_source,
            install_art_pack,
            get_dats,
            get_captures,
            cancel_get_dats,
            cancel_job,
            clear_get_dats,
            update_art_pack,
            remove_art_pack,
            set_art_pack_on,
            move_art_pack,
            pick_art_file,
            add_art_file,
            build_ac2_look,
            build_newdereth,
            rebuild_newdereth_for_hosts,
            put_off_newdereth_rebuild,
            set_ac2_look_part,
            set_ac2_look_creature,
            pick_ac2_look_folder,
            create_plugin,
            pick_plugin_folder,
            add_plugin_folder,
            remove_plugin_folder,
            open_plugin_folder,
        ])
        .build(tauri::generate_context!())
        .expect("the launcher window could not start");
    app.run(move |_, event| {
        if matches!(event, tauri::RunEvent::Exit) {
            // No launcher is open for a join link once this one has closed.
            running
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .take();
        }
    });
}

#[cfg(test)]
mod tests {
    /// A release plays the copy in the components folder over the client beside the launcher, which
    /// an update would delete, and the one beside it while there is no copy; `DERETH_CLIENT` wins.
    #[test]
    fn a_release_plays_the_copy_ahead_of_the_client_beside_the_launcher() {
        let temp = tempfile::tempdir().unwrap();
        let here = temp.path();
        let beside = here.join(super::CLIENT_NAMES[usize::from(!cfg!(windows))]);
        std::fs::write(&beside, b"packaged").unwrap();
        let copy = here.join("copy");
        let named = here.join("named");
        std::fs::write(&named, b"named").unwrap();

        assert_eq!(
            super::find_client(None, here, Some(copy.clone())),
            Some(copy.clone())
        );
        assert_eq!(super::find_client(None, here, None), Some(beside));
        assert_eq!(
            super::find_client(Some(named.clone()), here, Some(copy)),
            Some(named)
        );
    }

    /// A launcher built in a checkout plays the checkout's client from any of the profiles the
    /// workspace builds with, `test-release` among them, the release build first.
    #[test]
    fn a_checkout_plays_its_own_client_from_any_profile() {
        let temp = tempfile::tempdir().unwrap();
        let checkout = temp.path();
        std::fs::write(checkout.join("Cargo.toml"), b"[workspace]").unwrap();
        std::fs::create_dir_all(checkout.join("dereth/client")).unwrap();
        std::fs::write(checkout.join("dereth/client/Cargo.toml"), b"[package]").unwrap();
        let here = checkout.join("launcher/target/test-release");
        std::fs::create_dir_all(&here).unwrap();
        let name = super::CLIENT_NAMES[usize::from(!cfg!(windows))];
        assert_eq!(super::find_client(None, &here, None), None);
        for profile in ["debug", "test-release", "release"] {
            let dir = checkout.join("target").join(profile);
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(dir.join(name), b"client").unwrap();
            assert_eq!(super::find_client(None, &here, None), Some(dir.join(name)));
        }
    }

    /// Every launcher offers both realms: it opens in the one it last showed, and draws the
    /// portals that pick one.
    #[test]
    fn every_launcher_opens_in_the_realm_it_last_showed_and_draws_the_portals() {
        let open = page_function("openRealm");
        assert!(
            open.contains(r#"ui.realm = realms.includes(saved) ? saved : realms[0];"#),
            "{open}"
        );
        assert!(open.contains("data-realm-pick"), "{open}");
        assert!(!open.contains("if (both)"), "{open}");
    }

    /// Each realm of the page lists the worlds of the game the launcher's realm names, by the
    /// word the hub's list gives it, and a world that names none is Dereth's.
    #[test]
    fn each_realm_of_the_page_lists_its_own_games_worlds() {
        let page = include_str!("../ui/app.js");
        for realm in [super::Realm::Dereth, super::Realm::Auberean] {
            let id = serde_json::to_value(realm).expect("a realm");
            let id = id.as_str().expect("its word");
            let line = format!(
                r#"  {id}: {{ game: "{}", name: "{}" }},"#,
                realm.game().word(),
                id.to_uppercase()
            );
            assert!(page.contains(&line), "{line}");
        }
        assert!(
            page.contains(
                r#"const inRealm = (w) => (w?.game ?? "dereth") === REALMS[ui.realm].game;"#
            ),
            "the page's filter"
        );
    }

    /// Each realm's list is filtered by its own game's rules, as the launcher names each world's
    /// filter; a filter the realm does not offer filters nothing. A hosted Yalain world's rules are
    /// the ones its configuration takes, by the names the list shows.
    #[test]
    fn each_realms_rules_filter_is_its_own_games() {
        use dereth_launch::world::Game;
        let page = include_str!("../ui/app.js");
        for (game, word) in [(Game::Dereth, "dereth"), (Game::Auberean, "auberean")] {
            let filters: Vec<String> = game
                .rules_filters()
                .iter()
                .map(|(k, l)| format!(r#"["{k}", "{l}"]"#))
                .collect();
            let line = format!("  {word}: [{}],", filters.join(", "));
            assert!(page.contains(&line), "{line}");
        }
        assert!(page.contains(
            ".filter((w) => !realmFilters().some(([k]) => k === ui.filter) || w.rules === ui.filter)"
        ));
        let yalain: Vec<String> = crate::host_yalain::RULESETS
            .iter()
            .map(|(w, l)| format!(r#"["{w}", "{l}"]"#))
            .collect();
        let line = format!("const YALAIN_RULESETS = [{}];", yalain.join(", "));
        assert!(page.contains(&line), "{line}");
        assert!(page.contains(r#"data-srv-field="ruleset""#));
        // A hosted world is registered from the link that carries its rules.
        assert_eq!(
            page.matches("data-url=\"${esc(h.register_link ?? NETWORK_REGISTER)}\"")
                .count(),
            2
        );
    }

    /// The window is titled for the network, whichever game it opens on.
    #[test]
    fn the_window_is_titled_dereth_network() {
        let base: serde_json::Value =
            serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
        assert_eq!(base["app"]["windows"][0]["title"], "Dereth Network");
        assert!(include_str!("../ui/index.html").contains("<title>Dereth Network</title>"));
    }

    /// The release smoke run reads the first line: the program's name and its version.
    #[test]
    fn the_version_text_names_the_launcher_and_its_version_first() {
        let text = super::version_text();
        assert_eq!(
            text.lines().next().unwrap(),
            format!("dereth {}", env!("CARGO_PKG_VERSION"))
        );
        assert!(text.lines().any(|l| l.starts_with("target: ")), "{text}");
    }

    /// A release build has no developer tools, and the page then swallows every right-click
    /// outside a text box, so the web view's own menu (Reload, Inspect) never opens there. The
    /// page's handler is keyed on the snapshot's `devtools` and on the `contextmenu` event, and a
    /// text box keeps its own cut, copy and paste menu.
    #[test]
    fn a_release_build_has_no_devtools_and_the_page_hides_the_web_views_menu() {
        assert_eq!(
            super::DEVTOOLS,
            cfg!(debug_assertions),
            "developer tools only in a debug build"
        );
        let page = include_str!("../ui/app.js");
        let handler = page
            .find("addEventListener(\"contextmenu\"")
            .expect("the page handles the right-click menu");
        let rest = &page[handler..];
        let body = &rest[..rest.find("});").unwrap_or(rest.len())];
        assert!(body.contains("preventDefault()"), "{body}");
        assert!(body.contains("devtools"), "{body}");
        assert!(
            body.contains("input, textarea"),
            "text boxes keep their menu: {body}"
        );
    }

    /// In Auberean's realm, Play, a world's page, Accounts, the Library and the world servers are
    /// Dereth's own screens, with Asheron's Call 2's clients, data sets and server where they
    /// differ; the world builder's page is Athenaeum's; and the first start's questions about
    /// Dereth's game files and interface are Dereth's realm's alone.
    #[test]
    fn auberean_s_realm_plays_on_dereth_s_screens_with_its_own_clients_and_server() {
        // One Play, one world page, one server list for both realms.
        for function in ["home", "serverList", "worldPage", "openWorld", "accounts"] {
            let body = page_function(function);
            assert!(
                !body.contains(r#"ui.realm !== "dereth") return"#),
                "{function}"
            );
        }
        assert!(page_function("makePage")
            .contains(r#"if (ui.realm !== "dereth") return athenaeumPage();"#));
        // One Library for both realms, each with its own retail client and data sets.
        let library = page_function("library");
        assert!(library.contains("const r = ac2Realm ? s.auberean?.retail : s.retail;"));
        assert!(library.contains(r#"kindBody("auberean", s.auberean?.dat_sets ?? []"#));
        // Play lists the realm's own combinations, and plays them with the realm's clients.
        assert!(page_function("homeEntries").contains("inRealm(worldBy(e.world_slug))"));
        assert!(page_function("home").contains("clientOf(sel.client, game)"));
        // A world's page: Auberean or the retail client and the install, and Dereth's password
        // field and checkbox, the one field of both realms: no PLAY with no password typed or kept.
        let world = page_function("worldPage");
        assert!(world.contains("${isAc2 ? ac2Client : "), "{world}");
        assert_eq!(
            world.matches(r#"<input id="password""#).count(),
            1,
            "{world}"
        );
        assert!(world.contains(r#"placeholder="${f.remembered && !f.password ? "saved" : ""}""#));
        assert!(world.contains(r#"<input type="checkbox" id="remember""#));
        assert!(!world.contains("made for a new account") && !world.contains("kept\""));
        assert!(
            page_function("formChoice").contains("if (!f.password && !f.remembered) return null;")
        );
        // Its Accounts page shows an account's kept password when asked.
        let accounts = page_function("accountPane");
        assert!(accounts.contains(
            r#"ac2Realm && offered("kept_passwords") ? `<button class="btn" data-show-password="#
        ));
        assert!(include_str!("../ui/app.js").contains(r#"await api("kept_password""#));
        // The world servers: Yalain's, made and saved as Yalain's.
        assert!(page_function("serverList").contains("(h.game ?? \"dereth\") === game"));
        let page = include_str!("../ui/app.js");
        assert!(page.contains(
            r#"await api(realmGame() === "auberean" ? "create_yalain_host" : "create_host""#
        ));
        assert!(page.contains(
            r#"serverBy(edit.id)?.game === "auberean" ? "save_yalain_host" : "save_host""#
        ));
        // Only the interface's question is Dereth's; each realm has its first run.
        let pull = page_function("pull");
        assert_eq!(
            pull.matches(r#"ui.realm === "dereth" && "#).count(),
            1,
            "{pull}"
        );
        assert!(pull.contains("!ui.firstRun.dismissed[ui.realm]"), "{pull}");
        // A world's page says nothing of its friends service: the launch asks it, and that decides
        // the clients' friends options.
        assert!(!page.contains("probe_auberean_friends"));
        assert!(!page.contains("Friends and tells"));
        // The Library's Discord setting is the same one in both realms.
        assert_eq!(
            page.matches(r#"offered("discord") ? discordRow()"#).count(),
            1
        );
    }

    /// An Athenaeum world's row has Export For, as a Lyceum world's, for Yalain, above Publish To.
    #[test]
    fn an_athenaeum_world_exports_for_yalain_as_a_lyceum_world_exports() {
        let row = page_function("athenaeumRow");
        let export = row.find("data-ath-export=").expect("Export For");
        assert!(row[export..].contains(">Export For</button>"), "{row}");
        assert!(row.contains("<option>Yalain</option>"), "{row}");
        assert!(export < row.find("data-ath-publish=").unwrap(), "{row}");
        assert!(include_str!("../ui/app.js")
            .contains(r#"await act("export_athenaeum_world", { world: d.athExport })"#));
    }

    /// The Library names a retail client's modifications when it has some, and says nothing of an
    /// unmodified one, in either realm.
    #[test]
    fn the_library_says_nothing_of_an_unmodified_retail_client() {
        let library = page_function("library");
        assert!(
            library.contains(r#"r.modifications.length ? "modified" : null"#),
            "{library}"
        );
        assert!(!library.contains("\"stock\""), "{library}");
    }

    /// The retail client's friends library is the launcher's own business: no page speaks of it,
    /// as Dereth's pages say nothing of what the launcher carries.
    #[test]
    fn no_page_speaks_of_the_friends_library() {
        let page = include_str!("../ui/app.js");
        assert!(!page.contains("friends library"));
        assert!(!page.contains("friends_dll"));
    }

    /// The backend's error (a client that stopped at once, say) shows over the page's own
    /// "Launching..." notice, which would otherwise hide it until both are gone.
    #[test]
    fn the_backend_s_error_shows_over_the_page_s_own_notice() {
        assert!(page_function("statusArea").contains(
            "const msg = (s.message?.error ? s.message : null) ?? localToast ?? s.message;"
        ));
    }

    /// The Library's setting for the programs the player downloaded is one checkbox, "Automatically
    /// update components", which says what it does in its tooltip and nothing under it.
    #[test]
    fn the_component_update_setting_is_one_checkbox_whose_tooltip_says_what_it_does() {
        let page = include_str!("../ui/app.js");
        let row = &page[page
            .find("function updatesRow()")
            .expect("the setting's row")..];
        let row = &row[..row.find("\n}\n").unwrap()];
        assert!(
            row.contains(">Automatically update components</label>"),
            "{row}"
        );
        assert!(row.contains(
            r#"title="When checked components you've downloaded (Empyrean, Lyceum, etc.) will automatically update.""#
        ));
        assert!(!row.contains("class=\"sub\""), "no explainer under it");
        assert!(!page.contains("added optional components"));
    }

    /// The art packs' Add a pack file sits under Installed's list: the system's picker chooses a
    /// file, which is added at once, and a pack on this computer's row shows its path, and File not
    /// found when it is gone.
    #[test]
    fn add_a_pack_file_sits_under_installed_and_its_row_shows_the_path() {
        let art = page_function("artPacks");
        assert!(art.contains(
            r#"const addFile = `<div class="plugin-line add"><button class="btn" data-act="art-file-add" ${busy ? "disabled" : ""}>Add a pack file…</button></div>`;"#
        ));
        assert!(
            art.contains(
                r#"`<div class="list">${installed}</div>${addFile}`, { sub: true, closed: true })"#
            ),
            "the button sits under Installed's list"
        );
        assert!(art.contains(r#"(p.missing ? `<div class="sub bad">File not found</div>` : "")"#));
        assert!(art.contains(r#"${esc(p.file)}</div>"#));
        let add = page_function("addArtFile");
        let picked = add
            .find(r#"file = await api("pick_art_file");"#)
            .expect("the picker");
        let added = add
            .find(r#"if (file) await artFetch("add_art_file", { file });"#)
            .expect("added at once");
        assert!(picked < added, "{add}");
        let app = include_str!("../ui/app.js");
        assert!(app.contains(r#"case "art-file-add": await addArtFile(); break;"#));
        let main = include_str!("main.rs");
        for command in ["pick_art_file,", "add_art_file,"] {
            assert!(main.contains(command), "the app answers {command}");
        }
        assert_eq!(
            dereth_launch::art::THIS_COMPUTER,
            "local",
            "where the row says it is from"
        );
    }

    /// The Asheron's Call 2 art section: its title and what it does, the data set it is made
    /// from with the folder under it, the parts by name, the creatures folded under their own
    /// heading, and Built with the version and Build or Rebuild.
    #[test]
    fn the_asherons_call_2_art_section_says_what_it_makes_and_from_what() {
        let look = page_function("ac2Look");
        assert!(look.contains(r#"libFold("art.ac2look", "ASHERON'S CALL 2 ART","#));
        assert!(look.contains(
            "Create an art pack bringing Asheron's Call 2 art into Dereth from your own Asheron's Call 2 data files."
        ));
        assert!(look.contains(r#"<div class="name">Asheron's Call 2 data set</div>${from}"#));
        assert!(look.contains(r#"l.built ? `Built ${esc(l.built)}.`"#));
        assert!(look.contains(r#"${l.built ? "Rebuild" : "Build"}"#));
        let labels: Vec<&str> = dereth_launch::ac2_look::PARTS
            .iter()
            .map(|(_, label)| *label)
            .collect();
        assert_eq!(
            labels,
            [
                "Terrain",
                "Red Desert",
                "Trees and Ground Cover",
                "Rocks",
                "Sky"
            ]
        );
        // The creatures below the parts, under a heading that folds them, folded at first, each a
        // tick box, and nothing about holding weapons.
        assert!(look.contains(r#"data-lib-fold="art.ac2look.creatures" data-lib-closed="1""#));
        assert!(look.contains(r#"libOpen("art.ac2look.creatures", true)"#));
        assert!(look.contains("</span>Creatures</div>"));
        assert!(look.contains("data-look-creature="));
        assert!(look.find("${ticks}") < look.find("${creatureFold}"));
        assert!(!look.to_lowercase().contains("weapon") && !look.to_lowercase().contains("hold"));
        assert_eq!(dereth_launch::ac2_look::CREATURES.len(), 18);
        assert_eq!(
            dereth_launch::ac2_look::CREATURES[11],
            ("olthoi-grub", "Olthoi Grub")
        );
    }

    /// The Library's settings say what they do in their tooltips, with nothing under the checkbox,
    /// and the art packs' Refresh is inside their section, on its explainer's line, not in its
    /// heading.
    #[test]
    fn the_librarys_settings_explain_in_tooltips_and_refresh_sits_by_the_explainer() {
        let at = |name: &str| page_function(name);
        for row in ["discordRow", "updatesRow"] {
            let body = at(row);
            assert!(
                body.contains("<label class=\"check\" title=\""),
                "{row}: {body}"
            );
            assert!(
                !body.contains("class=\"sub\""),
                "{row}: nothing under the checkbox"
            );
        }
        assert!(at("discordRow").contains(
            r#"title="While a game the launcher started is running, Discord on this computer shows its world, its client and its era.""#
        ));
        let art = at("artPacks");
        assert!(!art.contains("extra:"), "nothing in the heading");
        let explain = &art[art
            .find(r#"<div class="lib-explain">"#)
            .expect("the explainer's line")..];
        let line = &explain[..explain.find("</div>").unwrap()];
        assert!(line.contains("${refresh}"), "{line}");
        assert!(art.contains(r#"data-act="art-refresh""#));
    }

    /// Every heading of the Library folds, its groups and the sections in them alike, each by a key
    /// of its own: Clients (Retail, the game's own), Data Sets (Modern, Classic, 1999), Art Packs
    /// (Installed, Available, Sources) and Settings.
    #[test]
    fn every_library_heading_folds_by_a_key_of_its_own() {
        let page = include_str!("../ui/app.js");
        let at = |name: &str| {
            let from = page.find(name).expect(name);
            let body = &page[from..];
            &body[..body.find("\n}\n").unwrap()]
        };
        for f in ["function library()", "function artPacks()"] {
            assert!(
                !at(f).contains("<h2>"),
                "{f} has a heading that does not fold"
            );
        }
        let both = format!("{}{}", at("function library()"), at("function artPacks()"));
        for key in [
            "\"clients\"",
            "\"clients.retail\"",
            "\"clients.dereth\"",
            "\"clients.auberean\"",
            "\"sets\"",
            "\"sets.modern\"",
            "\"sets.classic\"",
            "\"sets.newdereth\"",
            "\"art\"",
            "\"art.installed\"",
            "\"art.available\"",
            "\"art.sources\"",
            "\"settings\"",
        ] {
            assert!(
                both.contains(&format!("libFold({key}"))
                    || both.contains(&format!("? {key}"))
                    || both.contains(&format!(": {key}")),
                "{key}"
            );
        }
        assert!(page.contains(r#"await act("set_library_open", { key, open })"#));
    }

    /// Every command the page calls is one the app registers, and one the demo backend answers, so
    /// a new control never reaches the player calling nothing.
    #[test]
    fn every_command_the_page_calls_is_registered_and_in_the_demo() {
        let page = include_str!("../ui/app.js");
        let demo = include_str!("../ui/demo.js");
        let main = include_str!("main.rs");
        let handler = &main[main.find("generate_handler![").expect("the handler list")..];
        let handler = &handler[..handler.find(']').unwrap()];
        let mut called = std::collections::BTreeSet::new();
        for opener in ["api(\"", "act(\"", "pluginFetch(\"", "artFetch(\""] {
            for (at, _) in page.match_indices(opener) {
                let rest = &page[at + opener.len()..];
                called.insert(&rest[..rest.find('"').unwrap()]);
            }
        }
        assert!(
            called.contains("add_custom_world") && called.contains("snapshot"),
            "{called:?}"
        );
        for cmd in called {
            assert!(
                handler
                    .split(|c: char| !(c.is_alphanumeric() || c == '_'))
                    .any(|w| w == cmd),
                "the page calls {cmd}, which the app does not register"
            );
            assert!(
                demo.contains(&format!("{cmd}:")),
                "the demo backend does not answer {cmd}"
            );
        }
    }

    /// Dereth's Library opens on its data sets for a player who has folded nothing: its clients
    /// folded, Data Sets and Modern open, Classic and New Dereth folded, the art packs and every
    /// part of them folded, and Settings open. Auberean's Library keeps its clients open.
    #[test]
    fn dereth_s_library_starts_on_its_data_sets_with_the_rest_folded() {
        let library = page_function("library");
        assert!(library.contains("const folded = !ac2Realm;"));
        for (key, closed) in [
            ("\"clients\"", "{ closed: folded }"),
            ("\"clients.retail\"", "closed: folded }"),
            (
                "ac2Realm ? \"clients.auberean\" : \"clients.dereth\"",
                "closed: folded }",
            ),
            ("\"sets.classic\"", "closed: true }"),
            ("\"sets.newdereth\"", "closed: true }"),
        ] {
            let at = library.find(&format!("libFold({key}")).expect(key);
            let call = &library[at..];
            let next = call[1..].find("libFold(").map_or(call.len(), |n| n + 1);
            let own = &call[..next];
            // The group's own options follow its children's calls.
            let own = if key == "\"clients\"" { call } else { own };
            assert!(own.contains(closed), "{key} starts folded: {own}");
        }
        for open in ["\"sets\", \"DATA SETS\"", "\"sets.modern\"", "\"settings\""] {
            let at = library.find(&format!("libFold({open}")).expect(open);
            let call = &library[at..];
            let line = &call[..call.find('\n').unwrap_or(call.len())];
            assert!(!line.contains("closed:"), "{open} starts open: {line}");
        }
        let art = page_function("artPacks");
        for key in ["\"art.installed\"", "\"art.available\"", "\"art.sources\""] {
            let at = art.find(&format!("libFold({key}")).expect(key);
            let line = &art[at..];
            let line = &line[..line.find('\n').unwrap()];
            assert!(line.contains("closed: true }"), "{key}: {line}");
        }
        assert!(
            art.contains("{ closed: true },\n  );\n}"),
            "Art Packs folded"
        );
        let look = page_function("ac2Look");
        assert!(look.contains("{ sub: true, closed: true });"));
        assert!(look.contains("libOpen(\"art.ac2look.creatures\", true)"));
    }

    /// New Dereth's fold says what its data set is; with no Asheron's Call 2 files it offers Add
    /// Folder and Download into Auberean's library, and once they are there, Build Data Set, or
    /// Rebuild when the set is out of date.
    #[test]
    fn new_dereth_s_fold_adds_or_downloads_ac2_files_then_builds_its_data_set() {
        let fold = page_function("newDereth");
        for line in [
            "The data files for a New Dereth world, converted from Asheron's Call 2.",
            "No new dereth data files yet.",
            r#"setButtons("auberean", { game: "auberean", plain: true })"#,
            r#"!n.built ? "Build Data Set" : n.stale ? "Rebuild""#,
            r#"data-act="newdereth-build""#,
            "stepBar(p)",
        ] {
            assert!(fold.contains(line), "{line}");
        }
        let buttons = page_function("setButtons");
        assert!(buttons.contains(r#"data-game="${esc(game)}""#));
        assert!(buttons.contains(r#"Download${plain ? "" : ` ${esc(o.label)}`}"#));
        let page = include_str!("../ui/app.js");
        assert!(page.contains("const game = d.game ?? realmGame();"));
        assert!(page.contains(r#"case "newdereth-build": await buildNewDereth(); break;"#));
        assert!(page_function("buildNewDereth").contains(r#"api("build_newdereth")"#));
        // A hosted world playing the data set may change its era, and always sends the land.
        // So does one playing a month's data files, which the host may not change the era of itself.
        assert!(page.contains("const built = !!plays.data_set || !!plays.month_files;"));
        assert!(page.contains("const locked = !!plays.dat_overlay && !built;"));
        assert!(page.contains("const sends = !!plays.published || built;"));
    }

    /// The launcher's window can be resized by its edges and minimized, and never maximized.
    #[test]
    fn the_window_resizes_and_does_not_maximize() {
        let config: serde_json::Value =
            serde_json::from_str(include_str!("../tauri.conf.json")).expect("the configuration");
        let windows = config["app"]["windows"].as_array().expect("a window list");
        assert_eq!(windows.len(), 1);
        let main = &windows[0];
        assert_eq!(main["label"], "main");
        assert_eq!(main["maximizable"], false, "{main}");
        assert_eq!(main["resizable"], true, "{main}");
        assert_ne!(main["minimizable"], false, "{main}");
    }

    /// The text of the page's function `name`, up to the next top-level function.
    /// Each realm's first run says what its client loads and opens the Library; the Library gives
    /// each kind of set its own lines, Add Folder and a Download for each set on offer, whose
    /// explainer folds out under them, and AC1's retail row points at the community's guide.
    #[test]
    fn the_first_run_opens_the_library_where_each_kind_of_set_can_be_added_or_downloaded() {
        let first = page_function("firstRun");
        assert!(first.contains("loads original Asheron's Call${ac2Realm ? \" 2\" : \"\"} data files. Let's get you set up..."));
        assert!(first.contains(r#"data-act="fr-library">Open Library"#));
        let library = page_function("library");
        for line in [
            "The data files from a modern, post-ToD install.",
            "No modern data files yet.",
            "The data files from a pre-ToD install.",
            "No classic data files yet.",
            "No data files yet.",
            "No retail client chosen. Show me where",
        ] {
            assert!(library.contains(line), "{line}");
        }
        assert!(!library.contains("1999"), "one Classic kind");
        assert!(library.contains(r#"${ac2Realm ? "" : `<button class="btn" data-url="${GUIDE}">Open Community Guide</button>`}"#));
        let buttons = page_function("setButtons");
        assert!(buttons.contains(r#"say("library.add", "Add Folder")"#));
        assert!(buttons.contains(r#">Download${plain ? "" : ` ${esc(o.label)}`}</button>"#));
        assert!(buttons.contains("return buttons + setBelow(kind);"));
        assert!(buttons.contains("offers.filter((o) => !o.held).map("));
        let below = page_function("setBelow");
        assert!(below.contains("Dereth Network will try to fetch a community archive of the requested data files and verify them."));
        assert!(page_function("getBelow")
            .contains(">Download</button><button class=\"btn\" data-get-never>Nevermind</button>"));
        // Every set the archive offers has its kind's place, in both realms.
        let offers = dereth_launch::downloads::offers(&dereth_datfetch::Catalogue::built_in());
        let labels: Vec<_> = offers.iter().map(|o| (o.kind, o.label.as_str())).collect();
        use dereth_launch::SetKind::{Auberean, Classic, Modern};
        assert_eq!(
            labels,
            [
                (Modern, "End of Retail"),
                (Classic, "Infiltration"),
                (Classic, "AC1999"),
                (Auberean, "End of Retail")
            ]
        );
    }

    /// The era setting on the page of a world the player added shows the era the world says it
    /// plays, or a hosted world's settings give, and cannot change it; only for a world that says
    /// none does it show the era the player set, or "Not sure" for none.
    #[test]
    fn a_world_added_by_hand_shows_the_era_it_says_in_its_era_setting() {
        let setting = page_function("eraSetting");
        for line in [
            r#"const said = world.era_source === "world";"#,
            r#"const hosted = world.era_source === "host";"#,
            r#"const chosen = said || hosted ? world.era || "eor" : world.era_source === "player" ? world.era : null;"#,
            "const locked = said ? ` disabled",
            ": hosted ? ` disabled",
            "${locked}>${eraOptions(chosen)}</select>",
        ] {
            assert!(setting.contains(line), "{line}");
        }
        let page = page_function("worldPage");
        assert!(
            page.contains(r#"<label class="lab" for="world-era">ERA</label>${eraSetting(world)}"#),
            "the world page draws it for the world as shown"
        );
        assert!(
            !page.contains("custom_worlds.find((c) => c.slug === world.slug)?.era"),
            "what the player set is not the world's era"
        );
    }

    /// Fails unless the page's function `name` has every one of `lines`.
    #[track_caller]
    fn assert_page_function(name: &str, lines: &[&str]) {
        let body = page_function(name);
        for line in lines {
            assert!(body.contains(line), "{name}: {line}\n{body}");
        }
    }

    /// A world on a month of the game shows it in the Worlds list by its name with the month under
    /// it, and in a line on its open row, its page and Play, with how it is known. A world that
    /// says none shows its era as before.
    #[test]
    fn a_world_on_a_month_shows_it_and_any_other_its_era() {
        assert_page_function(
            "eraText",
            &[
                "if (w.month) return monthWords(w.month);",
                r#"if (w.era_state === "checking") return "Checking…";"#,
                r#"return eraLabel(w.era || "eor");"#,
            ],
        );
        assert_page_function(
            "eraCell",
            &[
                "<b>${esc(w.month ? w.month.title : eraText(w))}</b>",
                r#"${w.month ? `<span>${esc(monthYear(w.month.date))}</span>` : ""}"#,
            ],
        );
        assert_page_function("worldRow", &["<td>${eraCell(w)}</td>"]);
        // What a month changes from its era is no change of the world's own.
        assert_page_function(
            "worldDetail",
            &[
                r#"const changes = w.month ? "" : eraChanges(w);"#,
                "<b>ERA</b><span>${esc(eraText(w))}",
                "${eraNote(w)}",
            ],
        );
        assert_page_function("eraFact", &["if (w.month) return eraText(w);"]);
        assert_page_function(
            "worldPage",
            &["f === eraFact(world) ? esc(f) + eraNote(world)"],
        );
        assert_page_function("eraSetting", &["if (world.month) return `<div"]);
        // A narrow page hides the column by its cell's font size, so nothing in it has one of its own.
        let style = include_str!("../ui/style.css");
        assert!(style.contains(".era-cell span { font-size: 0.875em;"));
    }

    /// A new Empyrean world's month is picked by its era and a slider over that era's months, an
    /// arrow at each end: an era with no month to pick and an arrow with nowhere to go are off, and
    /// each has its words for a screen reader.
    #[test]
    fn a_new_world_picks_its_month_by_era_and_slider() {
        assert_page_function(
            "monthPicker",
            &[
                "const here = monthsFor(pick, era);",
                r#"role="group" aria-label="Era""#,
                r#"aria-pressed="${e === era}" ${monthsFor(pick, e).length ? "" : "disabled"}"#,
                r#"${here[at + by] ? "" : "disabled"}"#,
                r#"arrow("month-back", -1, "The month before", "#,
                r#"arrow("month-on", 1, "The month after", "#,
                r#"type="range" id="month-slider" min="0" max="${here.length - 1}""#,
                r#"aria-label="Month" aria-valuetext="${esc(monthWords(on))}" ${here.length > 1 ? "" : "disabled"}"#,
            ],
        );
        let page = include_str!("../ui/app.js");
        // The months of an era are those it has that can be hosted, and that the world can go to.
        assert!(
            page.contains("(era?.months ?? []).filter((m) => !pick.to || pick.to.includes(m));")
        );
        assert!(page.contains(r#"await api("create_month_host", { settings, month: pick.month, world: world?.path ?? null })"#));
        // A pad steps the slider as its arrow keys do.
        assert_page_function(
            "padMove",
            &[r#"if (el?.type === "range" && (step === "left" || step === "right")) {"#],
        );
        // The page isn't drawn anew under a slider being held.
        assert_page_function("render", &["(selectingInLog() || slidingMonth)"]);
        // Asheron's Call 2's worlds have no months.
        assert_page_function(
            "newWorldFields",
            &[r#"const months = game === "dereth" ? ui.months : null;"#],
        );
    }

    /// What a month needs downloaded, its size and the room it takes are on the page before the
    /// world can be made, and it can't be while that isn't known or there isn't the room.
    #[test]
    fn a_month_says_what_it_downloads_before_its_world_can_be_made() {
        assert_page_function(
            "monthNeedsRow",
            &[
                "DOWNLOAD",
                "Nothing to download.",
                "Takes about ${gb(n.disk)} on the disk",
                r#"n.fits ? "muted" : "bad""#,
                "if (pick.why) said = `<span class=\"bad\">${esc(pick.why)}</span>`;",
            ],
        );
        assert_page_function(
            "serverList",
            &[
                "draft?.pick ? !draft.pick.needs?.fits : !!ui.months?.reading || !!draft?.world",
                r#"data-act="srv-create" ${waits ? "disabled" : ""}>Make world</button>"#,
            ],
        );
        // An answer about a month no longer picked is dropped.
        assert_page_function("pickMonth", &["if (pick.month !== month) return;"]);
    }

    /// While the months can't be read a new world still takes an era, made as it always was, and
    /// the form says why there are no months, in the launcher's own words.
    #[test]
    fn with_no_months_to_read_a_new_world_takes_an_era_and_says_why() {
        assert_page_function(
            "newWorldFields",
            &[
                r#"formRow("new-era", "ERA", "#,
                r#"The months can't be read right now. ${esc(months.why ?? "")}"#,
                r#"data-act="months-again">Try again"#,
                "ui.snap.eras.filter((e) => e.offered)",
            ],
        );
        assert_page_function("readMonths", &["ui.months = { why: String(e) };"]);
        assert!(include_str!("../ui/app.js").contains(
            r#": await api(realmGame() === "auberean" ? "create_yalain_host" : "create_host", { settings });"#
        ));
    }

    /// A hosted world goes to another month from its Settings, by the same picker over the months
    /// it can go to, asked once with what becomes of its characters; where it can go to none, the
    /// launcher's own reason is there.
    #[test]
    fn a_hosted_world_is_moved_to_another_month_from_its_settings_once_confirmed() {
        assert_page_function("settingsPage", &["${monthRows(h, running, changed)}"]);
        assert_page_function(
            "monthRows",
            &[
                r#"m.why ?? (m.to.length ? null : "This is the last month.")"#,
                r#"if (none) return row("", none);"#,
                "Stop the world before changing its month.",
                "Move to another month</button>`, off)",
                "Its characters are backed up first, and they can't go back to an earlier month.",
                r#"data-act="month-go""#,
                "${monthPicker(pick)}${monthNeedsRow(pick)}",
            ],
        );
        let page = include_str!("../ui/app.js");
        assert_eq!(
            page.matches(r#"act("move_host_month""#).count(),
            1,
            "only the question's own button moves it"
        );
        let go = &page[page.find(r#"case "month-go": {"#).expect("its button")..];
        assert!(go[..go.find("break;").unwrap()].contains(r#"act("move_host_month""#));
    }

    /// What a month decides is said in its world's Settings and not asked: its game data and its
    /// world base, which is no other server's, and the systems it has before the world's own
    /// changes to them.
    #[test]
    fn what_a_month_decides_is_not_asked_in_its_worlds_settings() {
        assert_page_function(
            "settingsPage",
            &[
                r#"${month ? "" : formRow("set-era", "ERA""#,
                r#"${month ? monthDataRow(s.dats) : formRow("set-dats", "GAME DATA", datsField("set-dats", s, locked))}"#,
                "const aceToo = !month && (",
                "systemsOver(ownSystems(h, s), said)",
                r#"const unmade = month && plays.database === "era" && !plays.month_systems;"#,
                r#"${unmade ? "" : fold(`set-systems-"#,
                "Use defaults for ${esc(whose)}",
            ],
        );
        assert_page_function(
            "monthDataRow",
            &[r#"<span class="lab">GAME DATA</span><div class="plain""#],
        );
        let page = include_str!("../ui/app.js");
        assert!(page.contains(
            "const ownSystems = (h, s) => h?.plays?.month_systems ?? eraOf(s.era)?.features ?? {};"
        ));
        assert!(page.contains("systemsOver(ownSystems(serverBy(ui.serverId), s), without)"));
    }

    /// A world whose month is being made says the step it is at, with its downloads' bytes, on its
    /// row and its page, and Cancel stands where Start would.
    #[test]
    fn a_month_being_made_says_its_step_and_can_be_canceled() {
        assert_page_function("serverRow", &["${makingBlock(h)}"]);
        assert_page_function("serverPage", &["${makingBlock(h)}"]);
        assert_page_function(
            "serverPrimary",
            &["if (h.making) return `<button class=\"btn\" data-month-cancel=\"${h.id}\">Cancel</button>`;"],
        );
        let page = include_str!("../ui/app.js");
        assert!(page.contains(r#"await act("cancel_host_month", { id: d.monthCancel });"#));
        // One made of the person's own world is made again when they say so.
        // Its steps are told at the page's top, and the button is far below.
        assert!(page.contains(
            r#"document.querySelector("main .scroll")?.scrollTo(0, 0); await act("remake_host_month", { id: ui.serverId });"#
        ));
        assert_page_function(
            "lyceumBlock",
            &[r#"data-act="month-again" ${lyceum && !running && !h.busy ? "" : "disabled"}"#],
        );
        // Every step there is has its words.
        let words = &page[page.find("const MAKING = {").expect("its words")..];
        let words = &words[..words.find("};").unwrap()];
        for step in [
            "looking",
            "downloading",
            "unpacking",
            "backing-up",
            "building",
            "checking",
        ] {
            assert!(words.contains(step), "{step}");
        }
        // Its bytes are painted in place, not by drawing the page again.
        assert_page_function("pull", &["paintMaking();", "h.making?.done == null"]);
    }

    /// The function `name` of the page that imports an ACE server.
    fn ace_function(name: &str) -> &'static str {
        let page = include_str!("../ui/ace.js");
        let at = ["", "async "]
            .iter()
            .find_map(|a| page.find(&format!("\n{a}function {name}(")));
        let rest = &page[at.unwrap_or_else(|| panic!("the page has {name}"))..];
        &rest[..rest.find("\n}\n").map_or(rest.len(), |end| end + 3)]
    }

    /// An ACE server is imported from Dereth's world servers, once Empyrean is here, on a page of
    /// its own whose buttons the page's one click handler knows.
    #[test]
    fn an_ace_server_is_imported_from_the_world_servers_page() {
        assert_page_function(
            "serverList",
            &[
                r#"game === "dereth" && ready(product) ? `<button class="btn mini-btn" data-ace="open">Import from ACE...</button>`"#,
            ],
        );
        let page = include_str!("../ui/app.js");
        assert!(page.contains("[data-world-fav],[data-ace]\");"));
        assert!(page.contains("if (d.ace) { await aceClick(d); return; }"));
        assert!(page.contains("ace: acePage,"));
        // Every button it draws does something.
        let ace = include_str!("../ui/ace.js");
        for button in ace.split("data-ace=\"").skip(1) {
            let name = button.split('"').next().unwrap();
            let handled = format!("case \"{name}\":");
            assert!(ace_function("aceClick").contains(&handled), "{name}");
        }
        // Its third step edits the new world's settings by the same fields as every other form.
        assert_page_function(
            "srvSettings",
            &[r#"if (ui.screen === "ace" && ui.ace?.settings) return ui.ace.settings;"#],
        );
        // The new world's port is none that ACE has.
        assert!(ace_function("aceDraft").contains(r#"freePorts("dereth", report.port)"#));
    }

    /// What players would lose is there to agree to before the next step, and nothing but that
    /// agreement says yes for them.
    #[test]
    fn what_an_ace_import_would_lose_is_agreed_to_first() {
        let check = ace_function("aceCheck");
        for line in [
            r#"data-ace="next" ${needs.length && !a.ok ? "disabled" : ""}"#,
            "Make the world anyway",
            "NEEDS YOUR OK",
            "GOOD TO KNOW",
        ] {
            assert!(check.contains(line), "{line}");
        }
        assert!(ace_function("aceSend").contains("yes: a.report.needs.length > 0"));
        // Another check has to be agreed to again.
        assert!(ace_function("aceRead").contains("report: null, ok: false"));
        // Mods that weren't looked for aren't none.
        assert!(ace_function("aceStays").contains("if (s.mods == null) parts.push("));
    }

    /// An import that fails or is canceled brings the page back with what was chosen, and every
    /// step it and its check go through has its words.
    #[test]
    fn an_ace_import_that_fails_brings_its_page_back() {
        assert_page_function("pull", &["aceEnded();", "paintAce();"]);
        let ended = ace_function("aceEnded");
        assert!(ended.contains("Object.assign(a, { making: null, why: failed.why });"));
        let page = include_str!("../ui/app.js");
        let words = &page[page.find("const MAKING = {").expect("its words")..];
        let words = &words[..words.find("};").unwrap()];
        for step in [
            "starting",
            "dumping",
            "\"reading-accounts\"",
            "\"reading-characters\"",
            "\"sorting-characters\"",
            "\"reading-world\"",
            "downloading",
            "unpacking",
            "\"reading-release\"",
            "comparing",
            "checking",
            "writing",
        ] {
            assert!(words.contains(&format!("{step}: ")), "{step}");
        }
        // A world that came from ACE says so, and not that it plays a release's.
        assert_page_function("worldBase", &["w?.from_ace != null", "Your ACE server's"]);
        // It can't be published to, nor put on another era.
        assert_page_function(
            "settingsPage",
            &[r#"h.world_release?.from_ace != null ? "It came from your ACE server.""#],
        );
        // Only a server that is read where it runs is stopped first.
        assert!(
            ace_function("aceMake").contains(r#"a.by === "folder" ? `<p class="ace-stop">Stop"#)
        );
    }

    /// A world's base is named by the era it plays: every era a hosted world can play has its
    /// name, so a New Dereth world is never said to play the end of retail's.
    #[test]
    fn every_era_a_world_can_play_names_its_world_base() {
        let page = include_str!("../ui/app.js");
        let at = page
            .find("const BASE_NAMES = {")
            .expect("the page names world bases");
        let names = &page[at..at + page[at..].find("};").expect("their end")];
        for era in dereth_launch::eras::eras(true) {
            assert!(
                names.contains(&format!("{}: \"", era.name)),
                "{} has no world base name: {names}",
                era.name
            );
        }
    }

    /// A New Dereth world's page says which data files it plays: the end of retail's, with the
    /// land the world sends; a page whose sets change starts again on the shared set.
    #[test]
    fn a_new_dereth_world_says_it_plays_the_end_of_retails_files_with_its_own_land() {
        let page = page_function("worldPage");
        assert!(
            page.contains(r#"world.era === "newdereth""#)
                && page.contains(
                    "plays the end-of-retail Modern data files, and the world sends its land when you join."
                ),
            "{page}"
        );
        assert!(include_str!("../ui/app.js").contains(
            r#"ui.world.form.dat_set_id = (view.dat_sets.find((s) => s.origin.kind === "shared") ?? view.dat_sets[0])?.id ?? null;"#
        ));
    }

    /// A New Dereth world's settings take its world base as any era's does: the published world
    /// database, with no button to build it from New Dereth's world fetched for Lyceum.
    #[test]
    fn a_new_dereth_worlds_settings_offer_only_the_published_world_database() {
        let settings = page_function("settingsPage");
        assert!(
            settings.contains("Get world database")
                && !settings.contains("data-srv-build-base")
                && !settings.contains("Build from New Dereth"),
            "{settings}"
        );
        assert!(!include_str!("../ui/app.js").contains("srvBuildBase"));
    }

    /// While the launcher does not offer New Dereth the page draws none of it: no New Dereth fold
    /// in the Library, and its era for no world but one that plays it already, which keeps showing
    /// it. Offered, all of it is drawn.
    #[test]
    fn the_page_draws_new_dereth_only_while_the_launcher_offers_it() {
        assert!(page_function("library")
            .contains(r#"(ui.snap.new_dereth && ui.snap.newdereth ? libFold("sets.newdereth""#));
        let settings = page_function("settingsPage");
        assert!(settings
            .contains("ui.snap.eras.filter((e) => e.offered || e.name === h.settings.era).map("));
        assert!(page_function("eraOptions")
            .contains("(ui.snap?.eras ?? []).filter((e) => e.offered || e.name === chosen).map("));
        // A world's era is named from every era, offered or not.
        assert!(page_function("eraLabel")
            .contains("ui.snap?.eras.find((e) => e.name === name)?.label ?? name"));
        // The page's own demonstration offers it, as a development build does.
        let demo = include_str!("../ui/demo.js");
        assert!(demo.contains("new_dereth: true,"));
        assert_eq!(
            demo.matches("offered: true,").count(),
            3,
            "every era it lists"
        );
    }

    /// Every button the page's click handler acts on is one it finds: the handler takes the
    /// nearest element with one of the attributes it lists, so a button whose attribute is missing
    /// from the list does nothing (as the world update buttons once did).
    #[test]
    fn every_button_the_click_handler_acts_on_is_one_it_finds() {
        let page = include_str!("../ui/app.js");
        let at = page
            .find("document.addEventListener(\"click\", async (ev) => {")
            .expect("the click handler");
        let handler = &page[at..];
        let handler = &handler[..handler
            .find(
                "
});",
            )
            .expect("its end")];
        let list = handler
            .split_once("ev.target.closest(\"")
            .and_then(|(_, r)| r.split_once("\")"))
            .expect("the attributes it finds")
            .0;
        let mut acted = 0;
        for part in handler.split("if (d.").skip(1) {
            let name: String = part
                .chars()
                .take_while(char::is_ascii_alphanumeric)
                .collect();
            let mut attribute = String::from("[data-");
            for c in name.chars() {
                if c.is_ascii_uppercase() {
                    attribute.push('-');
                }
                attribute.push(c.to_ascii_lowercase());
            }
            attribute.push(']');
            assert!(
                list.contains(&attribute),
                "{attribute} is acted on but never found"
            );
            acted += 1;
        }
        assert!(acted > 50, "{acted}");
        for button in [
            "[data-world-take]",
            "[data-world-undo]",
            "[data-world-move]",
            "[data-srv-prepare-ace]",
            "[data-month-era]",
            "[data-month-step]",
            "[data-month-cancel]",
        ] {
            assert!(list.contains(button), "{button}");
        }
    }

    /// Lyceum's page lists the official worlds under their own heading, with what each is before it
    /// is fetched; once fetched, a world stays there, never among the player's own, with its
    /// release under its name and no line saying when it was fetched.
    #[test]
    fn a_fetched_official_world_stays_under_official_worlds_with_its_release() {
        let page = page_function("makePage");
        assert!(
            page.contains("<h2>OFFICIAL WORLDS</h2>") && !page.contains("SERVER WORLDS"),
            "{page}"
        );
        assert!(
            page.contains("const official = worlds.filter((w) => w.fetched);")
                && page.contains("const mine = worlds.filter((w) => w.home && !w.fetched);")
                && page.contains("const elsewhere = worlds.filter((w) => !w.home && !w.fetched);"),
            "{page}"
        );
        assert!(
            page.contains(
                r#"const officialRows = copyRows + official.map((w) => lyceumRow(w, on, busy)).join("") + fetchRows;"#
            ),
            "{page}"
        );
        assert!(
            page.contains(r#"<div class="sub about">${esc(o.about)}</div>"#),
            "{page}"
        );
        // What a world is said to be is read whole, however long it is.
        assert!(
            include_str!("../ui/style.css").contains(".row .sub.about { white-space: normal; }")
        );
        let row = page_function("lyceumRow");
        assert!(row.contains(r#"${esc(w.fetched ?? ("#), "{row}");
        assert!(!row.contains("Fetched:"), "{row}");
        assert!(
            row.contains(r#"title="Update to the latest official world version.">Update</button>"#),
            "{row}"
        );
        // The release the line shows is the fetch record's.
        let f = crate::world_repos::Fetched {
            release: Some("v0.1.0".into()),
            ..crate::world_repos::Fetched::default()
        };
        assert_eq!(f.version(), "v0.1.0");
    }

    /// Dereth is made one's own, not fetched: its button opens the new world's form on it. A world of
    /// months is neither exported nor published, and says which release it was made from.
    #[test]
    fn dereth_is_copied_under_a_name_of_ones_own_and_opened_deleted_or_left_alone() {
        let page = page_function("makePage");
        assert!(
            page.contains(r#"data-act="ly-copy""#) && page.contains(">Make Your Own</button>"),
            "{page}"
        );
        assert!(
            page.contains("(c?.offered ?? []).filter((o) => !o.copied && "),
            "{page}"
        );
        assert!(
            page.contains(r#"data-act="dereth-get""#)
                && page.contains("editButtons({ path: here.world, content: true }, on && free)"),
            "{page}"
        );
        // It folds out as the worlds beside it do, once it is here; a world that has nothing to fold
        // out leaves the room for the mark, so that the names stand under each other.
        assert!(
            page.contains(r#"data-ly-row="${esc(here.world)}""#)
                && page.contains(r#"data-act="dereth-host""#)
                && page
                    .contains(r#"<div class="row ly-row static"><span class="fold-mark"></span>"#),
            "{page}"
        );
        let row = page_function("lyceumRow");
        let months = row.find("if (w.months) {").expect("its own detail");
        let end = months + row[months..].find("\n  }\n").expect("its end");
        let own = &row[months..end];
        assert!(own.contains("MADE FROM") && own.contains("lyceumDeleteRow("));
        assert!(
            !own.contains("data-ly-export") && !own.contains("data-ly-publish"),
            "{own}"
        );
        // Deleting it names the worlds that start from it, and tells the launcher which it named.
        assert_page_function(
            "startsText",
            &[
                "from it and can't be opened without it.",
                "if (!starts.length) return \"\"",
            ],
        );
        assert_page_function("lyceumDeleteRow", &["${esc(startsText(w.starts))}"]);
        assert!(include_str!("../ui/app.js")
            .contains(r#"act("delete_lyceum_world", { world: d.lyDelete, told })"#));
        // It is hosted, a month at a time, from the form for a new world, and nothing publishes it.
        assert!(
            own.contains(r#"data-act="ly-host" data-path="${esc(w.path)}""#),
            "{own}"
        );
        // So is one that begins at a month of another world.
        assert!(!row[..months].contains("if (w.begins)"), "{row}");
        assert_page_function("builderWorlds", &[".filter((w) => !w.months)"]);
        assert_page_function(
            "readMonths",
            &[
                r#"api("world_months", { world })"#,
                "ui.months.world === world",
            ],
        );
        // The form starts at the month that is open in Lyceum.
        assert_page_function(
            "startPick",
            &["eraWith(ui.months.open) ? ui.months.open : written[written.length - 1]?.months[0]"],
        );
        assert_page_function("pickMonth", &["world: pick.world ?? null"]);
        assert!(include_str!("../ui/app.js").contains(
            r#"api("create_month_host", { settings, month: pick.month, world: world?.path ?? null })"#
        ));
        assert!(end < row.find("data-ly-export=").expect("another world's"));
    }

    /// A world's row offers its content, its land and dungeons, or both, by those names, and nothing a
    /// person reads calls either editor old or new.
    #[test]
    fn a_worlds_row_says_what_of_it_is_edited() {
        assert_page_function(
            "editButtons",
            &[
                r#"w.content ? button("content", "Edit Content""#,
                r#"w.land ? button("land", "Edit Land &amp; Dungeons""#,
                r#"data-edit="${edit}""#,
            ],
        );
        assert_page_function("lyceumRow", &["editButtons(w, on && !busy && !updating"]);
        let app = include_str!("../ui/app.js");
        assert!(app.contains("await openLyceum(d.lyceumWorld, d.edit ?? null)"));
        for name in ["old Lyceum", "new Lyceum", "Old Lyceum", "New Lyceum"] {
            for text in [app, include_str!("../ui/demo.js")] {
                assert!(!text.contains(&format!("the {name}")), "{name}");
            }
        }
    }

    /// A world whose land isn't on this computer says so in its row, with the way to build it and to a
    /// folder that has it; no folder is asked for before.
    #[test]
    fn a_world_without_its_land_says_where_that_is_built() {
        assert_page_function("lyceumRow", &["${landAsk(w)}"]);
        assert_page_function(
            "landAsk",
            &[
                "if (ui.lyNoLand !== w.path) return \"\"",
                "New Dereth's land isn't built on this computer yet.",
                r#"data-act="ly-land-build""#,
                r#"data-act="ly-land-choose" data-path="${esc(w.path)}""#,
            ],
        );
        assert_page_function("openLyceum", &["choose = false", r#"act("open_lyceum", {"#]);
        assert_page_function("noLand", &["ui.lyNoLand = opened.world"]);
        let app = include_str!("../ui/app.js");
        assert!(app.contains("noLand(opened);"));
        let said = serde_json::to_value(crate::components::Opened::NoLand {
            world: "w/world.toml".into(),
        });
        let told = serde_json::json!({ "kind": "no_land", "world": "w/world.toml" });
        assert_eq!(said.unwrap(), told);
    }

    /// A new world starts from a month of Dereth, New Dereth while that is offered, nothing, or the
    /// sample; a month is chosen by name, once Dereth is here, which the form offers to download.
    #[test]
    fn a_new_lyceum_world_says_what_it_starts_from() {
        let app = include_str!("../ui/app.js");
        assert!(app.contains(r#"["month", "A Month of Dereth","#));
        assert!(app.contains(r#"...(ui.snap.new_dereth ? [["newdereth", "New Dereth","#));
        assert!(app.contains(r#"["empty", "Empty World","#));
        assert_page_function(
            "startRows",
            &[
                r#"role="group" aria-label="Start from""#,
                "ui.snap.dereth_here ? monthList(d) : derethNeeded()",
            ],
        );
        assert_page_function("monthList", &["<optgroup", "Choose a month"]);
        assert_page_function("derethNeeded", &[r#"data-act="dereth-get""#]);
        assert_page_function(
            "makePage",
            &[
                r#"(d.start !== "month" || d.month) && (d.start !== "sample" || ui.snap.dereth_here)"#,
            ],
        );
        // Lyceum's sample is copied from its own files, and reads Dereth's.
        assert!(app.contains(r#"["sample", "Sample World","#));
        assert!(app.contains(r#"sample: draft.start === "sample""#));
        assert!(app.contains(r#"month: draft.start === "month" ? draft.month : null"#));
    }

    /// Update on an official world the player changed asks in the page whether to lose those
    /// changes; only Yes updates over them, and No leaves the world as it is.
    #[test]
    fn updating_a_changed_official_world_asks_first_and_only_yes_overwrites() {
        let ask = page_function("lyceumUpdateAsk");
        assert!(
            ask.contains("You have made changes to the world and updating will destroy those changes. Update?"),
            "{ask}"
        );
        assert!(
            ask.contains(r#"data-ly-update="${esc(w.path)}" data-overwrite="1">Yes</button>"#)
                && ask.contains(r#"data-act="ly-update-cancel">No</button>"#),
            "{ask}"
        );
        assert!(
            page_function("lyceumRow").contains("${lyceumUpdateAsk(w)}"),
            "drawn in the row"
        );
        let update = page_function("updateLyceumWorld");
        let called = update
            .find(r#"act("update_world_repository", { world, overwrite })"#)
            .expect("the call");
        let asked = update
            .find(r#"if (r?.kind === "changed") { ui.lyUpdateAsk = world;"#)
            .expect("the question");
        assert!(called < asked, "{update}");
        let app = include_str!("../ui/app.js");
        assert!(app.contains(
            r#"if (d.lyUpdate) { await updateLyceumWorld(d.lyUpdate, d.overwrite === "1"); return; }"#
        ));
        assert!(app.contains(r#"case "ly-update-cancel": ui.lyUpdateAsk = null; render(); break;"#));
        // The backend answers by the names the page reads.
        assert_eq!(
            serde_json::to_value(crate::components::WorldUpdate::Changed).unwrap(),
            serde_json::json!({ "kind": "changed" })
        );
        assert_eq!(
            serde_json::to_value(crate::components::WorldUpdate::Done { said: "x".into() })
                .unwrap(),
            serde_json::json!({ "kind": "done", "said": "x" })
        );
    }

    fn page_function(name: &str) -> &'static str {
        let page = include_str!("../ui/app.js");
        let at = page
            .find(&format!("\nfunction {name}("))
            .or_else(|| page.find(&format!("\nasync function {name}(")))
            .unwrap_or_else(|| panic!("the page has {name}"));
        let rest = &page[at + 1..];
        let end = ["\nfunction ", "\nasync function "]
            .iter()
            .filter_map(|f| rest[1..].find(f))
            .min()
            .map_or(rest.len(), |e| e + 1);
        &rest[..end]
    }

    /// A world's log stays at its newest line as lines come, and stays put while the person reads
    /// further up or selects in it: the page notes each log's place before it draws anew, and puts
    /// it back after, and does not draw anew under a selection. (The same is driven in a browser
    /// against the demo page; this keeps the page wired that way.)
    #[test]
    fn the_log_follows_its_newest_line_unless_the_person_is_reading_or_selecting_in_it() {
        let render = page_function("render");
        let noted = render.find("logPlaces()").expect("noted before drawing");
        let drawn = render.find("main.innerHTML =").expect("drawn");
        let kept = render
            .find("keepLogPlaces(")
            .expect("put back after drawing");
        assert!(noted < drawn && drawn < kept, "{render}");
        let held = render
            .find("selectingInLog()")
            .expect("held under a selection");
        assert!(held < drawn, "{render}");
        let keep = page_function("keepLogPlaces");
        assert!(
            keep.contains("p.atEnd") && keep.contains("el.scrollTop = el.scrollHeight"),
            "a log at its end stays at its end: {keep}"
        );
        assert!(
            keep.contains("p.anchor.text"),
            "a log scrolled up keeps its line: {keep}"
        );
        let console = page_function("consoleBlock");
        assert!(console.contains(r#"class="log" data-log="#), "{console}");
    }

    /// The Plugins section is always there in Dereth's realm, with no switch to start the launcher
    /// with: the rail lists it (folding it away only in Auberean's realm, which has no plugins), the
    /// shoulder buttons step to it, and its screen draws.
    #[test]
    fn the_plugins_section_is_always_there() {
        let app = include_str!("../ui/app.js");
        assert!(page_function("rail").contains(r#"    item("plugins", "PLUGINS", "dereth"),"#));
        assert!(!app.contains("ui.snap?.plugins") && !app.contains("ui.snap.plugins ?"));
        assert!(page_function("padSection").contains("const sections = padSections();"));
        assert!(app.contains(
            r#"const padSections = () => PAD_SECTIONS.filter((s) => s !== "plugins" || ui.realm === "dereth");"#
        ));
        assert!(page_function("render").contains(" plugins, \"first-run\": firstRun"));
        assert!(!include_str!("main.rs").contains(&["\"--", "plugins\""].concat()));
    }

    /// Under the Retail row, a checkbox for each client fix, one a line, labelled as the host lists
    /// it and switched through `set_retail_fix`; a client that isn't 6096 shows why it starts
    /// plain. The demo page lists the same fixes, at the same defaults.
    #[test]
    fn the_retail_row_has_a_checkbox_for_each_client_fix() {
        assert!(page_function("library").contains("(r && !ac2Realm ? retailFixes() : \"\")"));
        let fixes = page_function("retailFixes");
        assert!(fixes.contains(r#"<input type="checkbox" data-retail-fix="${esc(x.name)}" ${x.on ? "checked" : ""}>${esc(x.label)}"#));
        // One checkbox a line, a gap between them, so no label runs into the next box.
        assert!(fixes.contains(r#"<div class="fix-list">${ticks}</div>"#));
        assert!(include_str!("../ui/style.css").contains(
            ".fix-list { display: flex; flex-direction: column; align-items: flex-start; gap: 6px;"
        ));
        assert!(fixes
            .contains("Starts without Dereth's plugins and fixes: not acclient 00.00.11.6096."));
        let page = include_str!("../ui/app.js");
        assert!(page.contains(r#"if (t.dataset?.retailFix) { await act("set_retail_fix", { name: t.dataset.retailFix, on: t.checked }); return; }"#));
        let demo = include_str!("../ui/demo.js");
        for f in dereth_retail_start::fixes::FIXES {
            assert!(
                demo.contains(&format!(
                    r#"{{ name: "{}", label: "{}", on: {} }},"#,
                    f.name, f.label, f.on
                )),
                "{}",
                f.name
            );
        }
    }

    /// The Retail row's Remove of a client the launcher downloaded asks first, saying what deleting
    /// it frees, and only its Delete sends the confirmation; a chosen client's Remove forgets it
    /// at once.
    #[test]
    fn removing_the_downloaded_retail_client_is_confirmed_with_what_it_frees() {
        let library = page_function("library");
        assert!(library.contains("if (r.downloaded && ui.retailDelete !== null) {"));
        assert!(library
            .contains("Delete the downloaded retail client? It frees ${gb(ui.retailDelete)}."));
        assert!(library.contains(r#"<button class="btn mini-btn" data-act="retail-delete">Delete</button><button class="btn mini-btn" data-act="retail-delete-cancel">Cancel</button>"#));
        let page = include_str!("../ui/app.js");
        assert!(page.contains(r#"if (r?.downloaded) { ui.retailDelete = (await act("retail_frees", { game: realmGame() })) ?? 0; render(); break; }"#));
        assert!(page.contains(r#"case "retail-delete": ui.retailDelete = null; await act("forget_retail", { game: realmGame(), delete: true }); break;"#));
        assert_eq!(
            page.matches("delete: true").count(),
            1,
            "only the confirmation deletes"
        );
    }

    /// With no retail client chosen, Asheron's Call's Retail row downloads the end-of-retail client
    /// beside Choose Folder; its explainer says what it needs, and under the row its download goes
    /// as a set's does: going with Cancel, failed with Try Again, done with OK. The backend and the
    /// demo page offer the same install.
    #[test]
    fn the_retail_row_downloads_the_end_of_retail_client_while_none_is_chosen() {
        let library = page_function("library");
        assert!(library.contains("const offer = !ac2Realm && downloads().retail;"));
        assert!(library.contains(r#"<button class="btn" data-get-ask="${esc(offer.id)}""#));
        assert!(library.contains("getBelow([offer], r ? null"));
        assert!(library.contains("Dereth Network will try to fetch the end-of-retail client, ${offer.label}, from a community archive and verify it. It needs ${gb(offer.peak)} free while it unpacks; the client takes ${gb(offer.size)}."));
        assert!(library.contains(r#"`<div class="list">${retail}</div>${retailBelow}`"#));
        let below = page_function("getBelow");
        for state in [
            "data-get-cancel>Cancel</button>",
            ">Try Again</button>",
            "data-get-clear>OK</button>",
            "} else if (asked && explain) {",
        ] {
            assert!(below.contains(state), "{state}");
        }
        let offer = dereth_launch::downloads::retail_offer(&dereth_datfetch::Catalogue::built_in())
            .unwrap();
        assert_eq!(offer.id, dereth_launch::install::DOWNLOADED_RETAIL);
        let demo = include_str!("../ui/demo.js");
        assert!(demo.contains(&format!(
            r#"const RETAIL_OFFER = {{ id: "{}", label: "{}", download: {}, size: {}, peak: {} }};"#,
            offer.id, offer.label, offer.download, offer.size, offer.peak
        )));
        assert!(
            demo.contains("downloads: { offers: OFFERS.map(")
                && demo.contains("retail: RETAIL_OFFER,")
        );
    }

    /// The Plugins page is not marked experimental, and says what plugins are above its Installed
    /// section, in these words.
    #[test]
    fn the_plugins_page_says_what_plugins_are_above_installed() {
        let page = page_function("plugins");
        assert!(!page.to_lowercase().contains("experimental"), "{page}");
        let about = page
            .find("Plugins are like Decal for Dereth. You can build your own on our robust luau API, add others (from GitHub or elsewhere), or install any of the officially published Dereth Network plugins. Plugins are compatible with both <b>Dereth</b> and <b>Retail</b> clients.")
            .expect("what plugins are");
        let installed = page
            .find(r#"pluginSection("installed""#)
            .expect("Installed");
        assert!(about < installed);
    }

    /// The Plugins page installs only from sources: a listed plugin is installed by its source and
    /// its id, with no box for a zip's address or its hash; a source other than Dereth's is added
    /// only once the player confirms it, on a line under its address rather than a panel above.
    #[test]
    fn the_plugins_page_installs_from_sources_and_confirms_another_source() {
        let row = page_function("availableRow");
        assert!(
            row.contains(r#"data-plugin-install="${esc(a.source)}" data-plugin-id="${esc(a.id)}""#),
            "{row}"
        );
        let page = page_function("plugins");
        assert!(
            !page.contains("SHA-256") && !page.contains("plugin.zip"),
            "{page}"
        );
        assert!(
            page.contains("Dereth does not review plugins from other sources.")
                && page.contains(r#"data-act="plugin-source-confirm""#)
                && !page.contains("panel pending"),
            "{page}"
        );
        let add = page_function("addPluginSource");
        assert!(
            add.contains("!confirmed && url !== ui.snap.plugins.first_party"),
            "{add}"
        );
        let asked = add
            .find("ui.plugin.confirm = true")
            .expect("the confirmation");
        let added = add
            .find(r#"pluginFetch("add_plugin_source", { url })"#)
            .expect("the call");
        assert!(asked < added, "{add}");
    }

    /// The Plugins page's update setting is the shared one, by the names the shared code reads,
    /// with its caption; no plugin has a choice of its own, and the page's top is left free.
    #[test]
    fn the_plugins_page_offers_the_shared_update_setting_and_no_choice_per_plugin() {
        use dereth_launch::plugins::AutoUpdate;
        let app = include_str!("../ui/app.js");
        let choices = r#"const PLUGIN_UPDATES = [["none", "None"], ["all", "All"], ["first_party", "Only Dereth"]];"#;
        assert!(app.contains(choices));
        for (name, setting) in [
            ("none", AutoUpdate::None),
            ("all", AutoUpdate::All),
            ("first_party", AutoUpdate::FirstParty),
        ] {
            assert_eq!(AutoUpdate::parse(name), Some(setting));
        }
        let page = page_function("plugins");
        assert!(page.contains(r#"<div class="name">Automatically update plugins</div>"#));
        assert!(page.contains(
            "Plugin updates that ask for additional permissions will never automatically install."
        ));
        assert!(!app.contains("set_plugin_auto_update") && !app.contains("data-plugin-auto"));
        assert!(!page.contains("Plugins run in the Dereth client only"));
        assert!(include_str!("../ui/demo.js").contains(r#"auto_update: "first_party","#));
    }

    /// The Plugins page's four sections fold by their headings, Installed open at first and the
    /// rest folded, and a plugin's row opens in place, one at a time, as the Worlds list's do.
    #[test]
    fn the_plugins_pages_sections_fold_and_one_plugin_row_opens_at_a_time() {
        let app = include_str!("../ui/app.js");
        assert!(app
            .contains("folded: { installed: false, available: true, sources: true, build: true }"));
        assert!(app.contains(
            "if (d.pluginRow) { ui.plugin.open = ui.plugin.open === d.pluginRow ? null : d.pluginRow;"
        ));
        assert!(app.contains(
            "if (d.pluginFold) { ui.plugin.folded[d.pluginFold] = !ui.plugin.folded[d.pluginFold];"
        ));
        assert!(page_function("pluginSection").contains(r#"(open ? body : "")"#));
        assert!(page_function("pluginRow").contains("const open = ui.plugin.open === key;"));
        let page = page_function("plugins");
        for key in ["installed", "available", "sources", "build"] {
            assert!(page.contains(&format!("pluginSection(\"{key}\"")), "{key}");
        }
    }

    /// The rail: Play, Worlds, Accounts and Plugins; then the realm's server and world builder
    /// (Empyrean and Lyceum in Dereth's); then the Library, each group apart. The shoulder buttons
    /// step through the sections in the same order.
    #[test]
    fn the_rail_has_plugins_under_accounts_and_above_empyrean() {
        let rail = page_function("rail");
        let listed = &rail[rail.find("return [").expect("the rail's list")..];
        let mut items: Vec<(usize, &str)> = ["item(\"", "tool(\""]
            .iter()
            .flat_map(|opener| listed.match_indices(opener))
            .map(|(at, opener)| {
                let id = &listed[at + opener.len()..];
                (at, &id[..id.find('"').unwrap_or(0)])
            })
            .collect();
        items.sort();
        let items: Vec<&str> = items.into_iter().map(|(_, id)| id).collect();
        let order = [
            "home", "worlds", "accounts", "plugins", "server", "make", "library",
        ];
        assert_eq!(items, order);
        let at = |s: &str| listed.find(s).unwrap_or_else(|| panic!("{s}"));
        let divider = at("divider,");
        assert!(
            at(r#"item("plugins", "PLUGINS""#) < divider
                && divider < at(r#"tool("server", "empyrean")"#),
            "{listed}"
        );
        let pad = order.map(|s| format!("\"{s}\"")).join(", ");
        assert!(
            include_str!("../ui/app.js").contains(&format!("const PAD_SECTIONS = [{pad}];")),
            "the shoulder buttons step in the rail's order"
        );
    }

    /// The desktop's snapshot names nothing as not offered, and the page offers whatever the
    /// snapshot does not name: hosting, building, the retail client, downloads and both realms
    /// stay, and the page's host is what a page that loads this one brings, which the app's does not.
    #[test]
    fn the_desktop_offers_everything_the_page_would_hide() {
        let page = include_str!("../ui/app.js");
        assert!(page.contains(r#"const offered = (what) => ui.snap?.offers?.[what] !== false;"#));
        assert!(page.contains(
            r#"const realmsOffered = (snap) => Object.keys(REALMS).filter((r) => snap.offers?.realms?.includes(r) ?? true);"#
        ));
        let backend = include_str!("backend.rs");
        let snapshot = &backend[backend.find("pub struct Snapshot").expect("the snapshot")..];
        let snapshot = &snapshot[..snapshot.find("\n}").expect("its end")];
        assert!(!snapshot.contains("pub offers"), "{snapshot}");
        let shell = include_str!("../ui/index.html");
        assert!(!shell.contains("launcherHost"), "{shell}");
        for command in ["pick_folder", "start_host", "get_component", "open_lyceum"] {
            assert!(
                include_str!("main.rs").contains(command),
                "the app still answers {command}"
            );
        }
    }

    /// The Plugins page ends with Make Your Own: a name and an optional GitHub repository, and
    /// Create, which the launcher answers by checking them, asking for an empty folder or a plugin
    /// repository and writing the template there; the line under it says what was made, in the
    /// author's tool's words, and Open folder shows it.
    #[test]
    fn the_plugins_page_ends_with_make_your_own() {
        let page = page_function("plugins");
        let sources = page.find(r#"${pluginSection("sources""#).expect("Sources");
        let build = page
            .find(r#"${pluginSection("build", "MAKE YOUR OWN", "", build)}"#)
            .expect("Make Your Own");
        assert!(!include_str!("../ui/app.js").contains("BUILD PLUGINS"));
        assert!(sources < build, "{page}");
        for control in [
            r#"id="plugin-make-name""#,
            r#"id="plugin-make-github""#,
            r#"data-act="plugin-create" ${busy || !m.name.trim() ? "disabled" : ""}>Create</button>"#,
            r#"<span title="${esc(m.made.folder)}">${esc(m.made.said)}</span>"#,
            r#"data-act="plugin-open-made">Open folder</button>"#,
        ] {
            assert!(page.contains(control), "{control}");
        }
        let make = page_function("createPlugin");
        assert!(
            make.contains(r#"api("create_plugin", { name, github: m.github.trim() || null })"#),
            "{make}"
        );
        assert!(include_str!("../ui/app.js").contains(
            r#"case "plugin-open-made": await act("open_plugin_folder", { folder: ui.plugin.make.made.folder });"#
        ));
    }

    /// An open plugin row's labelled lines (what it uses, what it also asks for, what changed) put
    /// the value right after its label, at the facts' gap, wrapping under itself, rather than in a
    /// column of its own far to the right.
    #[test]
    fn an_open_plugin_rows_lines_put_each_value_right_after_its_label() {
        let style = include_str!("../ui/style.css");
        assert!(style.contains(
            ".plugin-detail .said { display: grid; grid-template-columns: max-content minmax(0, 1fr); column-gap: 7px;"
        ));
        assert!(
            style.contains(".strip span { display: inline-flex; align-items: center; gap: 7px; }")
        );
        assert!(page_function("pluginDetail").contains(r#"<div class="said"><b>USES</b>${esc("#));
    }

    /// The Plugins page reads every source again with one button, Refresh, which says what is new
    /// (or that nothing is); there is no other check for updates.
    #[test]
    fn the_plugins_page_refreshes_every_source_with_one_button() {
        let page = page_function("plugins");
        assert!(
            page.contains(
                r#"data-act="plugins-refresh" ${busy ? "disabled" : ""}>Refresh</button>"#
            ),
            "{page}"
        );
        let app = include_str!("../ui/app.js");
        assert!(app.contains(
            r#"case "plugins-refresh": await pluginFetch("refresh_plugins", {}); break;"#
        ));
        assert!(
            page_function("pluginFetch").contains(r#"cmd === "refresh_plugins" ? "Nothing new.""#)
        );
        assert!(!page.contains("Check for updates"));
    }

    /// Installed lists the plugins in folders on this computer, marked Local, and both rows of an
    /// id loaded from this computer say so. A Local row has no buttons of its own: open, its
    /// LOCATION line ends with Open and Remove, at the line's right. Add Plugin Folder, one button
    /// at the start of its line under the list, opens the system's picker and adds the folder
    /// chosen at once, with no question first and no box repeating the folder. With nothing
    /// installed, or nothing available, the line that says so sits at the rows' indent. A folder
    /// whose copy of the author's tool could not be brought up to date says so on its row.
    #[test]
    fn the_plugins_page_lists_folders_on_this_computer_and_adds_one_in_one_step() {
        let local = page_function("localPluginRow");
        for said in [
            r#"source_name: "Local""#,
            r#"<b>LOCATION</b><span class="path">${esc(x.folder)}</span>"#,
            r#"<span class="btns"><button class="btn" data-plugin-open="${esc(x.folder)}">Open</button><button class="btn" data-plugin-folder-remove="${esc(x.listed)}">Remove</button></span></div>"#,
            r#"const detail = (x.problem ? "" : pluginDetail(p) + importLines(x, ui.plugin.busy, x.folder)) + location;"#,
            r#"return pluginRow(`l:${x.folder}`, p, "", line + tool, detail);"#,
            r#"const tool = x.tool_problem ? `<div class="sub warn">${esc(x.tool_problem)}</div>` : "";"#,
            "x.in_place_of_installed ? `<div class=\"sub\">Loaded in place of the installed one.</div>`",
        ] {
            assert!(local.contains(said), "{said}");
        }
        assert!(
            !local.contains("FOLDER") && !local.contains("Open folder"),
            "{local}"
        );
        assert!(page_function("pluginRow")
            .contains(r#"${buttons ? `<div class="btns">${buttons}</div>` : ""}</div>`;"#));
        let style = include_str!("../ui/style.css");
        assert!(style.contains(
            ".plugin-location .btns { flex: none; flex-wrap: nowrap; margin-left: auto;"
        ));
        assert!(style.contains(".plugins-page .list > p.empty { margin: 6px 15px; }"));
        assert!(page_function("installedRow").contains("The local one is loaded in its place."));

        let page = page_function("plugins");
        assert!(page.contains("v.local.map(localPluginRow)"), "{page}");
        assert!(page.contains(
            r#"`<p class="muted empty">No plugins installed. Install one from the list below.</p>`"#
        ));
        // Available's lines for an empty list sit at the same indent.
        assert!(page.contains(
            r#"`<p class="muted empty">${q ? "No plugin matches." : listed ? "Every plugin the sources list is installed." : "No plugins listed yet. Refresh to read the sources."}</p>`"#
        ));
        assert!(
            page.contains(
                r#"const addFolder = `<div class="plugin-line add"><button class="btn" data-act="plugin-folder-add" ${busy ? "disabled" : ""}>Add Plugin Folder</button>${host.pluginAddButtons?.(v, busy) ?? ""}</div>`;"#
            ),
            "{page}"
        );
        let installed = page
            .find(r#"${pluginSection("installed""#)
            .expect("Installed");
        assert!(
            page[installed..].starts_with(
                r#"${pluginSection("installed", "INSTALLED", v.installed.length + v.local.length, `<div class="list">${installed}</div>${addFolder}${setting}`)}"#
            ),
            "the button sits under Installed's list"
        );
        let app = include_str!("../ui/app.js");
        for gone in [
            "plugin-folder-confirm",
            "plugin-folder-cancel",
            "plugin-folder-pick",
            r#"id="plugin-folder""#,
            "Plugins in this folder run with",
            "ui.plugin.folder",
            "pickPluginFolder",
        ] {
            assert!(!app.contains(gone), "{gone}");
        }
        let add = page_function("addPluginFolder");
        let picked = add
            .find(r#"folder = await api("pick_plugin_folder");"#)
            .expect("the picker");
        let added = add
            .find(r#"if (folder) await pluginFetch("add_plugin_folder", { folder });"#)
            .expect("added at once");
        assert!(picked < added, "{add}");
        assert!(app.contains(r#"case "plugin-folder-add": await addPluginFolder(); break;"#));
        assert!(app.contains(
            r#"if (d.pluginFolderRemove) { await act("remove_plugin_folder", { folder: d.pluginFolderRemove }); return; }"#
        ));
    }

    /// The emblems are on the servers' and the world builders' headings, Empyrean's and Lyceum's in
    /// Dereth's realm and Yalain's and Athenaeum's in Auberean's (the realm's tool by the same
    /// name), and on no button.
    #[test]
    fn each_emblem_is_on_its_pages_heading_and_on_no_button() {
        let page = include_str!("../ui/app.js");
        assert!(
            !page.contains("rail-icon"),
            "no emblem on the rail's buttons"
        );
        assert!(!page_function("rail").contains("<img"));
        let used: Vec<&str> = page
            .match_indices("brand(\"")
            .map(|(at, opener)| {
                let name = &page[at + opener.len()..];
                &name[..name.find('"').unwrap_or(0)]
            })
            .collect();
        // The server list is both realms' (its heading names the realm's server); the world
        // builders' pages are each realm's own.
        assert_eq!(
            used,
            ["empyrean", "lyceum", "lyceum"],
            "used once each in each realm"
        );
        assert!(page_function("serverList")
            .contains(r#"brand("empyrean")}<h1>${name.toUpperCase()}: HOST A WORLD SERVER"#));
        assert!(page_function("makePage").contains(r#"brand("lyceum")}<h1>LYCEUM: BUILD A WORLD"#));
        assert!(page_function("athenaeumPage")
            .contains(r#"brand("lyceum")}<h1>ATHENAEUM: BUILD A WORLD"#));
    }

    /// What's new shows its links as links that open in the system's browser, and it and the log
    /// use the page's own scroll bar.
    #[test]
    fn whats_new_links_open_in_the_browser_and_it_and_the_log_use_the_pages_scroll_bar() {
        let line = page_function("programLine");
        assert!(line.contains("linkify(notes)"), "{line}");
        let linkify = page_function("linkify");
        assert!(
            linkify.contains("data-url="),
            "opened through open_url: {linkify}"
        );
        let style = include_str!("../ui/style.css");
        for scrolled in [
            "details.notes pre::-webkit-scrollbar-thumb",
            ".log::-webkit-scrollbar-thumb",
        ] {
            assert!(style.contains(scrolled), "{scrolled}");
        }
    }

    /// A join link opens Worlds with Add world filled in, for the person to add; the macOS bundle
    /// carries the scheme.
    #[test]
    fn a_join_link_fills_add_world_and_the_bundle_carries_the_scheme() {
        let take = page_function("takeJoin");
        assert!(
            take.contains(r#"api("take_join")"#) && take.contains("ui.addServer = {"),
            "{take}"
        );
        assert!(
            !take.contains("add_custom_world"),
            "the person adds it: {take}"
        );
        let config: serde_json::Value =
            serde_json::from_str(include_str!("../tauri.conf.json")).expect("the configuration");
        assert_eq!(
            config["plugins"]["deep-link"]["desktop"]["schemes"],
            serde_json::json!(["dereth"])
        );
    }
}
