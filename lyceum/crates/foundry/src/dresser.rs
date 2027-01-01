//! What a server makes of a weenie's look, asked of the server's own tools.
//!
//! What a creature wears of what it wields, the order its pieces go over each other, and the
//! description that gives are the server's rules. So a [`Dresser`] keeps `empyrean-import looks`
//! running beside Lyceum and asks it: a look goes out as its weenie's rows have it, and what comes
//! back is what a player would be sent. Lyceum reads the data files and sends the program each
//! record it lacks, so both see the same ones, a pack's own and unsaved ones among them.
//!
//! **It never holds up who asks.** [`Dresser::ask`] says what is known now and leaves the rest to
//! a thread of its own; of the questions waiting for one place, only the newest is asked. A thread
//! that has nothing better to do waits for its answer with [`Dresser::wait`].
//!
//! **No record is out of date.** Each goes out with a stamp of its bytes, and an answer names the
//! stamps of the records it was made from. Where one is not what the files hold now, the record
//! goes out again and so does the question.
//!
//! **Without the program** (none beside Lyceum, or one too old to answer) every question is
//! answered with [`Reply::NoServer`], and a look is drawn as [`crate::looks::plain`] has it. A
//! program that stops is started again once. It ends when Lyceum does, however that ends: its
//! input closes.

use std::collections::{BTreeMap, HashMap, VecDeque};
use std::io::{self, BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use base64::engine::general_purpose::STANDARD;
use base64::Engine as _;
use dereth_animation::parts::ObjDesc;
use dereth_dat::{DbType, RetailDatStore};
use dereth_primitives::{ContainerEra, DataId};
use dereth_rules::appearance::{Look, LookFiles as _, Wield};
use dereth_scene::preview::build_obj_desc;
use serde::Deserialize;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

use crate::looks::{plain, DatFiles};

/// The form of the questions and answers this asks in.
const FORM: u64 = 1;

/// How many answers are kept before they are all let go and asked again as they are wanted.
const KEPT: usize = 8192;

/// How many times one question goes back for records before it is given up: each round brings
/// those the last one named, and no look names records more than a few deep.
const ROUNDS: usize = 16;

/// The records of the data files a look is worked out with: a store's, and those read in the
/// place of its own. Each is numbered apart from every other, so that an answer is known by the
/// files it was made from.
#[derive(Clone)]
pub struct Records {
    store: Arc<RetailDatStore>,
    over: Arc<BTreeMap<u32, Arc<[u8]>>>,
    number: u64,
}

impl std::fmt::Debug for Records {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Records")
            .field("number", &self.number)
            .field("over", &self.over.len())
            .finish_non_exhaustive()
    }
}

impl Records {
    #[must_use]
    pub fn new(store: Arc<RetailDatStore>) -> Self {
        Self::with(store, BTreeMap::new())
    }

    /// `store`'s, with `over` in the place of its own.
    #[must_use]
    pub fn with(store: Arc<RetailDatStore>, over: BTreeMap<u32, Arc<[u8]>>) -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        Self {
            store,
            over: Arc::new(over),
            number: NEXT.fetch_add(1, Ordering::Relaxed),
        }
    }

    #[must_use]
    pub fn store(&self) -> &Arc<RetailDatStore> {
        &self.store
    }

    /// The bytes of record `id`, of the kind `kind`.
    #[must_use]
    pub fn read(&self, kind: DbType, id: u32) -> Option<Vec<u8>> {
        match self.over.get(&id) {
            Some(b) => Some(b.to_vec()),
            None => self.store.read_typed(kind, DataId(id)).ok(),
        }
    }

    /// Record `id` of those a look reads, as it is sent: its stamp and the line.
    fn sent(&self, id: u32) -> (String, Value) {
        let kind = match id >> 24 {
            0x02 => Some(DbType::Setup),
            0x0E => Some(DbType::CharGen),
            0x0F => Some(DbType::PalSet),
            0x10 => Some(DbType::Clothing),
            _ => None,
        };
        let bytes = kind.and_then(|k| self.read(k, id));
        let layout = match self.store.era_of(DataId(id)) {
            ContainerEra::Modern => "modern",
            ContainerEra::Classic => "classic",
        };
        let stamp = match &bytes {
            None => "none".to_owned(),
            Some(b) => {
                let sum: String = Sha256::digest(b)
                    .iter()
                    .take(16)
                    .map(|b| format!("{b:02x}"))
                    .collect();
                format!("{layout}-{sum}")
            }
        };
        let bytes = bytes.map(|b| STANDARD.encode(b));
        let line = json!({"record": {"id": id, "stamp": stamp, "layout": layout, "bytes": bytes}});
        (stamp, line)
    }
}

