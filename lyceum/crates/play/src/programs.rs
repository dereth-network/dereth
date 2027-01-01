//! The three programs a month is played with: the server's import tool, the server, and the game.

use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Child, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::console::{hidden, Console};
use crate::ready::{
    asks_end_of_retail, heard, heard_end_of_retail, switches, Hosting, Joining, Tally, Unready,
};

/// How long the game has to leave before it is ended for it.
const LEAVE: Duration = Duration::from_secs(10);

/// A server that runs.
pub trait Serves: Send {
    /// Says `line` at its console.
    ///
    /// # Errors
    /// It takes no more.
    fn say(&mut self, line: &str) -> Result<(), String>;
    /// How many lines it has said.
    fn said(&self) -> usize;
    /// Its lines from line `from` on.
    fn from(&self, from: usize) -> Vec<String>;
    fn running(&mut self) -> bool;
    /// Ends it at once, the characters kept.
    fn stop(&mut self);
}

/// The game, running.
pub trait Runs: Send {
    fn running(&mut self) -> bool;
    /// Whether it ended by itself with an error, rather than being closed.
    fn failed(&mut self) -> bool;
    /// Ends it at once.
    fn stop(&mut self);
    /// Has it leave as its player would, the character logged off and its settings saved.
    fn leave(&mut self);
}

/// What the programs do.
pub trait Programs: Send + Sync {
    /// Whether this computer has the end-of-retail data files, which the game draws its interface
    /// from, or gets them with the month `month` of the world whose file is `world`. It is known
    /// at once, before anything of the month is, and is what [`Joining::end_of_retail`] says later.
    ///
    /// # Errors
    /// Why it can't be told.
    fn end_of_retail(&self, world: &Path, month: &str) -> Result<bool, String>;
    /// Makes a month ready, unless `stopped` says that nobody waits for it any more; `got` is told
    /// how many bytes are downloaded.
    ///
    /// # Errors
    /// What is missing, or why it isn't ready.
    fn host(
        &self,
        asked: &Hosting,
        stopped: &dyn Fn() -> bool,
        got: &dyn Fn(u64),
    ) -> Result<Joining, Unready>;
    /// Starts the server on the configuration `config`.
    ///
    /// # Errors
    /// It doesn't start.
    fn serve(&self, config: &Path) -> Result<Box<dyn Serves>, String>;
    /// Starts the game with its `switches`; what it keeps for its player is in `settings`.
    ///
    /// # Errors
    /// It doesn't start.
    fn game(&self, switches: &[String], settings: &Path) -> Result<Box<dyn Runs>, String>;
}

/// The programs as they are on this computer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ways {
    pub import: PathBuf,
    pub server: PathBuf,
    /// The program that is the game, and the switches that make it that.
    pub game: (PathBuf, Vec<String>),
    /// Where the game's data files and the captures of them are looked for besides where the
    /// import tool looks.
    pub files: Vec<PathBuf>,
    /// Where what is downloaded of them stays, when that isn't the import tool's own folder.
    pub keep: Option<PathBuf>,
}

impl Programs for Ways {
    fn end_of_retail(&self, world: &Path, month: &str) -> Result<bool, String> {
        let keep = self.keep.as_deref();
        let tool = hidden(&self.import)
            .args(asks_end_of_retail((world, month), &self.files, keep))
            .stdin(Stdio::null())
            .output()
            .map_err(|e| format!("{}: {e}", self.import.display()))?;
        let [said, complained] =
            [tool.stdout, tool.stderr].map(|o| String::from_utf8_lossy(&o).into_owned());
        heard_end_of_retail(tool.status.success(), &said, &complained)
    }

    fn host(
        &self,
        asked: &Hosting,
        stopped: &dyn Fn() -> bool,
        got: &dyn Fn(u64),
    ) -> Result<Joining, Unready> {
        let why = |e: std::io::Error| Unready::Why(format!("{}: {e}", self.import.display()));
        let mut tool = hidden(&self.import)
            .args(switches(asked, &self.files, self.keep.as_deref()))
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(why)?;
        let (out, err) = (tool.stdout.take(), tool.stderr.take());
        let bytes = Arc::new(AtomicU64::new(0));
        let all = |from: Option<Box<dyn Read + Send>>| {
            let bytes = Arc::clone(&bytes);
            std::thread::spawn(move || {
                let (mut all, mut tally) = (String::new(), Tally::default());
                let lines = from.map(|f| BufReader::new(f).split(b'\n'));
                for line in lines.into_iter().flatten().map_while(Result::ok) {
                    let line = String::from_utf8_lossy(&line);
                    if let Some(now) = tally.hear(&line) {
                        bytes.store(now, Ordering::Relaxed);
                    }
                    all.push_str(&line);
                    all.push('\n');
                }
                all
            })
        };
        let out = all(out.map(|o| Box::new(o) as _));
        let err = all(err.map(|e| Box::new(e) as _));
        let mut told = 0;
        let ended = loop {
            let now = bytes.load(Ordering::Relaxed);
            if now != told {
                told = now;
                got(now);
            }
            if let Some(ended) = tool.try_wait().map_err(why)? {
                break ended;
            }
            if stopped() {
                let _ = tool.kill();
            }
            std::thread::sleep(Duration::from_millis(20));
        };
        let (out, err) = (
            out.join().unwrap_or_default(),
            err.join().unwrap_or_default(),
        );
        heard(ended.success(), &out, &err)
    }

    fn serve(&self, config: &Path) -> Result<Box<dyn Serves>, String> {
        let dir = config.parent().ok_or("the server's folder wasn't found")?;
        Ok(Box::new(Console::start(&self.server, config, dir)?))
    }

    fn game(&self, switches: &[String], settings: &Path) -> Result<Box<dyn Runs>, String> {
        let (program, first) = &self.game;
        std::fs::create_dir_all(settings).map_err(|e| format!("{}: {e}", settings.display()))?;
        let game = hidden(program)
            .args(first)
            .args(switches)
            .env("DERETH_SETTINGS_DIR", settings)
            // The test ends with its window, so the game is not among those left playing.
            .env("DERETH_SESSIONS_DIR", "none")
            // It leaves once this end is gone, and so when this program is.
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("{}: {e}", program.display()))?;
        Ok(Box::new(Game(game)))
    }
}

impl Serves for Console {
    fn say(&mut self, line: &str) -> Result<(), String> {
        self.command(line)
    }

    fn said(&self) -> usize {
        self.len()
    }

    fn from(&self, from: usize) -> Vec<String> {
        Self::from(self, from)
    }

    fn running(&mut self) -> bool {
        Self::running(self)
    }

    fn stop(&mut self) {
        Self::stop(self);
    }
}

/// The game's program. It leaves by itself when this is gone.
struct Game(Child);

impl Runs for Game {
    fn running(&mut self) -> bool {
        matches!(self.0.try_wait(), Ok(None))
    }

    fn failed(&mut self) -> bool {
        matches!(self.0.try_wait(), Ok(Some(ended)) if !ended.success())
    }

    fn stop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }

    fn leave(&mut self) {
        drop(self.0.stdin.take());
        let start = Instant::now();
        while self.running() && start.elapsed() < LEAVE {
            std::thread::sleep(Duration::from_millis(10));
        }
        self.stop();
    }
}
