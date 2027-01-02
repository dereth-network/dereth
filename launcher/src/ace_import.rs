//! Import from ACE: an ACE server's accounts, characters and world read into a new world of its
//! own. The world's own `empyrean-import ace` reads them, out of the databases ACE's `Config.js`
//! names or out of dumps of them, and nothing of ACE's is written.
//!
//! It goes in two parts. The check ([`check_ace`]) reads everything and says what would move and
//! what wouldn't ([`Report`]), with nothing made. Making it ([`import_ace`]) makes a hosted world,
//! has the command write the server into [`FOLDER`] of it, and puts that in its place: one that is
//! stopped or fails leaves no world. Importing again makes another world.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use dereth_launch::world::Game;
use serde::{Deserialize, Serialize};
use tauri::State;
use tauri_plugin_dialog::DialogExt;

use crate::host_config::{self, Settings};
use crate::host_months::{Step, Stop, STOPPED, TOO_OLD};
use crate::host_world::{self, Import};
use crate::{backend, components, hosts};

/// The folder in a hosted world's that an import is written into until it is all there.
pub(crate) const FOLDER: &str = "ace-import";

/// ACE's settings file, which names its databases.
const CONFIG: &str = "Config.js";

/// Where an ACE server is read from.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(tag = "by", rename_all = "lowercase")]
pub enum From {
    /// The folder it runs from, whose `Config.js` names its databases.
    Folder { folder: PathBuf },
    /// Dumps of its three databases, and its `Config.js` for its settings, when there is one.
    Files {
        accounts: PathBuf,
        characters: PathBuf,
        world: PathBuf,
        #[serde(default)]
        settings: Option<PathBuf>,
    },
}

impl From {
    /// How the command is told.
    ///
    /// # Errors
    /// A file that isn't there, for a person.
    fn arguments(&self) -> Result<Vec<OsString>, String> {
        let mut args: Vec<OsString> = vec!["ace".into()];
        let mut option = |name: &str, file: &Path| {
            if !file.is_file() {
                return Err(format!("There is no file at {}.", file.display()));
            }
            args.extend([name.into(), file.into()]);
            Ok(())
        };
        match self {
            Self::Folder { folder } => option("--config", &config_in(folder)?)?,
            Self::Files {
                accounts,
                characters,
                world,
                settings,
            } => {
                option("--auth", accounts)?;
                option("--shard", characters)?;
                option("--world", world)?;
                if let Some(settings) = settings {
                    option("--config", settings)?;
                }
            }
        }
        Ok(args)
    }
}

/// The `Config.js` of the ACE server in `folder`: there, or in the one folder in it that has one.
fn config_in(folder: &Path) -> Result<PathBuf, String> {
    let here = folder.join(CONFIG);
    if here.is_file() {
        return Ok(here);
    }
    let inside = std::fs::read_dir(folder).into_iter().flatten().flatten();
    let mut found: Vec<PathBuf> = inside
        .map(|e| e.path().join(CONFIG))
        .filter(|f| f.is_file())
        .collect();
    match found.len() {
        0 => Err(format!(
            "There is no {CONFIG} in {}. Choose the folder your ACE server runs from.",
            folder.display()
        )),
        1 => Ok(found.remove(0)),
        _ => Err(format!(
            "More than one folder in {} has a {CONFIG}. Choose the one your ACE server runs from.",
            folder.display()
        )),
    }
}

/// How many of each thing move.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Counts {
    pub accounts: u64,
    pub characters: u64,
    pub items: u64,
    pub houses: u64,
    pub allegiances: u64,
    pub deleted_characters: u64,
}

/// The ACE world the server plays.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct World {
    /// The release of ACE's world it began as (`ACE-World v0.9.296`).
    pub release: Option<String>,
    /// How many of that release's records the operator changed, or why that isn't known.
    pub changes: Option<u64>,
    pub changes_unknown: Option<String>,
}

/// A setting: what the operator has, and what it is when nobody says.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Setting {
    pub name: String,
    pub value: serde_json::Value,
    pub default: serde_json::Value,
}

/// A table ACE doesn't have.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Table {
    pub name: String,
    pub rows: u64,
}

/// What doesn't move.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct StaysBehind {
    /// The mods' names; `None` when they weren't looked for.
    pub mods: Option<Vec<String>>,
    /// The mods' folder, when `Config.js` names one that isn't on this computer.
    pub mods_sought: Option<String>,
    pub tables: Vec<Table>,
    pub other: Vec<String>,
}