/// A look as it is asked: what its weenie's rows say of it, and what its create list always
/// wields, in the list's order.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Question {
    pub look: Look,
    pub wields: Vec<Wield>,
}

impl Question {
    /// Its line, as question `n`.
    fn line(&self, n: u64) -> Value {
        let l = &self.look;
        // A number as text arrives as the number it was.
        let text = |v: Option<f64>| v.map(|v| v.to_string());
        let wields: Vec<Value> = self
            .wields
            .iter()
            .map(|w| {
                json!({
                    "weenie_type": w.weenie_type,
                    "item_type": w.item_type,
                    "locations": w.locations,
                    "coverage": w.coverage,
                    "top_layer": w.top_layer,
                    "armor_level": w.armor_level,
                    "setup": w.setup,
                    "clothing_base": w.clothing_base,
                    "palette_template": w.palette_template,
                    "shade": text(w.shade),
                    "row": w.row.map(|r| json!([
                        r.palette,
                        f64::from(r.shade).to_string(),
                        r.treasure,
                    ])),
                })
            })
            .collect();
        json!({"ask": {
            "ask": n,
            "weenie_type": l.weenie_type,
            "setup": l.setup,
            "clothing_base": l.clothing_base,
            "palette_template": l.palette_template,
            "shade": text(l.shade),
            "palette_base": l.palette_base,
            "head": l.head,
            "hair_style": l.hair_style,
            "heritage": l.heritage,
            "gender": l.gender,
            "heritage_name": l.heritage_name,
            "sex": l.sex,
            "hair_palette": l.hair_palette,
            "skin_palette": l.skin_palette,
            "eyes_palette": l.eyes_palette,
            "eyes": l.eyes,
            "nose": l.nose,
            "mouth": l.mouth,
            "parts": l.own.parts,
            "textures": l.own.textures,
            "palettes": l.own.palettes,
            "wields": wields,
        }})
    }
}

/// A piece a creature wears: which of what it wields it is, where it is worn, and the color
/// scheme and shade it shows, which are not always those asked for.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Piece {
    pub wield: usize,
    pub location: u32,
    /// `None` for a piece whose clothing has no schemes.
    pub scheme: Option<u32>,
    pub shade: f64,
}

/// A look as a server has it.
#[derive(Debug, Clone, PartialEq)]
pub struct Answer {
    /// What a creature wears, in the order it puts the pieces on.
    pub worn: Vec<Piece>,
    /// The body whose clothing its pieces are taken from where they have none for its own.
    pub clothed_as: u32,
    /// The color scheme its own clothing look is in.
    pub scheme: Option<u32>,
    /// The description sent for it, as the client has it once it has read it.
    pub description: ObjDesc,
}

/// What is known of a look.
#[derive(Debug, Clone, PartialEq)]
pub enum Reply {
    Here(Arc<Answer>),
    /// It is being asked.
    Waiting,
    /// No server's tools answer.
    NoServer,
}

impl Reply {
    /// The answer, if it is here.
    #[must_use]
    pub fn here(self) -> Option<Arc<Answer>> {
        match self {
            Self::Here(a) => Some(a),
            _ => None,
        }
    }
}

