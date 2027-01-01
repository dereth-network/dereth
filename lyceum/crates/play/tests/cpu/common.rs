//! Programs that do nothing but note what is asked of them, and answer as the real ones do: for the
//! tests of this crate, and of what is built on it.

// Each uses its own part of it.
#![allow(dead_code)]

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use dereth_progression::conversation::{
    Answered, Asked, Ended, Heard, How, Step, CONVERSATION_VERSION,
};
use dereth_progression::order::{Item, Made, MadeItem, Order, MADE_VERSION};
use lyceum_play::programs::{Programs, Runs, Serves};
use lyceum_play::ready::{Hosting, Joining, Unready};

/// What was done, in order, and how the programs are to behave.
#[derive(Default)]
pub struct Stage {
    pub done: Mutex<Vec<String>>,
    /// The rows the last month was made ready of.
    pub rows: Mutex<String>,
    /// Files that are missing until they may be downloaded.
    pub missing: Mutex<Vec<String>>,
    /// Whether the end-of-retail files aren't on this computer.
    pub no_end_of_retail: AtomicBool,
    /// Making a month ready lasts until nobody waits for it.
    pub slow: AtomicBool,
    /// Whether the server and the game run.
    pub server: Arc<AtomicBool>,
    pub game: Arc<AtomicBool>,
    /// How many more times the world is said to be empty, or the character not to be in it.
    pub away: AtomicU32,
    /// How many more times a game that is gone is said to be in the world still.
    pub stays: AtomicU32,
    /// A character can carry whatever it is given.
    pub strong: AtomicBool,
    /// Whether the game ends with an error as soon as it is started.
    pub broken: AtomicBool,
    /// What came of the talks that are tried next, the last first; without, a word of thanks.
    pub answers: Mutex<Vec<Result<Answered, String>>>,
    /// The talks that were tried.
    pub asked: Mutex<Vec<Asked>>,
    /// The characters there are, each the things it was made with.
    pub people: Mutex<Vec<(String, Vec<u32>)>>,
}

impl Stage {
    pub fn note(&self, what: impl Into<String>) {
        self.all().push(what.into());
    }

    fn all(&self) -> MutexGuard<'_, Vec<String>> {
        self.done.lock().unwrap()
    }

    /// What was done since the last time this was asked.
    pub fn take(&self) -> Vec<String> {
        std::mem::take(&mut *self.all())
    }
}

/// Reads all that is in the folder `dir`, in the order of its names.
fn read(dir: &Path, out: &mut String) {
    let there = std::fs::read_dir(dir).unwrap();
    let mut there: Vec<PathBuf> = there.map(|e| e.unwrap().path()).collect();
    there.sort();
    for path in there {
        if path.is_dir() {
            read(&path, out);
        } else {
            out.push_str(&std::fs::read_to_string(path).unwrap());
        }
    }
}

/// The programs of a stage; every month hosted has files of its own.
pub struct Fakes(pub Arc<Stage>);

impl Programs for Fakes {
    fn end_of_retail(&self, _: &Path, _: &str) -> Result<bool, String> {
        Ok(!self.0.no_end_of_retail.load(Ordering::SeqCst))
    }

    fn host(
        &self,
        asked: &Hosting,
        stopped: &dyn Fn() -> bool,
        got: &dyn Fn(u64),
    ) -> Result<Joining, Unready> {
        let mut rows = String::new();
        read(&asked.rows, &mut rows);
        // Those of a whole month are many.
        let few = rows.lines().next().filter(|_| rows.lines().count() == 1);
        let mut said = format!("host {} {}", asked.month, few.unwrap_or_default());
        if let Some(dir) = &asked.artwork {
            said.push_str(", artwork ");
            read(dir, &mut said);
            if said.ends_with("torn") {
                let file = dir.join("2012-02").join("records.toml");
                return Err(Unready::Why(format!("{}:3: it's torn", file.display())));
            }
        }
        self.0.note(said);
        *self.0.rows.lock().unwrap() = rows;
        while self.0.slow.load(Ordering::SeqCst) {
            if stopped() {
                self.0.note("given up");
                return Err(Unready::Why("killed".into()));
            }
            std::thread::sleep(Duration::from_millis(1));
        }
        let missing = self.0.missing.lock().unwrap().clone();
        if !missing.is_empty() && !asked.fetch {
            return Err(Unready::Missing(missing));
        }
        if !missing.is_empty() {
            got(5_000_000);
        }
        std::fs::create_dir_all(&asked.out).unwrap();
        let config = asked.out.join("empyrean.toml");
        std::fs::write(&config, "[dat_overlay]\npath = \"own\"\n").unwrap();
        Ok(Joining {
            config,
            host: "127.0.0.1".into(),
            port: asked.port,
            end_of_retail: true,
            client: vec!["--era".into(), "eor".into()],
        })
    }

