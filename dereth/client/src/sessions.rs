//! The clients running on this computer, each a session a window can be put on and taken from.
//!
//! Every session keeps an entry in the settings folder's `sessions`, named for its process, and
//! in a program that holds several (`--together`) for its number there too (`<pid>-2`):
//!
//! | file | what it is |
//! |---|---|
//! | `<pid>.json` | the character and how it does, the world, and whether a window is open |
//! | `<pid>.lock` | held locked while the client runs, so that an entry left behind by one that ended is known for one |
//! | `<pid>.attach`, `<pid>.watch`, `<pid>.front`, `<pid>.detach`, `<pid>.quit` | made by another program to ask for a window to play in, for one that only shows the session, for the window to come to the front, for it to close, and for the character to log off |
//! | `<pid>.say` | what another program has the character say, as typed into its chat: a line of text or a command; the client removes it |
//! | `<pid>.look` | touched by a program that reads the chat; while it is recent, the client keeps `<pid>.chat` up to date |
//! | `<pid>.chat` | the latest lines of chat, each a JSON array of its kind and its text |
//! | `last/<account>@<server>.json` | the character last in the world on that account there, its level, where it was and when; it stays when the client ends |

use dereth_client_runtime::app::SessionNow;
use std::collections::{BTreeMap, HashMap};
use std::fs::{File, TryLockError};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant, SystemTime};

/// What another program asks of a session.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ask {
    /// A window on it, to play in.
    Attach,
    /// A window that only shows it.
    Watch,
    /// The window it has in front of the others.
    Front,
    /// Its window closed, and the session to go on.
    Detach,
    /// The character logged off and the client ended.
    Quit,
}

impl Ask {
    const ALL: [Self; 5] = [
        Self::Attach,
        Self::Watch,
        Self::Front,
        Self::Detach,
        Self::Quit,
    ];

    const fn word(self) -> &'static str {
        match self {
            Self::Attach => "attach",
            Self::Watch => "watch",
            Self::Front => "front",
            Self::Detach => "detach",
            Self::Quit => "quit",
        }
    }

    /// Whether it can be asked of `session` as it is.
    const fn fits(self, session: &Session) -> bool {
        match self {
            // There is no game yet to do anything else with.
            _ if session.reconnecting => matches!(self, Self::Quit),
            Self::Attach => session.detached || session.watching,
            Self::Watch => !session.watching,
            Self::Front | Self::Detach => !session.detached,
            Self::Quit => true,
        }
    }
}

/// What a session's entry says.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Session {
    pub pid: u32,
    /// What its entry is named.
    pub key: String,
    pub character: String,
    pub world: String,
    /// The account it plays on, never with its password.
    pub account: String,
    /// The world's server, as `host:port`: a relay's own server when it plays through one.
    pub server: String,
    pub detached: bool,
    /// Its window only shows it.
    pub watching: bool,
    /// It lost its connection and waits to connect again.
    pub reconnecting: bool,
    /// How the character does, once it is in the world.
    pub now: Option<SessionNow>,
}

impl Session {
    /// What a line about it calls it: its account while nobody is in the world.
    fn called(&self) -> &str {
        if self.character.is_empty() {
            &self.account
        } else {
            &self.character
        }
    }

    fn state(&self) -> &'static str {
        if self.reconnecting {
            return "reconnecting";
        }
        match (self.detached, self.watching) {
            (true, _) => "detached",
            (_, true) => "observed",
            _ => "in a window",
        }
    }

    fn json(&self) -> serde_json::Value {
        let mut value = serde_json::json!({
            "key": self.key,
            "pid": self.pid,
            "character": self.character,
            "world": self.world,
            "account": self.account,
            "server": self.server,
            "detached": self.detached,
            "watching": self.watching,
        });
        if self.reconnecting {
            value["reconnecting"] = true.into();
        }
        if let Some(now) = &self.now {
            value["level"] = now.level.into();
            value["health"] = serde_json::json!(now.health);
            value["stamina"] = serde_json::json!(now.stamina);
            value["mana"] = serde_json::json!(now.mana);
            value["place"] = now.place.clone().into();
            value["fighting"] = now.fighting.into();
        }
        value
    }
}