/// Something a player would lose or find changed, which the operator says yes to first.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Need {
    /// `account-name`, `character-name`, `house`, `no-account`, `left-out` or `cut-short`.
    pub kind: String,
    /// What it is and what happens, each a sentence with no full stop.
    pub what: String,
    pub then: String,
    /// For a name that two have: the name, and the one it becomes.
    pub was: Option<String>,
    pub is: Option<String>,
    /// For a house: whose it is.
    pub who: Option<String>,
}

/// What the command says of an ACE server: the last line it prints.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Report {
    pub counts: Counts,
    #[serde(default)]
    pub world: World,
    /// The settings the operator changed.
    #[serde(default)]
    pub settings: Vec<Setting>,
    /// Those they didn't, which are something else in Empyrean.
    #[serde(default)]
    pub new_defaults: Vec<Setting>,
    #[serde(default)]
    pub stays_behind: StaysBehind,
    #[serde(default)]
    pub needs: Vec<Need>,
    #[serde(default)]
    pub warnings: Vec<String>,
    #[serde(default)]
    pub loose_ends: Vec<String>,
    /// The port and the name ACE's `Config.js` gives.
    #[serde(default)]
    pub port: Option<u32>,
    #[serde(default)]
    pub world_name: Option<String>,
    /// All of it in words, to keep.
    #[serde(default)]
    pub text: String,
}

/// Runs the command with arguments, each line it prints given on.
type Run<'a> = dyn Fn(&[OsString], &mut dyn FnMut(&str)) -> Result<(), String> + 'a;

/// What is said when the command answers nothing that can be read.
const NO_ANSWER: &str = "Empyrean didn't say what it found.";

/// What is said when making a world finds something the check didn't.
const CHANGED: &str = "Something changed on your ACE server since the check. Check it again.";

/// Runs the command, its steps told to `tell`: its answer, and how it ended.
fn ask(
    run: &Run<'_>,
    args: &[OsString],
    tell: &dyn Fn(Step),
) -> (Option<Report>, Result<(), String>) {
    let mut report = None;
    // Between them are lines for a person who runs it by hand.
    let ended = run(args, &mut |line| {
        if let Some(step) = Step::said(line) {
            tell(step);
        } else if line.starts_with('{') {
            report = serde_json::from_str(line).ok().or(report.take());
        }
    });
    let ended = ended.map_err(|why| match why.as_str() {
        TOO_OLD => "This Empyrean can't import from ACE yet: update Empyrean first.".into(),
        "" => NO_ANSWER.into(),
        // Its own name before what it says is for who runs it by hand.
        _ => why
            .strip_prefix("empyrean-import ace: ")
            .map_or_else(|| why.clone(), str::to_owned),
    });
    (report, ended)
}

/// Reads the ACE server at `from`, played with the data files in `dats`, and makes nothing.
///
/// # Errors
/// What couldn't be read, for a person.
fn check(run: &Run<'_>, from: &From, dats: &Path, tell: &dyn Fn(Step)) -> Result<Report, String> {
    let mut args = from.arguments()?;
    args.extend(["--dats".into(), dats.into()]);
    args.extend(["--check", "--json", "--progress"].map(Into::into));
    match ask(run, &args, tell) {
        (_, Err(why)) if why == STOPPED => Err(why),
        // One that needs a yes ends as a failure.
        (Some(report), ended) if ended.is_ok() || !report.needs.is_empty() => Ok(report),
        (_, Err(why)) => Err(why),
        (None, Ok(())) | (Some(_), Ok(())) => Err(NO_ANSWER.into()),
    }
}

/// Writes the ACE server at `from` into the new folder `out`, as `settings` has the new world;
/// `yes` when the operator agreed to what the check said they would lose.
///
/// # Errors
/// What went wrong, for a person. What `out` holds then is no server.
fn write(
    run: &Run<'_>,
    from: &From,
    settings: &Settings,
    yes: bool,
    out: &Path,
    tell: &dyn Fn(Step),
) -> Result<Report, String> {
    let mut args = from.arguments()?;
    let mut option = |name: &str, value: OsString| args.extend([name.into(), value]);
    option("--out", out.into());
    option("--name", settings.name.clone().into());
    option(
        "--listen",
        format!("{}:{}", settings.bind, settings.port).into(),
    );
    option("--dats", settings.dats.clone().into());
    args.extend(["--json", "--progress"].map(Into::into));
    if yes {
        args.push("--yes".into());
    }
    match ask(run, &args, tell) {
        (_, Err(why)) if why == STOPPED => Err(why),
        (Some(report), Err(_)) if !yes && !report.needs.is_empty() => Err(CHANGED.into()),
        (_, Err(why)) => Err(why),
        (Some(report), Ok(())) => Ok(report),
        (None, Ok(())) => Err(NO_ANSWER.into()),
    }
}

