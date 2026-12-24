//! The plugin script engine: one Luau VM per plugin, sandboxed, with a memory cap and a time budget
//! per entry, and the plugin API's bindings in Lua.
//!
//! **Depends on** `dereth-plugin-api` and the Luau VM (through `mlua`). **Used by** the products
//! that load plugins, through the client SDK.
//!
//! **Must never** depend on another crate of this workspace or reach the game, the platform or a
//! file (`cargo xtask seams`, `seam: plugin-lua deps`). Everything a plugin does goes through
//! [`HostCalls`], which the host lends for the length of one entry into the VM.
//!
//! # How a VM is built
//!
//! [`LuauEngine::instantiate`] makes a VM with Luau's safe libraries, runs the bindings every game
//! shares (`base.lua`) with three private functions (the host call, a compiler for the plugin's own
//! modules and the traceback), runs the game's own layer of them over those (the engine's
//! [`Bindings`]: Dereth's are [`DERETH`]; [`LuauEngine::from_layers`] takes both layers from
//! elsewhere, such as the files read as a test runs), installs the table the bindings
//! return as globals, and
//! seals the sandbox: from then on the globals are read-only and the plugin's own globals live in a table of
//! its own. The host call is the only way out of the VM. It is a function that exists only while
//! the host is inside the VM ([`LuauInstance::load`], [`LuauInstance::deliver`]): outside, calling
//! it fails.
//!
//! # Budgets
//!
//! An entry has two limits. Its **budget** is what it should take: `task.budget_left()` reads what
//! is left of it, and a cooperative task yields once it is spent. Running past it is not a fault;
//! the host bills the time to the plugin's share of later frames. Its **stop** is the larger of the
//! budget and [`Limits::stop_ms`]: the guard against a plugin that loops forever.
//!
//! Luau calls the interrupt at every loop back-edge and function call, and as a pattern is tried;
//! the bindings do in pieces what a built-in would work on for long without one. The interrupt
//! compares the clock (the machine's monotonic clock, unless the VM is given another:
//! [`LuauInstance::with_clock`]) with the entry's stop and stops the VM past it, so a plugin
//! that loops forever costs one stop and is then reported. The time is the entry's, the host's
//! answers to its calls included: a call that makes the host work (a search, a pattern, a file
//! written) is the plugin's time. Past the stop the entry is stopped once it has also done a
//! least amount of work ([`MIN_WORK`] interrupts), so that a thread the system set aside for a
//! moment in the middle of a short entry has not overrun. Past the stop by [`STALL`] even a
//! few long calls can stop it. With [`LuauEngine::with_thread_clock`] a long scheduling pause
//! outside host calls can move the stop once, leaving the frame charge intact. The memory cap is
//! the VM allocator's: an allocation past it fails as a Lua memory error, which the plugin cannot
//! turn into success.

//!
//! # In a browser
//!
//! For `wasm32-unknown-unknown` the VM is compiled with Wasm exception handling and links a small C
//! and C++ runtime of its own (the build script, and `wasm_rt` for its Rust half). Its C++
//! static constructors are run once, before the first VM.

#![deny(unsafe_code)]

#[cfg(target_arch = "wasm32")]
#[allow(unsafe_code)]
pub mod wasm_rt;

pub mod profile;

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::Rc;

use dereth_plugin_api::{
    Event, HostCalls, Limits, ScriptEngine, ScriptError, ScriptErrorKind, ScriptInstance, Value,
    VmClock,
};
use mlua::chunk::ChunkMode;
use mlua::{Function, Lua, MultiValue, Table, VmState};
use web_time::{Duration, Instant};

/// The bindings every game shares, run once per VM before the game's layer.
const BASE: &str = include_str!("base.lua");

/// A game's own bindings: the Lua layer that adds the game's namespaces to the API every game
/// shares, and the host's libraries written in Lua for that game. An engine runs one game's.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Bindings {
    /// The game's name, which names its layer in tracebacks (`bindings.<name>`).
    pub name: &'static str,
    /// The layer: a chunk run once per VM with the API table, which it adds to, and the shared
    /// bindings' kit (the host call, `request`, `numbered`, the host's libraries by name and
    /// `on_entry`).
    pub layer: &'static str,
    /// The host's libraries written in Lua, by the name a plugin's `require` gives: each compiled
    /// the first time one is named.
    pub libraries: &'static [(&'static str, &'static str)],
}

/// Dereth's bindings: its namespaces over the shared ones, and its libraries.
pub const DERETH: Bindings = Bindings {
    name: "dereth",
    layer: include_str!("dereth.lua"),
    libraries: LIBRARIES,
};

/// Dereth's libraries written in Lua over the plugin interface, each compiled the first time a
/// plugin's `require` names it: UtilityBelt's script API (`dereth.ubscript`) and its parts.
pub const LIBRARIES: &[(&str, &str)] = &[
    ("dereth.ubscript", include_str!("ubscript/base.lua")),
    ("dereth.ubscript.enums", include_str!("ubscript/enums.lua")),
    (
        "dereth.ubscript.actions",
        include_str!("ubscript/actions.lua"),
    ),
    ("dereth.ubscript.world", include_str!("ubscript/world.lua")),
    ("dereth.ubscript.views", include_str!("ubscript/views.lua")),
    (
        "dereth.ubscript.modules",
        include_str!("ubscript/modules.lua"),
    ),
];