/// The account and the server `cfg` plays on. A server that takes the password in the account's own
/// argument (`name:password`) has only the name told.
#[must_use]
pub fn played_on(cfg: &dereth_client_runtime::config::Config) -> (String, String) {
    let account = cfg.account_as_typed.split(':').next().unwrap_or_default();
    let (host, port) = cfg
        .overlay_address
        .as_ref()
        .map_or((&cfg.host, cfg.port), |(host, port)| (host, *port));
    // `-h` may name the port too, and then that one counts.
    let host = host.split(',').next().unwrap_or_default();
    let server = match host.split_once(':') {
        Some(_) => host.to_owned(),
        None => format!("{host}:{port}"),
    };
    (account.to_owned(), server)
}

/// The files an entry has.
const KINDS: [&str; 10] = [
    "json", "attach", "watch", "front", "detach", "quit", "say", "look", "chat", "lock",
];

/// The files in the folder of entries and when each was last written.
fn listing(dir: &Path) -> HashMap<String, SystemTime> {
    std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().into_string().ok()?;
            Some((name, e.metadata().ok()?.modified().ok()?))
        })
        .collect()
}

/// The same, read for every session of this program at once and a few times a second.
fn files(dir: &Path) -> HashMap<String, SystemTime> {
    static READ: Mutex<Option<(Instant, HashMap<String, SystemTime>)>> = Mutex::new(None);
    let mut read = READ.lock().unwrap_or_else(|e| e.into_inner());
    match &*read {
        Some((at, files)) if at.elapsed() < Duration::from_millis(90) => files.clone(),
        _ => {
            let files = listing(dir);
            *read = Some((Instant::now(), files.clone()));
            files
        }
    }
}

/// How often how the character does is written down for when the client is gone: one that ends in
/// its own time writes it then too.
const LAST_EVERY: Duration = Duration::from_secs(30);

/// The name of the file that says how `account` was last seen on `server`: both in lower case, and
/// what a file's name may not hold as its number.
fn last_name(account: &str, server: &str) -> String {
    let mut name = String::new();
    for c in format!("{account}@{server}").to_lowercase().chars() {
        match c {
            c if c.is_alphanumeric() || "-_.@".contains(c) => name.push(c),
            c => name.push_str(&format!("%{:x}", u32::from(c))),
        }
    }
    name + ".json"
}

/// How long after a program last looked the chat is still written for it.
const LOOKED: Duration = Duration::from_secs(10);

/// The variable that names the folder of the entries, when it isn't the settings folder's own: a game
/// started with settings apart is listed among the player's others by it. [`UNLISTED`] keeps the game
/// off every list: a world builder's test of its world, which ends with its window.
pub const FOLDER_ENV: &str = "DERETH_SESSIONS_DIR";

/// What [`FOLDER_ENV`] says for a game that is on no list.
pub const UNLISTED: &str = "none";

/// The folder of the entries: the one [`FOLDER_ENV`] names, else `sessions` in `settings`; `None` for
/// a game that is on no list.
#[must_use]
pub fn folder(settings: Option<&Path>) -> Option<PathBuf> {
    folder_named(std::env::var_os(FOLDER_ENV).as_deref(), settings)
}

fn folder_named(named: Option<&std::ffi::OsStr>, settings: Option<&Path>) -> Option<PathBuf> {
    match named.filter(|v| !v.is_empty()) {
        Some(v) if v == UNLISTED => None,
        Some(v) => Some(PathBuf::from(v)),
        None => settings.map(|s| s.join("sessions")),
    }
}

/// How often the entry's files are looked at and written.
const ROUND: Duration = Duration::from_millis(100);

/// What a session's frames and the thread at its files ([`Clerk`]) hand each other. A folder can be
/// slow, on a network or behind a virus scanner, and no frame waits for it.
#[derive(Debug, Default)]
struct Desk {
    /// The files to write, by their kind, each as it is to be now; `None` for one to remove.
    write: BTreeMap<&'static str, Option<String>>,
    /// How the character was last seen, and the name of the file that says so.
    last: Option<(String, String)>,
    /// What other programs ask, and what one has the character say, until the session takes it.
    asked: Vec<Ask>,
    say: Option<String>,
    /// Whether a program reads the chat.
    read: bool,
    /// The session is over.
    over: bool,
}

