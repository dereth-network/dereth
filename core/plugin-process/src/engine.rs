//! The script engine for plugins in processes of their own: each instance starts its plugin,
//! waits for it to connect and prove its token, and then carries every entry and every call over
//! the connection, in-frame.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::fmt;
use std::rc::Rc;
use std::time::Duration;

use dereth_plugin_api::engine::{
    console_line, entry_budgets, CallError, HostCalls, Limits, ScriptEngine, ScriptError,
    ScriptErrorKind, ScriptInstance, Start, VmClock, LOAD_BUDGETS,
};
use dereth_plugin_api::schema::OPS;
use dereth_plugin_api::{ApiVersion, Event, Manifest, Value};
use dereth_plugin_remote::negotiate::{choose_protocol, grant_feeds};
use dereth_plugin_remote::{
    args, Budget, Dir, FailKind, Failure, Frame, Hello, InFrame, Message, MirrorFrame, Mode, Pace,
    Step, Welcome,
};

/// The plugins that connected of their own accord, by id, each waiting for its package to load.
pub type Attached = Rc<RefCell<BTreeMap<String, (Connection, Hello)>>>;

/// The feeds a mirror plugin may be granted.
const MIRROR_FEEDS: &[&str] = &["messages.raw", "frame.facts", "chat.lines", "snapshot"];

/// The event that is each frame's last, and closes a mirror frame.
const FRAME_FACTS: &str = "frame.facts";

use super::outbox::Outbox;
use super::transport::{Connection, Listener, RecvError};

/// How long a plugin's process has to start and connect: its start is not its load's entry, and
/// this guards only against one that never comes.
pub const START_WAIT: Duration = Duration::from_secs(10);

/// How long the host waits for a mirror plugin in lockstep to finish a frame, whatever its entry
/// budget: lockstep is for tests and replays, where the plugin's pace is the run's.
pub const LOCKSTEP_WAIT: Duration = Duration::from_secs(5);

/// The most bytes of frames and answers the host holds for a mirror plugin that has not read
/// them before it disconnects it as having stopped reading: twice the largest frame the wire
/// carries, so one frame of any size can always wait behind another. While a plugin is behind,
/// its frames merge and only their messages and events add up, so this is minutes of a busy
/// world's messages.
pub const MIRROR_BACKLOG: usize = 2 * dereth_plugin_remote::wire::MAX_FRAME;

/// A plugin's share of a frame, in entry budgets, as the welcome says: a mirror plugin's calls are
/// answered for at most this much of each frame.
const FRAME_ENTRIES: f64 = 2.0;

/// How long the host waits at a time for a mirror plugin in lockstep to read, while what it has
/// written waits to be taken: it writes again between waits, so neither side waits on the other.
const LOCKSTEP_POLL: Duration = Duration::from_millis(1);

/// A plugin started for an instance: its process, or whatever stands in for one.
pub trait Started: fmt::Debug {
    /// Why it will never connect, once it has ended.
    fn ended(&mut self) -> Option<String>;
    /// Stop it, if it is still running, and let it go.
    fn stop(&mut self);
    /// The lines its program wrote, on its standard output or error, since the last call: they
    /// go to the plugin's console.
    fn output(&mut self) -> Vec<String> {
        Vec::new()
    }
}

/// How an instance starts its plugin so that it connects to `endpoint` proving `token`.
pub trait Launcher: fmt::Debug {
    /// # Errors
    /// It could not be started; the text is why.
    fn start(
        &self,
        manifest: &Manifest,
        origin: &str,
        endpoint: &str,
        token: &str,
    ) -> Result<Box<dyn Started>, String>;
}

/// What the host says of itself in each welcome; the plugin's id and the session are filled in
/// at each load.
#[derive(Debug, Clone)]
pub struct HostFacts {
    pub game: String,
    pub host_name: String,
    pub host_version: String,
    /// Each capability it offers, by name, with how far it backs it.
    pub capabilities: Value,
    pub unavailable: Vec<String>,
    /// The frame facts it fills, for a mirror plugin.
    pub facts: Vec<String>,
}