/// The registry key of the host call that exists while the host is inside the VM.
const HOST_KEY: &str = "dereth.host";

/// Values nested deeper than this do not cross between a plugin and its host.
const MAX_DEPTH: usize = 64;

/// The game thread's CPU time, when the host can measure it.
type ThreadClock = fn() -> Option<Duration>;

/// The Luau engine, running one game's bindings.
#[derive(Debug, Clone, Copy)]
pub struct LuauEngine {
    /// The bindings every game shares: this crate's `base.lua`, unless given others.
    base: &'static str,
    bindings: Bindings,
    thread_clock: Option<ThreadClock>,
}

impl LuauEngine {
    /// An engine whose VMs run `bindings` over the shared ones.
    #[must_use]
    pub const fn new(bindings: Bindings) -> Self {
        Self::from_layers(BASE, bindings)
    }

    /// An engine whose VMs run `base` as the bindings every game shares and `bindings` over it:
    /// the layers as a copy of them gives them (`base.lua`, a game's layer and its libraries, read
    /// from their files) in place of the ones built into this crate.
    #[must_use]
    pub const fn from_layers(base: &'static str, bindings: Bindings) -> Self {
        Self {
            base,
            bindings,
            thread_clock: None,
        }
    }

    /// An engine running Dereth's bindings ([`DERETH`]).
    #[must_use]
    pub const fn dereth() -> Self {
        Self::new(DERETH)
    }

    /// Check an apparent runaway script against this thread's CPU time. The
    /// host can return `None` on systems without a per-thread clock.
    #[must_use]
    pub const fn with_thread_clock(mut self, read: ThreadClock) -> Self {
        self.thread_clock = Some(read);
        self
    }

    /// The bindings its VMs run.
    #[must_use]
    pub const fn bindings(&self) -> Bindings {
        self.bindings
    }
}

impl ScriptEngine for LuauEngine {
    fn name(&self) -> &'static str {
        "luau"
    }

    fn instantiate(&self, limits: Limits) -> Result<Box<dyn ScriptInstance>, ScriptError> {
        LuauInstance::new(self.base, self.bindings, limits, self.thread_clock)
            .map(|i| Box::new(i) as Box<dyn ScriptInstance>)
            .map_err(|e| {
                ScriptError::new(
                    ScriptErrorKind::Runtime,
                    format!("the VM could not be made: {e}"),
                )
            })
    }
}

/// Compile `source`, a plugin's script named `chunk_name`, as a VM compiles it at load, without
/// running anything: `Err` holds the compiler's message (its line included) for a script that does
/// not compile. The author's tool checks a package's scripts with it.
///
/// # Errors
/// The script does not compile.
pub fn compile_check(chunk_name: &str, source: &[u8]) -> Result<(), String> {
    #[cfg(target_arch = "wasm32")]
    wasm_rt::init();
    let lua = Lua::new();
    lua.load(source)
        .set_name(format!("={chunk_name}"))
        .set_mode(ChunkMode::Text)
        .into_function()
        .map(|_| ())
        .map_err(|e| e.to_string())
}

/// The interrupts an entry must have reached before its deadline can stop it: far less work than
/// any budget holds, more than a short entry does.
pub const MIN_WORK: u32 = 256;

/// The margin for small entries and the least pause worth correcting.
pub const STALL: Duration = Duration::from_millis(20);

/// Loading a plugin (its entry file's top level) has this many entries' budgets: it sets the plugin
/// up once. Compiling the plugin's own source, there or by `require`, is not counted at all.
pub const LOAD_BUDGETS: f64 = dereth_plugin_api::engine::LOAD_BUDGETS;

/// The names of the host's own chunks in a VM (its bindings, its layer and its libraries), whose
/// lines are none of the plugin's.
struct HostChunks(Vec<String>);

/// Where the script was when its budget ran out, innermost first: " (at engine:12 in tick <
/// engine:40)", or nothing when no frame of the plugin's is on the stack. The plugin's own lines
/// only, up to four, so its author can tell which work is too long for one entry: a frame of the
/// host's own chunks (a library the plugin called into, say) is passed over.
fn where_running(lua: &Lua) -> String {
    let host = lua.app_data_ref::<HostChunks>();
    let hosts = |src: &str| host.as_ref().is_some_and(|h| h.0.iter().any(|c| c == src));
    let mut frames = Vec::new();
    for level in 0..64 {
        let Some(frame) = lua.inspect_stack(level, |d| {
            let line = d.current_line()?;
            let src = d.source().short_src.map(|s| s.into_owned())?;
            if hosts(&src) {
                return None;
            }
            let name = d.names().name.map(|n| n.into_owned());
            Some(match name {
                Some(n) => format!("{src}:{line} in {n}"),
                None => format!("{src}:{line}"),
            })
        }) else {
            break;
        };
        if let Some(f) = frame {
            frames.push(f);
            if frames.len() == 4 {
                break;
            }
        }
    }
    if frames.is_empty() {
        String::new()
    } else {
        format!(" (at {})", frames.join(" < "))
    }
}

/// After the budget first runs out, how long the script may go on to handle the error (a task's
/// traceback reaching the plugin's console, a loop's `pcall` noting it and sleeping): one overrun
/// then costs the plugin an overrun, not the task it happened in. Past this the entry is stopped
/// whatever it catches.
const GRACE: Duration = Duration::from_millis(1);