/// Why no server's tools answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Missing {
    /// None are beside Lyceum, or those there are too old to.
    NotThere,
    /// They stopped, twice.
    Stopped,
}

/// What a question is known by: the files it is asked of, and what it says.
type Key = (u64, String);

struct Job {
    slot: String,
    key: Key,
    question: Question,
    records: Records,
}

#[derive(Default)]
struct State {
    queue: VecDeque<Job>,
    /// The question being asked.
    asking: Option<Key>,
    /// Each answer; `None` for a question that got none.
    answers: HashMap<Key, Option<Arc<Answer>>>,
    missing: Option<Missing>,
    /// Counts the questions answered or given up.
    done: u64,
    ended: bool,
    started: bool,
}

struct Shared {
    state: Mutex<State>,
    /// A question was queued, an answer came, or it ended.
    changed: Condvar,
    /// Called once for each answer that came.
    wake: Mutex<Option<Box<dyn Fn() + Send>>>,
}

impl Shared {
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Opens what answers the questions.
type Open = Box<dyn Fn() -> io::Result<Link> + Send>;

/// The two ends of what answers.
struct Link {
    write: Box<dyn Write + Send>,
    read: Box<dyn BufRead + Send>,
    child: Option<Child>,
}

impl Drop for Link {
    fn drop(&mut self) {
        // Its input closed, the program ends by itself.
        self.write = Box::new(io::sink());
        if let Some(mut c) = self.child.take() {
            let _ = c.wait();
        }
    }
}

/// What a test has in the place of the server's tools.
type StandIn = fn(&Question, &Records) -> Answer;

/// Asks the server's tools what they make of a look. See the module.
pub struct Dresser {
    stand_in: Option<StandIn>,
    shared: Arc<Shared>,
    open: Mutex<Option<Open>>,
}

impl std::fmt::Debug for Dresser {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let s = self.shared.state();
        f.debug_struct("Dresser")
            .field("waiting", &s.queue.len())
            .field("answers", &s.answers.len())
            .field("missing", &s.missing)
            .finish_non_exhaustive()
    }
}

impl Default for Dresser {
    /// One no server's tools answer.
    fn default() -> Self {
        Self::of(None)
    }
}

impl Drop for Dresser {
    fn drop(&mut self) {
        self.shared.state().ended = true;
        self.shared.changed.notify_all();
    }
}

impl Dresser {
    /// One that asks `program`, the server's `empyrean-import`; `None` where there is none.
    #[must_use]
    pub fn new(program: Option<PathBuf>) -> Self {
        Self::of(program.map(|p| -> Open { Box::new(move || start(&p)) }))
    }

    /// A test's, which needs no program: everything that is wielded is worn, as its row has it.
    #[doc(hidden)]
    #[must_use]
    pub fn wearing_all() -> Self {
        let mut d = Self::default();
        d.shared.state().missing = None;
        d.stand_in = Some(wears_all);
        d
    }

    fn of(open: Option<Open>) -> Self {
        let state = State {
            missing: open.is_none().then_some(Missing::NotThere),
            ..State::default()
        };
        Self {
            shared: Arc::new(Shared {
                state: Mutex::new(state),
                changed: Condvar::new(),
                wake: Mutex::new(None),
            }),
            open: Mutex::new(open),
            stand_in: None,
        }
    }

    /// Has `f` called, on a thread of this one's, whenever an answer comes.
    pub fn on_answer(&self, f: impl Fn() + Send + 'static) {
        *self
            .shared
            .wake
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = Some(Box::new(f));
    }

    /// Why no answer will come; `None` while they do.
    #[must_use]
    pub fn missing(&self) -> Option<Missing> {
        self.shared.state().missing
    }

    /// How many questions have been answered or given up.
    #[must_use]
    pub fn done(&self) -> u64 {
        self.shared.state().done
    }

    /// Whether nothing waits for an answer.
    #[must_use]
    pub fn idle(&self) -> bool {
        let s = self.shared.state();
        s.queue.is_empty() && s.asking.is_none()
    }

