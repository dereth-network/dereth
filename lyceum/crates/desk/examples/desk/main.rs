//! The workspace open on a real world.
//!
//! ```text
//! desk <world.toml> --empyrean <empyrean-import> [--databases <folder>] [--kept <folder>]
//!      [--own <folder>] [--land <data files or captures>…] [--cache <folder>]
//!      [--pictures <folder> [<scene>…]] [--times [map|review|send|play|pages|looks]]
//!      [--say [<month> [<question>]]] [--open <file that was sent>]
//!      [--game <lyceum-editor> --pictures <folder>] [--talks <class>… --pictures <folder>]
//! ```
//!
//! With `--pictures` it opens no window and writes what would be seen in one; with `--times` it
//! says how long what a person waits for takes, of the pages without a graphics card and of the
//! map and of how things look with one: in neither is a game started when a month is played; and
//! with `--say` it prints what a page says. The map is drawn over the land of the data files it is
//! given, each month's own when the captures it is made of are given too; what is made of them is
//! kept in the folder of `--cache`. With `--game` a thing is changed and
//! seen in the real game, twice: no window opens, but the server and the game run, and what the
//! game shows is written to the folder. With `--talks` a talk with each of the classes is tried on
//! the real server.

mod hands;
mod lines;
mod plays;
mod scenes;
mod talks;
mod times;

use std::path::{Path, PathBuf};
use std::sync::Arc;

use lyceum_desk::{Desk, Opening, Places, Shared};
use lyceum_foundry::dresser::Dresser;
use lyceum_foundry::export::{cache_folder, ImportProgram};
use lyceum_foundry::months::{self, Ways};
use lyceum_foundry::shared;
use lyceum_window::{reveal, run, Options};

/// What the example is started with.
#[derive(Clone, Debug, Default)]
struct Given {
    world: PathBuf,
    import: PathBuf,
    databases: Option<PathBuf>,
    kept: PathBuf,
    own: Option<PathBuf>,
    land: Vec<PathBuf>,
    /// Where what is made of captures is kept.
    cache: PathBuf,
    /// A file someone sent, opened with the world.
    open: Option<PathBuf>,
    /// Months can be played, by programs that only do as if.
    plays: bool,
    /// The program that is the game, where months are played with the real ones.
    game: Option<PathBuf>,
    /// Talks are tried, with the real server.
    talks: bool,
    /// Where pictures are written.
    pictures: PathBuf,
}