/// The configuration of a world imported from ACE, `text` as the command wrote it, hosted here:
/// the operator's own settings, with the name, the addresses and the data files `settings` has.
fn hosted_config(text: &str, settings: &Settings) -> Result<String, String> {
    let mut all = Settings::from_config(text)?;
    all.name.clone_from(&settings.name);
    all.dats.clone_from(&settings.dats);
    all.bind.clone_from(&settings.bind);
    all.port = settings.port;
    all.status_port = settings.status_port;
    all.status_host = settings.status_host;
    all.update_config(text)
}

/// Puts the server the command wrote into [`FOLDER`] of the hosted world in `dir` in its place.
/// `validated` keeps its configuration. The world is whole once that folder is gone, and not
/// before.
fn take_in(
    dir: &Path,
    settings: &Settings,
    release: Option<String>,
    validated: impl FnOnce(&str) -> Result<(), String>,
) -> Result<(), String> {
    let made = dir.join(FOLDER);
    let said = |path: &Path, e: std::io::Error| format!("{}: {e}", path.display());
    let config = made.join("empyrean.toml");
    let text = std::fs::read_to_string(&config).map_err(|e| said(&config, e))?;
    let text = hosted_config(&text, settings)?;
    for entry in std::fs::read_dir(&made).map_err(|e| said(&made, e))? {
        let from = entry.map_err(|e| said(&made, e))?.path();
        let Some(name) = from.file_name().filter(|n| *n != "empyrean.toml") else {
            continue;
        };
        let to = dir.join(name);
        if to.exists() {
            return Err(format!("{} is there already.", to.display()));
        }
        std::fs::rename(&from, &to).map_err(|e| said(&to, e))?;
    }
    validated(&text)?;
    let record = host_world::Record {
        from_ace: Some(release.unwrap_or_default()),
        ..Default::default()
    };
    host_world::save(dir, &record)?;
    std::fs::remove_dir_all(&made).map_err(|e| said(&made, e))
}

/// An import that left no world.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Failed {
    /// The world that was being made.
    pub id: String,
    /// Why, or `None` when it was canceled.
    pub why: Option<String>,
}

/// What the launcher keeps of imports while it runs.
#[derive(Default)]
pub struct Imports {
    /// How far the check is, and what stops it.
    checking: Option<(Step, Arc<Stop>)>,
    failed: Option<Failed>,
}

pub type Shared = Arc<Mutex<Imports>>;

fn lock(shared: &Shared) -> MutexGuard<'_, Imports> {
    shared.lock().unwrap_or_else(PoisonError::into_inner)
}

/// What the page shows of them.
#[derive(Serialize)]
pub struct View {
    pub checking: Option<Step>,
    /// The last import that left no world.
    pub failed: Option<Failed>,
}

pub fn view(shared: &Shared) -> View {
    let imports = lock(shared);
    View {
        checking: imports.checking.as_ref().map(|(step, _)| step.clone()),
        failed: imports.failed.clone(),
    }
}

/// The check's place: none other runs until it is dropped.
struct Checking(Shared, Arc<Stop>);

impl Checking {
    fn begin(shared: &Shared) -> Result<Self, String> {
        let mut imports = lock(shared);
        if imports.checking.is_some() {
            return Err("An ACE server is being checked already.".into());
        }
        let stop = Arc::new(Stop::default());
        imports.checking = Some((Step::named("starting"), stop.clone()));
        Ok(Self(shared.clone(), stop))
    }

    fn at(&self, step: Step) {
        if let Some((at, _)) = lock(&self.0).checking.as_mut() {
            *at = step;
        }
    }
}

impl Drop for Checking {
    fn drop(&mut self) {
        lock(&self.0).checking = None;
    }
}

/// Choose an ACE server's folder (`what` is `folder`), or a dump of its `accounts`, `characters` or
/// `world`, or its `settings`. `None` when the person cancels.
#[tauri::command]
pub async fn choose_ace(app: tauri::AppHandle, what: String) -> Result<Option<PathBuf>, String> {
    let dialog = app.dialog().file();
    let chosen = match what.as_str() {
        "folder" => dialog
            .set_title("Choose the folder your ACE server runs from")
            .blocking_pick_folder(),
        "settings" => dialog
            .set_title("Choose your ACE server's Config.js")
            .add_filter(CONFIG, &["js"])
            .blocking_pick_file(),
        _ => dialog
            .set_title("Choose a dump of the database")
            .blocking_pick_file(),
    };
    chosen
        .map(|f| f.into_path().map_err(|e| e.to_string()))
        .transpose()
}

