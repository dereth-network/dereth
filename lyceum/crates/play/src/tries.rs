//! What a character of a month says and does to a player, and what a loot table of it gives, tried
//! without the game: the month is made ready as it is by now and served, and its server is asked. It
//! does as if a player had come up to the character, or something had died, and nothing of it is kept.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use dereth_progression::conversation::{Answered, Asked, Deed, Done, CONVERSATION_VERSION};
use dereth_progression::order::Item;

use crate::console::console_path;
use crate::open::{hear, make, Month, Not, READY};
use crate::play::{is_last, Rows, Stage};
use crate::programs::{Programs, Serves};
use crate::rolls::{ends, roll, rolled_from, Draw};
use crate::who::Who;

/// How long a month is served that nothing is asked of. Its world takes a second to open again.
const REST: Duration = Duration::from_secs(5 * 60);

/// How many months stay ready.
const KEPT: usize = 2;

/// What a player does with a character, and what they come with.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Talk {
    /// The character, by its class.
    pub with: u32,
    /// The player: the things of it are what they carry besides [`Talk::carries`].
    pub who: Who,
    /// The quests they have done, by name.
    pub quests: BTreeMap<String, Done>,
    pub carries: Vec<Item>,
    pub does: Vec<Deed>,
    /// What is left to chance falls the same way for the same number.
    pub luck: u32,
}

/// What is asked of a month's server.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Ask {
    /// What comes of a talk with a character.
    Talk(Talk),
    /// What the loot table with this number gives, so many times.
    Roll { table: u32, times: u32 },
}

/// What came of it.
#[derive(Clone, Debug)]
pub enum Answer {
    Talk(Arc<Answered>),
    /// What was made each time.
    Roll(Arc<Vec<Draw>>),
}

/// Something to try in a month.
pub struct Question {
    /// The world's file, and the month's id.
    pub world: PathBuf,
    pub month: String,
    pub rows: Rows,
    /// What writes the world's own artwork that isn't saved, if there is any.
    pub artwork: Option<Rows>,
    /// What tells the month as it is from what it was: only a month with another mark is made
    /// ready anew.
    pub mark: u64,
    pub asks: Ask,
    /// Whether data files that aren't on this computer may be downloaded.
    pub fetch: bool,
}

impl std::fmt::Debug for Question {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Question")
            .field("month", &self.month)
            .field("mark", &self.mark)
            .field("asks", &self.asks)
            .finish_non_exhaustive()
    }
}

/// How far what was asked is.
#[derive(Clone, Debug)]
pub struct Tried {
    /// The one it is about, by the number [`Tries::ask`] gave it.
    pub turn: u64,
    /// [`Stage::Meeting`] while it goes on, [`Stage::Idle`] once it was answered.
    pub stage: Stage,
    /// Since when it is at that stage.
    pub since: Instant,
    pub answer: Option<Answer>,
}

impl Tried {
    /// What came of the talk, when it was one and was answered.
    #[must_use]
    pub fn talk(&self) -> Option<&Arc<Answered>> {
        match &self.answer {
            Some(Answer::Talk(answer)) => Some(answer),
            _ => None,
        }
    }

    /// What the loot table gave, when it was one and was drawn.
    #[must_use]
    pub fn rolled(&self) -> Option<&Arc<Vec<Draw>>> {
        match &self.answer {
            Some(Answer::Roll(draws)) => Some(draws),
            _ => None,
        }
    }
}

impl Default for Tried {
    fn default() -> Self {
        Self {
            turn: 0,
            stage: Stage::Idle,
            since: Instant::now(),
            answer: None,
        }
    }
}

/// Tries what is asked, one at a time: of those that wait only the last. What it starts ends with it.
pub struct Tries {
    questions: Sender<(u64, Question)>,
    tried: Arc<Mutex<Tried>>,
    /// The number of the last that was asked.
    turn: Arc<AtomicU64>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl std::fmt::Debug for Tries {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Tries")
            .field("tried", &self.tried())
            .finish()
    }
}