    fn serve(&self, _: &Path) -> Result<Box<dyn Serves>, String> {
        self.0.note("serve");
        self.0.server.store(true, Ordering::SeqCst);
        Ok(Box::new(Server {
            stage: Arc::clone(&self.0),
            said: vec![
                "INFO [main] The world is open".into(),
                "INFO command prompt ready".into(),
            ],
        }))
    }

    fn game(&self, switches: &[String], settings: &Path) -> Result<Box<dyn Runs>, String> {
        let at = settings.file_name().unwrap().to_str().unwrap();
        // The port is another each time.
        let switches = switches.iter().skip(2).map(|s| {
            let s = PathBuf::from(s);
            let s = if s.is_absolute() {
                s.file_name().unwrap().into()
            } else {
                s
            };
            s.to_str().unwrap().to_owned()
        });
        let switches: Vec<String> = switches.collect();
        self.0.note(format!("{at}: {}", switches.join(" ")));
        let broken = self.0.broken.load(Ordering::SeqCst);
        self.0.game.store(!broken, Ordering::SeqCst);
        Ok(Box::new(Game(Arc::clone(&self.0))))
    }
}

struct Game(Arc<Stage>);

impl Runs for Game {
    fn running(&mut self) -> bool {
        self.0.game.load(Ordering::SeqCst)
    }

    fn failed(&mut self) -> bool {
        self.0.broken.load(Ordering::SeqCst)
    }

    fn stop(&mut self) {
        self.0.note("close the game");
        self.0.game.store(false, Ordering::SeqCst);
    }

    fn leave(&mut self) {
        self.0.note("leave the game");
        self.0.game.store(false, Ordering::SeqCst);
    }
}

/// A character who says one thing.
pub fn thanks() -> Answered {
    Answered {
        version: CONVERSATION_VERSION,
        name: "Ada".into(),
        stands: true,
        steps: vec![Step {
            at: 0.0,
            deed: 0,
            line: None,
            heard: vec![Heard {
                how: How::Tells,
                who: "Ada".into(),
                text: "Thank you.".into(),
            }],
        }],
        undone: Vec::new(),
        ended: Ended::Done,
        quests: Vec::new(),
        items: Vec::new(),
        experience: 0,
        luminance: 0,
        level: (50, 50),
    }
}

struct Server {
    stage: Arc<Stage>,
    said: Vec<String>,
}

impl Server {
    /// The recipe in the file `at`, when a character can be made of it: one that isn't strong
    /// carries things worth a hundred together.
    fn order(&self, at: &str) -> Result<Order, String> {
        let order: Order = serde_json::from_slice(&std::fs::read(at).unwrap()).unwrap();
        let sum: u32 = order.items.iter().map(|i| i.class).sum();
        if sum > 100 && !self.stage.strong.load(Ordering::SeqCst) {
            return Err("it weighs more than it can carry".into());
        }
        Ok(order)
    }

    fn make(order: &Order, name: &str, to: &str) {
        let item = |i: &Item| MadeItem {
            name: format!("Thing {}", i.class),
            class: i.class,
            slot: 0,
            wield: String::new(),
            count: 1,
            gear: None,
        };
        let made = Made {
            version: MADE_VERSION,
            hash: order.hash.clone(),
            name: name.into(),
            id: 1,
            level: order.level,
            tier: 0,
            items: order.items.iter().map(item).collect(),
            burden: 0,
            capacity: 0,
            left_out: Vec::new(),
        };
        std::fs::write(to, serde_json::to_string(&made).unwrap()).unwrap();
    }