    /// What is known of `question` with the files `records`, asked for the place `slot`: a
    /// question of the same place that still waits its turn is asked no more.
    pub fn ask(&self, slot: &str, question: &Question, records: &Records) -> Reply {
        if let Some(f) = &self.stand_in {
            return Reply::Here(Arc::new(f(question, records)));
        }
        let key = (records.number, question.line(0).to_string());
        let mut s = self.shared.state();
        if let Some(a) = s.answers.get(&key) {
            return a.clone().map_or(Reply::NoServer, Reply::Here);
        }
        if s.missing.is_some() {
            return Reply::NoServer;
        }
        if s.asking.as_ref() == Some(&key) {
            s.queue.retain(|j| j.slot != slot);
            return Reply::Waiting;
        }
        let job = Job {
            slot: slot.to_owned(),
            key,
            question: question.clone(),
            records: records.clone(),
        };
        match s.queue.iter_mut().find(|j| j.slot == slot) {
            Some(j) if j.key == job.key => return Reply::Waiting,
            Some(j) => *j = job,
            None => s.queue.push_back(job),
        }
        if !s.started {
            s.started = true;
            let open = self
                .open
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .take();
            let shared = Arc::clone(&self.shared);
            let thread = open.and_then(|open| {
                std::thread::Builder::new()
                    .name("lyceum looks".into())
                    .spawn(move || run(&shared, &open))
                    .ok()
            });
            if thread.is_none() {
                s.missing = Some(Missing::NotThere);
                s.queue.clear();
                return Reply::NoServer;
            }
        }
        drop(s);
        self.shared.changed.notify_all();
        Reply::Waiting
    }

    /// The answer to `question`, waited for; `None` where none comes. For a thread nothing waits
    /// for.
    #[must_use]
    pub fn wait(&self, slot: &str, question: &Question, records: &Records) -> Option<Arc<Answer>> {
        loop {
            let before = self.done();
            match self.ask(slot, question, records) {
                Reply::Here(a) => return Some(a),
                Reply::NoServer => return None,
                Reply::Waiting => {}
            }
            let s = self.shared.state();
            let same = |s: &mut State| s.done == before && s.missing.is_none();
            drop(
                self.shared
                    .changed
                    .wait_while(s, same)
                    .unwrap_or_else(PoisonError::into_inner),
            );
        }
    }

    /// Waits until nothing waits for an answer, or `most` has gone by.
    pub fn settle(&self, most: Duration) {
        let s = self.shared.state();
        let busy =
            |s: &mut State| s.missing.is_none() && (!s.queue.is_empty() || s.asking.is_some());
        drop(self.shared.changed.wait_timeout_while(s, most, busy));
    }
}

/// `q` in its clothing look, and over it every piece it wields, in the list's order, in its row's
/// color and shade.
fn wears_all(q: &Question, records: &Records) -> Answer {
    let files = DatFiles::of(records.clone());
    let object = Look {
        weenie_type: 1,
        ..q.look.clone()
    };
    let mut description = plain(&object, &files);
    // The body's own palette, which the pieces' colors are laid over.
    if description.palette_id.0 == 0 {
        description.palette_id = DataId(0x0400_007E);
    }
    let worn: Vec<Piece> = q
        .wields
        .iter()
        .enumerate()
        .filter_map(|(wield, w)| {
            let row = w.row?;
            let named = u32::try_from(row.palette).ok().filter(|p| *p > 0);
            let scheme = named.or(w.palette_template.and_then(|p| u32::try_from(p).ok()));
            let own = w.shade.unwrap_or(0.0);
            let shade = if row.treasure { own } else { row.shade.into() };
            build_obj_desc(
                &*files.clothing(w.clothing_base?)?,
                DataId(q.look.setup?),
                scheme.unwrap_or(0),
                shade,
                &mut |set| files.palette_set(set.0).into_iter().map(DataId).collect(),
                &mut description,
            );
            Some(Piece {
                wield,
                location: w.locations.unwrap_or(0),
                scheme,
                shade,
            })
        })
        .collect();
    Answer {
        worn,
        clothed_as: q.look.setup.unwrap_or(0),
        scheme: q.look.palette_template.and_then(|p| u32::try_from(p).ok()),
        description,
    }
}