impl Tries {
    /// Tries them with `programs`, the months kept in `folder`; `tell` is called whenever there is
    /// something new to see.
    #[must_use]
    pub fn new(
        programs: Arc<dyn Programs>,
        folder: PathBuf,
        tell: Arc<dyn Fn() + Send + Sync>,
    ) -> Self {
        let (questions, from) = channel();
        let tried = Arc::new(Mutex::new(Tried::default()));
        let turn = Arc::new(AtomicU64::new(0));
        let asker = Asker {
            programs,
            folder,
            tell,
            tried: Arc::clone(&tried),
            turn: Arc::clone(&turn),
            mine: 0,
            open: None,
            server: None,
        };
        let thread = std::thread::spawn(move || asker.run(&from));
        Self {
            questions,
            tried,
            turn,
            thread: Some(thread),
        }
    }

    /// Tries this, and no longer what is tried now. The number that [`Tried::turn`] has from there
    /// on.
    pub fn ask(&self, question: Question) -> u64 {
        let turn = self.turn.fetch_add(1, Ordering::SeqCst) + 1;
        let _ = self.questions.send((turn, question));
        turn
    }

    #[must_use]
    pub fn tried(&self) -> Tried {
        let tried = self.tried.lock().unwrap_or_else(PoisonError::into_inner);
        tried.clone()
    }
}

