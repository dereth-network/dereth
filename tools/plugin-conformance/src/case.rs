//! A case, read from its folder: its header, its scenario, its steps and its expectations.

use std::path::{Path, PathBuf};

use serde_json::{Map, Value};

use crate::needs;
use crate::version::Version;

/// The keys a case's `expect.toml` may hold at its top.
const TOP_KEYS: &[&str] = &[
    "says", "case", "scenario", "object", "portal", "place", "recall", "wall", "ledge", "ceiling",
    "room", "contract", "spell", "skill", "step", "expect", "host", "net", "bindings",
];

/// The tables of a scripted world that sit at the top of `expect.toml`, each an array of tables.
pub const WORLD_TABLES: &[&str] = &[
    "object", "portal", "place", "recall", "wall", "ledge", "ceiling", "room", "contract", "spell",
    "skill",
];

/// The tables of a scripted world whose entries may each stand for many alike (`count`, `step`).
const COUNTED_TABLES: &[&str] = &["portal", "place"];

/// The keys of `[scenario]` that say which scenario it is, rather than describe its world.
const SCENARIO_KEYS: &[&str] = &["world", "session", "seconds", "pregame"];

/// The clear ground, in meters, a case in any world has around the character where it says none.
pub const DEFAULT_GROUND: f64 = 30.0;

/// What a case in any world writes on a line of its Lua where a number that looks like a place is
/// not one.
pub const NOT_A_PLACE: &str = "-- not a place";

/// The keys of `[case]`.
const HEADER_KEYS: &[&str] = &["profile", "since", "until", "game", "needs", "budget"];

/// What a case may expect, each compared by [`crate::check()`].
pub const EXPECT_KEYS: &[&str] = &[
    "status",
    "console",
    "printed",
    "printed_naming",
    "events",
    "hidden",
    "sent",
    "moves",
    "bar",
    "copied",
    "keys",
    "played",
    "overlays",
    "place",
    "ui",
    "layout",
    "immediate",
];

/// The steps the player takes, each a key of a `[[step]]` with the arguments beside it.
pub const PLAYER_STEPS: &[&str] = &[
    "say",
    "click",
    "set",
    "bar",
    "resize",
    "minimize",
    "canvas",
    "hotkey",
    "load",
    "unload",
    "select",
    "world_pick",
    "key_for",
    "press_key",
    "answer",
    "answer_question",
    "choose",
    "map_click",
    "player_moves",
    "pointer",
    "press",
    "hold",
    "drop",
    "pick_up",
    "cancel_drag",
    "key",
    "type",
    "paste",
];

/// The steps a scripted world's server takes.
pub const SERVER_STEPS: &[&str] = &[
    "teleport",
    "die",
    "server_takes_control",
    "move_object",
    "leave_world",
    "enter_world",
    "hear",
    "spawn",
    "remove",
    "offer_recipes",
    "answer_recipes",
    "ask_craft",
    "ask",
    "take_back",
    "contract",
    "myquests",
];

/// The games a case may be for.
pub const GAMES: &[&str] = &["dereth", "auberean", "any"];

/// The character a scripted world plays when its case names none.
pub const DEFAULT_CHARACTER: &str = "Tester";

/// A case's header (`[case]`): what it is for and what it needs of a host.
#[derive(Debug, Clone, PartialEq)]
pub struct Header {
    /// Its profile, as its folder says.
    pub profile: String,
    /// The first API version whose behavior it pins.
    pub since: Version,
    /// The last, when a later major changes the behavior.
    pub until: Option<Version>,
    /// The game it is for: `dereth`, `auberean` or `any`.
    pub game: String,
    /// What it needs of a host's fixture ([`crate::needs`]), in order.
    pub needs: Vec<String>,
    /// The time budget its plugin runs under.
    pub budget: Budget,
}

/// The time budget a case's plugin runs under.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Budget {
    /// Unhurried: no entry is stopped for its time however slow the machine (the default).
    #[default]
    Unhurried,
    /// The host's own budget, timed as each entry runs: for the cases about the budget itself.
    Host,
}

impl Budget {
    /// Its name in a header.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Unhurried => "unhurried",
            Self::Host => "host",
        }
    }
}

