//! Playing a case through a host's fixture.

use std::collections::BTreeMap;
use std::path::Path;

use serde_json::{Map, Value};

use crate::case::{Budget, Case, Scenario, Side, Step};
use crate::check::check;
use crate::outcome::Outcome;
use crate::version::Version;

/// What a host is and what its fixture can do: its answer to `describe`, which the runner selects
/// the cases it runs by.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Description {
    /// The host's name.
    pub host: String,
    /// The host's version.
    pub version: String,
    /// The API version it implements.
    pub api: Version,
    /// The game it is a host for: `dereth` or `auberean`.
    pub game: String,
    /// The profiles it claims.
    pub profiles: Vec<String>,
    /// The capabilities it offers, by name.
    pub capabilities: Vec<String>,
    /// The extensions it offers, each with its version.
    pub extensions: BTreeMap<String, u32>,
    /// What its fixture can do, as a case's header names needs ([`crate::needs`]); a name ending
    /// in `*` covers every need it begins (`input.*`).
    pub needs: Vec<String>,
    /// The clock its frames run on.
    pub clock: Clock,
}

/// The clock a host's frames run on in a case.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Clock {
    /// Its own, which `advance` runs on as fast as the frames go: the same run goes the same way
    /// on any machine.
    #[default]
    Virtual,
    /// A real client's frame clock: `advance` waits for the time to pass.
    Real,
}

impl Clock {
    /// Its name in a description and a report: `virtual` or `real`.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Virtual => "virtual",
            Self::Real => "real",
        }
    }

    /// The clock of that name; `None` for no such clock.
    #[must_use]
    pub fn parse(name: &str) -> Option<Self> {
        match name {
            "virtual" => Some(Self::Virtual),
            "real" => Some(Self::Real),
            _ => None,
        }
    }
}

impl Description {
    /// Whether its fixture can do `need`. Any world (`world.any`) is the scripted world or a live
    /// one.
    #[must_use]
    pub fn supports(&self, need: &str) -> bool {
        if need == "world.any" && (self.supports("world.scripted") || self.supports("world.live")) {
            return true;
        }
        self.needs.iter().any(|n| match n.strip_suffix('*') {
            Some(prefix) => need.starts_with(prefix),
            None => n == need,
        })
    }

    /// Whether it offers `capability`: a capability by its name, or an extension by its name and
    /// at least the version after an `@` (`x-example.radar@2`).
    #[must_use]
    pub fn offers(&self, capability: &str) -> bool {
        let (name, want) = match capability.split_once('@') {
            Some((n, v)) => (n, v.parse::<u32>().ok()),
            None => (capability, None),
        };
        self.capabilities.iter().any(|c| c == name)
            || self
                .extensions
                .get(name)
                .is_some_and(|have| want.is_none_or(|w| *have >= w))
    }
}

/// What a host does for the runner: sets up a case's scenario, plays its steps in the host's own
/// way, and collects what came out. Reading cases, timing steps and comparing results are the
/// runner's, so no two hosts can disagree about what a case means.
///
/// Time is the runner's: the host steps its own frames on a virtual clock up to each
/// [`Fixture::advance`], so a case's outcome never turns on how fast the machine runs it.
pub trait Fixture {
    /// What the host is and what its fixture can do.
    ///
    /// # Errors
    /// The host failed.
    fn describe(&mut self) -> Result<Description, FixtureError>;