/// Starts `program`'s looks.
fn start(program: &Path) -> io::Result<Link> {
    let mut cmd = Command::new(program);
    cmd.arg("looks")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // No console window of its own.
        cmd.creation_flags(0x0800_0000);
    }
    let mut child = cmd.spawn()?;
    let ends: Option<(ChildStdin, ChildStdout)> = child.stdin.take().zip(child.stdout.take());
    let (write, read) = ends.ok_or_else(|| io::Error::other("no pipes"))?;
    Ok(Link {
        write: Box::new(write),
        read: Box::new(BufReader::new(read)),
        child: Some(child),
    })
}

/// A line of the program's.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Line {
    Looks(u64),
    Needs { ask: u64, records: Vec<u32> },
    Answer(Box<Answered>),
    Problem(serde::de::IgnoredAny),
}

#[derive(Debug, Deserialize)]
struct Answered {
    ask: u64,
    worn: Vec<Worn>,
    clothed_as: u32,
    scheme: Option<u32>,
    description: Description,
    read: BTreeMap<u32, String>,
}

#[derive(Debug, Deserialize)]
struct Worn {
    wield: usize,
    location: u32,
    scheme: Option<u32>,
    shade: String,
}

#[derive(Debug, Deserialize)]
struct Description {
    palette: u32,
    subpalettes: Vec<(u32, u8, u8)>,
    textures: Vec<(u8, u32, u32)>,
    parts: Vec<(u8, u32)>,
}

impl Description {
    /// The description as the client has it once it has read it.
    fn read(&self) -> ObjDesc {
        let ranges = self.subpalettes.iter();
        crate::looks::description(
            self.palette,
            ranges.map(|(p, offset, length)| (*p, u32::from(*offset), u32::from(*length))),
            self.textures.iter().copied(),
            self.parts.iter().copied(),
        )
    }
}

impl Answered {
    fn answer(&self) -> Answer {
        Answer {
            worn: self
                .worn
                .iter()
                .map(|w| Piece {
                    wield: w.wield,
                    location: w.location,
                    scheme: w.scheme,
                    shade: w.shade.parse().unwrap_or(0.0),
                })
                .collect(),
            clothed_as: self.clothed_as,
            scheme: self.scheme,
            description: self.description.read(),
        }
    }
}

/// One run of the program, and the stamps of the files' records as they were sent or found.
struct Talk {
    link: Link,
    asked: u64,
    /// The stamp of each record looked at in the files numbered so, which are those last asked of.
    stamps: (u64, HashMap<u32, String>),
}

impl Talk {
    /// Opens one and hears that it answers in the form asked.
    fn open(open: &Open) -> io::Result<Self> {
        let mut t = Self {
            link: open()?,
            asked: 0,
            stamps: (u64::MAX, HashMap::new()),
        };
        match t.hear()? {
            Line::Looks(FORM) => Ok(t),
            l => Err(io::Error::other(format!("{l:?}"))),
        }
    }

    fn say(&mut self, v: &Value) -> io::Result<()> {
        let mut line = v.to_string();
        line.push('\n');
        self.link.write.write_all(line.as_bytes())?;
        self.link.write.flush()
    }

