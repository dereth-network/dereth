//! `lyceum month play`: a month of a world, with what a change does to it, played in the game.

use std::path::{Path, PathBuf};
use std::sync::mpsc::channel;
use std::sync::Arc;
use std::time::Instant;

use lyceum_annals::tell::count;
use lyceum_annals::{stands, whole, Annals, Ask, View, Work};
use lyceum_play::play::{Rows, Says};
use lyceum_play::{Place, Play, Programs, Stage, Wanted, Ways, Who};

use crate::Args;

/// What a month is played with, as the command's line says.
pub struct Line<'a> {
    args: &'a Args,
    ways: Ways,
}

/// The flags it takes besides those of every command of the months.
pub const FLAGS: [&str; 9] = [
    "with", "at", "kind", "level", "things", "files", "folder", "game", "picture",
];

impl<'a> Line<'a> {
    /// Reads the line; the import tool is `import`, and the server beside it.
    pub fn read(args: &'a Args, import: &Path) -> Result<Self, String> {
        let beside = |name: &str| {
            let file = format!("{name}{}", std::env::consts::EXE_SUFFIX);
            let at = import.with_file_name(file);
            let why = format!("{} is missing", at.display());
            at.is_file().then_some(at).ok_or(why)
        };
        let mut first = vec!["--game".to_owned()];
        if let Some(to) = args.value("picture") {
            let more = [
                "--headless",
                "--real-time",
                "--linger",
                "8",
                "--capture",
                to,
            ];
            first.extend(more.map(str::to_owned));
        }
        // The game is the editor's own program, or the Dereth client that is named.
        let game = match args.path("game") {
            Some(client) => (client, first.split_off(1)),
            None => (beside("lyceum-editor")?, first),
        };
        let files = args.values.iter().filter(|(n, _)| n == "files");
        let ways = Ways {
            import: import.to_path_buf(),
            server: beside("empyrean-server")?,
            game,
            files: files.map(|(_, f)| PathBuf::from(f)).collect(),
            keep: None,
        };
        Ok(Self { args, ways })
    }

    fn who(&self) -> Result<Who, String> {
        let mut who = Who {
            unseen: self.args.switch("unseen"),
            ..Who::default()
        };
        if let Some(kind) = self.args.value("kind") {
            let kinds = lyceum_play::who::kinds();
            if !kinds.iter().any(|k| k.id == kind) {
                let all: Vec<_> = kinds.into_iter().map(|k| k.id).collect();
                return Err(format!("--kind must be one of {}", all.join(", ")));
            }
            kind.clone_into(&mut who.kind);
        }
        if let Some(level) = self.args.value("level") {
            who.level = level
                .parse()
                .map_err(|_| "--level must be a whole number")?;
        }
        for class in self
            .args
            .value("things")
            .into_iter()
            .flat_map(|t| t.split(','))
        {
            let class = class.trim().parse();
            who.things
                .push(class.map_err(|_| "--things must be WCIDs")?);
        }
        Ok(who)
    }

    /// Plays the month at `at` of what `view` shows, in the folder `home`; `rows` writes it, and
    /// `says` tells of one class. Says each step, and returns once the game was closed.
    pub fn play(
        &self,
        (view, at): (&View<'_>, usize),
        home: &Path,
        (rows, says): (Rows, Says),
    ) -> Result<bool, String> {
        let place = self.args.value("at").map(|q| place(view, at, q));
        let wanted = Wanted {
            world: view.annals.world.clone(),
            month: view.annals.layers[at].id.clone(),
            rows,
            artwork: None,
            says,
            who: self.who()?,
            place: place.transpose()?,
            fetch: self.args.switch("fetch"),
        };
        let (tell, told) = channel();
        let tell = move || {
            let _ = tell.send(());
        };
        let programs: Arc<dyn Programs> = Arc::new(self.ways.clone());
        let play = Play::new(programs, home.to_path_buf(), Arc::new(tell));
        play.play(wanted);
        let (begun, mut last) = (Instant::now(), Stage::Idle);
        while told.recv().is_ok() {
            let seen = play.seen();
            if seen.stage == last {
                continue;
            }
            last = seen.stage;
            let what = match &last {
                Stage::Idle => continue,
                Stage::Writing => "writing the month's files",
                Stage::Making => "preparing the world",
                Stage::Serving => "starting the server",
                Stage::Meeting => "creating the character",
                Stage::Leaving => "waiting for the last game to close",
                Stage::Joining => "starting the game",
                Stage::Playing => "in the world",
                Stage::Left => "the game was closed",
                Stage::Missing(what) => {
                    return Err(format!(
                        "some files are missing. Use --fetch to download those that are available.\n  {}",
                        what.join("\n  ")
                    ))
                }
                Stage::Failed(why) => return Err(why.clone()),
            };
            println!("{:6.1} s  {what}", begun.elapsed().as_secs_f32());
            if last == Stage::Joining {
                for i in seen.made.iter().flat_map(|m| &m.items) {
                    println!("          {} ({})", i.name, i.class);
                }
                if !seen.left.is_empty() {
                    println!("          couldn't add: {:?}", seen.left);
                }
            }
            if let Some(why) = &seen.refused {
                println!("          couldn't move the character: {why}");
            }
            if last == Stage::Left {
                break;
            }
        }
        Ok(true)
    }
}

/// The field of a class that says what it brings forth where one of it stands.
const BRINGS: &str = "generator";

/// Where the thing `named` stands in the month at `at`, by its own name or as a question finds it:
/// the first that stands anywhere, and one of a class where the most of them do.
fn place(view: &View<'_>, at: usize, named: &str) -> Result<Place, String> {
    let all = match view.item(named) {
        Some(item) => vec![item],
        None => Ask::read(named, &view.annals.schema)?.find(view, at),
    };
    let refs = view.annals.refs().with(view);
    let most = |i: &_| Some(stands::met(view, &refs, BRINGS, *i, at).first()?.0);
    let found = all.iter().find_map(most);
    let found =
        found.ok_or_else(|| format!("no result of “{named}” is placed anywhere in this month"))?;
    // LINT-OK: places are floats of this size in the game.
    #[allow(clippy::cast_possible_truncation)]
    Ok(Place {
        cell: found.cell,
        at: found.at.map(|v| v as f32),
    })
}

/// Writes the month at `at` of `work` over `annals` into the folder it is given.
pub fn rows(annals: Arc<Annals>, work: Work, at: usize) -> Rows {
    Box::new(move |to| {
        let there = whole::write(&work.over(&annals), at, to)?;
        println!("          {}", count(there, "entry"));
        Ok(())
    })
}

/// Tells what the month at `at` of `work` over `annals` says of a class of things.
pub fn says(annals: Arc<Annals>, work: Work, at: usize) -> Says {
    Box::new(move |class| {
        let view = work.over(&annals);
        let item = view.item(&format!("weenie {class}"));
        item.map_or_else(String::new, |i| whole::text(&view, i, at))
    })
}