impl Budget {
    /// Start a wall and thread CPU interval. Compiling a script is already
    /// excluded, so a wait during compilation never earns time twice.
    fn sample(&self, now: Duration) {
        self.sampled.set(
            self.thread_clock
                .and_then(|read| read())
                .map(|cpu| (now, cpu)),
        );
        self.in_host.set(Duration::ZERO);
    }

    /// Check the hard stop once against the game thread's CPU time. A pause
    /// outside a host call consumes the frame and cooperative budget as usual.
    /// Charge at least all host time, even for calls blocked on I/O. Taking the
    /// sample bounds the correction even if the CPU clock stops advancing.
    fn exhausted(&self, now: Duration, stop: Duration, work: u32) -> bool {
        let due = |at| now > at && (work >= MIN_WORK || now > at + STALL);
        if !due(stop) {
            return false;
        }
        let Some((wall, cpu)) = self.sampled.take() else {
            return true;
        };
        let Some(ran) = self
            .thread_clock
            .and_then(|read| read())
            .and_then(|t| t.checked_sub(cpu))
        else {
            return true;
        };
        let pause = now
            .saturating_sub(wall)
            .saturating_sub(ran.max(self.in_host.get()));
        if pause < STALL {
            return true;
        }
        let adjusted = stop.saturating_add(pause);
        self.stop.set(Some(adjusted));
        self.pause.set(pause);
        due(adjusted)
    }

    /// Exclude compilation from both limits and start a fresh interval if
    /// this entry still has its CPU check.
    fn exclude_compilation(&self, start: Duration, end: Duration) {
        if self.sampled.get().is_some() {
            self.sample(end);
        }
        let by = end.saturating_sub(start);
        if let Some(d) = self.deadline.get() {
            self.deadline.set(Some(d + by));
        }
        if let Some(d) = self.stop.get() {
            self.stop.set(Some(d + by));
        }
    }

    /// The milliseconds of the entry's budget left at `now`: 0 once it has run out, and outside an
    /// entry.
    fn left_ms(&self, now: Duration) -> f64 {
        self.deadline
            .get()
            .map_or(0.0, |d| d.saturating_sub(now).as_secs_f64() * 1000.0)
    }

    /// The share of the entry's budget spent at `now`: 0 as it begins, 1 at its deadline; 0
    /// outside an entry.
    fn spent(&self, now: Duration) -> f64 {
        match (self.began.get(), self.deadline.get()) {
            (Some(began), Some(deadline)) if deadline > began => {
                now.saturating_sub(began).as_secs_f64() / (deadline - began).as_secs_f64()
            }
            _ => 0.0,
        }
    }
}

/// The deadline of the entry in progress, on the VM's clock.
#[derive(Debug, Default)]
struct Budget {
    thread_clock: Option<ThreadClock>,
    /// Wall and CPU time at the start of the interval, until checked once.
    sampled: Cell<Option<(Duration, Duration)>>,
    in_host: Cell<Duration>,
    pause: Cell<Duration>,
    /// When the entry began.
    began: Cell<Option<Duration>>,
    /// The end of the entry's budget: what `task.budget_left` and a cooperative task read.
    deadline: Cell<Option<Duration>>,
    /// Where the entry is stopped: never before its deadline.
    stop: Cell<Option<Duration>>,
    /// Interrupts since the entry began.
    work: Cell<u32>,
    tripped: Cell<bool>,
    /// The end of the grace after the first overrun of this entry.
    grace: Cell<Option<Duration>>,
}

/// The machine's monotonic clock: a VM's clock unless it is given another.
#[derive(Debug)]
struct MachineClock {
    start: Instant,
}

impl VmClock for MachineClock {
    fn now(&self) -> Duration {
        self.start.elapsed()
    }
}

/// One plugin's VM.
pub struct LuauInstance {
    lua: Lua,
    dispatch: Function,
    /// Run as each entry begins: the bindings forget what they read of the game in the last.
    new_entry: Function,
    budget: Rc<Budget>,
    /// What the budget and the profile read the time from.
    clock: Rc<dyn VmClock>,
    limits: Limits,
    /// Where the time goes, when [`Limits::profile`] asks.
    profile: Option<Rc<profile::Profile>>,
}

impl std::fmt::Debug for LuauInstance {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LuauInstance")
            .field("memory_used", &self.lua.used_memory())
            .field("limits", &self.limits)
            .finish_non_exhaustive()
    }
}

impl LuauInstance {
    fn new(
        base: &str,
        bindings: Bindings,
        limits: Limits,
        thread_clock: Option<ThreadClock>,
    ) -> mlua::Result<Self> {
        Self::built(
            base,
            bindings,
            limits,
            Rc::new(MachineClock {
                start: Instant::now(),
            }),
            thread_clock,
        )
    }

    /// A VM running `bindings` whose budget, and profile, read the time from `clock` rather than
    /// the machine's monotonic clock.
    ///
    /// # Errors
    /// The VM could not be made.
    pub fn with_clock(
        bindings: Bindings,
        limits: Limits,
        clock: Rc<dyn VmClock>,
    ) -> mlua::Result<Self> {
        Self::built(BASE, bindings, limits, clock, None)
    }