/// The one that reads and writes a session's files, on a thread of its own.
struct Clerk {
    dir: PathBuf,
    key: String,
    desk: Arc<(Mutex<Desk>, Condvar)>,
    /// The files in the folder and when each was last written.
    files: fn(&Path) -> HashMap<String, SystemTime>,
}

fn at(desk: &Mutex<Desk>) -> MutexGuard<'_, Desk> {
    desk.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Clerk {
    fn file(&self, kind: &str) -> PathBuf {
        self.dir.join(format!("{}.{kind}", self.key))
    }

    fn run(self) {
        let (desk, told) = &*self.desk;
        loop {
            let over = at(desk).over;
            self.round();
            if over {
                return;
            }
            let desk = at(desk);
            if !desk.over {
                drop(told.wait_timeout(desk, ROUND));
            }
        }
    }

    /// Write what there is to write, then look for what is asked. What can't be written is tried
    /// again the next time, unless there is something newer by then.
    fn round(&self) {
        let desk = &self.desk.0;
        let (write, last) = {
            let mut desk = at(desk);
            (std::mem::take(&mut desk.write), desk.last.take())
        };
        let mut written = Vec::new();
        for (kind, text) in write {
            written.push(kind);
            let done = match &text {
                None => match std::fs::remove_file(self.file(kind)) {
                    Err(e) => e.kind() == std::io::ErrorKind::NotFound,
                    Ok(()) => true,
                },
                Some(text) => put(&self.file("part"), &self.file(kind), text),
            };
            if !done {
                at(desk).write.entry(kind).or_insert(text);
            }
        }
        if let Some((name, text)) = last {
            let dir = self.dir.join("last");
            let _ = std::fs::create_dir_all(&dir);
            if !put(
                &dir.join(format!("{}.part", self.key)),
                &dir.join(&name),
                &text,
            ) {
                tracing::debug!("how the character was last seen can't be kept in {name}");
            }
        }
        // The listing may be another session's, from just before what was removed here.
        let files = (self.files)(&self.dir);
        let there = |kind: &str| {
            files
                .get(&format!("{}.{kind}", self.key))
                .filter(|_| !written.contains(&kind))
        };
        let read = there("look").is_some_and(|at| at.elapsed().is_ok_and(|ago| ago < LOOKED));
        let say = there("say").and_then(|_| std::fs::read_to_string(self.file("say")).ok());
        let mut desk = at(desk);
        // What the session has taken since is still there to be removed.
        let taken = |desk: &Desk, kind: &str| desk.write.contains_key(kind);
        desk.asked = Ask::ALL
            .into_iter()
            .filter(|ask| there(ask.word()).is_some() && !taken(&desk, ask.word()))
            .collect();
        desk.say = say.filter(|_| !taken(&desk, "say"));
        desk.read = read;
    }
}

/// Write `text` as `file` all at once, by way of `part`.
fn put(part: &Path, file: &Path, text: &str) -> bool {
    std::fs::write(part, text)
        .and_then(|()| std::fs::rename(part, file))
        .is_ok()
}

/// This client's own entry, removed when it ends.
#[derive(Debug)]
pub struct Entry {
    dir: PathBuf,
    key: String,
    /// Locked until the entry goes.
    _lock: File,
    desk: Arc<(Mutex<Desk>, Condvar)>,
    clerk: Option<std::thread::JoinHandle<()>>,
    said: Option<Session>,
    said_at: Instant,
    /// How many lines the chat file was written with.
    chat: Option<u64>,
    /// The session as it was when its character was last in the world, and when it was last
    /// written down as such.
    last: Option<Session>,
    last_at: Option<Instant>,
}

impl Entry {
    /// Make the entry of this client in the folder `dir`.
    ///
    /// # Errors
    /// The folder or its files can't be made, or there can be no thread for them.
    pub fn open(dir: &Path) -> std::io::Result<Self> {
        let (mut entry, mut clerk) = Self::make(dir)?;
        clerk.files = files;
        entry.clerk = Some(
            std::thread::Builder::new()
                .name("session-files".to_owned())
                .stack_size(256 << 10)
                .spawn(move || clerk.run())?,
        );
        Ok(entry)
    }

