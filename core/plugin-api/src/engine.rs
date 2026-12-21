//! The boundary between the plugin host and a script engine.
//!
//! The host owns everything a plugin can touch; the engine owns the language. The host asks the
//! engine for a VM per plugin ([`ScriptEngine::instantiate`]), loads the plugin's entry chunk into
//! it and delivers events to it. The plugin reaches back only through [`HostCalls`]: one entry
//! point taking an operation name and plain values, which the host checks against its own
//! rules. An engine therefore needs no knowledge of the game, and another engine is a new
//! implementation of these two traits and the Lua-level bindings, not a new host.

use std::fmt;

use crate::event::Event;
use crate::manifest::Manifest;
use crate::value::Value;

/// What a VM may use.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Limits {
    /// The most memory the VM may hold, in bytes.
    pub memory_bytes: usize,
    /// How long one entry into the VM (loading a chunk, or delivering one event) may run, in
    /// milliseconds, before the VM stops it.
    pub call_budget_ms: f64,
    /// The shortest time after which an entry is stopped, in milliseconds. An entry past its
    /// budget but short of this runs on, and its time is billed to the plugin's share of the next
    /// frames: a slow frame now and then, never a plugin turned off for one. This guards against a
    /// plugin that never returns.
    pub stop_ms: f64,
    /// Keep a profile of where the VM's time goes and write it to the log now and then (a tool
    /// for a plugin's author; off by default).
    pub profile: bool,
}

impl Default for Limits {
    /// 64 MiB, 4 ms per call and a stop at 100 ms, the spec's defaults.
    fn default() -> Self {
        Self {
            memory_bytes: 64 << 20,
            call_budget_ms: 4.0,
            stop_ms: STOP_MS,
            profile: false,
        }
    }
}

/// An entry runs at least this long, in milliseconds, before it is stopped ([`Limits::stop_ms`]).
pub const STOP_MS: f64 = 100.0;

/// The most values (each argument, table, string, number, boolean and nil; an entry is its value,
/// its key none) one value a plugin hands the host may hold, counted as it is copied: a table that shares its parts is counted once for every
/// place it appears, so a value small in the VM cannot become a large one in the host.
pub const COPY_NODES: usize = 1 << 18;

/// The most bytes one value a plugin hands the host may hold, counted as it is copied: a string's
/// or a key's bytes, 16 for a table and 8 for any other value.
pub const COPY_BYTES: usize = 16 << 20;

/// Loading a plugin (its entry file's top level, a compiled plugin's `init`) has this many entries'
/// budgets: it sets the plugin up once.
pub const LOAD_BUDGETS: f64 = 25.0;

/// The budgets an entry delivering event `name` has: the load's for `context.begin`, where a plugin
/// sets itself up for the part of the session it is now active in, else one.
#[must_use]
pub fn entry_budgets(name: &str) -> f64 {
    if name == "context.begin" {
        LOAD_BUDGETS
    } else {
        1.0
    }
}

/// The most bytes of one line a plugin writes to its console; a longer line is cut there.
pub const CONSOLE_LINE_BYTES: usize = 4096;

/// The most bytes one [`crate::Value::Bytes`] may hold, counted apart from [`COPY_BYTES`]: a
/// plugin process's binary attachment is held to the same, so a host whose address space is small
/// (a 32-bit one) never needs one larger block.
pub const BYTES_MAX: usize = 16 << 20;

/// Check a replaceable snapshot before any host copies it for a writer.
/// Hidden entries are excluded from the disk host's folder count.
///
/// # Errors
/// The path is outside the data folder, hidden or too long, or the text
/// exceeds the size reserved for one publication.
pub fn check_publication(path: &str, text: &str) -> Result<(), CallError> {
    if !crate::manifest::is_package_path(path)
        || path.len() > 512
        || path.contains('\0')
        || path.split('/').any(|part| part.starts_with('.'))
    {
        return Err(CallError::BadArgs(
            "publish to a visible data file with a path of at most 512 bytes".into(),
        ));
    }
    if text.len() > 64 * 1024 {
        return Err(CallError::BadArgs("a snapshot is at most 64 KiB".into()));
    }
    Ok(())
}

/// Why a copy into the host is refused for its size.
fn too_large() -> String {
    format!(
        "a value too large to hand to the host (more than {COPY_NODES} values or {} MiB)",
        COPY_BYTES >> 20
    )
}