    fn hear(&mut self) -> io::Result<Line> {
        let mut line = String::new();
        if self.link.read.read_line(&mut line)? == 0 {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        Ok(serde_json::from_str(&line)?)
    }

    fn send(&mut self, records: &Records, id: u32) -> io::Result<()> {
        let (stamp, line) = records.sent(id);
        self.stamps.1.insert(id, stamp);
        self.say(&line)
    }

    /// The answer to `q`; `None` for a question that gets none.
    fn answer(&mut self, q: &Question, records: &Records) -> io::Result<Option<Answer>> {
        if self.stamps.0 != records.number {
            self.stamps = (records.number, HashMap::new());
        }
        self.asked += 1;
        self.say(&q.line(self.asked))?;
        for _ in 0..ROUNDS {
            match self.hear()? {
                Line::Needs { ask, records: ids } if ask == self.asked => {
                    for id in ids {
                        self.send(records, id)?;
                    }
                }
                Line::Answer(a) if a.ask == self.asked => {
                    let mut old = Vec::new();
                    for (id, stamp) in &a.read {
                        let now = self
                            .stamps
                            .1
                            .entry(*id)
                            .or_insert_with(|| records.sent(*id).0);
                        if now != stamp {
                            old.push(*id);
                        }
                    }
                    if old.is_empty() {
                        return Ok(Some(a.answer()));
                    }
                    for id in old {
                        self.send(records, id)?;
                    }
                    self.asked += 1;
                    self.say(&q.line(self.asked))?;
                }
                Line::Problem(_) => return Ok(None),
                l => return Err(io::Error::other(format!("{l:?}"))),
            }
        }
        // It still goes back for more: what it says next is not for the next question.
        Err(io::Error::other("no answer"))
    }
}

/// Asks what is queued, until it ends.
fn run(shared: &Shared, open: &Open) {
    let mut talk = Talk::open(open).ok();
    // Whether it was started again already.
    let mut again = false;
    if talk.is_none() {
        give_up(shared, Missing::NotThere);
        return;
    }
    loop {
        let job = {
            let s = shared.state();
            let mut s = shared
                .changed
                .wait_while(s, |s| s.queue.is_empty() && !s.ended)
                .unwrap_or_else(PoisonError::into_inner);
            if s.ended {
                return;
            }
            let Some(job) = s.queue.pop_front() else {
                continue;
            };
            s.asking = Some(job.key.clone());
            job
        };
        let answer = loop {
            let said = match &mut talk {
                Some(t) => t.answer(&job.question, &job.records),
                None => Err(io::ErrorKind::BrokenPipe.into()),
            };
            match said {
                Ok(a) => break a,
                Err(_) if !again => {
                    again = true;
                    drop(talk.take());
                    talk = Talk::open(open).ok();
                }
                Err(_) => {
                    give_up(shared, Missing::Stopped);
                    return;
                }
            }
        };
        {
            let mut s = shared.state();
            if s.answers.len() >= KEPT {
                s.answers.clear();
            }
            s.answers.insert(job.key, answer.map(Arc::new));
            s.asking = None;
            s.done += 1;
        }
        shared.changed.notify_all();
        call(shared);
    }
}

fn call(shared: &Shared) {
    let wake = shared.wake.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(f) = &*wake {
        f();
    }
}

/// No answer comes any more: what waits for one is told.
fn give_up(shared: &Shared, why: Missing) {
    {
        let mut s = shared.state();
        s.missing = Some(why);
        s.queue.clear();
        s.asking = None;
        s.done += 1;
    }
    shared.changed.notify_all();
    call(shared);
}

#[cfg(test)]
mod tests {
    //! Behaviour: none (tooling: how the world builder asks the server's tools for a look)
    use std::sync::mpsc;

    use super::*;

    const BODY: u32 = 0x0200_0001;

    /// The files: nothing of their own, and the setup [`BODY`] of the bytes `body`.
    fn records(store: &Arc<RetailDatStore>, body: &[u8]) -> Records {
        Records::with(Arc::clone(store), [(BODY, body.into())].into())
    }