    /// The entry and the one that is to read and write its files.
    fn make(dir: &Path) -> std::io::Result<(Self, Clerk)> {
        let dir = dir.to_owned();
        std::fs::create_dir_all(&dir)?;
        static OPENED: AtomicU32 = AtomicU32::new(1);
        let pid = std::process::id();
        let key = match OPENED.fetch_add(1, Ordering::Relaxed) {
            1 => pid.to_string(),
            n => format!("{pid}-{n}"),
        };
        let lock = File::create(dir.join(format!("{key}.lock")))?;
        lock_soon(&lock)?;
        // A client that was killed and had this one's process number may have left the rest.
        for kind in KINDS.iter().filter(|k| **k != "lock") {
            let _ = std::fs::remove_file(dir.join(format!("{key}.{kind}")));
        }
        let desk = Arc::new((Mutex::new(Desk::default()), Condvar::new()));
        let clerk = Clerk {
            dir: dir.clone(),
            key: key.clone(),
            desk: Arc::clone(&desk),
            files: listing,
        };
        let entry = Self {
            dir,
            key,
            _lock: lock,
            desk,
            clerk: None,
            said: None,
            said_at: Instant::now(),
            chat: None,
            last: None,
            last_at: None,
        };
        Ok((entry, clerk))
    }

    fn desk(&self) -> MutexGuard<'_, Desk> {
        at(&self.desk.0)
    }

    /// Have the file `kind` say `text`, or be gone.
    fn write(&self, kind: &'static str, text: Option<String>) {
        self.desk().write.insert(kind, text);
    }

    /// Bring the entry up to date: at once when the session is another one or its window is, and
    /// once a second for how the character does.
    pub fn tell(&mut self, mut now: Session) {
        now.pid = std::process::id();
        now.key.clone_from(&self.key);
        if self.said.as_ref() == Some(&now) {
            return;
        }
        if now.now.is_some() && !now.character.is_empty() {
            self.last = Some(now.clone());
            if self.last_at.is_none_or(|at| at.elapsed() > LAST_EVERY) {
                self.keep_last();
            }
        }
        let only_does = self.said.as_ref().is_some_and(|was| {
            was.now.is_some() == now.now.is_some()
                && Session {
                    now: now.now.clone(),
                    ..was.clone()
                } == now
        });
        if only_does && self.said_at.elapsed() < Duration::from_secs(1) {
            return;
        }
        self.write("json", Some(now.json().to_string()));
        self.said = Some(now);
        self.said_at = Instant::now();
    }

    /// Write down how the character was last seen, for when the client is gone.
    fn keep_last(&mut self) {
        let Some((s, now)) = self.last.as_ref().and_then(|s| Some((s, s.now.as_ref()?))) else {
            return;
        };
        let at = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        let text = serde_json::json!({
            "account": s.account,
            "server": s.server,
            "character": s.character,
            "level": now.level,
            "place": now.place,
            "at": at,
        });
        self.desk().last = Some((last_name(&s.account, &s.server), text.to_string()));
        self.last_at = Some(Instant::now());
    }

    /// What another program has asked for, once.
    pub fn asked(&mut self) -> Option<Ask> {
        let mut desk = self.desk();
        if desk.asked.is_empty() {
            return None;
        }
        let ask = desk.asked.remove(0);
        desk.write.insert(ask.word(), None);
        Some(ask)
    }

    /// What another program has the character say, once.
    pub fn say(&mut self) -> Option<String> {
        let mut desk = self.desk();
        let text = desk.say.take()?;
        desk.write.insert("say", None);
        Some(text.trim().to_owned()).filter(|t| !t.is_empty())
    }

    /// Write the latest lines of chat, `count` of them so far, for the program that reads them,
    /// if there is one.
    pub fn tell_chat<'a>(&mut self, count: u64, lines: impl Iterator<Item = (u8, &'a str)>) {
        if !self.desk().read {
            if self.chat.take().is_some() {
                self.write("chat", None);
            }
            return;
        }
        if self.chat == Some(count) {
            return;
        }
        let text: Vec<String> = lines
            .map(|(kind, text)| serde_json::json!([kind, text]).to_string())
            .collect();
        self.write("chat", Some(text.join("\n")));
        self.chat = Some(count);
    }
}

impl Drop for Entry {
    fn drop(&mut self) {
        self.keep_last();
        {
            let mut desk = self.desk();
            desk.write.clear();
            desk.over = true;
        }
        self.desk.1.notify_all();
        if let Some(clerk) = self.clerk.take() {
            let _ = clerk.join();
        }
        for kind in KINDS {
            let _ = std::fs::remove_file(self.dir.join(format!("{}.{kind}", self.key)));
        }
    }
}