    /// Start a case: its host's configuration, before any plugin is loaded.
    ///
    /// # Errors
    /// The host cannot be configured so.
    fn begin(&mut self, begin: &Begin<'_>) -> Result<(), FixtureError>;

    /// Load a plugin package from its folder, as a player-installed one: the case's own first,
    /// then each of `[host] also`. Answers its id.
    ///
    /// # Errors
    /// The package cannot be loaded by this fixture (a plugin the host refuses is still loaded
    /// as far as this goes: its status says so).
    fn load(&mut self, package: &Path) -> Result<String, FixtureError>;

    /// Enter a scripted world: its `character`, its flags and its tables, as `conformance.md`
    /// describes the scripted world.
    ///
    /// # Errors
    /// The host cannot fake a server, or cannot fake this world.
    fn scripted_world(&mut self, world: &Map<String, Value>) -> Result<(), FixtureError>;

    /// Show the character list (`characters`, `still_in_world`), then enter the scripted world
    /// `world` by logging on.
    ///
    /// # Errors
    /// The host cannot fake a pre-game.
    fn pregame(
        &mut self,
        pregame: &Map<String, Value>,
        world: &Map<String, Value>,
    ) -> Result<(), FixtureError>;

    /// Put the character in a live world, in a fresh state: in the world and standing on clear,
    /// level, open ground at least `ground` meters about, in peace mode, with nothing selected,
    /// in no fight, no fellowship and no trade, with no vendor or panel open, and with the
    /// character's options as the fixture found them at its start. For a case in any world
    /// ([`Scenario::Any`]) on a host with no scripted world.
    ///
    /// # Errors
    /// The host has no live world ([`FixtureError::Unsupported`], the default), or cannot get the
    /// character to that state.
    fn live_world(&mut self, ground: f64) -> Result<(), FixtureError> {
        let _ = ground;
        Err(FixtureError::Unsupported("world.live".to_owned()))
    }

    /// Play a recorded session from the public recordings, as `character` (the first one where
    /// `None`), up to entering the world.
    ///
    /// # Errors
    /// The host cannot replay a recording.
    fn replay(&mut self, session: &str, character: Option<&str>) -> Result<(), FixtureError>;

    /// Run the host's frames until `to` seconds after entering the world (after loading, with no
    /// world); nothing where it is there already.
    ///
    /// # Errors
    /// The host failed.
    fn advance(&mut self, to: f64) -> Result<(), FixtureError>;

    /// Take a player's step ([`Side::Player`]).
    ///
    /// # Errors
    /// The host does not take this kind of step, or failed.
    fn input(&mut self, step: &Step) -> Result<(), FixtureError>;

    /// Take a server's step ([`Side::Server`]).
    ///
    /// # Errors
    /// The host's scripted server does not take this kind of step, or failed.
    fn server(&mut self, step: &Step) -> Result<(), FixtureError>;

    /// What the case produced: `plugin`'s status and console, and what the host did.
    ///
    /// # Errors
    /// The host failed.
    fn collect(&mut self, plugin: &str) -> Result<Outcome, FixtureError>;

    /// End the case: drop its plugins, stores, world and windows.
    fn end(&mut self);
}

/// A case's start, as a fixture is given it.
#[derive(Debug, Clone, Copy)]
pub struct Begin<'a> {
    /// The case, `profile/name`.
    pub case: &'a str,
    /// The time budget its plugins run under.
    pub budget: Budget,
    /// Its `[host]` table: the host's configuration.
    pub host: &'a Map<String, Value>,
    /// Its HTTPS answers: each URL and the body the host answers it with.
    pub net: &'a [(String, Vec<u8>)],
    /// Its `[bindings]` table: the client's keys.
    pub bindings: Option<&'a Map<String, Value>>,
}

/// Why a fixture did not do what it was asked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FixtureError {
    /// It does not do this: the case is skipped, naming it.
    Unsupported(String),
    /// It failed: the case is an error, not a failure.
    Failed(String),
}

/// How a case went.
#[derive(Debug, Clone, PartialEq)]
pub enum Verdict {
    /// Everything it expects held.
    Pass,
    /// It ran, and produced something other than it expects: each difference.
    Fail(Vec<String>),
    /// It was not run, for a reason a host may have: why (a capability it does not offer, a
    /// API version it does not implement).
    Skip(String),
    /// It was not run because the fixture lacks what it needs: the need.
    Lacks(String),
    /// The host failed: why.
    Error(String),
}

/// A case's run.
#[derive(Debug, Clone)]
pub struct CaseRun {
    /// The case, `profile/name`.
    pub case: String,
    /// How it went.
    pub verdict: Verdict,
    /// What it produced, where it ran to the end.
    pub outcome: Option<Outcome>,
}