/// Which packages the engine starts.
#[derive(Debug, Clone)]
pub enum Admits {
    /// Every package with a `[process]` table, which starts its program as it is enabled, and
    /// every plugin that connected of its own accord with the endpoint's token.
    Host,
    /// Every package, whatever its entry, the launcher standing in for each one's own program: a
    /// conformance run of a program that plays every case.
    StandIn,
}

/// The machine's monotonic clock.
#[derive(Debug)]
struct MachineClock(std::time::Instant);

impl VmClock for MachineClock {
    fn now(&self) -> Duration {
        self.0.elapsed()
    }
}

/// The origin of a package made for a plugin that connected of its own accord.
pub const ATTACHED_ORIGIN: &str = "attached:";

/// The engine for plugins in processes of their own.
#[derive(Debug, Clone)]
pub struct RemoteEngine {
    launcher: Rc<dyn Launcher>,
    admits: Admits,
    facts: HostFacts,
    clock: Rc<dyn VmClock>,
    attached: Option<Attached>,
    /// Whether an instance waits for its program to connect before it is ready, rather than
    /// answering [`Start::Starting`] until it has: a client with no window to keep drawing waits.
    wait_to_start: bool,
}

impl RemoteEngine {
    #[must_use]
    pub fn new(launcher: Rc<dyn Launcher>, admits: Admits, facts: HostFacts) -> Self {
        Self {
            launcher,
            admits,
            facts,
            clock: Rc::new(MachineClock(std::time::Instant::now())),
            attached: None,
            wait_to_start: true,
        }
    }

    /// The same engine, its instances starting their programs across frames: each answers
    /// [`Start::Starting`] until its program has connected, and fails if it never does, so a client
    /// that draws a window keeps drawing it meanwhile.
    #[must_use]
    pub fn starting_across_frames(mut self) -> Self {
        self.wait_to_start = false;
        self
    }

    /// The same engine, also running the plugins that connect of their own accord, from `attached`.
    #[must_use]
    pub fn with_attached(mut self, attached: Attached) -> Self {
        self.attached = Some(attached);
        self
    }

    /// The same engine, reading an entry's time from `clock`.
    #[must_use]
    pub fn with_clock(mut self, clock: Rc<dyn VmClock>) -> Self {
        self.clock = clock;
        self
    }
}

impl ScriptEngine for RemoteEngine {
    fn name(&self) -> &'static str {
        "process"
    }

    /// A mirror plugin may connect, or be enabled, with the character already in the world.
    fn joins_late(&self) -> bool {
        true
    }

    fn handles(&self, _entry: &str) -> bool {
        matches!(self.admits, Admits::StandIn)
    }

    fn handles_package(&self, manifest: &Manifest) -> bool {
        if self
            .attached
            .as_ref()
            .is_some_and(|a| a.borrow().contains_key(manifest.id.as_str()))
        {
            return true;
        }
        match self.admits {
            Admits::StandIn => true,
            Admits::Host => manifest.process.is_some(),
        }
    }

    fn declined(&self, manifest: &Manifest, origin: &str, why: &str) {
        if !origin.starts_with(ATTACHED_ORIGIN) {
            return;
        }
        let waiting = self
            .attached
            .as_ref()
            .and_then(|a| a.borrow_mut().remove(manifest.id.as_str()));
        if let Some((link, _)) = waiting {
            refuse_and_close(link, why);
        }
    }

    fn instantiate(&self, limits: Limits) -> Result<Box<dyn ScriptInstance>, ScriptError> {
        Ok(Box::new(RemoteInstance {
            engine: self.clone(),
            limits,
            manifest: None,
            origin: String::new(),
            link: None,
            started: None,
            launch: None,
            waiting: None,
            entries: InFrame::new(),
            ended: None,
            mirror: None,
        }))
    }
}