    fn store() -> Arc<RetailDatStore> {
        let dir = dereth_dat::testing::ScratchDir::new("dresser").unwrap();
        for (name, block) in [("portal.dat", 0x400), ("cell.dat", 0x100)] {
            let none = dereth_dat::testing::classic_container(block, 1, &[]);
            std::fs::write(dir.path().join(name), none).unwrap();
        }
        Arc::new(RetailDatStore::open_classic_dir(dir.path()).unwrap())
    }

    fn of_setup(setup: u32) -> Question {
        let look = Look {
            setup: Some(setup),
            ..Look::default()
        };
        Question {
            look,
            wields: Vec::new(),
        }
    }

    /// A dresser whose program is `program`, run on a thread of its own: given each line it is
    /// sent, it says what it answers, or `None` to stop.
    fn asks(
        program: impl Fn(usize) -> Box<dyn FnMut(Value) -> Option<Vec<Value>> + Send> + Send + 'static,
    ) -> Dresser {
        let runs = AtomicU64::new(0);
        Dresser::of(Some(Box::new(move || {
            let run = usize::try_from(runs.fetch_add(1, Ordering::Relaxed)).unwrap();
            let mut answers = program(run);
            let (to_read, to_write) = io::pipe()?;
            let (from_read, mut from_write) = io::pipe()?;
            std::thread::spawn(move || {
                writeln!(from_write, "{}", json!({"looks": FORM})).unwrap();
                for line in BufReader::new(to_read).lines() {
                    let line = serde_json::from_str(&line.unwrap()).unwrap();
                    let Some(said) = answers(line) else { return };
                    for v in said {
                        // Nobody may be listening any more.
                        let _ = writeln!(from_write, "{v}");
                    }
                }
            });
            Ok(Link {
                write: Box::new(to_write),
                read: Box::new(BufReader::new(from_read)),
                child: None,
            })
        })))
    }

    /// The answer to question `n`, read from the record `stamp`, which names the part `part`.
    fn answer(n: &Value, stamp: &Value, part: u64) -> Value {
        json!({"answer": {
            "ask": n, "worn": [], "clothed_as": BODY, "scheme": null,
            "description": {
                "palette": 0, "subpalettes": [], "textures": [],
                "parts": [[0, 1], [3, 2], [0, part]],
            },
            "read": {BODY.to_string(): stamp},
        }})
    }

    /// A program that keeps [`BODY`]'s record and answers with its length.
    fn keeps() -> Box<dyn FnMut(Value) -> Option<Vec<Value>> + Send> {
        let mut kept: Option<Value> = None;
        let mut waits = Value::Null;
        Box::new(move |line| {
            if let Some(r) = line.get("record") {
                let was = kept.replace(r.clone());
                if was.is_some() {
                    return Some(Vec::new());
                }
            } else {
                waits = line["ask"]["ask"].clone();
            }
            Some(vec![match &kept {
                None => json!({"needs": {"ask": waits, "records": [BODY]}}),
                Some(r) => {
                    let bytes = STANDARD.decode(r["bytes"].as_str().unwrap()).unwrap();
                    answer(&waits, &r["stamp"], bytes.len() as u64)
                }
            }])
        })
    }

    /// What part 0 of the answer is.
    fn part(a: Option<Arc<Answer>>) -> u32 {
        let d = a.expect("an answer").description.clone();
        // A change of a part takes the place of the one before it.
        assert_eq!(d.part_changes.len(), 2);
        d.part_changes[1].part_id.raw()
    }

    #[test]
    fn a_look_is_answered_with_the_records_the_files_hold_now() {
        let (d, store) = (asks(|_| keeps()), store());
        let q = of_setup(BODY);
        let first = records(&store, &[1; 10]);
        assert_eq!(part(d.wait("a", &q, &first)), 10);
        // The same files in another place: the record is not out of date.
        assert_eq!(part(d.wait("a", &q, &records(&store, &[1; 10]))), 10);
        // The record is another now.
        assert_eq!(part(d.wait("a", &q, &records(&store, &[1; 20]))), 20);
        // And what was asked of the first files is still what they say.
        assert_eq!(part(d.wait("a", &q, &first)), 10);
        assert_eq!(part(d.wait("a", &of_setup(2), &first)), 10);
        assert_eq!(d.missing(), None);
    }