    /// A VM running `base` as the shared bindings and `bindings` over it, its budget read from
    /// `clock`.
    fn built(
        base: &str,
        bindings: Bindings,
        limits: Limits,
        clock: Rc<dyn VmClock>,
        thread_clock: Option<ThreadClock>,
    ) -> mlua::Result<Self> {
        #[cfg(target_arch = "wasm32")]
        wasm_rt::init();
        let lua = Lua::new();
        let budget = Rc::new(Budget {
            thread_clock,
            ..Budget::default()
        });
        let b = budget.clone();
        let profile = limits.profile.then(|| Rc::new(profile::Profile::default()));
        let p = profile.clone();
        let c = clock.clone();
        lua.set_interrupt(move |lua| {
            if let Some(deadline) = b.stop.get() {
                let now = c.now();
                if let Some(p) = &p {
                    p.sample(lua, now);
                }
                let work = b.work.get().saturating_add(1);
                b.work.set(work);
                if now > deadline && b.exhausted(now, deadline, work) {
                    match b.grace.get() {
                        None => b.grace.set(Some(now + GRACE)),
                        Some(end) if now < end => return Ok(VmState::Continue),
                        Some(_) => {}
                    }
                    b.tripped.set(true);
                    return Err(mlua::Error::runtime(format!(
                        "the plugin ran past its time budget{}",
                        where_running(lua)
                    )));
                }
            }
            Ok(VmState::Continue)
        });
        // The host call's permanent half: it finds the scoped half, which exists only while the
        // host is inside the VM.
        let hostcall = lua.create_function(|lua, args: MultiValue| {
            let f: Option<Function> = lua.named_registry_value(HOST_KEY)?;
            let f = f.ok_or_else(|| {
                mlua::Error::runtime("the host is not reachable outside an entry")
            })?;
            f.call::<MultiValue>(args)
        })?;
        // Compiling one of the plugin's own modules is the host's work on its package, bounded by
        // the package and done once a module: the deadline moves on by it.
        let compiling = budget.clone();
        let c = clock.clone();
        // A host library may compile a module with globals of its own (`env`): a script written
        // for UtilityBelt's scripting sees that API's globals in place of the plugin interface's.
        let compile = lua.create_function(
            move |lua, (name, source, env): (String, mlua::LuaString, Option<Table>)| {
                let started = c.now();
                let mut chunk = lua
                    .load(source.as_bytes().to_vec())
                    .set_name(format!("={name}"))
                    .set_mode(ChunkMode::Text);
                if let Some(env) = env {
                    chunk = chunk.set_environment(env);
                }
                let f = chunk.into_function();
                compiling.exclude_compilation(started, c.now());
                f
            },
        )?;
        let libraries = lua.create_table()?;
        for (name, source) in bindings.libraries {
            libraries.set(*name, *source)?;
        }
        let traceback: Function = lua.globals().get::<Table>("debug")?.get("traceback")?;
        // The share of its budget the entry in progress has spent (0 outside an entry), for the
        // libraries that split long work across a task's entries.
        let spending = budget.clone();
        let c = clock.clone();
        let spent = lua.create_function(move |_, ()| Ok(spending.spent(c.now())))?;
        // The milliseconds of its budget the entry in progress has left, for the plugin itself
        // (`task.budget_left`).
        let leaving = budget.clone();
        let c = clock.clone();
        let left = lua.create_function(move |_, ()| Ok(leaving.left_ms(c.now())))?;
        let (api, dispatch, new_entry, kit): (Table, Function, Function, Table) = lua
            .load(base)
            .set_name("=bindings")
            .set_mode(ChunkMode::Text)
            .call((hostcall, compile, traceback, libraries, spent, left))?;
        // The equipment slots by name, for a game's layer to give as `game.slots`.
        let slots = lua.create_table()?;
        for (name, bits) in dereth_plugin_api::slots::EQUIPMENT_SLOTS {
            slots.set(*name, *bits)?;
        }
        kit.set("slots", slots)?;
        lua.load(bindings.layer)
            .set_name(format!("=bindings.{}", bindings.name))
            .set_mode(ChunkMode::Text)
            .call::<()>((api.clone(), kit))?;
        lua.set_app_data(HostChunks(
            ["bindings".to_owned(), format!("bindings.{}", bindings.name)]
                .into_iter()
                .chain(
                    bindings
                        .libraries
                        .iter()
                        .map(|(name, _)| (*name).to_owned()),
                )
                .collect(),
        ));
        let globals = lua.globals();
        let mut api_names = Vec::new();
        for pair in api.pairs::<String, mlua::Value>() {
            let (k, v) = pair?;
            api_names.push(k.clone());
            globals.set(k, v)?;
        }
        // The API's tables answer from the game as it is now (`game.player.level`,
        // `store.character.x`): the compiler is told they change, or it would read such a path
        // once, when the code is loaded, and keep that value.
        lua.set_compiler(mlua::chunk::Compiler::new().set_mutable_globals(api_names));
        // Source is compiled only through `require`, and only from the plugin's own package.
        globals.set("loadstring", mlua::Value::Nil)?;
        lua.sandbox(true)?;
        lua.set_memory_limit(limits.memory_bytes)?;
        Ok(Self {
            lua,
            dispatch,
            new_entry,
            budget,
            clock,
            limits,
            profile,
        })
    }