/// One plugin in a process of its own.
pub struct RemoteInstance {
    engine: RemoteEngine,
    limits: Limits,
    manifest: Option<Manifest>,
    origin: String,
    link: Option<Connection>,
    started: Option<Box<dyn Started>>,
    /// The listener its program was started to connect to, and when, while it has not.
    launch: Option<(Listener, std::time::Instant)>,
    /// The connection its program made, not yet welcomed.
    waiting: Option<(Connection, Hello)>,
    entries: InFrame,
    /// Why the plugin is gone, once it is.
    ended: Option<String>,
    /// In mirror mode, what the frame in progress has gathered.
    mirror: Option<Mirror>,
}

/// A mirror plugin's frame in progress, and what waits to be written to it.
#[derive(Debug, Default)]
struct Mirror {
    pace: Pace,
    frames: u64,
    messages: Vec<Message>,
    events: Vec<(String, Value)>,
    outbox: Outbox,
}

impl fmt::Debug for RemoteInstance {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RemoteInstance")
            .field("plugin", &self.manifest.as_ref().map(|m| m.id.to_string()))
            .field("connected", &self.link.is_some())
            .field("ended", &self.ended)
            .finish_non_exhaustive()
    }
}

/// Tell a connection why it is not let in, and close it.
fn refuse_and_close(mut link: Connection, why: &str) {
    let _ = link.send(&Frame::Refused {
        reason: why.to_owned(),
    });
    link.close();
}

fn runtime(s: impl Into<String>) -> ScriptError {
    ScriptError::new(ScriptErrorKind::Runtime, s)
}

/// The session's phase as a welcome names it.
/// The contract version the host implements and the extensions it offers, each with its version,
/// as it tells them (`host.info`); this build's version and none where it does not.
fn contract(host: &mut dyn HostCalls) -> (String, BTreeMap<String, u32>) {
    let info = host.call("host.info", &[]).unwrap_or_default();
    let api = info
        .get("api")
        .as_str()
        .map_or_else(|| ApiVersion::CURRENT.to_string(), str::to_owned);
    let extensions = info
        .get("extensions")
        .as_map()
        .map(|m| {
            m.iter()
                .filter_map(|(k, n)| Some((k.clone(), u32::try_from(n.as_i64()?).ok()?)))
                .collect()
        })
        .unwrap_or_default();
    (api, extensions)
}

fn session(host: &mut dyn HostCalls) -> &'static str {
    let phase = host
        .call("session.info", &[])
        .ok()
        .and_then(|v| v.get("phase").as_str().map(str::to_owned))
        .unwrap_or_default();
    match phase.as_str() {
        "world" | "in_world" | "portal_space" => "world",
        "" | "disconnected" | "none" => "none",
        _ => "pregame",
    }
}

impl RemoteInstance {
    /// End the plugin: tell it, close the connection and stop its process. A mirror plugin is
    /// told only as far as its connection takes it now, behind what it has not yet read.
    fn end(&mut self, why: &str) {
        if let Some(link) = self.link.as_mut() {
            let bye = Frame::Bye {
                reason: why.to_owned(),
            };
            match self.mirror.as_mut() {
                Some(m) => {
                    if m.outbox.push(&bye).is_ok() {
                        let _ = m.outbox.flush(|b| link.write_now(b));
                    }
                }
                None => {
                    let _ = link.send(&bye);
                }
            }
            link.close();
        }
        self.link = None;
        if let Some(mut s) = self.started.take() {
            s.stop();
        }
        if self.ended.is_none() {
            self.ended = Some(why.to_owned());
        }
    }

    /// What its program wrote since the last look, each line to the plugin's log.
    fn tell_output(&mut self, host: &mut dyn HostCalls) {
        let Some(started) = self.started.as_mut() else {
            return;
        };
        for line in started.output() {
            host.output(&line);
        }
    }

    fn fault(&mut self, why: String) -> ScriptError {
        self.end(&why);
        ScriptError::new(ScriptErrorKind::Ended, why)
    }