    fn character(&self, words: &[&str]) -> Result<&'static str, (&'static str, String)> {
        let mut people = self.stage.people.lock().unwrap();
        match words {
            ["preview", order, _] => match self.order(order) {
                Ok(_) => Ok("previewed."),
                Err(e) => Err(("not previewed", e)),
            },
            ["create", _, name, order, to] => {
                if people.iter().any(|p| p.0 == *name) {
                    return Err(("unchanged", format!("{name} is taken")));
                }
                let order = self.order(order).map_err(|e| ("unchanged", e))?;
                Self::make(&order, name, to);
                let things = order.items.iter().map(|i| i.class).collect();
                self.stage.note(format!("create {name} {things:?}"));
                people.push(((*name).to_owned(), things));
                Ok("created.")
            }
            ["apply", name, order, "-", to, "replace"] => {
                let who = people.iter_mut().find(|p| p.0 == *name);
                let who = who.ok_or(("unchanged", format!("there is no {name}")))?;
                let order = self.order(order).map_err(|e| ("unchanged", e))?;
                Self::make(&order, name, to);
                who.1 = order.items.iter().map(|i| i.class).collect();
                self.stage.note(format!("change {name} {:?}", who.1));
                Ok("updated.")
            }
            ["teleloc", name, cell, x, y, z, ..] => {
                if self.away() {
                    return Err(("not moved", format!("{name} is not in the world")));
                }
                self.stage.note(format!("put {name} {cell} {x} {y} {z}"));
                Ok("moved.")
            }
            _ => panic!("asked {words:?}"),
        }
    }

    fn talk(&self, asked: &str, answered: &str) -> String {
        let asked: Asked = serde_json::from_slice(&std::fs::read(asked).unwrap()).unwrap();
        self.stage.note(format!("talk with {}", asked.with));
        self.stage.asked.lock().unwrap().push(asked);
        let answer = self.stage.answers.lock().unwrap().pop();
        match answer.unwrap_or_else(|| Ok(thanks())) {
            Ok(answer) => {
                std::fs::write(answered, serde_json::to_string(&answer).unwrap()).unwrap();
                "INFO Conversation tried.".into()
            }
            Err(why) => format!("ERROR Conversation not tried: {why}"),
        }
    }

    fn away(&self) -> bool {
        once_more(&self.stage.away)
    }

    /// Whether the game's character is in the world: one that is gone without a word stays.
    fn there(&self) -> bool {
        match self.stage.game.load(Ordering::SeqCst) {
            true => !self.away(),
            false => once_more(&self.stage.stays),
        }
    }
}

/// Whether it is so once more, of the times that `left` says.
fn once_more(left: &AtomicU32) -> bool {
    left.try_update(Ordering::SeqCst, Ordering::SeqCst, |n| n.checked_sub(1))
        .is_ok()
}

impl Serves for Server {
    fn say(&mut self, line: &str) -> Result<(), String> {
        let line = line.replace('"', "");
        let words: Vec<&str> = line.split(' ').collect();
        let answer = match &words[..] {
            ["pop"] => {
                let there = usize::from(self.there());
                format!("Current world population: {there}")
            }
            ["accountcreate", ..] => "Account successfully created".into(),
            ["set-accountaccess", who, level] => {
                self.stage.note(format!("{who} is {level}"));
                format!("Account {who} updated with access rights set as {level}.")
            }
            ["playtest-character", words @ ..] => match self.character(words) {
                Ok(done) => format!("INFO Playtest character {done}"),
                Err((what, why)) => format!("ERROR Playtest character {what}: {why}"),
            },
            ["try-conversation", asked, answered] => self.talk(asked, answered),
            ["roll-treasure", id, times] => {
                self.stage.note(format!("roll {id} {times} times"));
                let n: usize = times.parse().unwrap();
                // Every other time a coin and two axes, and nothing in between.
                self.said.extend((1..=n).map(|i| match i % 2 {
                    1 => format!("INFO Treasure roll {i}: 1 x2 Short Axe; 99 Coin"),
                    _ => format!("INFO Treasure roll {i}: nothing"),
                }));
                format!("INFO Rolled treasure {id}: {times} time(s).")
            }
            _ => panic!("said {line}"),
        };
        self.said.push(answer);
        Ok(())
    }

    fn said(&self) -> usize {
        self.said.len()
    }

    fn from(&self, from: usize) -> Vec<String> {
        self.said[from.min(self.said.len())..].to_vec()
    }

    fn running(&mut self) -> bool {
        self.stage.server.load(Ordering::SeqCst)
    }

    fn stop(&mut self) {
        self.stage.note("stop the server");
        self.stage.server.store(false, Ordering::SeqCst);
    }
}