    /// Run `body` inside the VM with `host` reachable through the host call, under the budget.
    fn enter<R>(
        &mut self,
        host: &mut dyn HostCalls,
        label: &str,
        body: impl FnOnce(&Lua) -> mlua::Result<R>,
    ) -> Result<R, ScriptError> {
        let clock = &*self.clock;
        let entered = clock.now();
        if let Some(p) = &self.profile {
            p.begin(entered);
        }
        let cell = RefCell::new(host);
        let lua = &self.lua;
        self.budget.tripped.set(false);
        self.budget.grace.set(None);
        self.budget.work.set(0);
        let entries = if label == "load" {
            LOAD_BUDGETS
        } else {
            dereth_plugin_api::engine::entry_budgets(label)
        };
        let began = clock.now();
        self.budget.began.set(Some(began));
        self.budget.pause.set(Duration::ZERO);
        self.budget.sample(began);
        let budget_ms = self.limits.call_budget_ms.max(0.0) * entries;
        self.budget
            .deadline
            .set(Some(began + Duration::from_secs_f64(budget_ms / 1000.0)));
        self.budget.stop.set(Some(
            began + Duration::from_secs_f64(budget_ms.max(self.limits.stop_ms) / 1000.0),
        ));
        let profile = self.profile.as_deref();
        let new_entry = self.new_entry.clone();
        let result = lua.scope(|scope| {
            // The host's time answering a call is the entry's time: the deadline stays where it
            // is, and the next interrupt past it stops the entry.
            let call = scope.create_function(|lua, args: MultiValue| {
                let start = clock.now();
                let op = profile.map(|_| match args.front() {
                    Some(mlua::Value::String(s)) => s.to_string_lossy(),
                    _ => String::new(),
                });
                let out = host_call(lua, &cell, args);
                if self.budget.sampled.get().is_some() || profile.is_some() {
                    let now = clock.now();
                    let elapsed = now.saturating_sub(start);
                    self.budget.in_host.set(self.budget.in_host.get() + elapsed);
                    if let (Some(p), Some(op)) = (profile, op) {
                        p.host_call(&op, elapsed, now);
                    }
                }
                out
            })?;
            lua.set_named_registry_value(HOST_KEY, call)?;
            new_entry.call::<()>(())?;
            body(lua)
        });
        self.budget.deadline.set(None);
        self.budget.stop.set(None);
        self.budget.began.set(None);
        let _ = lua.set_named_registry_value(HOST_KEY, mlua::Value::Nil);
        let pause = self.budget.pause.get();
        if !pause.is_zero() {
            cell.borrow_mut().note(&format!(
                "{label}: the game thread was off the CPU for {:.1} ms",
                pause.as_secs_f64() * 1000.0
            ));
        }
        let table = self.profile.as_ref().and_then(|p| {
            let now = clock.now();
            p.end(label, now.saturating_sub(entered), lua.used_memory(), now)
        });
        if let Some(table) = table {
            // To the plugin's record, which the client also writes to its log.
            if let Ok(mut host) = cell.try_borrow_mut() {
                host.note(&format!("profile {table}"));
            }
        }
        let result = result.map_err(|e| self.error(&e));
        if matches!(&result, Err(e) if e.kind == ScriptErrorKind::Memory) {
            // What the failed entry allocated is garbage now; collect it so the next entry starts
            // from what the plugin actually keeps.
            let _ = self.lua.gc_collect();
        }
        result
    }

    fn error(&self, e: &mlua::Error) -> ScriptError {
        if self.budget.tripped.take() {
            return ScriptError::new(ScriptErrorKind::Budget, e.to_string());
        }
        match e {
            mlua::Error::SyntaxError { message, .. } => {
                ScriptError::new(ScriptErrorKind::Syntax, message.clone())
            }
            mlua::Error::MemoryError(m) => ScriptError::new(ScriptErrorKind::Memory, m.clone()),
            other => classify(other.to_string()),
        }
    }
}

/// A handler's failure message, as the kind it is.
fn classify(message: String) -> ScriptError {
    if message.contains("not enough memory") {
        ScriptError::new(ScriptErrorKind::Memory, message)
    } else {
        ScriptError::new(ScriptErrorKind::Runtime, message)
    }
}

/// One call from the plugin into the host.
fn host_call(
    lua: &Lua,
    host: &RefCell<&mut dyn HostCalls>,
    args: MultiValue,
) -> mlua::Result<MultiValue> {
    let mut host = host
        .try_borrow_mut()
        .map_err(|_| mlua::Error::runtime("a host call cannot re-enter itself"))?;
    let mut args = args.into_iter();
    let op = match args.next() {
        Some(mlua::Value::String(s)) => s.to_str()?.to_owned(),
        _ => {
            return Err(mlua::Error::runtime(
                "a host call names its operation first",
            ));
        }
    };
    match op.as_str() {
        "console.print" => {
            // Only what the console keeps of the line is copied out of the VM.
            let text = match args.next() {
                Some(mlua::Value::String(s)) => {
                    let b = s.as_bytes();
                    let cut = &b[..b
                        .len()
                        .min(dereth_plugin_api::engine::CONSOLE_LINE_BYTES + 4)];
                    String::from_utf8_lossy(cut).into_owned()
                }
                _ => String::new(),
            };
            host.console(&dereth_plugin_api::engine::console_line(&text));
            Ok(MultiValue::new())
        }
        "module.source" => {
            let name = match args.next() {
                Some(mlua::Value::String(s)) => s.to_str()?.to_owned(),
                _ => return Err(mlua::Error::runtime("require(name): name must be a string")),
            };
            let src = host.module_source(&name);
            Ok(MultiValue::from_vec(vec![match src {
                Some(s) => mlua::Value::String(lua.create_string(s)?),
                None => mlua::Value::Nil,
            }]))
        }
        _ => {
            // One budget for the call's arguments together.
            let mut budget = Copy::default();
            let vals = args
                .map(|v| budget.copy(&v, 0))
                .collect::<mlua::Result<Vec<_>>>()?;
            let out = match host.call(&op, &vals) {
                Ok(out) => out,
                // Still being read: no error, but nil and the word, for the plugin to ask again.
                Err(dereth_plugin_api::CallError::Pending) => {
                    return Ok(MultiValue::from_vec(vec![
                        mlua::Value::Nil,
                        mlua::Value::String(lua.create_string(dereth_plugin_api::engine::PENDING)?),
                    ]));
                }
                Err(e) => return Err(mlua::Error::runtime(e.to_string())),
            };
            Ok(MultiValue::from_vec(vec![from_value(lua, &out, 0)?]))
        }
    }
}