    /// Start the plugin, or take the connection it made of its own accord, and agree on the
    /// protocol and the mode.
    fn connect(&mut self, host: &mut dyn HostCalls) -> Result<(), ScriptError> {
        let m = self
            .manifest
            .clone()
            .ok_or_else(|| runtime("no package to start"))?;
        let attached = self
            .engine
            .attached
            .as_ref()
            .and_then(|a| a.borrow_mut().remove(m.id.as_str()));
        let (mut link, hello) = match self.waiting.take().or(attached) {
            Some(w) => w,
            None => {
                self.begin(true)?;
                self.waiting
                    .take()
                    .ok_or_else(|| runtime("its program did not connect"))?
            }
        };
        let refuse = |link: &mut Connection, why: String| {
            let _ = link.send(&Frame::Refused {
                reason: why.clone(),
            });
            why
        };
        if hello.mode == Mode::Fixture {
            // The conformance runner is no plugin: a host's attach point takes it apart, and
            // only a host started for conformance (`AttachPoint::open_for_conformance`).
            let why = refuse(
                &mut link,
                dereth_plugin_remote::fixture::NOT_OFFERED.to_owned(),
            );
            return Err(self.fault(why));
        }
        let protocol = match choose_protocol(&hello) {
            Ok(p) => p,
            Err(why) => {
                let why = refuse(&mut link, why);
                return Err(self.fault(why));
            }
        };
        let f = &self.engine.facts;
        let mirror = hello.mode == Mode::Mirror;
        let mut feeds = Vec::new();
        if mirror {
            feeds = match grant_feeds(&hello.feeds, MIRROR_FEEDS) {
                Ok(g) => g,
                Err(why) => {
                    let why = refuse(&mut link, why);
                    return Err(self.fault(why));
                }
            };
            // The raw messages are the message stream's, which a host offers or does not.
            if f.capabilities.get("messages").is_nil() {
                feeds.retain(|g| g != "messages.raw");
            }
            // The snapshot is raw messages: only with them, and only from a host that keeps it.
            if !feeds.iter().any(|g| g == "messages.raw") || host.snapshot().is_none() {
                feeds.retain(|g| g != "snapshot");
            }
        }
        let (api, extensions) = contract(host);
        let welcome = Welcome {
            protocol,
            api,
            game: f.game.clone(),
            host_name: f.host_name.clone(),
            host_version: f.host_version.clone(),
            plugin: m.id.to_string(),
            capabilities: f.capabilities.clone(),
            ops: None,
            unavailable: f.unavailable.clone(),
            extensions,
            feeds: feeds.clone(),
            facts: if mirror { f.facts.clone() } else { Vec::new() },
            budget: Budget {
                entry_ms: self.limits.call_budget_ms,
                load_entries: LOAD_BUDGETS,
                frame_entries: FRAME_ENTRIES,
                backlog_bytes: mirror.then_some(MIRROR_BACKLOG as u64),
            },
            mode: hello.mode,
            pace: hello.pace,
            session: session(host).to_owned(),
        };
        if let Err(e) = link.send(&Frame::Welcome(Box::new(welcome))) {
            return Err(self.fault(format!("the plugin's connection failed: {e}")));
        }
        if mirror {
            let mut hear = vec![FRAME_FACTS];
            if feeds.iter().any(|g| g == "messages.raw") {
                hear.extend(["messages.raw.received", "messages.raw.sent"]);
            }
            if feeds.iter().any(|g| g == "chat.lines") {
                hear.push("chat.line");
            }
            for e in hear {
                host.call("events.subscribe", &[Value::from(e)])
                    .map_err(|e| runtime(e.to_string()))?;
            }
            let mut m = Mirror {
                pace: hello.pace,
                ..Mirror::default()
            };
            // A plugin that asked for the snapshot is sent it first: the state so far, then the
            // stream. Outside the world it is empty, and says the plugin is caught up.
            if feeds.iter().any(|g| g == "snapshot") {
                let messages = host
                    .snapshot()
                    .unwrap_or_default()
                    .into_iter()
                    .map(|bytes| Message {
                        dir: Dir::Received,
                        bytes,
                    })
                    .collect();
                m.outbox.push_frame(MirrorFrame {
                    n: 0,
                    messages,
                    events: Vec::new(),
                    facts: Value::map(),
                    more: false,
                    snapshot: true,
                });
            }
            self.mirror = Some(m);
        }
        self.link = Some(link);
        Ok(())
    }

