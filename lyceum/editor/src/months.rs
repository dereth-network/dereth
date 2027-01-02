//! A world's months, open in the workspace (`lyceum-desk`) in a window of its own: any month of a
//! world is looked at and changed there, and the changes are sent for review. It needs no data
//! files: its map shows the land of those there are, each month's own once it was made of them, and
//! without any what stands over nothing.
//!
//! What a person does is kept in the editor's settings, in `changes/<the world's key>`: not in the
//! world's folder, which holds only what is the world's, and not by where that folder is, so a
//! newer copy of the world goes on with the same work. What can be made again is in the cache
//! ([`crate::world_home::kept`]), the months' data files in one place for every world.

use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use dereth_desktop::Product as _;
use lyceum_annals::repository;
use lyceum_desk::{At, Desk, Land, Lands, Opening, Places, Playing, Shared};
use lyceum_foundry::content::Schema;
use lyceum_foundry::dresser::Dresser;
use lyceum_foundry::export::ImportProgram;
use lyceum_foundry::months::{self, Ways};
use lyceum_foundry::shared;
use lyceum_window::{reveal, run, Options, Picture};

use crate::args::Months;
use crate::beside::{self, Listener};
use crate::programs::program_file;
use crate::text::Table;
use crate::{programs, world_home, Lyceum};

/// What opening a world's months takes.
struct Given {
    world: PathBuf,
    /// The server's import tool, or what is said when it isn't there.
    import: Result<PathBuf, String>,
    kept: PathBuf,
    databases: Option<PathBuf>,
}

impl Given {
    /// The same for another world.
    fn of(&self, world: &Path) -> Self {
        Self {
            world: world.to_owned(),
            import: self.import.clone(),
            kept: world_home::kept(world),
            databases: self.databases.clone(),
        }
    }