/// What a case runs in.
#[derive(Debug, Clone, PartialEq)]
pub enum Scenario {
    /// The host's frames alone: no world, no login.
    Frames,
    /// A recorded session, from the public recordings, as a character of it.
    Replay {
        /// The recording's name.
        session: String,
        /// The character, or the first of the recording's.
        character: Option<String>,
        /// The seconds run after entering the world.
        seconds: f64,
    },
    /// A scripted world: a server the host stands in for, answering as the conformance page's
    /// scripted world does.
    Scripted {
        /// The world: `character`, the `[scenario]` flags and the world's tables
        /// ([`WORLD_TABLES`]).
        world: Map<String, Value>,
        /// The seconds run after entering the world.
        seconds: f64,
    },
    /// Any world the host can put the character in (`world = "any"`): the scripted world with
    /// nothing in it, or a live one, in the fresh state [`crate::Fixture::live_world`] promises.
    /// The case works relative to where the character stands.
    Any {
        /// The meters of clear, level, open ground it needs around the character.
        ground: f64,
        /// The seconds run after entering the world.
        seconds: f64,
    },
    /// The character list first, then the scripted world entered by logging on.
    Pregame {
        /// `characters` and `still_in_world`.
        pregame: Map<String, Value>,
        /// The world entered, as [`Scenario::Scripted`] holds it.
        world: Map<String, Value>,
        /// The seconds run after entering the world.
        seconds: f64,
    },
}

/// Who takes a step.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    /// The player, at the host's own input.
    Player,
    /// The scripted world's server.
    Server,
}

/// One timed step.
#[derive(Debug, Clone, PartialEq)]
pub struct Step {
    /// Seconds after entering the world, or after loading with no world.
    pub after: f64,
    /// Who takes it.
    pub side: Side,
    /// Its kind: the key naming it (`say`, `click`, `teleport`, …).
    pub kind: String,
    /// Its arguments: the step's table without `after`, its kind's key among them.
    pub args: Map<String, Value>,
}

/// One case, read from its folder.
#[derive(Debug, Clone)]
pub struct Case {
    /// Its profile: the folder it is in.
    pub profile: String,
    /// Its name: its own folder's.
    pub name: String,
    /// Its folder.
    pub dir: PathBuf,
    /// Its header; `None` where it has none ([`Case::problems`] says so).
    pub header: Option<Header>,
    /// What it proves.
    pub says: String,
    /// What it runs in.
    pub scenario: Scenario,
    /// The host it runs on (`[host]`): the configuration a fixture gives its host.
    pub host: Map<String, Value>,
    /// HTTPS answers (`[net]`): each URL and the bytes of its file in the case's folder.
    pub net: Vec<(String, Vec<u8>)>,
    /// The client's keys (`[bindings]`).
    pub bindings: Option<Map<String, Value>>,
    /// Its steps, in time order.
    pub steps: Vec<Step>,
    /// What it must produce (`[expect]`).
    pub expect: Map<String, Value>,
    /// What was wrong in reading it that [`Case::problems`] reports.
    malformed: Vec<String>,
}

impl Case {
    /// Its id: `profile/name`.
    #[must_use]
    pub fn id(&self) -> String {
        format!("{}/{}", self.profile, self.name)
    }

    /// The seconds it runs: those of its scenario, or with no world until its last step.
    #[must_use]
    pub fn seconds(&self) -> f64 {
        match &self.scenario {
            Scenario::Replay { seconds, .. }
            | Scenario::Scripted { seconds, .. }
            | Scenario::Any { seconds, .. }
            | Scenario::Pregame { seconds, .. } => *seconds,
            Scenario::Frames => self.steps.last().map_or(0.0, |s| s.after),
        }
    }

    /// The time budget its plugin runs under.
    #[must_use]
    pub fn budget(&self) -> Budget {
        self.header.as_ref().map(|h| h.budget).unwrap_or_default()
    }

    /// The other plugins its host loads after its own (`[host] also`): folders in its own.
    #[must_use]
    pub fn also(&self) -> Vec<PathBuf> {
        self.host
            .get("also")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .map(|n| self.dir.join(n))
            .collect()
    }

    /// Each plugin a `load` step loads, by the folder it is in: the case's own, or one of its
    /// host's others. A plugin a step loads is not loaded before the world.
    #[must_use]
    pub fn loaded_late(&self) -> Vec<PathBuf> {
        let folders: Vec<PathBuf> = std::iter::once(self.dir.clone())
            .chain(self.also())
            .collect();
        self.steps
            .iter()
            .filter(|s| s.kind == "load")
            .filter_map(|s| s.args.get("load").and_then(Value::as_str))
            .filter_map(|id| folders.iter().find(|d| plugin_id(d) == id).cloned())
            .collect()
    }