/// Lock a new entry's file. Whoever lists the sessions tries every lock for a moment; one that
/// stays held is not waited for.
fn lock_soon(lock: &File) -> std::io::Result<()> {
    let mut tries = 20;
    loop {
        match lock.try_lock() {
            Ok(()) => return Ok(()),
            Err(TryLockError::WouldBlock) if tries > 0 => tries -= 1,
            Err(e) => return Err(e.into()),
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// Have `waits`, which waits to connect again, on the list of the sessions in `dir` for as long as
/// `wait`, calling `rest` meanwhile. Whether it was told to quit instead.
pub fn wait(dir: Option<&Path>, waits: &Session, wait: Duration, mut rest: impl FnMut()) -> bool {
    let until = Instant::now() + wait;
    let mut entry = dir.and_then(|dir| Entry::open(dir).ok());
    if let Some(entry) = &mut entry {
        entry.tell(Session {
            detached: true,
            reconnecting: true,
            ..waits.clone()
        });
    }
    while Instant::now() < until {
        rest();
        while let Some(ask) = entry.as_mut().and_then(Entry::asked) {
            if ask == Ask::Quit {
                return true;
            }
        }
        std::thread::sleep(ROUND);
    }
    false
}

/// Every session running, in the order of their characters' names. What ended clients left behind
/// is removed.
#[must_use]
pub fn running(dir: &Path) -> Vec<Session> {
    let mut found = Vec::new();
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = entry.path();
        if path.extension().is_none_or(|e| e != "json") {
            continue;
        }
        let lock = path.with_extension("lock");
        if File::open(&lock).is_ok_and(|f| f.try_lock().is_err()) {
            found.extend(read(&path));
        } else {
            for kind in KINDS {
                let _ = std::fs::remove_file(path.with_extension(kind));
            }
        }
    }
    found.sort_by(|a, b| {
        a.character
            .cmp(&b.character)
            .then_with(|| a.key.cmp(&b.key))
    });
    found
}

fn read(path: &Path) -> Option<Session> {
    let value: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(path).ok()?).ok()?;
    let text = |key: &str| value[key].as_str().unwrap_or_default().to_owned();
    Some(Session {
        pid: u32::try_from(value["pid"].as_u64()?).ok()?,
        key: path.file_stem()?.to_str()?.to_owned(),
        character: text("character"),
        world: text("world"),
        account: text("account"),
        server: text("server"),
        detached: value["detached"].as_bool()?,
        watching: value["watching"].as_bool().unwrap_or_default(),
        reconnecting: value["reconnecting"].as_bool().unwrap_or_default(),
        now: value["level"].as_i64().map(|level| {
            let pair = |key: &str| {
                let of = |i: usize| value[key][i].as_u64().and_then(|v| u32::try_from(v).ok());
                (of(0).unwrap_or_default(), of(1).unwrap_or_default())
            };
            SessionNow {
                level: i32::try_from(level).unwrap_or_default(),
                health: pair("health"),
                stamina: pair("stamina"),
                mana: pair("mana"),
                place: text("place"),
                fighting: value["fighting"].as_bool().unwrap_or_default(),
            }
        }),
    })
}

/// The one of `sessions` that `name` means: a character's name or the start of one, or a process
/// id; with no name, the only one `ask` can be asked of.
///
/// # Errors
/// None is meant, or more than one.
pub fn meant<'a>(
    sessions: &'a [Session],
    ask: Ask,
    name: Option<&str>,
) -> Result<&'a Session, String> {
    let lower = name.map(str::to_lowercase);
    let fits: Vec<&Session> = sessions
        .iter()
        .filter(|s| match &lower {
            None => ask.fits(s),
            Some(n) => s.character.to_lowercase().starts_with(n) || s.key == *n,
        })
        .collect();
    let exact = fits
        .iter()
        .find(|s| lower.as_ref() == Some(&s.character.to_lowercase()));
    match (exact, fits.as_slice()) {
        (Some(one), _) | (None, [one]) => Ok(one),
        (None, []) => Err(name.map_or_else(
            || format!("No session to {}.", ask.word()),
            |n| format!("No session called {n}."),
        )),
        (None, _) => Err(format!(
            "Which one? Use --{} with a character's name.",
            ask.word()
        )),
    }
}