/// A Lua value as a plain value. A table whose keys are exactly `1..=n` is a list; any other
/// table is a map, its keys strings (a number key is written as its decimal text).
///
/// # Errors
/// A function, a coroutine or userdata, nesting past [`MAX_DEPTH`], a table that holds itself, or
/// a value larger than one copy into the host may be ([`dereth_plugin_api::engine::CopyBudget`]).
pub fn to_value(v: &mlua::Value, depth: usize) -> mlua::Result<Value> {
    Copy::default().copy(v, depth)
}

/// One copy of a plugin's values into the host: what it has used of the copy's bounds, and the
/// tables it is inside, so that a table holding itself is refused rather than followed.
///
/// A table is read in one pass, each entry copied as it is read ([`Copy::table`]). Where that could
/// come out other than reading it in two (its entries counted and gathered, then copied: the copy
/// this one stands for), the value is copied again from where it began in two passes
/// ([`Copy::table_in_two`]): on any error, so that the error and the bounds it is held to are the
/// same, and for a table whose entries are as many as its length but not all at `1..=n`, which two
/// passes copy as the list `t[1..=n]`.
#[derive(Default)]
struct Copy {
    budget: dereth_plugin_api::engine::CopyBudget,
    inside: Vec<*const std::ffi::c_void>,
    /// Copying in two passes.
    in_two: bool,
}

/// What a one-pass copy says when it must be done again in two; never seen outside [`Copy::copy`].
const IN_TWO: &str = "copied again in two passes";

/// An entry's key as a one-pass copy reads it: a place `1..=n` of the table's list, or a map key.
enum Key {
    At(usize),
    Text(String),
}

impl Copy {
    fn take(&mut self, bytes: usize) -> mlua::Result<()> {
        self.budget.take(bytes).map_err(mlua::Error::runtime)
    }

    /// `v` copied, as [`struct@Copy`] says: in one pass, or again in two from where it began.
    fn copy(&mut self, v: &mlua::Value, depth: usize) -> mlua::Result<Value> {
        if self.in_two {
            return self.value(v, depth);
        }
        let budget = self.budget.clone();
        self.value(v, depth).or_else(|_| {
            self.budget = budget;
            self.in_two = true;
            let out = self.value(v, depth);
            self.in_two = false;
            out
        })
    }

    fn value(&mut self, v: &mlua::Value, depth: usize) -> mlua::Result<Value> {
        if depth > MAX_DEPTH {
            return Err(mlua::Error::runtime(
                "a value nested too deeply to pass to the host",
            ));
        }
        Ok(match v {
            mlua::Value::Nil => {
                self.take(8)?;
                Value::Nil
            }
            mlua::Value::Boolean(b) => {
                self.take(8)?;
                Value::Bool(*b)
            }
            // A whole number the VM hands over as an integer (32 bits in a browser, 64 elsewhere) is
            // a number like any other: whole within ±2^53, so a browser and a desktop agree.
            mlua::Value::Integer(i) => {
                self.take(8)?;
                number(integer(*i))
            }
            mlua::Value::Number(n) => {
                self.take(8)?;
                number(*n)
            }
            mlua::Value::String(s) => {
                // Counted before it is copied.
                self.take(s.as_bytes().len())?;
                Value::Str(s.to_string_lossy())
            }
            mlua::Value::Buffer(b) => {
                // Only an operation's own argument may be bytes ([`Value::Bytes`]).
                if depth > 0 {
                    return Err(mlua::Error::runtime(
                        "a buffer can be handed to the host only as an argument of its own",
                    ));
                }
                self.budget
                    .take_bytes(b.len())
                    .map_err(mlua::Error::runtime)?;
                Value::Bytes(b.to_vec())
            }
            mlua::Value::Table(t) => {
                let at = t.to_pointer();
                if self.inside.contains(&at) {
                    return Err(mlua::Error::runtime(
                        "a table that holds itself cannot be passed to the host",
                    ));
                }
                self.take(16)?;
                self.inside.push(at);
                let out = self.table(t, depth);
                self.inside.pop();
                out?
            }
            other => {
                return Err(mlua::Error::runtime(format!(
                    "a {} cannot be passed to the host",
                    other.type_name()
                )));
            }
        })
    }