/// Reads the ACE server at `from` and says what an import would bring. The page's view says how far
/// it is, and [`cancel_ace_check`] stops it.
#[tauri::command]
pub async fn check_ace(
    shared: State<'_, Shared>,
    components: State<'_, components::Shared>,
    from: From,
    dats: PathBuf,
) -> Result<Report, String> {
    let server = components::server(&components)?;
    let checking = Checking::begin(&shared)?;
    tauri::async_runtime::spawn_blocking(move || {
        let import = Import::beside(&server.program)?;
        let folder = std::env::temp_dir();
        let run = |args: &[OsString], line: &mut dyn FnMut(&str)| {
            checking.1.run(&import.program, args, &folder, line)
        };
        check(&run, &from, &dats, &|step| checking.at(step))
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Stops the check.
#[tauri::command]
pub fn cancel_ace_check(shared: State<'_, Shared>) {
    let stop = lock(&shared).checking.as_ref().map(|(_, s)| s.clone());
    if let Some(stop) = stop {
        stop.stop();
    }
}

/// Makes a world of the ACE server at `from`, called and reached as `settings` says; its id. It
/// gets ready by itself and its view says how far that is. When it fails or is canceled the world
/// goes, and [`View::failed`] says so.
#[tauri::command]
pub async fn import_ace(
    shared: State<'_, Shared>,
    hosts: State<'_, hosts::Shared>,
    components: State<'_, components::Shared>,
    backend: State<'_, backend::Shared>,
    from: From,
    mut settings: Settings,
    yes: bool,
) -> Result<String, String> {
    hosts::may_make_month(&hosts)?;
    settings.validate()?;
    host_config::check_game_data(&settings.era, &settings.dats)?;
    from.arguments()?;
    settings.status_port = hosts::free_status_port(&hosts)?;
    let server = components::server(&components)?;
    let first = settings.clone();
    let write_first = move |program: &Path, dir: &Path| {
        // Closed before it is done, the launcher knows by this that there is no world here.
        std::fs::create_dir(dir.join(FOLDER)).map_err(|e| e.to_string())?;
        hosts::validate_config(program, dir, &first.update_config("")?)
    };
    let id = hosts::create(&hosts, server, Game::Dereth, write_first).await?;
    let (shared, hosts) = (shared.inner().clone(), hosts.inner().clone());
    let backend = backend.inner().clone();
    let (dir, stop) = match hosts::begin_making(&hosts, &id, "Importing from ACE...", "starting") {
        Ok(begun) => begun,
        Err(why) => {
            hosts::discard(&hosts, &id);
            return Err(why);
        }
    };
    let world = id.clone();
    std::thread::spawn(move || {
        let made = || {
            let import = Import::of(&dir)?;
            let run = |args: &[OsString], line: &mut dyn FnMut(&str)| {
                stop.run(&import.program, args, &dir, line)
            };
            let tell = |step| hosts::at_step(&hosts, &world, step);
            let report = write(&run, &from, &settings, yes, &dir.join(FOLDER), &tell)?;
            if stop.stopped() {
                return Err(STOPPED.to_owned());
            }
            let program = crate::host_runtime::read_definition(&dir)?.program;
            take_in(&dir, &settings, report.world.release, |text| {
                hosts::validate_config(&program, &dir, text)
            })
        };
        match made() {
            Ok(()) => {
                hosts::finish(&hosts, &world, Ok(()), "Imported from your ACE server.");
                backend::lock(&backend).hosted_eras_changed();
            }
            Err(why) => {
                lock(&shared).failed = Some(Failed {
                    id: world.clone(),
                    why: (why != STOPPED).then_some(why),
                });
                hosts::discard(&hosts, &world);
            }
        }
    });
    Ok(id)
}

/// Keeps a report's words in a file the person chooses.
#[tauri::command]
pub async fn save_ace_report(app: tauri::AppHandle, text: String) -> Result<(), String> {
    let chosen = app
        .dialog()
        .file()
        .set_file_name("ace-import.txt")
        .blocking_save_file();
    let Some(file) = chosen else { return Ok(()) };
    std::fs::write(file.into_path().map_err(|e| e.to_string())?, text).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests;