/// Answer `--sessions`, `--attach`, `--watch`, `--front`, `--detach`, `--quit`, `--tell` and `--chat`, which are
/// about the running clients and start none. `None` when `argv` has none of them.
#[must_use]
pub fn answer(argv: &[String], folder: Option<&Path>) -> Option<Result<String, String>> {
    let at = |switch: &str| argv.iter().position(|a| a == switch);
    let word = |at: usize| argv.get(at).map(String::as_str);
    let sessions = || folder.map(running).unwrap_or_default();
    let dir = || folder.ok_or_else(|| "No settings folder.".to_owned());
    if let Some((ask, at)) = Ask::ALL
        .into_iter()
        .find_map(|ask| Some((ask, at(&format!("--{}", ask.word()))?)))
    {
        return Some(meant(&sessions(), ask, word(at + 1)).and_then(|s| put_to(dir()?, s, ask)));
    }
    if let Some(at) = at("--tell") {
        let (Some(name), Some(text)) = (word(at + 1), word(at + 2)) else {
            return Some(Err("--tell takes a character and what to say.".to_owned()));
        };
        return Some(
            meant(&sessions(), Ask::Quit, Some(name)).and_then(|s| tell_to(dir()?, s, text)),
        );
    }
    if let Some(at) = at("--chat") {
        return Some(meant(&sessions(), Ask::Quit, word(at + 1)).and_then(|s| chat_of(dir()?, s)));
    }
    at("--sessions")?;
    Some(Ok(if argv.iter().any(|a| a == "--json") {
        let all: Vec<_> = sessions().iter().map(Session::json).collect();
        serde_json::Value::from(all).to_string()
    } else {
        listed(&sessions())
    }))
}

/// Wait for the client to take `file`, or take it back.
fn taken(file: &Path, s: &Session) -> Result<(), String> {
    let until = Instant::now() + Duration::from_secs(5);
    while file.exists() {
        if Instant::now() > until {
            let _ = std::fs::remove_file(file);
            return Err(format!("{} does not answer.", s.called()));
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    Ok(())
}

/// Wait until the session's entry `file` says that `ask` is done, so that one who lists the sessions
/// next sees it.
fn done(file: &Path, ask: Ask) {
    let until = Instant::now() + Duration::from_secs(5);
    while read(file).is_some_and(|now| ask.fits(&now)) && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(50));
    }
}

fn put_to(dir: &Path, s: &Session, ask: Ask) -> Result<String, String> {
    if !ask.fits(s) {
        let already = if s.reconnecting { "" } else { " already" };
        return Err(format!("{} is {}{already}.", s.called(), s.state()));
    }
    let file = dir.join(format!("{}.{}", s.key, ask.word()));
    dereth_console::allow_front(s.pid);
    File::create(&file).map_err(|e| e.to_string())?;
    taken(&file, s)?;
    if matches!(ask, Ask::Attach | Ask::Watch | Ask::Detach) {
        done(&dir.join(format!("{}.json", s.key)), ask);
    }
    Ok(match ask {
        Ask::Attach => format!("Attached to {}.", s.called()),
        Ask::Watch => format!("Observing {}.", s.called()),
        Ask::Front => format!("{}'s window is in front.", s.called()),
        Ask::Detach => format!("Detached from {}.", s.called()),
        Ask::Quit => format!("{} logs off.", s.called()),
    })
}

fn tell_to(dir: &Path, s: &Session, text: &str) -> Result<String, String> {
    let file = dir.join(format!("{}.say", s.key));
    // One said just before is taken first.
    taken(&file, s)?;
    let part = dir.join(format!("{}.say-{}", s.key, std::process::id()));
    std::fs::write(&part, text)
        .and_then(|()| std::fs::rename(&part, &file))
        .map_err(|e| e.to_string())?;
    taken(&file, s)?;
    Ok(format!("{}: {text}", s.called()))
}

