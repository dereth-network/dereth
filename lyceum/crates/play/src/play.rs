//! A month played, step by step, on a thread of its own: its rows written, the month made ready of
//! them, served on this computer alone, the character made, and the game started, which it is seen
//! through until its window is closed. Whoever asked is told of each step, and never waits.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use dereth_progression::order::{Item, Made};

use crate::cast;
use crate::console::{
    account_commands, console_path, put, served_folder, ACCESS_GIVEN, ACCOUNT, PATIENCE,
};
use crate::open::{hear, last_words, make, Month, Not, READY};
use crate::programs::{Programs, Runs, Serves};
use crate::who::{along, digest, Who, NAME};

/// Writes every row of the month into the new folder it is given.
pub type Rows = Box<dyn FnOnce(&Path) -> Result<(), String> + Send>;

/// All that the month says of the class of things with a number; empty when there is none.
pub type Says = Box<dyn Fn(u32) -> String + Send>;

/// How often what runs is looked at.
const BEAT: Duration = Duration::from_millis(250);

/// How many months stay ready to be played again, the one that is played among them.
const KEPT: usize = 5;

/// A point of the world: meters within a cell.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    pub cell: u32,
    pub at: [f32; 3],
}

/// A month to play.
pub struct Wanted {
    /// The world's file, and the month's id.
    pub world: PathBuf,
    pub month: String,
    pub rows: Rows,
    /// What writes the world's own textures, models and looks that aren't saved into a folder: each
    /// changed pack whole, as `<update>/<pack>/records` and `art`, and `world.lock` beside them
    /// (`dereth_artwork::own`). None when all of them are.
    pub artwork: Option<Rows>,
    pub says: Says,
    pub who: Who,
    /// Where the character is put once it is in the world; else it is where it was left, or where
    /// a new one starts.
    pub place: Option<Place>,
    /// Whether data files that aren't on this computer may be downloaded.
    pub fetch: bool,
}

impl std::fmt::Debug for Wanted {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Wanted")
            .field("month", &self.month)
            .field("who", &self.who)
            .field("place", &self.place)
            .finish_non_exhaustive()
    }
}

/// How far it is.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Stage {
    /// Nothing is played.
    #[default]
    Idle,
    /// The month's rows are being written.
    Writing,
    /// The month is being made ready of them.
    Making,
    /// The server is starting.
    Serving,
    /// The character is being made.
    Meeting,
    /// The game that was closed or broke off is still in the world, for a moment: the server lets
    /// nobody in twice.
    Leaving,
    /// The game is starting, and the character isn't in the world yet.
    Joining,
    Playing,
    /// The game was closed. The server still runs, so the game can be opened again at once.
    Left,
    /// Files that aren't on this computer: each a line for the person.
    Missing(Vec<String>),
    Failed(String),
}

impl Stage {
    /// Whether something is going on that ends by itself.
    #[must_use]
    pub fn busy(&self) -> bool {
        use Stage::{Joining, Leaving, Making, Meeting, Serving, Writing};
        matches!(
            self,
            Writing | Making | Serving | Meeting | Leaving | Joining
        )
    }

    /// Whether the month's server runs, so that its character can be put elsewhere or the game
    /// opened again.
    #[must_use]
    pub fn served(&self) -> bool {
        matches!(
            self,
            Self::Leaving | Self::Joining | Self::Playing | Self::Left
        )
    }
}

/// What there is to see of it.
#[derive(Clone, Debug)]
pub struct Seen {
    /// The month it is about, by the number [`Play::play`] gave it; none before the first, and once
    /// it was stopped.
    pub turn: u64,
    pub stage: Stage,
    /// Since when it is at that stage.
    pub since: Instant,
    /// How many bytes of the month's data files were downloaded for it.
    pub got: u64,
    /// The month's id; empty before there was one.
    pub month: String,
    /// The character, once the server made it.
    pub made: Option<Made>,
    /// The classes of things that were to be along and that it couldn't be given.
    pub left: Vec<u32>,
    /// What the server said to the last thing that was asked while the game ran, when it wouldn't.
    pub refused: Option<String>,
    /// The stages it has been through, each with how long that took.
    pub took: Vec<(Stage, Duration)>,
}