    /// Does something with the world, in the ways that were given.
    fn with<T>(
        &self,
        act: impl FnOnce(&Path, &Ways<'_>) -> Result<T, String>,
    ) -> Result<T, String> {
        let import = ImportProgram(self.import.clone()?);
        let ways = Ways {
            import: &import,
            kept: &self.kept,
            databases: self.databases.as_deref(),
        };
        act(&self.world, &ways)
    }
}

/// How the months `asked` for are opened, by a person whose settings are in `settings`; `words`
/// are the editor's.
#[must_use]
pub fn opening(asked: &Months, settings: Option<&Path>, words: &Table) -> Opening {
    let world = std::path::absolute(&asked.world).unwrap_or_else(|_| asked.world.clone());
    let mut found = asked.empyrean.clone();
    let folder = programs::ready(&mut found, words)
        .and_then(|()| found.ok_or_else(|| "the server programs couldn't be found".to_owned()));
    let import = folder.map(|f| f.join(program_file("empyrean-import")));
    let home = repository::home(&world);
    let folder = world.parent().and_then(Path::file_name);
    let name = match folder {
        Some(n) if home.title.is_empty() => n.to_string_lossy().into_owned(),
        _ => home.title,
    };
    let kept = world_home::kept(&world);
    let files = Places::new(&world, &asked.dats, &world_home::cache(), &kept);
    let play = import.as_ref().ok();
    let play = play.and_then(|import| playing(import, asked, (&world, &kept), settings));
    let tools = import.clone().ok();
    let given = Arc::new(Given {
        import,
        kept,
        databases: asked.databases.clone(),
        world: world.clone(),
    });
    let (gets, others) = (Arc::clone(&given), Arc::clone(&given));
    let shared = shared(&given);
    Opening {
        name,
        open: Arc::new(move |far| given.with(|w, ways| months::open(w, ways, far))),
        others: Arc::new(move |world, far| {
            let given = others.of(world);
            given.with(|w, ways| months::open(w, ways, far))
        }),
        gets: Some(Arc::new(move |world, getting| {
            let given = gets.of(world);
            given.with(|w, ways| months::get(w, ways, getting))
        })),
        files: Some(files),
        root: world.parent().map(Path::to_owned).unwrap_or_default(),
        folder: settings.map(|s| months::changes(s, &home.key, &world)),
        tries: lyceum_desk::TRIES,
        reveal: Some(Arc::new(reveal)),
        file: asked.open.clone(),
        looks: looks(),
        dresser: Arc::new(Dresser::new(tools)),
        shared: Some(shared),
        play,
        asked: None,
        lands: Some(lands(asked, world)),
        watches: lyceum_desk::WATCHES,
    }
}

/// How the land of `world`, whose months are `asked` for, is shown in Edit Land & Dungeons: in its
/// window when that is open, else in one that is started.
fn lands(asked: &Months, world: PathBuf) -> Lands {
    let (empyrean, dats, keep) = (
        asked.empyrean.clone(),
        asked.dats.clone(),
        asked.keep.clone(),
    );
    let meets = beside::folder(&world);
    let started: Mutex<Option<Child>> = Mutex::new(None);
    Arc::new(move |land: &Land| {
        if beside::ask(&meets, land)? {
            return Ok(true);
        }
        let mut started = started.lock().unwrap_or_else(PoisonError::into_inner);
        // It was started a moment ago and isn't there yet.
        let waits = |c: &mut Child| matches!(c.try_wait(), Ok(None));
        if !started.as_mut().is_some_and(waits) {
            let argv = beside::land_argv(&world, land, empyrean.as_deref(), &dats, keep.as_deref());
            let me = std::env::current_exe().map_err(|e| e.to_string())?;
            let child = Command::new(me).args(argv).spawn();
            *started = Some(child.map_err(|e| e.to_string())?);
        }
        Ok(false)
    })
}

/// How files are read that people share what they made for a server in.
fn shared(given: &Arc<Given>) -> Shared {
    let given = Arc::clone(given);
    // The program has the same names as long as the editor runs.
    let known: OnceLock<Schema> = OnceLock::new();
    Shared {
        sorts: "weenies as ACE's SQL or JSON, and emotes as EmoteScript".to_owned(),
        goes: "Emotes".to_owned(),
        ends: shared::ENDS.map(str::to_owned).to_vec(),
        read: Arc::new(move |view, words, at, paths| {
            let schema = match known.get() {
                Some(schema) => schema,
                None => {
                    let schema = given.with(|_, ways| months::names(ways))?;
                    known.get_or_init(|| schema)
                }
            };
            shared::read_all(schema, view, words, at, paths)
        }),
    }
}

/// What the months of `world` are played with: the server's programs, of which one is `import`, the
/// client's data files in the folders `asked` for, and the Dereth client that `DERETH_CLIENT` names as
/// the game, or the editor itself. The played months are in the folder of what is `kept` of the
/// world.
fn playing(
    import: &Path,
    asked: &Months,
    (world, kept): (&Path, &Path),
    settings: Option<&Path>,
) -> Option<Playing> {
    let game = game().ok()?;
    let ways = lyceum_play::Ways {
        import: import.to_owned(),
        server: import.with_file_name(program_file("empyrean-server")),
        game,
        files: asked.dats.clone(),
        keep: asked.keep.clone(),
    };
    Some(Playing {
        programs: Arc::new(ways),
        world: world.to_owned(),
        folder: kept.join("played"),
        characters: characters(world, settings),
    })
}

/// The program a month is played in, with its switches: the Dereth client that `DERETH_CLIENT`
/// names, else the editor itself.
///
/// # Errors
/// The editor can't be found.
pub(crate) fn game() -> Result<(PathBuf, Vec<String>), String> {
    let client = std::env::var_os("DERETH_CLIENT").map(PathBuf::from);
    if let Some(client) = client.filter(|c| c.is_file()) {
        return Ok((client, Vec::new()));
    }
    let editor = std::env::current_exe().map_err(|e| e.to_string())?;
    let switches = [crate::game::SWITCH, crate::game::UNTIL_INPUT_ENDS];
    Ok((editor, switches.map(str::to_owned).to_vec()))
}

/// The folder of the person's own test characters: with the world's other files that both ways of
/// editing it have, or, for a world of months, in the `settings`, where a later copy of the world
/// has them too.
fn characters(world: &Path, settings: Option<&Path>) -> Option<PathBuf> {
    // One with land of its own is one that both ways are for.
    let both =
        !lyceum_foundry::repo_world::is_repository(world) || dereth_pack::land::is_own(world);
    let home = if both {
        world_home::world_home(world)
    } else {
        settings?.to_path_buf()
    };
    Some(home.join("characters"))
}

/// The folders in which files that someone sent mostly are: where browsers put them, and the
/// person's desktop.
#[must_use]
pub fn looks() -> Vec<PathBuf> {
    let home = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME"));
    let beside = dereth_desktop::folders::documents_dir();
    let beside = beside.and_then(|d| d.parent().map(Path::to_owned));
    let mut out: Vec<PathBuf> = Vec::new();
    for at in home.map(PathBuf::from).into_iter().chain(beside) {
        for name in ["Downloads", "Desktop"] {
            let folder = at.join(name);
            if !out.contains(&folder) && folder.is_dir() {
                out.push(folder);
            }
        }
    }
    out
}

/// Opens the window on the months `asked` for, until it is closed.
///
/// # Errors
/// No window or no graphics device to be had.
pub fn open(asked: &Months, words: &Table) -> Result<(), String> {
    let settings = dereth_desktop::folders::default_settings_dir(Lyceum::SETTINGS_DIR_NAME);
    let mut opening = opening(asked, settings.as_deref(), words);
    // It opens at what it was started for, and goes to what Edit Land & Dungeons asks for later.
    let (asks, asked_for) = std::sync::mpsc::channel();
    if asked.at != At::default() {
        let _ = asks.send(asked.at.clone());
    }
    opening.asked = Some(asked_for);
    let listens = Listener::new(&beside::folder(&asked.world));
    let options = Options {
        title: Lyceum::TITLE.to_owned(),
        icon: Picture::read(Lyceum::ICON_PNG).ok(),
        size: [1600.0, 950.0],
        folder: settings.map(|s| s.join("window")),
        ..Options::default()
    };
    run(options, |setup| {
        if let Some(listens) = listens {
            let waker = setup.waker.clone();
            listens.hand_on(asks, move || waker.wake());
        }
        Desk::new(setup, opening)
    })
}