    /// What is wrong with the case: no header, a header that does not match its folder or what
    /// it needs, an expectation no checker reads, a `load` step naming no plugin of the case.
    /// Empty for a sound case.
    #[must_use]
    pub fn problems(&self) -> Vec<String> {
        let mut out = self.malformed.clone();
        let ids: Vec<String> = std::iter::once(self.dir.clone())
            .chain(self.also())
            .map(|d| plugin_id(&d))
            .collect();
        let mut loaded = Vec::new();
        for s in self.steps.iter().filter(|s| s.kind == "load") {
            match s.args.get("load").and_then(Value::as_str) {
                Some(id) if loaded.contains(&id) => {
                    out.push(format!("a load step loads {id:?} a second time"));
                }
                Some(id) if ids.iter().any(|i| i == id) => loaded.push(id),
                other => out.push(format!(
                    "a load step names {other:?}, which is not the case's plugin or one of its \
                     host's others ({ids:?})"
                )),
            }
        }
        match &self.header {
            None => out.push("it has no [case] header".to_owned()),
            Some(h) => {
                if h.profile != self.profile {
                    out.push(format!(
                        "its header's profile is {:?}, but it is in {:?}",
                        h.profile, self.profile
                    ));
                }
                let needs = needs::of(self);
                if h.needs != needs {
                    out.push(format!(
                        "its header's needs are {:?}, but it needs {needs:?}",
                        h.needs
                    ));
                }
            }
        }
        if matches!(self.scenario, Scenario::Any { .. }) {
            out.extend(self.any_world_problems());
        }
        out
    }

    /// What a case in any world holds that only the scripted world gives: a server's step, a
    /// place it expects, an overlay drawn at a place, or a number in its Lua that looks like a
    /// place (a heuristic: a line that ends [`NOT_A_PLACE`] is let be).
    fn any_world_problems(&self) -> Vec<String> {
        let mut out = Vec::new();
        for s in self.steps.iter().filter(|s| s.side == Side::Server) {
            out.push(format!("in any world, no server takes a step ({})", s.kind));
        }
        if self.expect.contains_key("place") {
            out.push("in any world, it cannot expect a place".to_owned());
        }
        let overlays = self.expect.get("overlays").and_then(Value::as_str);
        for line in overlays.into_iter().flat_map(str::lines) {
            if line.split([' ', '[', ',', ']']).any(is_place_word) {
                out.push(format!(
                    "in any world, it cannot expect an overlay at a place: {line}"
                ));
            }
        }
        for (file, n, number) in places_in_lua(&self.dir) {
            out.push(format!(
                "in any world, {file}:{n} names {number}, which looks like a place: work from \
                 where the character stands, or end the line {NOT_A_PLACE:?} if it is not one"
            ));
        }
        out
    }
}

/// A plugin's id, as a case's `load` step names it: its manifest's `id`, or, for a script with no
/// manifest, its folder's name.
#[must_use]
pub fn plugin_id(dir: &Path) -> String {
    std::fs::read_to_string(dir.join("plugin.toml"))
        .ok()
        .and_then(|text| toml::from_str::<toml::Table>(&text).ok())
        .and_then(|t| t.get("id").and_then(toml::Value::as_str).map(str::to_owned))
        .unwrap_or_else(|| {
            dir.file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default()
        })
}

/// Why a case could not be read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CaseError(pub String);

impl std::fmt::Display for CaseError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for CaseError {}

/// A word of an overlay line that is a place's coordinate: `42.20N`, `33.80E`.
fn is_place_word(w: &str) -> bool {
    w.strip_suffix(['N', 'S', 'E', 'W'])
        .is_some_and(|n| n.contains('.') && n.parse::<f64>().is_ok())
}