impl Default for Seen {
    fn default() -> Self {
        Self {
            turn: 0,
            stage: Stage::Idle,
            since: Instant::now(),
            got: 0,
            month: String::new(),
            made: None,
            left: Vec::new(),
            refused: None,
            took: Vec::new(),
        }
    }
}

impl Seen {
    /// Goes on to `stage`. What was going on is through, unless it came to nothing.
    fn at(&mut self, stage: Stage) {
        let now = Instant::now();
        let is_through = stage.busy() || stage == Stage::Playing;
        let was = std::mem::replace(&mut self.stage, stage);
        if was.busy() && is_through {
            self.took.retain(|t| t.0 != was);
            self.took.push((was, now - self.since));
        }
        self.since = now;
    }
}

enum Order {
    Play(u64, Box<Wanted>),
    /// The game again, on the server that still runs.
    Again,
    Go(Place),
    Stop,
}

/// Plays months, one at a time. What was started for it ends with it.
pub struct Play {
    orders: Sender<Order>,
    seen: Arc<Mutex<Seen>>,
    /// The number of the last month that was asked for, or of the stop since.
    turn: Arc<AtomicU64>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl std::fmt::Debug for Play {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Play").field("seen", &self.seen()).finish()
    }
}

impl Play {
    /// Plays with `programs`, each month kept in a folder of its own in `folder`; `tell` is called
    /// whenever there is something new to see.
    #[must_use]
    pub fn new(
        programs: Arc<dyn Programs>,
        folder: PathBuf,
        tell: Arc<dyn Fn() + Send + Sync>,
    ) -> Self {
        let (orders, from) = channel();
        let seen = Arc::new(Mutex::new(Seen::default()));
        let turn = Arc::new(AtomicU64::new(0));
        let player = Player {
            programs,
            folder,
            tell,
            seen: Arc::clone(&seen),
            turn: Arc::clone(&turn),
            mine: 0,
            server: None,
            game: None,
            name: NAME.to_owned(),
            join: Vec::new(),
            settings: PathBuf::new(),
        };
        let thread = std::thread::spawn(move || player.run(&from));
        Self {
            orders,
            seen,
            turn,
            thread: Some(thread),
        }
    }

    /// Plays `wanted`, and no longer what is played now, which ends first: until then what is seen
    /// is still about that. The number that [`Seen::turn`] has from there on.
    pub fn play(&self, wanted: Wanted) -> u64 {
        let turn = self.turn.fetch_add(1, Ordering::SeqCst) + 1;
        let _ = self.orders.send(Order::Play(turn, Box::new(wanted)));
        turn
    }

    /// Opens the game again, when it was closed.
    pub fn again(&self) {
        let _ = self.orders.send(Order::Again);
    }

    /// Puts the character at `place`, in the game that is opened again for it when it was closed.
    pub fn go(&self, place: Place) {
        let _ = self.orders.send(Order::Go(place));
    }

    /// Ends the game and the server, the character kept.
    pub fn stop(&self) {
        self.turn.fetch_add(1, Ordering::SeqCst);
        let _ = self.orders.send(Order::Stop);
    }

    #[must_use]
    pub fn seen(&self) -> Seen {
        let seen = self.seen.lock().unwrap_or_else(PoisonError::into_inner);
        seen.clone()
    }
}