impl Given {
    /// Does something with the world, in the ways that were given.
    fn with<T>(&self, act: impl FnOnce(&Path, &Ways<'_>) -> T) -> T {
        let import = ImportProgram(self.import.clone());
        let ways = Ways {
            import: &import,
            kept: &self.kept,
            databases: self.databases.as_deref(),
        };
        act(&self.world, &ways)
    }

    fn opening(&self) -> Opening {
        let given = Arc::new(self.clone());
        let (getting, others) = (Arc::clone(&given), Arc::clone(&given));
        let reading = Arc::clone(&given);
        let shared = Shared {
            sorts: "weenies as ACE's SQL or JSON, and emotes as EmoteScript".into(),
            goes: "Emotes".into(),
            ends: shared::ENDS.map(str::to_owned).to_vec(),
            read: Arc::new(move |view, words, at, paths| {
                let schema = reading.with(|_, ways| months::names(ways))?;
                shared::read_all(&schema, view, words, at, paths)
            }),
        };
        let name = self.world.parent().and_then(|p| p.file_name());
        let name = name.map_or_else(|| "the world".into(), |n| n.to_string_lossy().into_owned());
        Opening {
            name,
            open: Arc::new(move |far| given.with(|world, ways| months::open(world, ways, far))),
            others: Arc::new(move |world, far| {
                let given = Given {
                    world: world.to_owned(),
                    ..(*others).clone()
                };
                given.with(|world, ways| months::open(world, ways, far))
            }),
            gets: Some(Arc::new(move |world, far| {
                let given = Given {
                    world: world.to_owned(),
                    ..(*getting).clone()
                };
                given.with(|world, ways| months::get(world, ways, far))
            })),
            root: self.world.parent().map(Path::to_owned).unwrap_or_default(),
            folder: self.own.clone(),
            files: (!self.land.is_empty())
                .then(|| Places::new(&self.world, &self.land, &self.cache, &self.kept)),
            tries: lyceum_desk::TRIES,
            reveal: None,
            file: self.open.clone(),
            looks: Vec::new(),
            dresser: Arc::new(Dresser::new(Some(self.import.clone()))),
            shared: Some(shared),
            play: self.plays.then(|| plays::playing(self)),
            asked: None,
            lands: None,
            watches: lyceum_desk::WATCHES,
        }
    }
}

const USAGE: &str = "desk <world.toml> [--empyrean <file>] [--databases <folder>] [--kept <folder>]
     [--own <folder>] [--land <data files or captures>]... [--cache <folder>] [--open <file>]
     [--pictures <folder> [light] [<scene>...] | --times [map | review | send | play | pages | looks] | --say <what>...]
     [--game <lyceum-editor> --pictures <folder>] [--talks <class>... --pictures <folder>]";

fn main() -> Result<(), String> {
    let mut args = std::env::args().skip(1);
    let mut given = Given::default();
    let (mut pictures, mut wanted, mut times, mut say) = (None, Vec::new(), false, false);
    while let Some(a) = args.next() {
        let mut next = || args.next().map(PathBuf::from).ok_or(format!("{a} what?"));
        match a.as_str() {
            "--empyrean" => given.import = next()?,
            "--databases" => given.databases = Some(next()?),
            "--kept" => given.kept = next()?,
            "--own" => given.own = Some(next()?),
            "--land" => given.land.push(next()?),
            "--cache" => given.cache = next()?,
            "--open" => given.open = Some(next()?),
            "--game" => given.game = Some(next()?),
            "--pictures" => pictures = Some(next()?),
            "--talks" => given.talks = true,
            "--times" => times = true,
            "--say" => say = true,
            // Asked for help, or for something it hasn't, it opens no window.
            _ if a.starts_with('-') => return Err(format!("{a} is not a flag here\n{USAGE}")),
            _ if given.world.as_os_str().is_empty() => given.world = a.into(),
            _ => wanted.push(a),
        }
    }
    if given.world.as_os_str().is_empty() {
        return Err(format!("which world?\n{USAGE}"));
    }
    if given.cache.as_os_str().is_empty() {
        given.cache = cache_folder("Lyceum").ok_or("no folder to keep the world in")?;
    }
    if given.kept.as_os_str().is_empty() {
        given.kept = months::folder(&given.cache, &given.world);
    }
    given.plays = times || pictures.is_some();
    if let Some(folder) = pictures {
        if given.talks {
            given.pictures = folder;
            return talks::all(&given, &wanted);
        }
        if given.game.is_some() {
            given.pictures = folder;
            return plays::really(&given);
        }
        // What is sent to be reviewed is kept in a person's own folder: one of the run's, when none
        // is named.
        given.own.get_or_insert_with(|| {
            std::env::temp_dir().join(format!("lyceum-own-{}", std::process::id()))
        });
        return scenes::all(&given, &folder, &wanted);
    }
    if say {
        return lines::all(&given, &wanted);
    }
    if times {
        return match wanted.first().map(String::as_str) {
            Some("map") => hands::all,
            Some("review") => times::review,
            Some("play") => plays::times,
            Some("send") => times::send,
            Some("pages") => times::pages,
            Some("looks") => times::looks,
            _ => times::all,
        }(&given);
    }
    let options = Options {
        title: "Lyceum".into(),
        size: [1600.0, 950.0],
        ..Options::default()
    };
    let opening = Opening {
        reveal: Some(Arc::new(reveal)),
        ..given.opening()
    };
    run(options, |setup| Desk::new(setup, opening))
}