fn chat_of(dir: &Path, s: &Session) -> Result<String, String> {
    // With something in it: writing nothing to an empty file leaves its time as it was.
    std::fs::write(dir.join(format!("{}.look", s.key)), "look").map_err(|e| e.to_string())?;
    let file = dir.join(format!("{}.chat", s.key));
    let until = Instant::now() + Duration::from_secs(5);
    while !file.exists() {
        if Instant::now() > until {
            return Err(format!("{} does not answer.", s.called()));
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    let text = std::fs::read_to_string(&file).map_err(|e| e.to_string())?;
    let lines = text.lines().filter_map(|l| {
        let line: serde_json::Value = serde_json::from_str(l).ok()?;
        Some(line[1].as_str()?.trim_end().to_owned())
    });
    Ok(lines.collect::<Vec<_>>().join("\n"))
}

fn listed(sessions: &[Session]) -> String {
    if sessions.is_empty() {
        return "No sessions are running.".to_owned();
    }
    let rows = sessions.iter().map(|s| {
        let name = if s.character.is_empty() {
            "(no character yet)"
        } else {
            &s.character
        };
        let state = s.state();
        format!("{name:<24} {:<20} {state:<12} {}", s.world, s.key)
    });
    rows.collect::<Vec<_>>().join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn session(pid: u32, character: &str, detached: bool) -> Session {
        Session {
            pid,
            key: pid.to_string(),
            character: character.to_owned(),
            world: "Test".to_owned(),
            detached,
            ..Session::default()
        }
    }

    #[test]
    fn the_list_is_the_named_folder_or_the_settings_own_and_a_test_game_is_on_none() {
        let of = |named: Option<&str>| {
            folder_named(named.map(std::ffi::OsStr::new), Some(Path::new("settings")))
        };
        assert_eq!(of(None), Some(Path::new("settings").join("sessions")));
        assert_eq!(of(Some("")), of(None));
        assert_eq!(of(Some("elsewhere")), Some(PathBuf::from("elsewhere")));
        assert_eq!(of(Some(UNLISTED)), None);
    }

    #[test]
    fn a_session_is_meant_by_its_name_its_start_or_its_process() {
        let all = [
            session(10, "Ann", true),
            session(11, "Annabel", false),
            session(12, "Bo", true),
        ];
        assert_eq!(meant(&all, Ask::Attach, Some("ann")).map(|s| s.pid), Ok(10));
        assert_eq!(
            meant(&all, Ask::Attach, Some("annab")).map(|s| s.pid),
            Ok(11)
        );
        assert_eq!(meant(&all, Ask::Attach, Some("12")).map(|s| s.pid), Ok(12));
        assert!(meant(&all, Ask::Attach, Some("an")).is_err());
        assert!(meant(&all, Ask::Attach, Some("cy")).is_err());
        assert!(meant(&all, Ask::Attach, None).is_err());
        assert_eq!(meant(&all[..2], Ask::Attach, None).map(|s| s.pid), Ok(10));
    }

    #[test]
    fn a_game_that_waits_to_connect_again_is_listed_and_can_be_told_to_quit() {
        let dir = std::env::temp_dir().join(format!("dereth-waiting-{}", std::process::id()));
        let waits = session(0, "Ann", true);
        assert!(!wait(Some(&dir), &waits, Duration::ZERO, || {}));
        assert!(running(&dir).is_empty());
        let asked = std::cell::Cell::new(false);
        let told = wait(Some(&dir), &waits, Duration::from_secs(60), || {
            let Some(now) = running(&dir).pop().filter(|_| !asked.get()) else {
                return;
            };
            assert_eq!(
                (now.state(), now.character.as_str()),
                ("reconnecting", "Ann")
            );
            let said = put_to(&dir, &now, Ask::Attach);
            assert_eq!(said, Err("Ann is reconnecting.".to_owned()));
            // Before anybody is in the world it goes by its account.
            let nobody = Session {
                character: String::new(),
                account: "ann-account".to_owned(),
                ..now.clone()
            };
            let said = put_to(&dir, &nobody, Ask::Attach);
            assert_eq!(said, Err("ann-account is reconnecting.".to_owned()));
            File::create(dir.join(format!("{}.quit", now.key))).unwrap();
            asked.set(true);
        });
        assert!(told && running(&dir).is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn an_entry_names_the_account_without_its_password_and_the_worlds_own_server() {
        let mut cfg = dereth_client_runtime::config::Config {
            account_as_typed: "Ann:secret".to_owned(),
            host: "127.0.0.1".to_owned(),
            port: 9400,
            ..Default::default()
        };
        let told = |cfg: &_| played_on(cfg);
        assert_eq!(told(&cfg), ("Ann".to_owned(), "127.0.0.1:9400".to_owned()));
        cfg.host = "127.0.0.1:9500".to_owned();
        assert_eq!(told(&cfg).1, "127.0.0.1:9500");
        cfg.overlay_address = Some(("play.example".to_owned(), 9000));
        assert_eq!(told(&cfg).1, "play.example:9000");
    }

    #[test]
    fn a_client_is_listed_while_it_runs_and_answers_when_asked_for() {
        let dir = std::env::temp_dir().join(format!("dereth-sessions-{}", std::process::id()));
        let (mut entry, clerk) = Entry::make(&dir).unwrap();
        entry.tell(session(0, "Ann", true));
        clerk.round();
        let now = running(&dir);
        let told = Session {
            key: entry.key.clone(),
            ..session(std::process::id(), "Ann", true)
        };
        assert_eq!(now, [told]);
        // Another session of the same program has an entry of its own.
        let (mut other, others) = Entry::make(&dir).unwrap();
        other.tell(session(0, "Bo", false));
        others.round();
        let keys: Vec<_> = running(&dir).into_iter().map(|s| s.key).collect();
        assert_eq!(keys, [entry.key.as_str(), other.key.as_str()]);
        assert_ne!(entry.key, other.key);
        // Whoever asks is answered when the list says so.
        let asks = {
            let (dir, bo) = (dir.clone(), running(&dir).remove(1));
            std::thread::spawn(move || {
                let said = put_to(&dir, &bo, Ask::Detach);
                (said, running(&dir).remove(1).detached)
            })
        };
        while other.asked().is_none() {
            others.round();
        }
        others.round();
        other.tell(session(0, "Bo", true));
        others.round();
        assert_eq!(
            asks.join().unwrap(),
            (Ok("Detached from Bo.".to_owned()), true)
        );
        drop(other);
        // It takes what was asked once.
        clerk.round();
        assert_eq!((entry.asked(), entry.say()), (None, None));
        File::create(clerk.file("watch")).unwrap();
        std::fs::write(clerk.file("say"), "/loc\n").unwrap();
        clerk.round();
        assert_eq!(entry.asked(), Some(Ask::Watch));
        assert_eq!(entry.say().as_deref(), Some("/loc"));
        assert_eq!((entry.asked(), entry.say()), (None, None));
        assert!(clerk.file("say").exists());
        clerk.round();
        assert!(!clerk.file("say").exists() && !clerk.file("watch").exists());
        assert_eq!((entry.asked(), entry.say()), (None, None));
        // Its chat is written while somebody reads it.
        entry.tell_chat(1, [(2, "Hello")].into_iter());
        clerk.round();
        assert!(!clerk.file("chat").exists());
        File::create(clerk.file("look")).unwrap();
        clerk.round();
        entry.tell_chat(1, [(2, "Hello")].into_iter());
        clerk.round();
        let said = std::fs::read_to_string(clerk.file("chat")).unwrap();
        assert_eq!(said.trim(), r#"[2,"Hello"]"#);
        // How its character does is written down for when it is gone.
        let now = |level, place: &str| SessionNow {
            level,
            place: place.to_owned(),
            ..SessionNow::default()
        };
        let mut played = Session {
            account: "Ann".to_owned(),
            server: "play.example:9000".to_owned(),
            now: Some(now(7, "1.0N, 2.0E")),
            ..session(0, "Ann", true)
        };
        entry.tell(played.clone());
        played.now = Some(now(8, "3.0N, 2.0E"));
        played.detached = false;
        entry.tell(played);
        entry.tell(session(0, "", true));
        drop(entry);
        clerk.round();
        assert!(running(&dir).is_empty());
        let last = dir.join("last").join(last_name("ANN", "play.example:9000"));
        assert!(last.ends_with("ann@play.example%3a9000.json"));
        let last = std::fs::read_to_string(last).unwrap();
        let last: serde_json::Value = serde_json::from_str(&last).unwrap();
        assert_eq!(
            (&last["character"], &last["level"], &last["place"]),
            (&"Ann".into(), &8.into(), &"3.0N, 2.0E".into())
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