impl Drop for Play {
    fn drop(&mut self) {
        // What is being made for nobody is given up.
        self.turn.fetch_add(1, Ordering::SeqCst);
        drop(std::mem::replace(&mut self.orders, channel().0));
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// Whether nothing was asked for since the number `mine`.
pub(crate) fn is_last(mine: u64, turn: &AtomicU64) -> Result<(), Not> {
    let is = mine == turn.load(Ordering::SeqCst);
    is.then_some(()).ok_or(Not::Wanted)
}

/// Without the end-of-retail files the game can't be played, whatever the month.
fn no_interface() -> Not {
    let why = "The game needs the end-of-retail DAT files for its interface. Download them in the \
               launcher's Library, then play again.";
    Not::from(why.to_owned())
}

struct Player {
    programs: Arc<dyn Programs>,
    folder: PathBuf,
    tell: Arc<dyn Fn() + Send + Sync>,
    seen: Arc<Mutex<Seen>>,
    turn: Arc<AtomicU64>,
    mine: u64,
    server: Option<Box<dyn Serves>>,
    game: Option<Box<dyn Runs>>,
    /// What the character is called that the month is played with.
    name: String,
    /// The game's switches for the month that is served, and the folder of its settings.
    join: Vec<String>,
    settings: PathBuf,
}

impl Player {
    fn run(mut self, orders: &Receiver<Order>) {
        loop {
            let order = if self.server.is_some() {
                orders.recv_timeout(BEAT)
            } else {
                orders.recv().map_err(|_| RecvTimeoutError::Disconnected)
            };
            match order {
                Ok(Order::Play(turn, wanted)) => {
                    self.mine = turn;
                    if let Err(Not::Ready(stage)) = self.play(*wanted) {
                        self.end();
                        self.at(stage);
                    }
                }
                Ok(Order::Again) => self.again(None),
                Ok(Order::Go(place)) => self.go(place),
                Ok(Order::Stop) => {
                    self.end();
                    self.see(|s| *s = Seen::default());
                }
                Err(RecvTimeoutError::Timeout) => self.look(),
                Err(RecvTimeoutError::Disconnected) => break,
            }
        }
        // First the game, whose character is logged off, then the server, which keeps it.
        if let Some(game) = &mut self.game {
            if game.running() {
                game.leave();
            }
        }
        if let Some(server) = &mut self.server {
            server.stop();
        }
    }

    fn see(&self, change: impl FnOnce(&mut Seen)) {
        change(&mut self.seen.lock().unwrap_or_else(PoisonError::into_inner));
        (self.tell)();
    }

    fn at(&self, stage: Stage) {
        self.see(|s| s.at(stage));
    }

    fn stage(&self) -> Stage {
        let seen = self.seen.lock().unwrap_or_else(PoisonError::into_inner);
        seen.stage.clone()
    }

    /// Whether what it does is still what was asked for last.
    fn wanted(&self) -> Result<(), Not> {
        is_last(self.mine, &self.turn)
    }

    /// Ends what runs: first the server, which keeps the character as it is, then the game.
    fn end(&mut self) {
        if let Some(mut server) = self.server.take() {
            server.stop();
        }
        if let Some(mut game) = self.game.take() {
            game.stop();
        }
    }

    fn play(&mut self, wanted: Wanted) -> Result<(), Not> {
        self.wanted()?;
        self.see(|s| {
            *s = Seen {
                turn: self.mine,
                stage: Stage::Writing,
                month: wanted.month.clone(),
                ..Seen::default()
            }
        });
        self.end();
        // Asked first: a month can take many minutes to download and build.
        let has = self.programs.end_of_retail(&wanted.world, &wanted.month)?;
        self.wanted()?;
        if !has {
            return Err(no_interface());
        }
        let month = Month {
            world: wanted.world,
            id: wanted.month.clone(),
            rows: wanted.rows,
            artwork: wanted.artwork,
            fetch: wanted.fetch,
        };
        let programs = Arc::clone(&self.programs);
        let (ready, own) = make(
            &*programs,
            (&self.folder, KEPT),
            month,
            &|| self.wanted(),
            &|stage| self.at(stage),
            &|bytes| self.see(|s| s.got = bytes),
        )?;
        // They may have been taken away meanwhile.
        if !ready.end_of_retail {
            return Err(no_interface());
        }

        self.at(Stage::Serving);
        self.server = Some(self.programs.serve(&ready.config)?);
        self.hear(0, &[READY])?;
        let laid = served_folder(&self.server()?.from(0)).or(own);

        self.at(Stage::Meeting);
        let from = self.server()?.said();
        for line in account_commands(wanted.who.unseen) {
            self.server()?.say(&line)?;
        }
        self.hear(from, &[ACCESS_GIVEN])?;
        let month = self.folder.join(&wanted.month);
        let notes = match &wanted.who.own {
            Some(own) => cast::notes(&month, &own.name),
            None => month.join("who"),
        };
        wanted.who.name().clone_into(&mut self.name);
        self.meet(&wanted.who, &wanted.says, &notes)?;

        self.join = [
            "-h",
            &format!("{}:{}", ready.host, ready.port),
            "-a",
            ACCOUNT,
            "-v",
            ACCOUNT,
            "--playtest",
            "-u",
            &self.name,
        ]
        .map(str::to_owned)
        .to_vec();
        self.join.extend(ready.client);
        if let Some(laid) = laid {
            self.join.push("--overlay-dat-dir".to_owned());
            self.join.push(laid.display().to_string());
        }
        self.settings = self.folder.join("game");
        // A world being made has ways of its own, which are none for the player's own game.
        self.join.push("--nav-cache".to_owned());
        let ways = self.settings.join("navigation");
        self.join.push(ways.display().to_string());
        // It is the same world each time, on whatever port, and the game's log is beside its
        // settings.
        self.join.push("--world-address".to_owned());
        self.join.push(wanted.month);
        self.join.push("--log-file".to_owned());
        self.join(wanted.place)
    }

    /// The server that runs.
    fn server(&mut self) -> Result<&mut Box<dyn Serves>, String> {
        self.server
            .as_mut()
            .ok_or_else(|| "no game is running".to_owned())
    }

    /// The first line from line `from` on that holds any of `needles`, waited for.
    fn hear(&mut self, from: usize, needles: &[&str]) -> Result<String, Not> {
        let (mine, turn) = (self.mine, Arc::clone(&self.turn));
        let server = self.server()?;
        hear(&mut **server, from, needles, &|| is_last(mine, &turn))
    }

    /// What the server answers to `line`, a wish for the character.
    fn ask(&mut self, line: &str) -> Result<Result<(), String>, Not> {
        let from = self.server()?.said();
        self.server()?.say(line)?;
        let said = self.hear(from, &["Playtest character "])?;
        let said = said
            .split_once("Playtest character ")
            .map_or("", |(_, what)| what);
        // One that wasn't done says why.
        Ok(match said.split_once(": ") {
            Some((what, why)) if what.starts_with("not ") || what == "unchanged" => {
                Err(why.to_owned())
            }
            _ => Ok(()),
        })
    }

    /// The character made as `who` says, in the folder `notes`; one that is so already is left as
    /// it was left, unless the month `says` something else by now of a thing it has: a thing is
    /// what its class was when it was made. A person's own goes on whatever is said by now, until it
    /// is to be made anew.
    fn meet(&mut self, who: &Who, says: &Says, notes: &Path) -> Result<(), Not> {
        let said = |e: std::io::Error| format!("{}: {e}", notes.display());
        std::fs::create_dir_all(notes).map_err(said)?;
        let [asked, trial, result, were] =
            ["asked.json", "trial.json", "made.json", "things.json"].map(|n| notes.join(n));
        let read =
            || -> Option<Made> { serde_json::from_slice(&std::fs::read(&result).ok()?).ok() };
        let before = read();
        if let (Some(_), Some(made)) = (&who.own, &before) {
            let has = |class: &u32| made.items.iter().any(|i| i.class == *class);
            let left = who.things.iter().copied().filter(|t| !has(t)).collect();
            self.see(|s| (s.made, s.left) = (before, left));
            return Ok(());
        }
        let write = |things: &[Item]| -> Result<String, String> {
            let order = who.order(things)?;
            let text = serde_json::to_string(&order).map_err(|e| e.to_string())?;
            std::fs::write(&asked, text).map_err(said)?;
            Ok(order.hash)
        };
        // The classes of what a character has, each with a mark of all that is said of it.
        let marks = |made: &Made| -> BTreeMap<u32, String> {
            let classes = made.items.iter().map(|i| i.class);
            classes.map(|c| (c, digest(&says(c)))).collect()
        };
        let is_same = before.as_ref().is_some_and(|b| {
            let were = std::fs::read(&were).ok();
            were.and_then(|w| serde_json::from_slice(&w).ok()) == Some(marks(b))
        });
        // Which things it can have is asked of the server without making anything.
        let trying = format!(
            "playtest-character preview {} {}",
            console_path(&asked),
            console_path(&trial)
        );
        let mut gone = None;
        let things = along(&who.along(), |some| {
            write(some)?;
            self.ask(&trying).unwrap_or_else(|not| {
                gone = Some(not);
                Err("it was canceled".to_owned())
            })
        });
        if let Some(not) = gone {
            return Err(not);
        }
        let things = things?;
        let hash = write(&things)?;
        if !is_same || before.as_ref().is_none_or(|b| b.hash != hash) {
            let (asked, result) = (console_path(&asked), console_path(&result));
            let name = self.name.clone();
            let new = format!("playtest-character create {ACCOUNT} \"{name}\" {asked} {result}");
            let over = format!("playtest-character apply \"{name}\" {asked} - {result} replace");
            let (first, then) = if before.is_some() {
                (over, new)
            } else {
                (new, over)
            };
            // The folder's notes and its characters may not know of each other.
            if self.ask(&first)?.is_err() {
                self.ask(&then)?.map_err(Not::from)?;
            }
        }
        let made = read();
        if let Some(made) = &made {
            let marks = serde_json::to_string(&marks(made)).map_err(|e| e.to_string())?;
            std::fs::write(&were, marks).map_err(said)?;
        }
        let left = who.things.iter();
        let left = left.filter(|t| !things.iter().any(|i| i.class == **t));
        let left = left.copied().collect();
        self.see(|s| (s.made, s.left) = (made, left));
        Ok(())
    }

    /// Whether somebody is in the world.
    fn is_there(&mut self) -> Result<bool, Not> {
        let from = self.server()?.said();
        self.server()?.say("pop")?;
        let there = self.hear(from, &["Current world population:"])?;
        Ok(!there.trim_end().ends_with(": 0"))
    }

    /// Waits until the character is out of the world, once its game is gone: one that broke off
    /// said no farewell, and the server only finds that out after a while.
    fn leaves(&mut self) -> Result<(), Not> {
        let start = Instant::now();
        while !self.game.as_mut().is_some_and(|g| g.running()) && self.is_there()? {
            self.wanted()?;
            if start.elapsed() > PATIENCE {
                break;
            }
            if self.stage() != Stage::Leaving {
                self.at(Stage::Leaving);
            }
            std::thread::sleep(BEAT);
        }
        Ok(())
    }

    /// Starts the game on the server that runs, and has its character put at `place`.
    fn join(&mut self, place: Option<Place>) -> Result<(), Not> {
        if self.game.as_mut().is_some_and(|g| g.running()) {
            return Ok(());
        }
        self.server()?;
        self.see(|s| {
            s.refused = None;
            s.at(Stage::Joining);
        });
        self.game = Some(self.programs.game(&self.join, &self.settings)?);
        let start = Instant::now();
        loop {
            self.wanted()?;
            if !self.game.as_mut().is_some_and(|g| g.running()) {
                if self.game.as_mut().is_some_and(|g| g.failed()) {
                    return Err("the game couldn't start".to_owned().into());
                }
                self.at(Stage::Left);
                return Ok(());
            }
            if self.is_there()? {
                break;
            }
            if start.elapsed() > PATIENCE {
                return Err("the game couldn't enter the world".to_owned().into());
            }
            std::thread::sleep(BEAT);
        }
        if let Some(place) = place {
            // It takes a moment to be in the world after it is counted there.
            while let Err(why) = self.ask(&put(&self.name.clone(), place.cell, place.at))? {
                if start.elapsed() > PATIENCE / 4 {
                    self.see(|s| s.refused = Some(why));
                    break;
                }
                std::thread::sleep(BEAT);
            }
        }
        self.at(Stage::Playing);
        Ok(())
    }

    /// The game once more, its character put at `place`.
    fn again(&mut self, place: Option<Place>) {
        if let Err(Not::Ready(stage)) = self.leaves().and_then(|()| self.join(place)) {
            self.at(stage);
        }
    }

    fn go(&mut self, place: Place) {
        match self.stage() {
            Stage::Playing => {}
            Stage::Left => return self.again(Some(place)),
            _ => return,
        }
        let refused = match self.ask(&put(&self.name.clone(), place.cell, place.at)) {
            Ok(done) => done.err(),
            Err(Not::Ready(Stage::Failed(why))) => Some(why),
            Err(_) => None,
        };
        self.see(|s| s.refused = refused);
    }

    /// Looks whether what ran still runs.
    fn look(&mut self) {
        if !self.server.as_mut().is_some_and(|s| s.running()) {
            let last = self.server.as_ref().map(|s| last_words(&s.from(0)));
            self.end();
            let last = last.unwrap_or_default();
            self.at(Stage::Failed(format!("the server stopped{last}")));
        } else if self.stage() == Stage::Playing && !self.game.as_mut().is_some_and(|g| g.running())
        {
            self.game = None;
            self.at(Stage::Left);
        }
    }
}