impl Drop for Tries {
    fn drop(&mut self) {
        // What is being made for nobody is given up.
        self.turn.fetch_add(1, Ordering::SeqCst);
        drop(std::mem::replace(&mut self.questions, channel().0));
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// A month that is ready.
struct Open {
    month: String,
    mark: u64,
    config: PathBuf,
}

struct Asker {
    programs: Arc<dyn Programs>,
    folder: PathBuf,
    tell: Arc<dyn Fn() + Send + Sync>,
    tried: Arc<Mutex<Tried>>,
    turn: Arc<AtomicU64>,
    mine: u64,
    open: Option<Open>,
    server: Option<Box<dyn Serves>>,
}

impl Asker {
    fn run(mut self, questions: &Receiver<(u64, Question)>) {
        loop {
            let next = if self.server.is_some() {
                questions.recv_timeout(REST)
            } else {
                questions.recv().map_err(|_| RecvTimeoutError::Disconnected)
            };
            match next {
                Ok((turn, question)) => {
                    self.mine = turn;
                    let end = match self.answer(question) {
                        Ok(answer) => (Stage::Idle, Some(answer)),
                        Err(Not::Wanted) => continue,
                        Err(Not::Ready(stage)) => (stage, None),
                    };
                    self.see(end);
                }
                Err(RecvTimeoutError::Timeout) => self.close(),
                Err(RecvTimeoutError::Disconnected) => break,
            }
        }
        self.close();
    }

    fn see(&self, (stage, answer): (Stage, Option<Answer>)) {
        let next = Tried {
            turn: self.mine,
            stage,
            since: Instant::now(),
            answer,
        };
        *self.tried.lock().unwrap_or_else(PoisonError::into_inner) = next;
        (self.tell)();
    }

    fn close(&mut self) {
        if let Some(mut server) = self.server.take() {
            server.stop();
        }
    }

    fn answer(&mut self, question: Question) -> Result<Answer, Not> {
        let (mine, turn) = (self.mine, Arc::clone(&self.turn));
        let wanted = move || is_last(mine, &turn);
        wanted()?;
        let Question {
            month, mark, asks, ..
        } = question;
        let is_open = |o: &Open| o.month == month && o.mark == mark;
        if !self.open.as_ref().is_some_and(is_open) {
            self.close();
            self.open = None;
            self.see((Stage::Writing, None));
            let programs = Arc::clone(&self.programs);
            let wants = Month {
                world: question.world,
                id: month.clone(),
                rows: question.rows,
                artwork: question.artwork,
                fetch: question.fetch,
            };
            let (ready, _) = make(
                &*programs,
                (&self.folder, KEPT),
                wants,
                &wanted,
                &|stage| self.see((stage, None)),
                &|_| {},
            )?;
            self.open = Some(Open {
                month: month.clone(),
                mark,
                config: ready.config,
            });
        }
        if !self.server.as_mut().is_some_and(|s| s.running()) {
            self.close();
            self.see((Stage::Serving, None));
            // One that doesn't come up is made anew the next time.
            let Some(open) = self.open.take() else {
                return Err(Not::Wanted);
            };
            let mut server = self.programs.serve(&open.config)?;
            match hear(&mut *server, 0, &[READY], &wanted) {
                Ok(_) => {}
                Err(not) => {
                    server.stop();
                    if matches!(not, Not::Wanted) {
                        self.open = Some(open);
                    }
                    return Err(not);
                }
            }
            (self.open, self.server) = (Some(open), Some(server));
        }
        self.see((Stage::Meeting, None));
        let Some(server) = &mut self.server else {
            return Err(Not::Wanted);
        };
        let from = server.said();
        // It is over in a moment, and only then can the next be asked.
        let answer = match asks {
            Ask::Talk(talk) => {
                let notes = self.folder.join(&month).join("who");
                server.say(&talk.question(&notes)?)?;
                let line = hear(&mut **server, from, &ANSWERS, &|| Ok(()))?;
                Answer::Talk(Arc::new(answer(&notes, &line)?))
            }
            Ask::Roll { table, times } => {
                server.say(&roll(table, times))?;
                let ends = ends(table);
                let ends = ends.each_ref().map(String::as_str);
                hear(&mut **server, from, &ends, &|| Ok(()))?;
                let rolled = rolled_from(&server.from(from), table);
                let rolled = rolled.unwrap_or_else(|| Err("it said nothing of it".to_owned()));
                Answer::Roll(Arc::new(rolled?))
            }
        };
        wanted()?;
        Ok(answer)
    }
}

/// What a server says once it has tried a talk, and when it can't.
pub const ANSWERS: [&str; 2] = ["Conversation tried.", "Conversation not tried: "];

/// The answer a server has left in the folder `notes` to the talk asked there, when it says `line`
/// of it.
///
/// # Errors
/// Why it wasn't tried, or an answer that can't be read.
pub fn answer(notes: &Path, line: &str) -> Result<Answered, String> {
    if let Some((_, why)) = line.split_once(ANSWERS[1]) {
        return Err(why.trim().to_owned());
    }
    let file = notes.join(ANSWERED);
    let text = std::fs::read(&file).map_err(|e| format!("{}: {e}", file.display()))?;
    serde_json::from_slice(&text).map_err(|e| format!("couldn't read the server's response: {e}"))
}

/// The files a talk is asked and answered in.
const ASKED: &str = "asked.json";
const ANSWERED: &str = "answered.json";

impl Talk {
    /// Writes the talk down in the folder `notes`: what a server is told at its console to try it.
    ///
    /// # Errors
    /// A kind of player there isn't, or a folder that can't be written.
    pub fn question(self, notes: &Path) -> Result<String, String> {
        let said = |e: std::io::Error| format!("{}: {e}", notes.display());
        std::fs::create_dir_all(notes).map_err(said)?;
        let [asked, answered] = [ASKED, ANSWERED].map(|n| notes.join(n));
        let text = serde_json::to_string(&self.asked()?).map_err(|e| e.to_string())?;
        std::fs::write(&asked, text).map_err(said)?;
        let [asked, answered] = [asked, answered].map(|f| console_path(&f));
        Ok(format!("try-conversation {asked} {answered}"))
    }

    /// What the server is asked.
    fn asked(self) -> Result<Asked, String> {
        Ok(Asked {
            version: CONVERSATION_VERSION,
            with: self.with,
            player: self.who.order(&self.who.along())?,
            quests: self.quests,
            carries: self.carries,
            does: self.does,
            luck: self.luck,
        })
    }
}