/// What one copy of a plugin's value into the host has used of [`COPY_NODES`] and
/// [`COPY_BYTES`]: each value once (each argument, each table and each entry's value; a key is
/// no value), and toward the bytes a string's or a key's bytes, 16 a table and 8 any other value.
#[derive(Debug, Clone, Default)]
pub struct CopyBudget {
    nodes: usize,
    bytes: usize,
}

impl CopyBudget {
    /// Count one value of `bytes` bytes, or fail once the copy is over either bound.
    ///
    /// # Errors
    /// The value being copied is larger than one copy may be.
    pub fn take(&mut self, bytes: usize) -> Result<(), String> {
        self.nodes += 1;
        self.bytes = self.bytes.saturating_add(bytes);
        self.check()
    }

    /// Count a table's key of `bytes` bytes: its bytes alone, for a key is no value of its own.
    ///
    /// # Errors
    /// The copy is over its bytes' bound.
    pub fn take_key(&mut self, bytes: usize) -> Result<(), String> {
        self.bytes = self.bytes.saturating_add(bytes);
        self.check()
    }

    /// Whether `more` values can still be counted: a table's entries gathered before they are
    /// copied, so that one too large to copy is refused before it is gathered.
    ///
    /// # Errors
    /// They would take the copy past its values' bound.
    pub fn room(&self, more: usize) -> Result<(), String> {
        if self.nodes.saturating_add(more) > COPY_NODES {
            return Err(too_large());
        }
        Ok(())
    }

    fn check(&self) -> Result<(), String> {
        if self.nodes > COPY_NODES || self.bytes > COPY_BYTES {
            return Err(too_large());
        }
        Ok(())
    }

    /// Count one [`crate::Value::Bytes`] of `len` bytes: a value, but its bytes are held to
    /// [`BYTES_MAX`] alone rather than to the copy's [`COPY_BYTES`].
    ///
    /// # Errors
    /// More than [`BYTES_MAX`] bytes, or a copy past its values' bound.
    pub fn take_bytes(&mut self, len: usize) -> Result<(), String> {
        if len > BYTES_MAX {
            return Err(format!(
                "bytes too large to hand to the host (more than {} MiB)",
                BYTES_MAX >> 20
            ));
        }
        self.take(0)
    }
}

/// `line` cut to at most [`CONSOLE_LINE_BYTES`] bytes, on a character boundary, with `…` where it
/// was cut.
#[must_use]
pub fn console_line(line: &str) -> std::borrow::Cow<'_, str> {
    if line.len() <= CONSOLE_LINE_BYTES {
        return std::borrow::Cow::Borrowed(line);
    }
    let mut end = CONSOLE_LINE_BYTES - '…'.len_utf8();
    while !line.is_char_boundary(end) {
        end -= 1;
    }
    std::borrow::Cow::Owned(format!("{}…", &line[..end]))
}

/// Why a host operation failed. It becomes a Lua error at the call site.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CallError {
    /// No such operation.
    Unknown(String),
    /// The arguments are wrong.
    BadArgs(String),
    /// The operation failed for a reason of its own.
    Failed(String),
    /// What the operation answers is still being read: asked again later (from the next frame
    /// on), it answers. No error: a Lua plugin's call answers `nil, "pending"`, a compiled
    /// plugin's the error `pending`, a socket plugin's the failure `unavailable` with the text
    /// `pending`.
    Pending,
}

/// The word an operation's answer still being read is told by.
pub const PENDING: &str = "pending";

impl fmt::Display for CallError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unknown(op) => write!(f, "no host operation {op:?}"),
            Self::BadArgs(s) | Self::Failed(s) => f.write_str(s),
            Self::Pending => f.write_str(PENDING),
        }
    }
}

impl std::error::Error for CallError {}

/// The host side of a plugin's calls, lent to the engine for the length of one entry.
pub trait HostCalls {
    /// Perform one operation for the plugin.
    ///
    /// # Errors
    /// [`CallError`], which the engine raises in the plugin as a Lua error.
    fn call(&mut self, op: &str, args: &[Value]) -> Result<Value, CallError>;

    /// A line the plugin printed (`print`): kept in its record and told in the chat.
    fn console(&mut self, line: &str);

    /// A line the engine writes about the plugin (where its time goes): kept in its record and
    /// the log, and not told in the chat.
    fn note(&mut self, line: &str) {
        self.console(line);
    }