    /// Start the package's program the first time; then take its
    /// connection once it has made it ([`Self::waiting`]), waiting for it with `wait`. Answers
    /// whether it is ready: connected of its own accord, or its program connected.
    fn begin(&mut self, wait: bool) -> Result<Start, ScriptError> {
        if self.waiting.is_some() || self.link.is_some() {
            return Ok(Start::Ready);
        }
        let m = self
            .manifest
            .clone()
            .ok_or_else(|| runtime("no package to start"))?;
        if self
            .engine
            .attached
            .as_ref()
            .is_some_and(|a| a.borrow().contains_key(m.id.as_str()))
        {
            return Ok(Start::Ready);
        }
        if self.origin.starts_with(ATTACHED_ORIGIN) {
            return Err(runtime(
                "it connected of its own accord, and its connection is gone: start it again",
            ));
        }
        if self.launch.is_none() {
            let listener = Listener::bind().map_err(runtime)?;
            let started = self
                .engine
                .launcher
                .start(&m, &self.origin, listener.endpoint(), listener.token())
                .map_err(|e| runtime(format!("it could not be started: {e}")))?;
            self.started = Some(started);
            self.launch = Some((listener, std::time::Instant::now()));
        }
        loop {
            if let Some(why) = self.started.as_mut().and_then(|s| s.ended()) {
                return Err(self.fault(why));
            }
            let Some((listener, since)) = &self.launch else {
                return Err(runtime("its program did not connect"));
            };
            match listener.poll_now() {
                Ok(Some(connected)) => {
                    self.waiting = Some(connected);
                    self.launch = None;
                    return Ok(Start::Ready);
                }
                Ok(None) => {}
                Err(e) => return Err(self.fault(e)),
            }
            if since.elapsed() >= START_WAIT {
                return Err(self.fault(format!(
                    "its program did not connect within {} seconds",
                    START_WAIT.as_secs()
                )));
            }
            if !wait {
                return Ok(Start::Starting);
            }
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    /// A mirror plugin's event: gathered into the frame in progress, which `frame.facts` closes
    /// and sends; then the calls it made since are answered, as of this frame.
    fn mirror_deliver(
        &mut self,
        host: &mut dyn HostCalls,
        event: &Event,
    ) -> Result<Value, ScriptError> {
        let Some(mirror) = self.mirror.as_mut() else {
            return Ok(Value::Nil);
        };
        let dir = match event.name.as_str() {
            "messages.raw.received" => Some(Dir::Received),
            "messages.raw.sent" => Some(Dir::Sent),
            _ => None,
        };
        if let Some(dir) = dir {
            let bytes = event.data.as_bytes().unwrap_or_default().to_vec();
            mirror.messages.push(Message { dir, bytes });
            return Ok(Value::Nil);
        }
        if event.name != FRAME_FACTS {
            mirror.events.push((event.name.clone(), event.data.clone()));
            return Ok(Value::Nil);
        }
        mirror.frames += 1;
        let n = mirror.frames;
        let pace = mirror.pace;
        // Queued, not yet written: at its own pace, the plugin's calls are read and its frames
        // written once a frame ([`ScriptInstance::service`]), the answers behind the frame they
        // are answered as of.
        mirror.outbox.push_frame(MirrorFrame {
            n,
            messages: std::mem::take(&mut mirror.messages),
            events: std::mem::take(&mut mirror.events),
            facts: event.data.clone(),
            more: false,
            snapshot: false,
        });
        match pace {
            Pace::Free => Ok(Value::Nil),
            Pace::Lockstep => self.serve_lockstep(host, n),
        }
    }

    /// Answer the calls a mirror plugin has sent, for at most its share of this frame on the
    /// host's clock ([`FRAME_ENTRIES`] entry budgets): the call it started is finished, and the
    /// rest wait in the connection for the next frame. A plugin that sends faster than the host
    /// answers is slowed by its own connection filling, never stopped.
    fn answer_calls(&mut self, host: &mut dyn HostCalls) -> Result<(), ScriptError> {
        let share =
            Duration::from_secs_f64((self.limits.call_budget_ms * FRAME_ENTRIES).max(0.0) / 1000.0);
        let clock = self.engine.clock.clone();
        let start = clock.now();
        let mut spent = Duration::ZERO;
        loop {
            let Some(link) = self.link.as_mut() else {
                return Err(ScriptError::new(
                    ScriptErrorKind::Ended,
                    "the plugin is gone",
                ));
            };
            let frame = match link.try_recv() {
                Ok(Some(f)) => f,
                Ok(None) => return Ok(()),
                Err(RecvError::Protocol(why)) => {
                    return Err(self.fault(format!("the plugin broke the protocol: {why}")))
                }
                Err(_) => return Err(self.fault("the plugin's process ended".into())),
            };
            let reply = match frame {
                Frame::Call {
                    id,
                    entry: None,
                    op,
                    args,
                } => Frame::Result {
                    id,
                    answer: answer(host, &op, &args, share.saturating_sub(spent)),
                },
                Frame::FrameDone { .. } | Frame::Extension { .. } => continue,
                other => {
                    return Err(self.fault(format!(
                        "the plugin broke the protocol: a `{}` frame out of turn",
                        other.kind()
                    )))
                }
            };
            let queued = self.mirror.as_mut().map(|m| m.outbox.push(&reply));
            if let Some(Err(e)) = queued {
                return Err(self.fault(format!("its answer could not be sent: {e}")));
            }
            spent = clock.now().saturating_sub(start);
            if spent >= share {
                return Ok(());
            }
        }
    }

    /// Write what waits for a mirror plugin as far as its connection takes it now, never waiting
    /// for it to read. Past [`MIRROR_BACKLOG`] bytes it has not taken, it has stopped reading and
    /// it ends.
    fn flush_mirror(&mut self) -> Result<(), ScriptError> {
        let (Some(m), Some(link)) = (self.mirror.as_mut(), self.link.as_mut()) else {
            return Ok(());
        };
        let flushed = m.outbox.flush(|b| link.write_now(b));
        let held = m.outbox.held();
        if let Err(e) = flushed {
            return Err(self.fault(format!("the plugin's connection failed: {e}")));
        }
        if held > MIRROR_BACKLOG {
            return Err(self.fault(format!(
                "the plugin stopped reading: more than {} MiB waited for it",
                MIRROR_BACKLOG >> 20
            )));
        }
        Ok(())
    }

    /// Whether anything waits to be written to a mirror plugin.
    fn mirror_waiting(&self) -> bool {
        self.mirror.as_ref().is_some_and(|m| !m.outbox.is_empty())
    }

    /// Answer a mirror plugin's calls in lockstep until its `frame-done` for frame `n`, within
    /// [`LOCKSTEP_WAIT`]. Neither reading nor writing waits on the other: its frame goes out
    /// between waits.
    fn serve_lockstep(&mut self, host: &mut dyn HostCalls, n: u64) -> Result<Value, ScriptError> {
        let clock = self.engine.clock.clone();
        let start = clock.now();
        loop {
            let left = LOCKSTEP_WAIT.saturating_sub(clock.now().saturating_sub(start));
            // Its frame goes out before the host waits for it to be done.
            self.flush_mirror()?;
            let waiting = self.mirror_waiting();
            let Some(link) = self.link.as_mut() else {
                return Err(ScriptError::new(
                    ScriptErrorKind::Ended,
                    "the plugin is gone",
                ));
            };
            if left.is_zero() {
                return Err(ScriptError::new(
                    ScriptErrorKind::Budget,
                    "the plugin did not finish its frame within its time budget",
                ));
            }
            let wait = if waiting {
                left.min(LOCKSTEP_POLL)
            } else {
                left
            };
            let got = match link.recv(Some(wait)) {
                Err(RecvError::Timeout) => continue,
                other => other,
            };
            let frame = match got {
                Ok(f) => f,
                Err(RecvError::Protocol(why)) => {
                    return Err(self.fault(format!("the plugin broke the protocol: {why}")))
                }
                Err(_) => return Err(self.fault("the plugin's process ended".into())),
            };
            let reply = match frame {
                Frame::Call {
                    id,
                    entry: None,
                    op,
                    args,
                } => Frame::Result {
                    id,
                    answer: answer(host, &op, &args, left),
                },
                Frame::FrameDone { n: done } if done == n => {
                    self.flush_mirror()?;
                    return Ok(Value::Nil);
                }
                Frame::FrameDone { .. } | Frame::Extension { .. } => continue,
                other => {
                    return Err(self.fault(format!(
                        "the plugin broke the protocol: a `{}` frame out of turn",
                        other.kind()
                    )))
                }
            };
            let queued = self.mirror.as_mut().map(|m| m.outbox.push(&reply));
            if let Some(Err(e)) = queued {
                return Err(self.fault(format!("its answer could not be sent: {e}")));
            }
        }
    }

    /// Run one entry: send `first`, answer the calls it makes, and wait for its `done` within
    /// `entries` budgets.
    fn run(
        &mut self,
        host: &mut dyn HostCalls,
        first: Frame,
        entries: f64,
    ) -> Result<Value, ScriptError> {
        let budget =
            Duration::from_secs_f64((self.limits.call_budget_ms * entries).max(0.0) / 1000.0);
        let clock = self.engine.clock.clone();
        let start = clock.now();
        let left =
            |clock: &Rc<dyn VmClock>| budget.saturating_sub(clock.now().saturating_sub(start));
        let Some(link) = self.link.as_mut() else {
            return Err(runtime(self.ended.clone().unwrap_or_default()));
        };
        if let Err(e) = link.send(&first) {
            return Err(self.fault(format!("the plugin's connection failed: {e}")));
        }
        loop {
            let wait = left(&clock);
            if wait.is_zero() {
                if let (Some(over), Some(link)) = (self.entries.over(), self.link.as_mut()) {
                    let _ = link.send(&over);
                }
                return Err(ScriptError::new(
                    ScriptErrorKind::Budget,
                    "the plugin did not finish within its time budget",
                ));
            }
            let Some(link) = self.link.as_mut() else {
                return Err(ScriptError::new(
                    ScriptErrorKind::Ended,
                    "the plugin is gone",
                ));
            };
            let frame = match link.recv(Some(wait)) {
                Ok(f) => f,
                Err(RecvError::Timeout) => continue,
                Err(RecvError::Closed) => {
                    return Err(self.fault("the plugin's process ended".into()))
                }
                Err(RecvError::Protocol(why)) => {
                    return Err(self.fault(format!("the plugin broke the protocol: {why}")))
                }
            };
            let reply = match self.entries.on(frame) {
                Step::Call { id, op, args } => Frame::Result {
                    id,
                    answer: answer(host, &op, &args, left(&clock)),
                },
                Step::Late { id } => Frame::Result {
                    id,
                    answer: Err(Failure {
                        kind: FailKind::Late,
                        text: "the entry this call belongs to is over".into(),
                    }),
                },
                Step::Finished(Ok(v)) => return Ok(v),
                Step::Finished(Err(e)) => return Err(runtime(e)),
                Step::Ignore => continue,
                Step::Fault(why) => {
                    return Err(self.fault(format!("the plugin broke the protocol: {why}")))
                }
            };
            if let Some(link) = self.link.as_mut() {
                if let Err(e) = link.send(&reply) {
                    return Err(self.fault(format!("the plugin's connection failed: {e}")));
                }
            }
        }
    }
}

/// The host's answer to one call, `left` of the entry's budget remaining.
pub(crate) fn answer(
    host: &mut dyn HostCalls,
    op: &str,
    named: &Value,
    left: Duration,
) -> Result<Value, Failure> {
    let fail = |kind, text: String| Failure { kind, text };
    let schema_op = OPS.iter().find(|o| o.name == op);
    let Some(schema_op) = schema_op else {
        return if op.starts_with("x-") {
            host.call(op, std::slice::from_ref(named))
                .map_err(|e| call_failure(&e))
        } else {
            Err(fail(FailKind::Unknown, format!("no host operation {op:?}")))
        };
    };
    let values = args::positional(schema_op, named).map_err(|e| fail(FailKind::BadArgs, e))?;
    match op {
        "task.budget_left" => Ok(Value::Num(left.as_secs_f64() * 1000.0)),
        "console.print" => {
            let text = values.first().and_then(Value::as_str).unwrap_or_default();
            host.console(&console_line(text));
            Ok(Value::Nil)
        }
        _ => host.call(op, &values).map_err(|e| call_failure(&e)),
    }
}

fn call_failure(e: &CallError) -> Failure {
    let kind = match e {
        CallError::Unknown(_) => FailKind::Unknown,
        CallError::BadArgs(_) => FailKind::BadArgs,
        CallError::Failed(s) if s.starts_with("unavailable") => FailKind::Unavailable,
        CallError::Failed(_) => FailKind::Failed,
        // Being read: the host cannot answer just now, and a call later will.
        CallError::Pending => FailKind::Unavailable,
    };
    Failure {
        kind,
        text: e.to_string(),
    }
}

impl ScriptInstance for RemoteInstance {
    fn package(&mut self, manifest: &Manifest, origin: &str, _files: &BTreeMap<String, Vec<u8>>) {
        self.manifest = Some(manifest.clone());
        self.origin = origin.to_owned();
    }

    fn start(&mut self) -> Result<Start, ScriptError> {
        if self.ended.is_some() {
            return Err(runtime(self.ended.clone().unwrap_or_default()));
        }
        self.begin(self.engine.wait_to_start)
    }

    fn load(
        &mut self,
        host: &mut dyn HostCalls,
        chunk_name: &str,
        source: &str,
    ) -> Result<(), ScriptError> {
        self.load_bytes(host, chunk_name, source.as_bytes())
    }

    fn load_bytes(
        &mut self,
        host: &mut dyn HostCalls,
        _chunk_name: &str,
        _bytes: &[u8],
    ) -> Result<(), ScriptError> {
        self.connect(host)?;
        if self.mirror.is_some() {
            // A mirror plugin has no entries: it set itself up before it connected.
            return Ok(());
        }
        let init = self.entries.init();
        self.run(host, init, LOAD_BUDGETS).map(|_| ())
    }

    fn deliver(&mut self, host: &mut dyn HostCalls, event: &Event) -> Result<Value, ScriptError> {
        self.tell_output(host);
        if let Some(why) = &self.ended {
            return Err(ScriptError::new(ScriptErrorKind::Ended, why.clone()));
        }
        if self.mirror.is_some() {
            return self.mirror_deliver(host, event);
        }
        let frame = self.entries.deliver(&event.name, event.data.clone());
        self.run(host, frame, entry_budgets(&event.name))
    }

    fn memory_used(&self) -> usize {
        0
    }

    fn holds_frames(&self) -> bool {
        self.mirror
            .as_ref()
            .is_some_and(|m| m.pace == Pace::Lockstep)
    }

    fn queues_events(&self) -> bool {
        self.mirror.is_some() && self.link.is_some() && self.ended.is_none()
    }

    fn wants_service(&self) -> bool {
        self.started.is_some() || self.queues_events()
    }

    fn service(&mut self, host: &mut dyn HostCalls) -> Result<(), ScriptError> {
        self.tell_output(host);
        if !self.queues_events() {
            return Ok(());
        }
        // Read before anything is written; the host waits for nothing, whatever the pace.
        self.answer_calls(host)?;
        self.flush_mirror()
    }

    fn suspended(&mut self, why: &str) {
        self.end(&format!("suspended: {why}"));
    }
}

impl Drop for RemoteInstance {
    fn drop(&mut self) {
        self.end("unloaded");
    }
}