    #[test]
    fn of_the_questions_for_one_place_only_the_newest_is_asked() {
        let (go, wait) = mpsc::channel::<()>();
        let (tell, asked) = mpsc::channel::<u64>();
        let wait = Mutex::new(Some(wait));
        let d = asks(move |_| {
            let wait = wait.lock().unwrap().take().unwrap();
            let tell = tell.clone();
            Box::new(move |line| {
                let ask = &line["ask"];
                tell.send(ask["setup"].as_u64().unwrap()).unwrap();
                wait.recv().unwrap();
                let mut a = answer(&ask["ask"], &Value::Null, 7);
                a["answer"]["read"] = json!({});
                Some(vec![a])
            })
        });
        let files = records(&store(), &[]);
        assert_eq!(d.ask("a", &of_setup(1), &files), Reply::Waiting);
        // The first is being asked: what comes now waits its turn.
        assert_eq!(asked.recv().unwrap(), 1);
        for n in 2..=5 {
            assert_eq!(d.ask("a", &of_setup(n), &files), Reply::Waiting);
        }
        assert_eq!(d.ask("b", &of_setup(9), &files), Reply::Waiting);
        assert!(!d.idle());
        for _ in 0..3 {
            go.send(()).unwrap();
        }
        d.settle(Duration::from_secs(600));
        assert!(d.idle());
        assert_eq!(asked.try_iter().collect::<Vec<_>>(), [5, 9]);
        assert!(matches!(d.ask("a", &of_setup(5), &files), Reply::Here(_)));
    }

    #[test]
    fn a_program_that_stops_is_started_again_once() {
        let files = records(&store(), &[1; 10]);
        // The first stops at once; the second at its second question.
        let d = asks(|run| {
            let (mut asked, mut keeps) = (0, keeps());
            Box::new(move |line| {
                asked += usize::from(line.get("ask").is_some());
                let most = if run == 0 { 0 } else { 1 };
                assert!(run < 2, "it is started again once");
                (asked <= most).then(|| keeps(line)).flatten()
            })
        });
        assert_eq!(part(d.wait("a", &of_setup(1), &files)), 10);
        assert_eq!(d.missing(), None);
        assert_eq!(d.wait("a", &of_setup(2), &files), None);
        assert_eq!(d.missing(), Some(Missing::Stopped));
        // What is known stays known.
        assert!(matches!(d.ask("a", &of_setup(1), &files), Reply::Here(_)));
        assert_eq!(d.ask("a", &of_setup(3), &files), Reply::NoServer);
    }

    #[test]
    fn without_a_program_that_answers_looks_there_is_no_server() {
        let files = records(&store(), &[]);
        let none = Dresser::default();
        let gone = Dresser::new(Some(PathBuf::from("no/such/program")));
        // One of before it could: it says how it is used and ends.
        let old = Dresser::of(Some(Box::new(|| {
            Ok(Link {
                write: Box::new(io::sink()),
                read: Box::new(io::empty()),
                child: None,
            })
        })));
        for d in [none, gone, old] {
            assert_eq!(d.wait("a", &of_setup(1), &files), None);
            assert_eq!(d.missing(), Some(Missing::NotThere));
            assert!(d.idle());
        }
    }

    #[test]
    fn a_question_the_program_cant_read_is_given_up_and_the_next_is_answered() {
        let files = records(&store(), &[1; 10]);
        let d = asks(|_| {
            let mut keeps = keeps();
            Box::new(move |line| match line["ask"]["setup"].as_u64() {
                Some(1) => Some(vec![json!({"problem": "what"})]),
                _ => keeps(line),
            })
        });
        assert_eq!(d.wait("a", &of_setup(1), &files), None);
        assert_eq!(part(d.wait("a", &of_setup(2), &files)), 10);
    }
}