    /// A line the plugin's program wrote on its standard output or error: kept in its record and
    /// its log, never told in the chat, where only what the plugin says through the interface
    /// goes.
    fn output(&mut self, line: &str) {
        self.note(line);
    }

    /// The source of a module in the plugin's own package, for `require`: `name` is the module name
    /// (`"lib.util"`), the answer the file's text.
    fn module_source(&mut self, name: &str) -> Option<String>;

    /// The mirror feed `snapshot`: the received messages that bring a client that has just entered
    /// the world to the present, in the order they came; empty outside the world. `None` from a
    /// host that keeps none.
    fn snapshot(&mut self) -> Option<Vec<Vec<u8>>> {
        None
    }
}

/// Where the time a plugin's entries into its VM take is read from: by the engine against each
/// entry's budget, and by the host for the plugins' shares of a frame. Only the differences
/// between readings count. Each reads the machine's monotonic clock unless it is given another.
pub trait VmClock: fmt::Debug {
    /// The time since some fixed instant, never going back.
    fn now(&self) -> std::time::Duration;
}

/// What kind of failure a VM reports.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScriptErrorKind {
    /// The source does not compile.
    Syntax,
    /// A Lua error raised while running.
    Runtime,
    /// The entry ran past its time budget and was stopped.
    Budget,
    /// The VM reached its memory limit.
    Memory,
    /// The instance can run no more: the program it ran in ended, or its connection was lost.
    Ended,
}

/// A failure inside a VM, with the message and, for runtime errors, a traceback.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScriptError {
    pub kind: ScriptErrorKind,
    pub message: String,
}

impl ScriptError {
    #[must_use]
    pub fn new(kind: ScriptErrorKind, message: impl Into<String>) -> Self {
        Self {
            kind,
            message: message.into(),
        }
    }
}

impl fmt::Display for ScriptError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let what = match self.kind {
            ScriptErrorKind::Syntax => "syntax error",
            ScriptErrorKind::Runtime => "error",
            ScriptErrorKind::Budget => "stopped: over its time budget",
            ScriptErrorKind::Memory => "stopped: out of memory",
            ScriptErrorKind::Ended => "gone",
        };
        write!(f, "{what}: {}", self.message)
    }
}

impl std::error::Error for ScriptError {}

/// A script engine: makes VMs.
pub trait ScriptEngine: fmt::Debug {
    /// The engine's name, for the plugin console and bug reports.
    fn name(&self) -> &'static str;

    /// Whether it runs a package whose manifest's entry is `entry`: by default a Lua or Luau
    /// file.
    fn handles(&self, entry: &str) -> bool {
        let e = entry.to_ascii_lowercase();
        e.ends_with(".lua") || e.ends_with(".luau")
    }

    /// Whether it runs the package `manifest` describes: by default one with no `[process]` table
    /// whose entry it [`handles`](Self::handles). A plugin that runs as a program of its own goes
    /// only to an engine that starts programs.
    fn handles_package(&self, manifest: &Manifest) -> bool {
        manifest.process.is_none() && self.handles(&manifest.entry)
    }

    /// A fresh, sandboxed VM with the plugin API's Lua-level bindings installed.
    ///
    /// # Errors
    /// The VM could not be made.
    fn instantiate(&self, limits: Limits) -> Result<Box<dyn ScriptInstance>, ScriptError>;

    /// Whether a plugin of this engine may join part-way through a session and ask for the state so
    /// far (the mirror feed `snapshot`): a host with such an engine keeps the message stream from the
    /// start, whether or not any plugin listens to it yet.
    fn joins_late(&self) -> bool {
        false
    }

    /// The package `manifest` describes, from `origin`, will not run (the host refused it, `why`):
    /// what the engine holds for it (a connection waiting to be let in) is let go, told why.
    fn declined(&self, manifest: &Manifest, origin: &str, why: &str) {
        let _ = (manifest, origin, why);
    }
}

/// Whether a plugin's VM is ready for its entry ([`ScriptInstance::start`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Start {
    /// It is: the entry runs now.
    Ready,
    /// What it runs in is still starting: ask again at the next frame.
    Starting,
}

/// One plugin's VM.
pub trait ScriptInstance: fmt::Debug {
    /// The package about to be loaded into this VM, before its entry is: its manifest, where it came
    /// from (a folder's path, a zip's) and its files by path. An engine that runs the plugin
    /// outside the host needs them to start it; the others ignore them.
    fn package(
        &mut self,
        manifest: &Manifest,
        origin: &str,
        files: &std::collections::BTreeMap<String, Vec<u8>>,
    ) {
        let _ = (manifest, origin, files);
    }