    /// A table in one pass: each entry counted and copied as it is read, the list's by its index
    /// wherever it lies in the table, then a list when its keys are exactly `1..=n`, else a map
    /// with the entries in the order read.
    fn table(&mut self, t: &mlua::Table, depth: usize) -> mlua::Result<Value> {
        if self.in_two {
            return self.table_in_two(t, depth);
        }
        let n = t.raw_len();
        if n == 0 {
            // No list: every key is a map key, each entry put in the map as it is read.
            let mut map = BTreeMap::new();
            t.for_each(|k: mlua::Value, v: mlua::Value| {
                let Key::Text(key) = self.key(&k, 0)? else {
                    unreachable!("no place in a table of length 0")
                };
                map.insert(key, self.value(&v, depth + 1)?);
                Ok(())
            })?;
            return Ok(if map.is_empty() {
                Value::List(Vec::new())
            } else {
                Value::Map(map)
            });
        }
        let mut entries: Vec<(Key, Value)> = Vec::with_capacity(n);
        let mut at = 0;
        t.for_each(|k: mlua::Value, v: mlua::Value| {
            let key = self.key(&k, n)?;
            if matches!(key, Key::At(_)) {
                at += 1;
            }
            entries.push((key, self.value(&v, depth + 1)?));
            Ok(())
        })?;
        if entries.len() == n && at < n {
            return Err(mlua::Error::runtime(IN_TWO));
        }
        Ok(assembled(n, entries))
    }

    /// An entry's key in a table of length `n`, a text key counted as it is read.
    fn key(&mut self, k: &mlua::Value, n: usize) -> mlua::Result<Key> {
        let index = |i: i64| {
            usize::try_from(i)
                .ok()
                .filter(|i| (1..=n).contains(i))
                .map(Key::At)
        };
        // A Luau integer is 32 bits in a browser, 64 elsewhere.
        #[allow(clippy::useless_conversion)]
        Ok(match k {
            mlua::Value::String(s) => {
                self.budget
                    .take_key(s.as_bytes().len())
                    .map_err(mlua::Error::runtime)?;
                Key::Text(s.to_string_lossy())
            }
            mlua::Value::Integer(i) => match number(integer(*i)) {
                Value::Int(i) => index(i).unwrap_or_else(|| Key::Text(i.to_string())),
                _ => Key::Text(number_key(integer(*i))),
            },
            mlua::Value::Number(x) => match number(*x) {
                Value::Int(i) => index(i).unwrap_or_else(|| Key::Text(i.to_string())),
                _ => Key::Text(number_key(*x)),
            },
            _ => return Err(mlua::Error::runtime(IN_TWO)),
        })
    }

    /// A table in two passes: each entry counted as it is gathered, so a table too large to copy
    /// is refused before any of it is copied; then `t[1..=n]` when it has as many entries as its
    /// length `n`, else a map of every entry.
    fn table_in_two(&mut self, t: &mlua::Table, depth: usize) -> mlua::Result<Value> {
        let n = t.raw_len();
        let mut entries: Vec<(mlua::Value, mlua::Value)> = Vec::new();
        for pair in t.pairs::<mlua::Value, mlua::Value>() {
            // Each entry is its value, counted as it is copied; the room for it is checked as it
            // is read, so a table too large to copy is refused before it is gathered.
            self.budget
                .room(entries.len() + 1)
                .map_err(mlua::Error::runtime)?;
            entries.push(pair?);
        }
        if entries.is_empty() {
            return Ok(Value::List(Vec::new()));
        }
        if n > 0 && entries.len() == n {
            let mut list = Vec::with_capacity(n);
            for i in 1..=n {
                list.push(self.value(&t.raw_get::<mlua::Value>(i)?, depth + 1)?);
            }
            return Ok(Value::List(list));
        }
        let mut map = BTreeMap::new();
        for (k, val) in &entries {
            let key = match k {
                mlua::Value::String(s) => {
                    self.budget
                        .take_key(s.as_bytes().len())
                        .map_err(mlua::Error::runtime)?;
                    s.to_string_lossy()
                }
                mlua::Value::Integer(i) => match number(integer(*i)) {
                    Value::Int(i) => i.to_string(),
                    _ => number_key(integer(*i)),
                },
                mlua::Value::Number(n) => match number(*n) {
                    Value::Int(i) => i.to_string(),
                    _ => number_key(*n),
                },
                _ => {
                    return Err(mlua::Error::runtime(
                        "only string and number keys can be passed to the host",
                    ));
                }
            };
            map.insert(key, self.value(val, depth + 1)?);
        }
        Ok(Value::Map(map))
    }
}

/// An integer the VM hands over, as the number it is.
#[allow(clippy::cast_precision_loss, clippy::useless_conversion)]
fn integer(i: mlua::Integer) -> f64 {
    // LINT-OK: a Luau number is a double: the integer mlua makes of one is exactly a double.
    i64::from(i) as f64
}

/// A number key that is not a whole number within ±2^53 as text: the shortest decimal that reads
/// back as the same number, plain from 1e-4 up to 1e16 and in exponent form outside that (`1.5`,
/// `1e-5`, `1e300`), a whole one with `.0` (`9007199254740994.0`), `inf` and `-inf` as themselves.
/// It is how a number that is not whole is written wherever the host writes one as text.
fn number_key(n: f64) -> String {
    format!("{n:?}")
}