/// Each number in the Lua under `dir` that looks like a place, on a line that does not say it is
/// not one: the file (from `dir`), the line and the number. A place's coordinate is written with a
/// decimal point and is at least 10 (the scripted world stands at 42.2N 33.8E); the seconds,
/// meters and fractions a case otherwise writes are smaller.
fn places_in_lua(dir: &Path) -> Vec<(String, usize, String)> {
    let mut out = Vec::new();
    let mut dirs = vec![dir.to_path_buf()];
    while let Some(d) = dirs.pop() {
        let mut entries: Vec<PathBuf> = std::fs::read_dir(&d)
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.path())
            .collect();
        entries.sort();
        for p in entries {
            if p.is_dir() {
                dirs.push(p);
                continue;
            }
            if p.extension().is_none_or(|e| e != "lua") {
                continue;
            }
            let text = std::fs::read_to_string(&p).unwrap_or_default();
            let file = p
                .strip_prefix(dir)
                .unwrap_or(&p)
                .to_string_lossy()
                .replace('\\', "/");
            for (i, line) in text.lines().enumerate() {
                if line.trim_end().ends_with(NOT_A_PLACE) {
                    continue;
                }
                let code = line.split("--").next().unwrap_or_default();
                for number in decimals(code) {
                    if number.parse::<f64>().is_ok_and(|v| v >= 10.0) {
                        out.push((file.clone(), i + 1, number));
                    }
                }
            }
        }
    }
    out
}

/// The numbers with a decimal point in `code`, as written, outside names (`v2.5x` is none).
fn decimals(code: &str) -> Vec<String> {
    let mut out = Vec::new();
    let bytes = code.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let starts = bytes[i].is_ascii_digit()
            && (i == 0 || !(bytes[i - 1].is_ascii_alphanumeric() || bytes[i - 1] == b'_'));
        if !starts {
            i += 1;
            continue;
        }
        let from = i;
        while i < bytes.len() && (bytes[i].is_ascii_digit() || bytes[i] == b'.') {
            i += 1;
        }
        let word = &code[from..i];
        let ends = i == bytes.len() || !(bytes[i].is_ascii_alphabetic() || bytes[i] == b'_');
        if ends && word.contains('.') && !word.ends_with('.') {
            out.push(word.to_owned());
        }
    }
    out
}

/// Read a case and check it is sound ([`Case::problems`]).
///
/// # Errors
/// The case cannot be read, or is not sound.
pub fn read_case(dir: &Path) -> Result<Case, CaseError> {
    let case = read_case_as_is(dir)?;
    let problems = case.problems();
    if problems.is_empty() {
        Ok(case)
    } else {
        Err(CaseError(format!(
            "{}: {}",
            dir.join("expect.toml").display(),
            problems.join("; ")
        )))
    }
}

/// Read a case as it is, sound or not: for writing its header.
///
/// # Errors
/// Its `expect.toml` is missing or is not TOML, or a step or a scenario cannot be told.
pub fn read_case_as_is(dir: &Path) -> Result<Case, CaseError> {
    let path = dir.join("expect.toml");
    let err = |what: String| CaseError(format!("{}: {what}", path.display()));
    let text = std::fs::read_to_string(&path).map_err(|e| err(e.to_string()))?;
    let table: toml::Table = toml::from_str(&text).map_err(|e| err(e.to_string()))?;
    let Ok(Value::Object(doc)) = serde_json::to_value(&table) else {
        return Err(err("it is not a table".to_owned()));
    };
    let mut malformed = Vec::new();
    for key in doc.keys() {
        if key == "grants" {
            return Err(err(
                "a case grants nothing: every plugin may do what each permission covers".to_owned(),
            ));
        }
        if !TOP_KEYS.contains(&key.as_str()) {
            malformed.push(format!("no case has a {key:?}"));
        }
    }
    let table_of = |key: &str| -> Map<String, Value> {
        doc.get(key)
            .and_then(Value::as_object)
            .cloned()
            .unwrap_or_default()
    };
    let expect = table_of("expect");
    for key in expect.keys() {
        if !EXPECT_KEYS.contains(&key.as_str()) {
            malformed.push(format!("nothing checks the expectation {key:?}"));
        }
    }
    let scenario = scenario(&doc).map_err(err)?;
    let steps = steps(&doc).map_err(err)?;
    let header = match doc.get("case") {
        None => None,
        Some(h) => Some(header(h).map_err(err)?),
    };
    let mut net = Vec::new();
    for (url, file) in table_of("net") {
        let f = dir.join(file.as_str().unwrap_or_default());
        let bytes = std::fs::read(&f).map_err(|e| err(format!("{}: {e}", f.display())))?;
        net.push((url, bytes));
    }
    let name_of = |p: &Path| {
        p.file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default()
    };
    Ok(Case {
        profile: dir.parent().map(name_of).unwrap_or_default(),
        name: name_of(dir),
        dir: dir.to_path_buf(),
        header,
        says: doc
            .get("says")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned(),
        scenario,
        host: table_of("host"),
        net,
        bindings: doc.get("bindings").and_then(Value::as_object).cloned(),
        steps,
        expect,
        malformed,
    })
}