impl CaseRun {
    /// Whether it passed.
    #[must_use]
    pub fn passed(&self) -> bool {
        self.verdict == Verdict::Pass
    }
}

/// Which world a case in any world runs in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AnyWorld {
    /// The scripted world, with nothing in it but the character.
    Scripted,
    /// A live one ([`Fixture::live_world`]).
    Live,
}

impl AnyWorld {
    /// The one for a host so described: the scripted world where its fixture has it.
    #[must_use]
    pub fn for_host(host: &Description) -> Self {
        if host.supports("world.scripted") {
            Self::Scripted
        } else {
            Self::Live
        }
    }
}

/// Run a case on `fixture` and check what it produced; a case in any world runs in the scripted
/// world.
pub fn run_case(fixture: &mut dyn Fixture, case: &Case) -> CaseRun {
    run_case_in(fixture, case, AnyWorld::Scripted)
}

/// Run a case on `fixture` and check what it produced; a case in any world runs in `any`.
pub fn run_case_in(fixture: &mut dyn Fixture, case: &Case, any: AnyWorld) -> CaseRun {
    let id = case.id();
    let result = play(fixture, case, any);
    fixture.end();
    let (verdict, outcome) = match result {
        Ok(out) => {
            let diffs = check(case, &out);
            let verdict = if diffs.is_empty() {
                Verdict::Pass
            } else {
                Verdict::Fail(diffs)
            };
            (verdict, Some(out))
        }
        Err(FixtureError::Unsupported(what)) => (Verdict::Lacks(what), None),
        Err(FixtureError::Failed(why)) => (Verdict::Error(why), None),
    };
    CaseRun {
        case: id,
        verdict,
        outcome,
    }
}

fn play(f: &mut dyn Fixture, case: &Case, any: AnyWorld) -> Result<Outcome, FixtureError> {
    let id = case.id();
    f.begin(&Begin {
        case: &id,
        budget: case.budget(),
        host: &case.host,
        net: &case.net,
        bindings: case.bindings.as_ref(),
    })?;
    // The plugin loads before the world, so that it hears the login; the host's other plugins
    // after it. One a `load` step loads waits for that step.
    let late = case.loaded_late();
    let mut plugin = crate::case::plugin_id(&case.dir);
    if !late.contains(&case.dir) {
        plugin = f.load(&case.dir)?;
    }
    for other in case.also() {
        if !late.contains(&other) {
            f.load(&other)?;
        }
    }
    match &case.scenario {
        Scenario::Frames => {}
        Scenario::Replay {
            session, character, ..
        } => f.replay(session, character.as_deref())?,
        Scenario::Scripted { world, .. } => f.scripted_world(world)?,
        Scenario::Any { ground, .. } => match any {
            AnyWorld::Scripted => {
                let mut world = Map::new();
                world.insert(
                    "character".to_owned(),
                    Value::from(crate::case::DEFAULT_CHARACTER),
                );
                f.scripted_world(&world)?;
            }
            AnyWorld::Live => f.live_world(*ground)?,
        },
        Scenario::Pregame { pregame, world, .. } => f.pregame(pregame, world)?,
    }
    for step in &case.steps {
        f.advance(step.after)?;
        if step.kind == "load" {
            // The player installs the plugin now: loaded as it would be before the world.
            let id = step
                .args
                .get("load")
                .and_then(Value::as_str)
                .unwrap_or_default();
            let dirs = std::iter::once(case.dir.clone()).chain(case.also());
            if let Some(dir) = dirs.into_iter().find(|d| crate::case::plugin_id(d) == id) {
                let loaded = f.load(&dir)?;
                if dir == case.dir {
                    plugin = loaded;
                }
            }
            continue;
        }
        match step.side {
            Side::Player => f.input(step)?,
            Side::Server => f.server(step)?,
        }
    }
    f.advance(case.seconds())?;
    f.collect(&plugin)
}