/// A table of length `n` from its entries in the order they were read, each value already copied:
/// a list when every key is a place `1..=n` (each value at its own place, in whatever order the
/// table gave them), else a map, a later entry of the same text replacing an earlier one.
fn assembled(n: usize, entries: Vec<(Key, Value)>) -> Value {
    if entries.is_empty() {
        return Value::List(Vec::new());
    }
    if entries.len() == n && entries.iter().all(|(k, _)| matches!(k, Key::At(_))) {
        let mut list = vec![Value::Nil; n];
        for (k, v) in entries {
            if let Key::At(i) = k {
                list[i - 1] = v;
            }
        }
        return Value::List(list);
    }
    let mut map = BTreeMap::new();
    for (k, v) in entries {
        let key = match k {
            Key::At(i) => i.to_string(),
            Key::Text(s) => s,
        };
        map.insert(key, v);
    }
    Value::Map(map)
}

/// A Luau number (every number is a double) as an integer when it is one.
fn number(n: f64) -> Value {
    if n.fract() == 0.0 && n.abs() <= 9_007_199_254_740_992.0 {
        #[allow(clippy::cast_possible_truncation)]
        // LINT-OK: integral and within 2^53, so the conversion is exact.
        let i = n as i64;
        Value::Int(i)
    } else {
        Value::Num(n)
    }
}

/// A plain value as a Lua value.
///
/// # Errors
/// Nesting past [`MAX_DEPTH`], or the VM's memory limit.
pub fn from_value(lua: &Lua, v: &Value, depth: usize) -> mlua::Result<mlua::Value> {
    if depth > MAX_DEPTH {
        return Err(mlua::Error::runtime(
            "a value nested too deeply to pass to the plugin",
        ));
    }
    Ok(match v {
        Value::Nil => mlua::Value::Nil,
        Value::Bool(b) => mlua::Value::Boolean(*b),
        #[allow(clippy::cast_precision_loss)]
        Value::Int(i) => mlua::Value::Number(*i as f64),
        Value::Num(n) => mlua::Value::Number(*n),
        Value::Str(s) => mlua::Value::String(lua.create_string(s)?),
        Value::List(l) => {
            let t = lua.create_table_with_capacity(l.len(), 0)?;
            for (i, e) in l.iter().enumerate() {
                t.raw_set(i + 1, from_value(lua, e, depth + 1)?)?;
            }
            mlua::Value::Table(t)
        }
        Value::Map(m) => {
            let t = lua.create_table_with_capacity(0, m.len())?;
            for (k, e) in m {
                t.raw_set(k.as_str(), from_value(lua, e, depth + 1)?)?;
            }
            mlua::Value::Table(t)
        }
        Value::Bytes(b) => mlua::Value::Buffer(lua.create_buffer(b)?),
    })
}

impl ScriptInstance for LuauInstance {
    fn load(
        &mut self,
        host: &mut dyn HostCalls,
        chunk_name: &str,
        source: &str,
    ) -> Result<(), ScriptError> {
        let budget = Rc::clone(&self.budget);
        let clock = Rc::clone(&self.clock);
        self.enter(host, "load", |lua| {
            let started = clock.now();
            let chunk = lua
                .load(source)
                .set_name(format!("={chunk_name}"))
                .set_mode(ChunkMode::Text)
                .into_function()?;
            budget.exclude_compilation(started, clock.now());
            chunk.call::<()>(())
        })?;
        if self.budget.tripped.take() {
            return Err(ScriptError::new(
                ScriptErrorKind::Budget,
                "the plugin ran past its time budget (the script caught the error)".to_owned(),
            ));
        }
        Ok(())
    }

    fn deliver(&mut self, host: &mut dyn HostCalls, event: &Event) -> Result<Value, ScriptError> {
        let dispatch = self.dispatch.clone();
        let name = event.name.clone();
        let data = event.data.clone();
        let label = event.name.clone();
        let outcome = self.enter(
            host,
            &label,
            move |lua| -> mlua::Result<Result<Value, String>> {
                // The two lifecycle hooks are the plugin's own globals, not handlers.
                let hook = match name.as_str() {
                    "plugin.unload" => Some("on_unload"),
                    "plugin.reload" => Some("on_reload"),
                    _ => None,
                };
                if let Some(hook) = hook {
                    let f: Option<Function> = lua.globals().get(hook)?;
                    let Some(f) = f else {
                        return Ok(Ok(Value::Nil));
                    };
                    let arg = from_value(lua, &data, 0)?;
                    return Ok(match f.call::<mlua::Value>(arg) {
                        Ok(v) => Ok(to_value(&v, 0).unwrap_or(Value::Nil)),
                        Err(e) => Err(e.to_string()),
                    });
                }
                let arg = from_value(lua, &data, 0)?;
                let first_error: Option<String> = dispatch.call((name.as_str(), arg))?;
                Ok(first_error.map_or(Ok(Value::Nil), Err))
            },
        )?;
        let outcome = outcome.map_err(|message| {
            if self.budget.tripped.take() {
                ScriptError::new(ScriptErrorKind::Budget, message)
            } else {
                let e = classify(message);
                if e.kind == ScriptErrorKind::Memory {
                    let _ = self.lua.gc_collect();
                }
                e
            }
        });
        // An overrun the script caught within its grace (a task that reported it, a `pcall` that
        // noted it) is still an overrun.
        if outcome.is_ok() && self.budget.tripped.take() {
            return Err(ScriptError::new(
                ScriptErrorKind::Budget,
                "the plugin ran past its time budget (the script caught the error)".to_owned(),
            ));
        }
        outcome
    }

    fn memory_used(&self) -> usize {
        self.lua.used_memory()
    }
}

#[cfg(test)]
mod tests;