fn scenario(doc: &Map<String, Value>) -> Result<Scenario, String> {
    let Some(s) = doc.get("scenario").and_then(Value::as_object) else {
        return Ok(Scenario::Frames);
    };
    let seconds = s.get("seconds").and_then(Value::as_f64).unwrap_or(0.0);
    if s.get("world").and_then(Value::as_str) == Some("scripted") {
        let mut world: Map<String, Value> = s
            .iter()
            .filter(|(k, _)| !SCENARIO_KEYS.contains(&k.as_str()))
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect();
        world
            .entry("character")
            .or_insert_with(|| Value::from(DEFAULT_CHARACTER));
        for t in WORLD_TABLES {
            if let Some(v) = doc.get(*t) {
                let v = if COUNTED_TABLES.contains(t) {
                    counted(t, v)?
                } else {
                    v.clone()
                };
                world.insert((*t).to_owned(), v);
            }
        }
        return Ok(match s.get("pregame").and_then(Value::as_object) {
            Some(p) => Scenario::Pregame {
                pregame: p.clone(),
                world,
                seconds,
            },
            None => Scenario::Scripted { world, seconds },
        });
    }
    if s.get("world").and_then(Value::as_str) == Some("any") {
        if let Some(k) = s
            .keys()
            .find(|k| !["world", "seconds", "ground"].contains(&k.as_str()))
        {
            return Err(format!(
                "in any world, a scenario has no {k:?}: it is the scripted world's"
            ));
        }
        if let Some(t) = WORLD_TABLES.iter().find(|t| doc.contains_key(**t)) {
            return Err(format!(
                "in any world, a case has no {t:?}: it is the scripted world's"
            ));
        }
        return Ok(Scenario::Any {
            ground: s
                .get("ground")
                .and_then(Value::as_f64)
                .unwrap_or(DEFAULT_GROUND),
            seconds,
        });
    }
    if let Some(w) = s.get("world") {
        return Err(format!("no scenario world {w}"));
    }
    let session = s
        .get("session")
        .and_then(Value::as_str)
        .ok_or("a scenario is a scripted world or a recorded session")?;
    Ok(Scenario::Replay {
        session: session.to_owned(),
        character: s
            .get("character")
            .and_then(Value::as_str)
            .map(str::to_owned),
        seconds,
    })
}

/// A scripted world's `table` with each entry that gives a `count` made that many entries alike:
/// the nth named `<name> <n>` and standing `step` (`[ns, ew]`) on from the one before, its `at`.
fn counted(table: &str, v: &Value) -> Result<Value, String> {
    let Some(entries) = v.as_array() else {
        return Ok(v.clone());
    };
    let mut out = Vec::new();
    for e in entries {
        let Some(count) = e.get("count") else {
            out.push(e.clone());
            continue;
        };
        let count = count
            .as_u64()
            .filter(|&n| n > 0)
            .ok_or_else(|| format!("a {table}'s count is a whole number above 0"))?;
        let pair = |k: &str| -> Option<(f64, f64)> {
            let l = e.get(k)?.as_array()?;
            match l.as_slice() {
                [a, b] => Some((a.as_f64()?, b.as_f64()?)),
                _ => None,
            }
        };
        let at = pair("at").ok_or_else(|| format!("a counted {table} stands at [ns, ew]"))?;
        let step = pair("step").ok_or_else(|| format!("a counted {table} has a step, [ns, ew]"))?;
        let name = e.get("name").and_then(Value::as_str).unwrap_or(table);
        let mut one = e.as_object().cloned().unwrap_or_default();
        one.remove("count");
        one.remove("step");
        for n in 0..count {
            // Rounded to the thousandth of a coordinate, a fraction of a metre, so each stands
            // where its case's arithmetic puts it.
            #[allow(clippy::cast_precision_loss)]
            let k = n as f64;
            let round = |x: f64| (x * 1000.0).round() / 1000.0;
            one.insert("name".to_owned(), Value::from(format!("{name} {}", n + 1)));
            one.insert(
                "at".to_owned(),
                Value::from(vec![round(at.0 + step.0 * k), round(at.1 + step.1 * k)]),
            );
            out.push(Value::Object(one.clone()));
        }
    }
    Ok(Value::Array(out))
}