    /// Start what the plugin runs in, where that takes longer than a frame (a program of its own):
    /// asked after [`Self::package`] and before the entry, and again each frame while it answers
    /// [`Start::Starting`]. By default it is ready at once.
    ///
    /// # Errors
    /// It could not be started, or gave up: the text says why, for the player.
    fn start(&mut self) -> Result<Start, ScriptError> {
        Ok(Start::Ready)
    }

    /// Compile and run a chunk (the plugin's entry file) at the VM's top level.
    ///
    /// # Errors
    /// A compile or run failure.
    fn load(
        &mut self,
        host: &mut dyn HostCalls,
        chunk_name: &str,
        source: &str,
    ) -> Result<(), ScriptError>;

    /// Load the entry file from its bytes: a text engine takes them as source (by default, as
    /// UTF-8 through [`ScriptInstance::load`]); a compiled one as its module.
    ///
    /// # Errors
    /// A compile or run failure.
    fn load_bytes(
        &mut self,
        host: &mut dyn HostCalls,
        chunk_name: &str,
        bytes: &[u8],
    ) -> Result<(), ScriptError> {
        let source = std::str::from_utf8(bytes).map_err(|_| {
            ScriptError::new(
                ScriptErrorKind::Syntax,
                format!("{chunk_name} is not UTF-8 text"),
            )
        })?;
        self.load(host, chunk_name, source)
    }

    /// Deliver one event to the handlers the plugin registered for it, and answer what they
    /// returned (the state an unload hands to the next load, for example).
    ///
    /// # Errors
    /// A handler failed. Handlers after a failing one still run; the first failure is reported.
    fn deliver(&mut self, host: &mut dyn HostCalls, event: &Event) -> Result<Value, ScriptError>;

    /// The bytes the VM holds.
    fn memory_used(&self) -> usize;

    /// Whether the host waits for it each frame however long it takes (a plugin in its own
    /// process in lockstep, for tests and replays): its time is then no part of any frame's
    /// share.
    fn holds_frames(&self) -> bool {
        false
    }

    /// Whether delivering an event only queues it for the plugin, which keeps a connection of its
    /// own that [`Self::service`] keeps going (a plugin in its own process in mirror mode). Such a
    /// plugin is handed every event as it comes, never held to a share of the frame nor suspended
    /// for one: [`Self::service`] answers its calls for at most its share of each frame, and the
    /// rest wait for the next.
    fn queues_events(&self) -> bool {
        false
    }

    /// Whether [`Self::service`] has work every host frame: a plugin whose events only queue
    /// ([`Self::queues_events`]), or one whose program the host started, whose output goes to the
    /// plugin's console as it is written. False for a plugin the host runs itself.
    fn wants_service(&self) -> bool {
        self.queues_events()
    }

    /// Keep the plugin's own connection going, every host frame, whether or not the host enters
    /// the plugin with an event then: a plugin in a process of its own has what its program wrote
    /// told to its console, and in mirror mode what it sent read and answered, and what waits for
    /// it written. Nothing for a plugin the host runs itself.
    ///
    /// # Errors
    /// The plugin is gone, or broke the protocol: the text says why.
    fn service(&mut self, host: &mut dyn HostCalls) -> Result<(), ScriptError> {
        let _ = host;
        Ok(())
    }

    /// The host suspended the plugin and will not enter it again until it is loaded afresh: a
    /// plugin in a process of its own is told why and let go. Nothing for a plugin the host runs
    /// itself.
    fn suspended(&mut self, why: &str) {
        let _ = why;
    }
}

#[cfg(test)]
mod tests {
    //! Behaviour: none (the budget rule as numbers; the conformance suite's `core/budget` pins an
    //! entry stopped at its budget).
    use super::{entry_budgets, LOAD_BUDGETS};

    #[test]
    fn the_entry_telling_a_plugin_it_is_active_has_the_loads_budget() {
        assert!((entry_budgets("context.begin") - LOAD_BUDGETS).abs() < f64::EPSILON);
        for other in ["context.end", "task.timer", "chat.line", "ui.clicked"] {
            assert!((entry_budgets(other) - 1.0).abs() < f64::EPSILON, "{other}");
        }
    }
}