fn steps(doc: &Map<String, Value>) -> Result<Vec<Step>, String> {
    let mut out = Vec::new();
    for s in doc
        .get("step")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let s = s.as_object().ok_or("a step is a table")?;
        let after = s.get("after").and_then(Value::as_f64).unwrap_or(0.0);
        let args: Map<String, Value> = s
            .iter()
            .filter(|(k, _)| k.as_str() != "after")
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect();
        let kinds: Vec<(Side, &str)> = PLAYER_STEPS
            .iter()
            .map(|k| (Side::Player, *k))
            .chain(SERVER_STEPS.iter().map(|k| (Side::Server, *k)))
            .filter(|(_, k)| args.contains_key(*k))
            .collect();
        let [(side, kind)] = kinds[..] else {
            return Err(format!(
                "a step takes one of {PLAYER_STEPS:?} or {SERVER_STEPS:?}; this one: {:?}",
                args.keys().collect::<Vec<_>>()
            ));
        };
        out.push(Step {
            after,
            side,
            kind: kind.to_owned(),
            args,
        });
    }
    out.sort_by(|a, b| a.after.total_cmp(&b.after));
    Ok(out)
}

fn header(h: &Value) -> Result<Header, String> {
    let h = h.as_object().ok_or("[case] is a table")?;
    if let Some(k) = h.keys().find(|k| !HEADER_KEYS.contains(&k.as_str())) {
        return Err(format!("[case] has no {k:?}"));
    }
    let text = |k: &str| h.get(k).and_then(Value::as_str);
    let version = |k: &str| -> Result<Option<Version>, String> {
        text(k)
            .map(|t| Version::parse(t).ok_or(format!("[case] {k} {t:?} is not a version")))
            .transpose()
    };
    let game = text("game").ok_or("[case] names its game")?;
    if !GAMES.contains(&game) {
        return Err(format!("[case] game {game:?} is not one of {GAMES:?}"));
    }
    Ok(Header {
        profile: text("profile")
            .ok_or("[case] names its profile")?
            .to_owned(),
        since: version("since")?.ok_or("[case] names the version since")?,
        until: version("until")?,
        game: game.to_owned(),
        needs: h
            .get("needs")
            .and_then(Value::as_array)
            .ok_or("[case] lists what it needs")?
            .iter()
            .map(|n| n.as_str().map(str::to_owned).ok_or("a need is a name"))
            .collect::<Result<_, _>>()?,
        budget: match text("budget") {
            None | Some("unhurried") => Budget::Unhurried,
            Some("host") => Budget::Host,
            Some(b) => return Err(format!("[case] budget {b:?} is unhurried or host")),
        },
    })
}

/// Every case of a profile under the suite's folder, in name order.
///
/// # Errors
/// The profile's folder cannot be read, or a case of it cannot be read or is not sound.
pub fn cases(suite: &Path, profile: &str) -> Result<Vec<Case>, CaseError> {
    case_dirs(suite, profile)?
        .iter()
        .map(|d| read_case(d))
        .collect()
}

/// The folders of a profile's cases, in name order: each folder holding an `expect.toml`.
///
/// # Errors
/// The profile's folder cannot be read.
pub fn case_dirs(suite: &Path, profile: &str) -> Result<Vec<PathBuf>, CaseError> {
    let dir = suite.join(profile);
    let mut dirs: Vec<PathBuf> = std::fs::read_dir(&dir)
        .map_err(|e| CaseError(format!("{}: {e}", dir.display())))?
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.join("expect.toml").is_file())
        .collect();
    dirs.sort();
    Ok(dirs)
}

/// The suite's profiles: its folders, in name order.
///
/// # Errors
/// The suite's folder cannot be read.
pub fn profiles(suite: &Path) -> Result<Vec<String>, CaseError> {
    let mut out: Vec<String> = std::fs::read_dir(suite)
        .map_err(|e| CaseError(format!("{}: {e}", suite.display())))?
        .filter_map(Result::ok)
        .filter(|e| e.path().is_dir())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    out.sort();
    Ok(out)
}
