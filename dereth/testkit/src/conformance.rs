//! The plugin conformance cases, read, run on this client's driver ([`crate::plugins`]) and checked.
//!
//! A case is a folder under `docs/plugins/conformance/<profile>/`: a test plugin (`plugin.toml`,
//! its Lua files or a compiled `plugin.wasm`) and an `expect.toml` saying what it proves, what it
//! needs of a host, the scenario it runs in, what happens to it, and what it must produce:
//!
//! ```toml
//! says = "A handler hears the login, then each experience gain, in order."
//! [case]                     # the header: every case has one
//! profile = "core"           # its folder's profile
//! since = "0.3"              # the first API version whose behavior it pins
//! game = "dereth"            # the game it is for
//! budget = "host"            # its plugin runs at the host's own time budget; unhurried when absent
//! needs = ["input.say", "world.scripted"]   # what it needs of a host, sorted (`needs`)
//! [scenario]                 # absent: no login, the host's frames alone
//! session = "long-solo-play" # a recording under fixtures/packet-captures, as `character`; or
//! world = "scripted"         # a scripted world: a character and the tables below; or
//! world = "any"              # any world the character can stand in, with `ground` meters clear
//! character = "+Aldric"      # optional
//! seconds = 120              # seconds to run after entering the world
//! pk = true                  # a scripted world's flags (pk, motions, repeat_attacks,
//!                            #   attack_refusals, ambient, sounds, loaded, myquests, ...)
//! [scenario.pregame]         # optional, with world = "scripted": the character list comes
//! characters = ["A", "B"]    #   first, and the world is entered by logging on
//! still_in_world = ["A"]     #   the first entry of each is refused as still in the world
//! [[object]]                 # a scripted world's tables: object, portal, place, recall, wall,
//! id = 0x80000010            #   ledge, ceiling, room, contract, spell and skill; a portal or a
//! name = "Corpse of a Drudge" #  place with `count` and `step` stands for that many alike
//! [net]                      # optional: HTTPS answers, URL = a file in the case's folder
//! [host]                     # optional: the host's configuration (`HOST_KEYS`)
//! [bindings]                 # optional: the client's keys, by action, and those kept
//! [[step]]
//! after = 30                 # seconds after entering the world (or after loading)
//! say = "/xp"                # one kind of step: the player's (`PLAYER_STEPS`) or the scripted
//!                            #   server's (`SERVER_STEPS`), its arguments beside it
//! [expect]                   # every key optional (`EXPECT_KEYS`), each compared exactly
//! status = "running"
//! console = ["login\t+Brann"]
//! ```
//!
//! [`case`] and [`cases`] read them, and hold each to what it reads: a key nothing reads, a header
//! that does not name its folder's profile, or needs that are not what the case needs, is an error
//! in the case. [`run`] plays one on a [`PluginRun`]: it is skipped where the driver cannot be the
//! host it asks for (another game's, a newer API's, one set up in a way the driver does not know),
//! and otherwise run and compared with its expectations ([`check`]). What the host did with its
//! plugins (loaded, a fault, suspended, ...) comes from the host's own record of it, never from its
//! words in the chat.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use dereth_plugin_api::{ApiVersion, AutoDomain, DomainRule, Value};
use dereth_plugin_host::{Note, Package, PluginHost};

use crate::plugins::{read_package, PluginRun, ScriptedObject, ScriptedPregame};

/// Where the conformance cases are, relative to the workspace root.
pub const CASES_DIR: &str = "docs/plugins/conformance";

/// The cases about the time budget of an entry itself, as `<profile>/<case>`: a handler that never
/// returns, stopped by its budget until the plugin is suspended for it. Their headers say
/// `budget = "host"`: they run at the host's own budget, timed as an entry runs; every other case
/// runs at [`crate::plugins::UNHURRIED_BUDGET_MS`].
pub const BUDGET_CASES: &[&str] = &["core/budget"];

/// The workspace root, from this crate's manifest.
#[must_use]
pub fn workspace_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

// -------------------------------------------------------------------------------------------------
// A case, read from its folder
// -------------------------------------------------------------------------------------------------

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
const HEADER_KEYS: &[&str] = &["profile", "since", "game", "needs", "budget"];

/// What a case may expect, each compared by [`check`].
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

/// The keys of a case's `[host]` the driver sets its host up by.
pub const HOST_KEYS: &[&str] = &[
    "store_quota",
    "data_pending",
    "api",
    "later",
    "data_folder",
    "audio",
    "retail_ui",
    "also",
    "policy",
    "policy_document",
];

/// The character a scripted world plays when its case names none.
pub const DEFAULT_CHARACTER: &str = "Tester";

/// The game the driver is a host for.
const GAME: &str = "dereth";

/// A case's header (`[case]`): what it is for and what it needs of a host.
#[derive(Debug, Clone, PartialEq)]
pub struct Header {
    /// Its profile, as its folder says.
    pub profile: String,
    /// The first API version whose behavior it pins.
    pub since: ApiVersion,
    /// The game it is for: `dereth`, `auberean` or `any`.
    pub game: String,
    /// What it needs of a host ([`needs`]), sorted.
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

/// What a case runs in.
#[derive(Debug, Clone, PartialEq)]
pub enum World {
    /// The host's frames alone: no world, no login.
    Frames,
    /// A recorded session, from the public recordings ([`Case::scenario`]).
    Replay,
    /// A scripted world: `character`, the `[scenario]` flags and the world's tables
    /// ([`WORLD_TABLES`]).
    Scripted(Value),
    /// Any world the character can stand in (`world = "any"`), with this many meters of clear,
    /// level, open ground about it: here, the scripted world with nothing in it but the character.
    /// The case works relative to where the character stands.
    Any(f64),
    /// The character list first (`characters`, `still_in_world`), then the scripted world entered
    /// by logging on.
    Pregame {
        /// The character list.
        pregame: Value,
        /// The world entered, as [`World::Scripted`] holds it.
        world: Value,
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

/// What a step does.
#[derive(Debug, Clone, PartialEq)]
pub enum Action {
    Say(String),
    Click(String),
    Set(String, Value),
    /// A teleport of the scripted character to map coordinates (north-south, east-west).
    Teleport(f64, f64),
    /// The scripted character dies.
    Die,
    /// The player works a movement key.
    PlayerMoves,
    /// The server takes control of the character's movement.
    ServerTakesControl,
    /// The player unloads a plugin.
    Unload(String),
    /// The player clicks a plugin's button on the plugin bar.
    Bar(String),
    /// The player resizes a window to cells and lines.
    Resize(String, i64, i64),
    /// The player presses a window's minimize button: it rolls up, or, rolled up, is shown whole.
    Minimize(String),
    /// The player turns the wheel over a canvas, or drags across it: `window.node`, and the
    /// pointer, the wheel and the drag in its own pixels.
    Canvas(String, [f64; 5]),
    /// A scripted object walks to map coordinates (north-south, east-west).
    MoveObject(u32, f64, f64),
    /// A scripted object leaves the world, still held by id (`true`), or stands in it again.
    OutOfWorld(u32, bool),
    /// The player presses a plugin's hotkey, by its node's id.
    Hotkey(String),
    /// The player presses the game's map.
    MapClick(dereth_client_contract::panels::map::MapClick),
    /// The pointer moves to a place on the screen.
    Pointer(f32, f32),
    /// The player clicks a button at a place on the screen.
    Press(f32, f32, dereth_plugin_immediate::Button),
    /// The player presses the left button at a place on the screen and holds it.
    Hold(f32, f32),
    /// The player lets go of the left button at a place, dropping what the pointer carries.
    Drop(f32, f32),
    /// The player picks up a game object in the host's own window, carrying it on the pointer.
    PickUp(u32),
    /// The player gives up what the pointer carries.
    CancelDrag,
    /// The player presses and lets go a key, by name, with the modifiers held.
    Key(String, dereth_plugin_immediate::Mods),
    /// The player types text.
    Type(String),
    /// The player presses the paste keystroke with this text on the clipboard.
    Paste(String),
    /// An object is selected, as a click on it in the world selects it.
    Select(u32),
    /// The player picks an object in the world for the plugins, with the host's key for it.
    WorldPick(u32),
    /// The player presses a key in the host's prompt for one ("Esc" cancels it).
    KeyFor(String),
    /// The player presses a key given to a plugin's command.
    PressKey(String),
    /// The player answers the host's question: yes or no, the line named picked.
    Answer {
        yes: bool,
        pick: Option<String>,
    },
    /// Someone speaks to the character: `kind` is `tell` (a tell to it), `say` (speech near it)
    /// or `emote`, from `from` (an object id, `id`), the words `text`.
    Hear {
        kind: String,
        from: String,
        id: u32,
        text: String,
    },
    /// The player chooses rows of a list (from 1), or a tab of a `tabs` node.
    Choose(String, Vec<i64>),
    /// Objects come into the scripted world.
    Spawn(Vec<ScriptedObject>),
    /// An object leaves the scripted world.
    Remove(u32),
    /// The world offers its recipe answers, as a server that knows them does after login.
    OfferRecipes,
    /// The world answers the latest recipe query: how, and the recipes it names.
    AnswerRecipes(
        dereth_protocol::admin::RecipeAnswerStatus,
        Vec<dereth_protocol::admin::RecipeMatch>,
    ),
    /// The server asks the character to confirm a craft: its question's number and text.
    AskCraft(u32, String),
    /// The server asks the character a question: its type (6 an augmentation's use, 7 a plain
    /// Yes/No), its number and its text.
    Ask(i32, u32, String),
    /// The server takes back its question: its kind and context.
    TakeBack(i32, u32),
    /// The player answers the server's question in the game's box: its context and the answer.
    AnswerQuestion(u32, bool),
    /// The server sends one of the character's contracts again, or takes it away.
    Contract(crate::plugins::ScriptedTracker),
    /// The server answers `@myquests` with these lines from now on.
    QuestList(Vec<String>),
}

/// One timed step.
#[derive(Debug, Clone, PartialEq)]
pub struct Step {
    /// Seconds after entering the world, or after loading with no world.
    pub after: f64,
    /// Who takes it.
    pub side: Side,
    /// Its kind: the key naming it (`say`, `click`, `teleport`, ...).
    pub kind: String,
    /// What it does.
    pub action: Action,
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
    /// Its header.
    pub header: Header,
    /// What it proves.
    pub says: String,
    /// What it runs in.
    pub world: World,
    /// A recorded session it replays: its name, the character (the first one where `None`), and
    /// the seconds run after entering the world.
    pub scenario: Option<(String, Option<String>, f64)>,
    /// The seconds it runs: those of its scenario, or with no world until its last step.
    pub seconds: f64,
    /// The host it runs on (`[host]`).
    pub host: Value,
    /// HTTPS answers (`[net]`): each URL and the bytes of its file in the case's folder.
    pub net: Vec<(String, Vec<u8>)>,
    /// The client's keys (`[bindings]`).
    pub bindings: Option<Value>,
    /// Its steps, in time order.
    pub steps: Vec<Step>,
    /// What it must produce (`[expect]`).
    pub expect: Value,
}

impl Case {
    /// Its id: `profile/name`.
    #[must_use]
    pub fn id(&self) -> String {
        format!("{}/{}", self.profile, self.name)
    }

    /// The other plugins its host loads after its own (`[host] also`): folders in its own.
    #[must_use]
    pub fn also(&self) -> Vec<PathBuf> {
        self.host
            .get("also")
            .as_list()
            .unwrap_or_default()
            .iter()
            .filter_map(Value::as_str)
            .map(|n| self.dir.join(n))
            .collect()
    }

    /// What is wrong with the case beyond what reading it found: a header that does not match its
    /// folder or what it needs, and in any world what only the scripted world gives. Empty for a
    /// sound case.
    fn problems(&self) -> Vec<String> {
        let mut out = Vec::new();
        if self.header.profile != self.profile {
            out.push(format!(
                "its header's profile is {:?}, but it is in {:?}",
                self.header.profile, self.profile
            ));
        }
        let needs = needs(self);
        if self.header.needs != needs {
            out.push(format!(
                "its header's needs are {:?}, but it needs {needs:?}",
                self.header.needs
            ));
        }
        if matches!(self.world, World::Any(_)) {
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
        if !self.expect.get("place").is_nil() {
            out.push("in any world, it cannot expect a place".to_owned());
        }
        let overlays = self.expect.get("overlays").as_str();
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
    for p in files_under(dir) {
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
    out
}

/// Every file under `dir`, at any depth, in name order within each folder.
fn files_under(dir: &Path) -> Vec<PathBuf> {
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
            } else {
                out.push(p);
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

/// Read one case and hold it to what it reads.
///
/// # Panics
/// Panics when `expect.toml` is missing or malformed, or the case is not sound: the cases are
/// committed with the docs.
#[must_use]
pub fn read_case(dir: &Path) -> Case {
    let path = dir.join("expect.toml");
    let fail = |what: &str| -> ! { panic!("{}: {what}", path.display()) };
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| fail(&e.to_string()));
    let table: toml::Table = toml::from_str(&text).unwrap_or_else(|e| fail(&e.to_string()));
    let doc = dereth_plugin_host::package::toml_to_value(&toml::Value::Table(table));
    let mut malformed = Vec::new();
    for key in doc.as_map().into_iter().flatten().map(|(k, _)| k) {
        if key == "grants" {
            fail("a case grants nothing: every plugin may do what each permission covers");
        }
        if !TOP_KEYS.contains(&key.as_str()) {
            malformed.push(format!("no case has a {key:?}"));
        }
    }
    let expect = doc.get("expect").clone();
    for key in expect.as_map().into_iter().flatten().map(|(k, _)| k) {
        if !EXPECT_KEYS.contains(&key.as_str()) {
            malformed.push(format!("nothing checks the expectation {key:?}"));
        }
    }
    let (world, scenario, seconds) = scenario(&doc).unwrap_or_else(|e| fail(&e));
    let steps = steps(&doc, &path).unwrap_or_else(|e| fail(&e));
    let header = match doc.get("case") {
        Value::Nil => fail("it has no [case] header"),
        h => header(h).unwrap_or_else(|e| fail(&e)),
    };
    let net = doc
        .get("net")
        .as_map()
        .into_iter()
        .flatten()
        .map(|(url, file)| {
            let f = dir.join(file.as_str().unwrap_or_default());
            let bytes = std::fs::read(&f).unwrap_or_else(|e| panic!("{}: {e}", f.display()));
            (url.clone(), bytes)
        })
        .collect();
    let name_of = |p: &Path| {
        p.file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default()
    };
    let seconds = match world {
        World::Frames => steps.last().map_or(0.0, |s: &Step| s.after),
        _ => seconds,
    };
    let case = Case {
        profile: dir.parent().map(name_of).unwrap_or_default(),
        name: name_of(dir),
        dir: dir.to_path_buf(),
        header,
        says: doc.get("says").as_str().unwrap_or_default().to_owned(),
        world,
        scenario,
        seconds,
        host: doc.get("host").clone(),
        net,
        bindings: doc
            .get("bindings")
            .as_map()
            .map(|_| doc.get("bindings").clone()),
        steps,
        expect,
    };
    malformed.extend(case.problems());
    if !malformed.is_empty() {
        fail(&malformed.join("; "));
    }
    case
}

/// A recorded session's name, character and seconds.
type Session = (String, Option<String>, f64);

/// What a case runs in, the recorded session it replays, and the seconds it runs.
fn scenario(doc: &Value) -> Result<(World, Option<Session>, f64), String> {
    let Some(s) = doc.get("scenario").as_map() else {
        return Ok((World::Frames, None, 0.0));
    };
    let seconds = doc.get("scenario").get("seconds").as_f64().unwrap_or(0.0);
    let kind = s.get("world").and_then(Value::as_str);
    if kind == Some("scripted") {
        let mut world: BTreeMap<String, Value> = s
            .iter()
            .filter(|(k, _)| !SCENARIO_KEYS.contains(&k.as_str()))
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect();
        world
            .entry("character".to_owned())
            .or_insert_with(|| Value::from(DEFAULT_CHARACTER));
        for t in WORLD_TABLES {
            let v = doc.get(t);
            if v.is_nil() {
                continue;
            }
            let v = if COUNTED_TABLES.contains(t) {
                counted(t, v)?
            } else {
                v.clone()
            };
            world.insert((*t).to_owned(), v);
        }
        let world = Value::Map(world);
        let w = match s.get("pregame") {
            Some(p) if p.as_map().is_some() => World::Pregame {
                pregame: p.clone(),
                world,
            },
            _ => World::Scripted(world),
        };
        return Ok((w, None, seconds));
    }
    if kind == Some("any") {
        if let Some(k) = s
            .keys()
            .find(|k| !["world", "seconds", "ground"].contains(&k.as_str()))
        {
            return Err(format!(
                "in any world, a scenario has no {k:?}: it is the scripted world's"
            ));
        }
        if let Some(t) = WORLD_TABLES.iter().find(|t| !doc.get(t).is_nil()) {
            return Err(format!(
                "in any world, a case has no {t:?}: it is the scripted world's"
            ));
        }
        let ground = s
            .get("ground")
            .and_then(Value::as_f64)
            .unwrap_or(DEFAULT_GROUND);
        return Ok((World::Any(ground), None, seconds));
    }
    if let Some(w) = s.get("world") {
        return Err(format!("no scenario world {w:?}"));
    }
    let session = s
        .get("session")
        .and_then(Value::as_str)
        .ok_or("a scenario is a scripted world, any world or a recorded session")?;
    let character = s
        .get("character")
        .and_then(Value::as_str)
        .map(str::to_owned);
    Ok((
        World::Replay,
        Some((session.to_owned(), character, seconds)),
        seconds,
    ))
}

/// A scripted world's `table` with each entry that gives a `count` made that many entries alike:
/// the nth named `<name> <n>` and standing `step` (`[ns, ew]`) on from the one before, its `at`.
fn counted(table: &str, v: &Value) -> Result<Value, String> {
    let Some(entries) = v.as_list() else {
        return Ok(v.clone());
    };
    let mut out = Vec::new();
    for e in entries {
        let count = match e.get("count") {
            Value::Nil => {
                out.push(e.clone());
                continue;
            }
            c => c
                .as_i64()
                .and_then(|n| u32::try_from(n).ok())
                .filter(|&n| n > 0)
                .ok_or_else(|| format!("a {table}'s count is a whole number above 0"))?,
        };
        let pair = |k: &str| -> Option<(f64, f64)> {
            match e.get(k).as_list()? {
                [a, b] => Some((a.as_f64()?, b.as_f64()?)),
                _ => None,
            }
        };
        let at = pair("at").ok_or_else(|| format!("a counted {table} stands at [ns, ew]"))?;
        let step = pair("step").ok_or_else(|| format!("a counted {table} has a step, [ns, ew]"))?;
        let name = e.get("name").as_str().unwrap_or(table).to_owned();
        let mut one = e.as_map().cloned().unwrap_or_default();
        one.remove("count");
        one.remove("step");
        for n in 0..count {
            // Rounded to the thousandth of a coordinate, a fraction of a meter, so each stands
            // where its case's arithmetic puts it.
            let k = f64::from(n);
            let round = |x: f64| (x * 1000.0).round() / 1000.0;
            one.insert("name".to_owned(), Value::from(format!("{name} {}", n + 1)));
            one.insert(
                "at".to_owned(),
                Value::List(vec![
                    Value::from(round(at.0 + step.0 * k)),
                    Value::from(round(at.1 + step.1 * k)),
                ]),
            );
            out.push(Value::Map(one.clone()));
        }
    }
    Ok(Value::List(out))
}

fn steps(doc: &Value, path: &Path) -> Result<Vec<Step>, String> {
    let mut out = Vec::new();
    for s in doc.get("step").as_list().unwrap_or_default() {
        let table = s.as_map().ok_or("a step is a table")?;
        let after = s.get("after").as_f64().unwrap_or(0.0);
        let kinds: Vec<(Side, &str)> = PLAYER_STEPS
            .iter()
            .map(|k| (Side::Player, *k))
            .chain(SERVER_STEPS.iter().map(|k| (Side::Server, *k)))
            .filter(|(_, k)| table.contains_key(*k))
            .collect();
        let [(side, kind)] = kinds[..] else {
            return Err(format!(
                "a step takes one of {PLAYER_STEPS:?} or {SERVER_STEPS:?}; this one: {:?}",
                table.keys().filter(|k| *k != "after").collect::<Vec<_>>()
            ));
        };
        out.push(Step {
            after,
            side,
            kind: kind.to_owned(),
            action: step_action(s, path),
        });
    }
    out.sort_by(|a, b| a.after.total_cmp(&b.after));
    Ok(out)
}

fn header(h: &Value) -> Result<Header, String> {
    let t = h.as_map().ok_or("[case] is a table")?;
    if let Some(k) = t.keys().find(|k| !HEADER_KEYS.contains(&k.as_str())) {
        return Err(format!("[case] has no {k:?}"));
    }
    let text = |k: &str| h.get(k).as_str();
    let since = text("since").ok_or("[case] names the version since")?;
    let since =
        ApiVersion::parse(since).ok_or(format!("[case] since {since:?} is not a version"))?;
    let game = text("game").ok_or("[case] names its game")?;
    if !["dereth", "auberean", "any"].contains(&game) {
        return Err(format!(
            "[case] game {game:?} is not dereth, auberean or any"
        ));
    }
    Ok(Header {
        profile: text("profile")
            .ok_or("[case] names its profile")?
            .to_owned(),
        since,
        game: game.to_owned(),
        needs: h
            .get("needs")
            .as_list()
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

/// What `case` needs of a host, sorted. A need is named by where it comes from:
/// - `world.scripted`, `world.pregame`, `world.replay` or `world.any`: the scenario (none for the
///   host's frames alone);
/// - `world.scripted.<key>`: each key of a scripted world besides its character and its objects
///   (which any scripted world has): a `[scenario]` flag or a table;
/// - `input.<kind>` and `server.<kind>`: each kind of step the player and the server take;
/// - `host.<key>`: each key of `[host]`, and `host.net` and `host.bindings` for `[net]` and
///   `[bindings]`;
/// - `outcome.moves` and `outcome.overlays`: what the case expects of the host's record of the
///   client's movement and of what the plugins drew.
#[must_use]
pub fn needs(case: &Case) -> Vec<String> {
    let mut out = BTreeSet::new();
    let world = match &case.world {
        World::Frames => None,
        World::Replay => {
            out.insert("world.replay".to_owned());
            None
        }
        World::Scripted(world) => {
            out.insert("world.scripted".to_owned());
            Some(world)
        }
        World::Pregame { world, .. } => {
            out.insert("world.pregame".to_owned());
            Some(world)
        }
        World::Any(_) => {
            out.insert("world.any".to_owned());
            None
        }
    };
    // Any scripted world has a character, named as the case likes, and objects.
    for key in world
        .and_then(Value::as_map)
        .into_iter()
        .flatten()
        .map(|(k, _)| k)
    {
        if key != "character" && key != "object" {
            out.insert(format!("world.scripted.{key}"));
        }
    }
    for s in &case.steps {
        let side = match s.side {
            Side::Player => "input",
            Side::Server => "server",
        };
        out.insert(format!("{side}.{}", s.kind));
    }
    for (key, _) in case.host.as_map().into_iter().flatten() {
        out.insert(format!("host.{key}"));
    }
    if !case.net.is_empty() {
        out.insert("host.net".to_owned());
    }
    if case.bindings.is_some() {
        out.insert("host.bindings".to_owned());
    }
    for kind in ["moves", "overlays"] {
        if !case.expect.get(kind).is_nil() {
            out.insert(format!("outcome.{kind}"));
        }
    }
    out.into_iter().collect()
}

/// The profiles: the folders under [`CASES_DIR`], in name order.
///
/// # Panics
/// Panics when the cases' folder cannot be read.
#[must_use]
pub fn profiles() -> Vec<String> {
    let dir = workspace_root().join(CASES_DIR);
    let mut out: Vec<String> = std::fs::read_dir(&dir)
        .unwrap_or_else(|e| panic!("{}: {e}", dir.display()))
        .filter_map(Result::ok)
        .filter(|e| e.path().is_dir())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    out.sort();
    out
}

/// Every case of a profile, in name order.
///
/// # Panics
/// Panics when the profile's folder cannot be read, or a case of it is not sound.
#[must_use]
pub fn cases(profile: &str) -> Vec<Case> {
    let dir = workspace_root().join(CASES_DIR).join(profile);
    let mut dirs: Vec<PathBuf> = std::fs::read_dir(&dir)
        .unwrap_or_else(|e| panic!("{}: {e}", dir.display()))
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.join("expect.toml").is_file())
        .collect();
    dirs.sort();
    dirs.iter().map(|d| read_case(d)).collect()
}

/// One case of a profile, by folder name.
///
/// # Panics
/// Panics when the profile has no such case, or it is not sound.
#[must_use]
pub fn case(profile: &str, name: &str) -> Case {
    read_case(&workspace_root().join(CASES_DIR).join(profile).join(name))
}

// -------------------------------------------------------------------------------------------------
// A step's action and a scripted world's parts
// -------------------------------------------------------------------------------------------------

/// A place a case names: `[ns, ew]` outdoors, or `{ cell, x, y, z }`.
fn case_place(v: &Value, path: &Path) -> dereth_primitives::Position {
    match v.as_list() {
        Some(l) if l.len() == 2 => dereth_plugin_host::places::from_coords(
            l[0].as_f64().unwrap_or_default(),
            l[1].as_f64().unwrap_or_default(),
            0.0,
        ),
        _ => dereth_plugin_host::places::from_value(v).ok(),
    }
    .unwrap_or_else(|| panic!("{}: {v:?} is not a place", path.display()))
}

/// What a step does, from its table (its kind's key and the arguments beside it).
#[allow(clippy::too_many_lines)] // one arm a kind of step
fn step_action(s: &Value, path: &Path) -> Action {
    let whole = |v: &Value| v.as_i64().and_then(|i| u32::try_from(i).ok());
    #[allow(clippy::cast_possible_truncation)] // a place on the screen
    let screen = |at: &[Value]| -> (f32, f32) {
        let n = |i: usize| at.get(i).and_then(Value::as_f64).unwrap_or_default() as f32;
        (n(0), n(1))
    };
    if let Some(line) = s.get("say").as_str() {
        Action::Say(line.to_owned())
    } else if let Some(node) = s.get("click").as_str() {
        Action::Click(node.to_owned())
    } else if let Some(node) = s.get("set").as_str() {
        Action::Set(node.to_owned(), s.get("value").clone())
    } else if let Some(to) = s.get("teleport").as_list() {
        let n = |i: usize| to.get(i).and_then(Value::as_f64).unwrap_or_default();
        Action::Teleport(n(0), n(1))
    } else if s.get("die").as_bool() == Some(true) {
        Action::Die
    } else if s.get("player_moves").as_bool() == Some(true) {
        Action::PlayerMoves
    } else if s.get("server_takes_control").as_bool() == Some(true) {
        Action::ServerTakesControl
    } else if let Some(id) = s.get("unload").as_str() {
        Action::Unload(id.to_owned())
    } else if let Some(id) = s.get("bar").as_str() {
        Action::Bar(id.to_owned())
    } else if let Some(node) = s.get("hotkey").as_str() {
        Action::Hotkey(node.to_owned())
    } else if let Some(answer) = s.get("answer").as_str() {
        Action::Answer {
            yes: answer == "yes",
            pick: s.get("pick").as_str().map(str::to_owned),
        }
    } else if let Some(id) = whole(s.get("select")) {
        Action::Select(id)
    } else if let Some(key) = s.get("key_for").as_str() {
        Action::KeyFor(key.to_owned())
    } else if let Some(key) = s.get("press_key").as_str() {
        Action::PressKey(key.to_owned())
    } else if let Some(id) = whole(s.get("world_pick")) {
        Action::WorldPick(id)
    } else if let Some(id) = whole(s.get("leave_world")) {
        Action::OutOfWorld(id, true)
    } else if let Some(id) = whole(s.get("enter_world")) {
        Action::OutOfWorld(id, false)
    } else if let Some(text) = s.get("hear").get("text").as_str() {
        let h = s.get("hear");
        Action::Hear {
            kind: h.get("kind").as_str().unwrap_or("tell").to_owned(),
            from: h.get("from").as_str().unwrap_or("Someone").to_owned(),
            id: whole(h.get("id")).unwrap_or(0x5000_0100),
            text: text.to_owned(),
        }
    } else if let Some(node) = s.get("choose").as_str() {
        Action::Choose(
            node.to_owned(),
            s.get("rows")
                .as_list()
                .unwrap_or_default()
                .iter()
                .filter_map(Value::as_i64)
                .collect(),
        )
    } else if let Some(list) = s.get("spawn").as_list() {
        Action::Spawn(list.iter().map(|o| scripted_object(o, path)).collect())
    } else if let Some(id) = whole(s.get("remove")) {
        Action::Remove(id)
    } else if s.get("offer_recipes").as_bool() == Some(true) {
        Action::OfferRecipes
    } else if let Some(status) = s.get("answer_recipes").get("status").as_str() {
        use dereth_protocol::admin::{RecipeAnswerStatus as A, RecipeMatch};
        let a = s.get("answer_recipes");
        let n = |v: &Value| whole(v).unwrap_or(0);
        let matches = a
            .get("matches")
            .as_list()
            .unwrap_or_default()
            .iter()
            .map(|m| RecipeMatch {
                source: n(m.get("item")),
                target: n(m.get("target")),
                recipe: n(m.get("recipe")),
                skill: n(m.get("skill")),
                difficulty: n(m.get("difficulty")),
                #[allow(clippy::cast_possible_truncation)]
                chance: m.get("chance").as_f64().unwrap_or(1.0) as f32,
                makes_wcid: n(m.get("wcid")),
                makes_name: m.get("makes").as_str().unwrap_or_default().to_owned(),
                makes_count: n(m.get("count")),
                fails: if m.get("fails").as_bool() == Some(true) {
                    RecipeMatch::FAIL_SOURCE | RecipeMatch::FAIL_TARGET
                } else {
                    0
                },
            })
            .collect();
        let status = match status {
            "too_soon" => A::TooSoon,
            "not_held" => A::NotHeld,
            _ => A::Answered,
        };
        Action::AnswerRecipes(status, matches)
    } else if let Some(text) = s.get("ask_craft").get("text").as_str() {
        let q = whole(s.get("ask_craft").get("question")).unwrap_or(1);
        Action::AskCraft(q, text.to_owned())
    } else if let Some(text) = s.get("ask").get("text").as_str() {
        let a = s.get("ask");
        Action::Ask(
            a.get("type")
                .as_i64()
                .and_then(|t| i32::try_from(t).ok())
                .unwrap_or(7),
            whole(a.get("question")).unwrap_or(1),
            text.to_owned(),
        )
    } else if s.get("take_back").as_map().is_some() {
        let a = s.get("take_back");
        Action::TakeBack(
            a.get("type")
                .as_i64()
                .and_then(|t| i32::try_from(t).ok())
                .unwrap_or(7),
            whole(a.get("question")).unwrap_or(1),
        )
    } else if s.get("answer_question").as_map().is_some() {
        let a = s.get("answer_question");
        Action::AnswerQuestion(
            whole(a.get("question")).unwrap_or(1),
            a.get("yes").as_bool().unwrap_or(false),
        )
    } else if let Some(lines) = s.get("myquests").as_list() {
        Action::QuestList(
            lines
                .iter()
                .filter_map(|l| l.as_str().map(str::to_owned))
                .collect(),
        )
    } else if s.get("contract").as_map().is_some() {
        Action::Contract(scripted_tracker(s.get("contract"), path))
    } else if let Some(id) = whole(s.get("move_object").get("id")) {
        let m = s.get("move_object");
        Action::MoveObject(
            id,
            m.get("ns").as_f64().unwrap_or_default(),
            m.get("ew").as_f64().unwrap_or_default(),
        )
    } else if let Some(at) = s.get("canvas").as_str() {
        let n = |k: &str| s.get(k).as_f64().unwrap_or_default();
        Action::Canvas(
            at.to_owned(),
            [n("x"), n("y"), n("wheel"), n("dx"), n("dy")],
        )
    } else if let Some(w) = s.get("minimize").as_str() {
        Action::Minimize(w.to_owned())
    } else if let Some(w) = s.get("resize").as_str() {
        Action::Resize(
            w.to_owned(),
            s.get("width").as_i64().unwrap_or(0),
            s.get("height").as_i64().unwrap_or(0),
        )
    } else if let Some(at) = s.get("pointer").as_list() {
        let (x, y) = screen(at);
        Action::Pointer(x, y)
    } else if let Some(at) = s.get("press").as_list() {
        use dereth_plugin_immediate::Button;
        let (x, y) = screen(at);
        let button = match s.get("button").as_str().unwrap_or("left") {
            "left" => Button::Left,
            "right" => Button::Right,
            "middle" => Button::Middle,
            other => panic!("{}: no button {other:?}", path.display()),
        };
        Action::Press(x, y, button)
    } else if let Some(at) = s.get("hold").as_list() {
        let (x, y) = screen(at);
        Action::Hold(x, y)
    } else if let Some(at) = s.get("drop").as_list() {
        let (x, y) = screen(at);
        Action::Drop(x, y)
    } else if let Some(object) = whole(s.get("pick_up")) {
        Action::PickUp(object)
    } else if s.get("cancel_drag").as_bool() == Some(true) {
        Action::CancelDrag
    } else if let Some(key) = s.get("key").as_str() {
        let held = |k: &str| s.get(k).as_bool() == Some(true);
        Action::Key(
            key.to_owned(),
            dereth_plugin_immediate::Mods {
                ctrl: held("ctrl"),
                shift: held("shift"),
                alt: held("alt"),
            },
        )
    } else if let Some(text) = s.get("type").as_str() {
        Action::Type(text.to_owned())
    } else if let Some(text) = s.get("paste").as_str() {
        Action::Paste(text.to_owned())
    } else if s.get("map_click").as_map().is_some() {
        use dereth_client_contract::panels::map::{MapButton, MapClick};
        let m = s.get("map_click");
        let held = |k: &str| m.get(k).as_bool() == Some(true);
        Action::MapClick(MapClick {
            ns: m.get("ns").as_f64().unwrap_or_default(),
            ew: m.get("ew").as_f64().unwrap_or_default(),
            button: match m.get("button").as_str().unwrap_or("left") {
                "left" => MapButton::Left,
                "right" => MapButton::Right,
                "middle" => MapButton::Middle,
                other => panic!("{}: no map button {other:?}", path.display()),
            },
            ctrl: held("ctrl"),
            shift: held("shift"),
            alt: held("alt"),
        })
    } else {
        panic!(
            "{}: a step says, clicks, sets, answers, teleports, dies, moves the character, hands \
             it to the server, unloads a plugin, presses the map or a key, or selects an object",
            path.display()
        )
    }
}

/// The item-type bits a case names by word.
fn item_type(v: &Value, path: &Path) -> u32 {
    use dereth_rules::weenie::item_type as t;
    if let Some(n) = v.as_i64() {
        return u32::try_from(n).unwrap_or(0);
    }
    match v.as_str().unwrap_or("misc") {
        "melee_weapon" => t::MELEE_WEAPON,
        "missile_weapon" => t::MISSILE_WEAPON,
        "caster" => t::CASTER,
        "armor" => t::ARMOR,
        "clothing" => t::CLOTHING,
        "jewelry" => t::JEWELRY,
        "gem" => t::GEM,
        "food" => t::FOOD,
        "money" => t::MONEY,
        "misc" => t::MISC,
        "container" => t::CONTAINER,
        "creature" => t::CREATURE,
        "salvage" => t::TINKERING_MATERIAL,
        "spell_component" => t::SPELL_COMPONENTS,
        "salvaging_tool" => t::TINKERING_TOOL,
        other => panic!("{}: no item type {other:?}", path.display()),
    }
}

/// A table keyed by property number, each value read by `f`.
fn keyed<T>(v: &Value, f: impl Fn(&Value) -> Option<T>) -> Vec<(u32, T)> {
    v.as_map()
        .into_iter()
        .flatten()
        .filter_map(|(k, v)| Some((k.parse().ok()?, f(v)?)))
        .collect()
}

fn scripted_object(o: &Value, path: &Path) -> ScriptedObject {
    let int = |k: &str| o.get(k).as_i64();
    let id = int("id")
        .and_then(|i| u32::try_from(i).ok())
        .unwrap_or_else(|| panic!("{}: an object needs an id", path.display()));
    let mut bitfield = 0;
    if o.get("corpse").as_bool() == Some(true) {
        use dereth_rules::weenie::bitfield as b;
        bitfield |= b::CORPSE | b::OPENABLE | b::STUCK;
    }
    let obj_type = item_type(o.get("type"), path);
    if o.get("player").as_bool() == Some(true) {
        // Another player's character.
        bitfield |= dereth_rules::weenie::bitfield::PLAYER;
    } else if obj_type & dereth_rules::weenie::item_type::CREATURE != 0
        && o.get("vendor") == &Value::Nil
    {
        // A creature a case names is a monster: one the player can attack.
        bitfield |= dereth_rules::weenie::bitfield::ATTACKABLE;
    }
    let container = match o.get("container") {
        Value::Str(s) if s == "player" => Some(crate::plugins::SCRIPTED_PLAYER),
        v => v.as_i64().and_then(|i| u32::try_from(i).ok()),
    };
    ScriptedObject {
        id,
        name: o.get("name").as_str().unwrap_or("Thing").to_owned(),
        obj_type,
        bitfield,
        container,
        value: int("value")
            .and_then(|v| u32::try_from(v).ok())
            .unwrap_or(0),
        stack: int("stack").and_then(|v| u16::try_from(v).ok()),
        effects: (o.get("magical").as_bool() == Some(true)).then_some(1),
        icon: int("icon").and_then(|v| u32::try_from(v).ok()),
        ints: o
            .get("ints")
            .as_map()
            .into_iter()
            .flatten()
            .filter_map(|(k, v)| Some((k.parse().ok()?, i32::try_from(v.as_i64()?).ok()?)))
            .collect(),
        spells: o
            .get("spells")
            .as_list()
            .unwrap_or_default()
            .iter()
            .filter_map(|v| v.as_i64().and_then(|i| u32::try_from(i).ok()))
            .collect(),
        int64s: keyed(o.get("int64s"), Value::as_i64),
        floats: keyed(o.get("floats"), Value::as_f64),
        strings: keyed(o.get("strings"), |v| v.as_str().map(str::to_owned)),
        bools: keyed(o.get("bools"), Value::as_bool),
        dids: keyed(o.get("dids"), |v| {
            v.as_i64().and_then(|i| u32::try_from(i).ok())
        }),
        health: o
            .get("health")
            .as_list()
            .and_then(|l| Some((l.first()?.as_i64()?, l.get(1)?.as_i64()?)))
            .and_then(|(a, b)| Some((u32::try_from(a).ok()?, u32::try_from(b).ok()?))),
        locations: int("locations").and_then(|v| u32::try_from(v).ok()),
        worn: o.get("worn").as_bool() == Some(true),
        door: match o.get("door").as_str() {
            Some("locked") => Some(crate::plugins::ScriptedDoor { locked: true }),
            Some(_) => Some(crate::plugins::ScriptedDoor { locked: false }),
            None => None,
        },
        place: o
            .get("place")
            .get("ns")
            .as_f64()
            .zip(o.get("place").get("ew").as_f64()),
        max_stack: int("max_stack").and_then(|v| u16::try_from(v).ok()),
        material: int("material").and_then(|v| u32::try_from(v).ok()),
        #[allow(clippy::cast_possible_truncation)]
        workmanship: o.get("workmanship").as_f64().map(|w| w as f32),
        structure: int("structure").and_then(|v| u16::try_from(v).ok()),
        spell_id: int("spell_id").and_then(|v| u16::try_from(v).ok()),
        useability: int("useability").and_then(|v| u32::try_from(v).ok()),
        target_type: match o.get("target_type") {
            Value::Nil => None,
            v => Some(item_type(v, path)),
        },
        vendor: match o.get("vendor") {
            Value::Nil => None,
            v => Some(crate::plugins::ScriptedVendor {
                buys: item_type(v.get("buys"), path),
                #[allow(clippy::cast_possible_truncation)]
                sell_rate: v.get("sell_rate").as_f64().map(|r| r as f32),
                #[allow(clippy::cast_possible_truncation)]
                buy_rate: v.get("buy_rate").as_f64().map(|r| r as f32),
                currency: match v.get("currency") {
                    Value::Nil => None,
                    c => Some((
                        c.get("name")
                            .as_str()
                            .unwrap_or_else(|| {
                                panic!("{}: a currency names its item", path.display())
                            })
                            .to_owned(),
                        c.get("wcid")
                            .as_i64()
                            .and_then(|w| u32::try_from(w).ok())
                            .unwrap_or_else(|| {
                                panic!("{}: a currency gives its wcid", path.display())
                            }),
                    )),
                },
            }),
        },
        stock: int("stock").and_then(|v| i32::try_from(v).ok()),
        remade_as: None,
    }
}

/// A contract the scripted server sends: `{ id, stage, done_in, repeats_in }`, or
/// `{ id, remove = true }`.
fn scripted_tracker(v: &Value, path: &Path) -> crate::plugins::ScriptedTracker {
    let whole = |k: &str| v.get(k).as_i64().and_then(|i| u32::try_from(i).ok());
    crate::plugins::ScriptedTracker {
        id: whole("id").unwrap_or_else(|| panic!("{}: a contract's id", path.display())),
        stage: whole("stage").unwrap_or(0),
        done_in: v.get("done_in").as_f64(),
        repeats_in: v.get("repeats_in").as_f64(),
        remove: v.get("remove").as_bool() == Some(true),
    }
}

/// A scripted world's contract table (`[[contract]]`).
fn world_contracts(w: &Value, path: &Path) -> Vec<crate::plugins::ScriptedContract> {
    let text_of = |c: &Value, k: &str| c.get(k).as_str().unwrap_or_default().to_owned();
    let place = |c: &Value, k: &str| match c.get(k) {
        Value::Nil => None,
        v => Some(case_place(v, path)),
    };
    w.get("contract")
        .as_list()
        .unwrap_or_default()
        .iter()
        .map(|c| crate::plugins::ScriptedContract {
            id: c
                .get("id")
                .as_i64()
                .and_then(|i| u32::try_from(i).ok())
                .unwrap_or_else(|| panic!("{}: a contract's id", path.display())),
            name: text_of(c, "name"),
            description: text_of(c, "description"),
            progress: text_of(c, "progress"),
            start: text_of(c, "start"),
            finish: text_of(c, "finish"),
            start_at: place(c, "start_at"),
            finish_at: place(c, "finish_at"),
            area_at: place(c, "area_at"),
            repeats: c.get("repeats").as_bool() == Some(true),
            timed: c.get("timed").as_bool() == Some(true),
        })
        .collect()
}

/// A scripted world's objects (`[[object]]`).
fn world_objects(w: &Value, path: &Path) -> Vec<ScriptedObject> {
    w.get("object")
        .as_list()
        .unwrap_or_default()
        .iter()
        .map(|o| scripted_object(o, path))
        .collect()
}

// -------------------------------------------------------------------------------------------------
// Running a case
// -------------------------------------------------------------------------------------------------

/// What a case produced.
#[derive(Debug, Clone, Default)]
pub struct Outcome {
    /// The case's plugin's status: `running`, `faulted`, `suspended`, or `absent` where it is not
    /// loaded.
    pub status: String,
    /// The case's plugin's console lines, in order.
    pub console: Vec<String>,
    /// The lines the plugins printed to the chat (`chat.print`), in order.
    pub printed: Vec<String>,
    /// The lines the host told the chat in its own words, in order.
    pub told: Vec<String>,
    /// What the host did with the plugins, in order: `<kind> <plugin>`, then ` <detail>` where it
    /// has one (`fault test.x main.lua:2: always`).
    pub events: Vec<String>,
    /// The incoming chat lines the plugins hid, in order.
    pub hidden: Vec<String>,
    /// The plugins' declared windows, as text.
    pub ui: String,
    /// Each open window laid out by a host with no display.
    pub layout: String,
    /// The messages the plugins' actions sent.
    pub sent: Vec<String>,
    /// What the character's body and the session were asked.
    pub moves: Vec<String>,
    /// The markers in the world and on the map, as the host lists them.
    pub overlays: String,
    /// Where the character ended: map coordinates (north-south, east-west).
    pub place: Option<(f64, f64)>,
    /// The plugin bar: `id\tstate\topen|closed`.
    pub bar: Vec<String>,
    /// The plugins' windows of their own drawing, as the host keeps them.
    pub immediate: String,
    /// What the plugins copied to the clipboard, in order.
    pub copied: Vec<String>,
    /// What was done with the client's keys, in order.
    pub keys: Vec<String>,
    /// The sounds played, in order: `game 0x0A000001 0.5`, `file alert.wav 1`.
    pub played: Vec<String>,
}

/// How a case went.
#[derive(Debug, Clone, PartialEq)]
pub enum Verdict {
    /// Everything it expects held.
    Pass,
    /// It ran, and produced something other than it expects: each difference.
    Fail(Vec<String>),
    /// It was not run, because the driver cannot be the host it asks for: why.
    Skip(String),
}

/// A case's run.
#[derive(Debug, Clone)]
pub struct CaseRun {
    /// The case, `profile/name`.
    pub case: String,
    /// How it went.
    pub verdict: Verdict,
    /// What it produced, where it ran.
    pub outcome: Option<Outcome>,
}

impl CaseRun {
    /// Whether it passed.
    #[must_use]
    pub fn passed(&self) -> bool {
        self.verdict == Verdict::Pass
    }
}

/// Run a case on the driver's host and check what it produced.
#[must_use]
pub fn run(case: &Case) -> CaseRun {
    run_with(case, None, true)
}

/// Run a case with `engine`, when given, asked first for its plugins.
#[must_use]
pub fn run_on(
    case: &Case,
    engine: Option<Box<dyn dereth_plugin_api::engine::ScriptEngine>>,
) -> CaseRun {
    run_with(case, engine, true)
}

/// Run a case on a host that draws nothing: the driver's host without the capabilities that need
/// the game drawn ([`dereth_plugin_api::HostCapability::needs_drawing`]), as a headless or a
/// terminal client offers it, and no world light drawn.
#[must_use]
pub fn run_drawing_nothing(case: &Case) -> CaseRun {
    run_with(case, None, false)
}

fn run_with(
    case: &Case,
    engine: Option<Box<dyn dereth_plugin_api::engine::ScriptEngine>>,
    draws: bool,
) -> CaseRun {
    if let Some(why) = skipped(case, draws) {
        return CaseRun {
            case: case.id(),
            verdict: Verdict::Skip(why),
            outcome: None,
        };
    }
    let out = play(case, engine, draws);
    let diffs = check(case, &out);
    CaseRun {
        case: case.id(),
        verdict: if diffs.is_empty() {
            Verdict::Pass
        } else {
            Verdict::Fail(diffs)
        },
        outcome: Some(out),
    }
}

/// Why a case is not run on the driver's host, if it is not: it is for another game, or for a
/// newer API; or it needs what the driver cannot set up, a key of `[host]` it does not know or, on
/// a host that draws nothing, the game's own panels. A capability its plugin requires and the host
/// does not offer is no reason: the case runs, and the host refuses the plugin as any host would.
#[must_use]
pub fn skipped(case: &Case, draws: bool) -> Option<String> {
    let api = crate::plugins::conformance_config().api;
    let h = &case.header;
    if h.game != "any" && h.game != GAME {
        return Some(format!("for {}", h.game));
    }
    if h.since.major != api.major || h.since > api {
        return Some(format!("newer than the host: since {}", h.since));
    }
    let supported = |need: &str| match need.strip_prefix("host.") {
        Some("retail_ui") => draws,
        Some(key) => HOST_KEYS.contains(&key) || key == "net" || key == "bindings",
        None => true,
    };
    h.needs
        .iter()
        .find(|n| !supported(n))
        .map(|n| format!("the driver lacks {n}"))
}

/// The game's data with one record still being read: asked for first at some frame, it is pending
/// in that frame and the `frames` - 1 after it, then what `inner` holds. The driver's frames are
/// [`crate::plugins::FRAME_RATE`] a second.
#[derive(Debug)]
struct PendingData {
    inner: crate::plugins::GameSounds,
    /// The cell file's record: a landblock's (`0xXXYYFFFF`) or a cell's.
    record: u32,
    frames: u32,
    /// When it was first asked for, on the host's frame clock.
    first: std::cell::Cell<Option<f64>>,
}

impl dereth_plugin_host::gamedata::PluginGameData for PendingData {
    fn read_cell(&self, id: u32) -> Option<Vec<u8>> {
        self.inner.read_cell(id)
    }

    fn read_portal(&self, id: u32) -> Option<Vec<u8>> {
        self.inner.read_portal(id)
    }

    fn cell_now(&self, id: u32, now: f64) -> dereth_plugin_host::gamedata::Read {
        if id == self.record {
            let first = self.first.get().unwrap_or(now);
            self.first.set(Some(first));
            if ((now - first) * crate::plugins::FRAME_RATE).round() < f64::from(self.frames) {
                return dereth_plugin_host::gamedata::Read::Pending;
            }
        }
        self.inner.cell_now(id, now)
    }
}

/// The run a case plays on: its host configured as `[host]` says, the scripted world's server set
/// up as `world` (its flags and tables) says, and the client's keys as `[bindings]` says.
#[allow(clippy::too_many_lines)] // one block a key of the host or the world
fn start(
    case: &Case,
    world: &Value,
    engine: Option<Box<dyn dereth_plugin_api::engine::ScriptEngine>>,
    draws: bool,
) -> PluginRun {
    let path = case.dir.join("expect.toml");
    let path = path.as_path();
    let host = &case.host;
    let budget = case.header.budget == Budget::Host;
    let configure = |c: &mut dereth_plugin_host::HostConfig| {
        if budget {
            c.limits.call_budget_ms = dereth_plugin_api::engine::Limits::default().call_budget_ms;
        }
        if let Some(q) = host.get("store_quota").as_i64() {
            c.store_quota = usize::try_from(q).unwrap_or(0);
        }
        // What the host takes as added in a later API version than the schema says.
        for (name, v) in host.get("later").as_map().into_iter().flatten() {
            let v = v
                .as_str()
                .and_then(ApiVersion::parse)
                .unwrap_or_else(|| panic!("{}: [host] later {name:?}", path.display()));
            c.later.insert(name.clone(), v);
        }
        // A host built to claim another API version than this build's.
        if let Some(api) = host.get("api").as_str() {
            c.api = ApiVersion::parse(api)
                .unwrap_or_else(|| panic!("{}: [host] api {api:?}", path.display()));
        }
        // A host without sound: no `audio.play`.
        if host.get("audio").as_bool() == Some(false) {
            c.capabilities
                .retain(|c| *c != dereth_plugin_api::HostCapability::AudioPlay);
        }
        if host.get("retail_ui").as_bool() == Some(true) {
            c.capabilities
                .push(dereth_plugin_api::HostCapability::RetailUi);
        }
        for (d, r) in host.get("policy").as_map().into_iter().flatten() {
            let d = AutoDomain::parse(d).unwrap_or_else(|| panic!("no automation domain {d}"));
            let r = r
                .as_str()
                .and_then(DomainRule::parse)
                .unwrap_or_else(|| panic!("no policy rule {r:?}"));
            c.policy.automation.insert(d, r);
        }
        if !draws {
            c.capabilities.retain(|c| !c.needs_drawing());
        }
    };
    let mut run = match engine {
        Some(e) => PluginRun::with_engine(e, configure),
        None => PluginRun::with_config(configure),
    };
    run.keep_notes();
    let w = world;
    if w.get("pk").as_bool() == Some(true) {
        run = run.with_player_killer();
    }
    run = run.with_attack_refusals(
        w.get("attack_refusals")
            .as_list()
            .unwrap_or_default()
            .iter()
            .filter_map(|v| u32::try_from(v.as_i64()?).ok())
            .collect::<Vec<u32>>(),
    );
    let whole = |v: &Value, key: &str| v.get(key).as_i64().and_then(|n| u32::try_from(n).ok());
    for s in w.get("spell").as_list().into_iter().flatten() {
        let id = whole(s, "id").unwrap_or_else(|| panic!("{}: a spell's id", path.display()));
        let name = s
            .get("name")
            .as_str()
            .unwrap_or_else(|| panic!("{}: a spell's name", path.display()));
        let school = whole(s, "school").unwrap_or(1);
        let known = s.get("known").as_bool().unwrap_or(false);
        run = run.with_spells(&[(id, name, school)], known);
    }
    for s in w.get("skill").as_list().into_iter().flatten() {
        let id = whole(s, "id").unwrap_or_else(|| panic!("{}: a skill's id", path.display()));
        let name = s
            .get("name")
            .as_str()
            .unwrap_or_else(|| panic!("{}: a skill's name", path.display()));
        let credits = s
            .get("credits")
            .as_i64()
            .and_then(|n| i32::try_from(n).ok())
            .unwrap_or_else(|| panic!("{}: a skill's credits", path.display()));
        run = run.with_trainable_skills(&[(id, name, credits)]);
    }
    {
        use crate::plugins::UnknownCommands as U;
        let unknown = match w.get("unknown_commands").as_str() {
            None if w.get("myquests").is_nil() => U::Silent,
            None | Some("named") => U::Named,
            Some("bare") => U::Bare,
            Some("silent") => U::Silent,
            Some(other) => panic!("{}: no unknown_commands {other:?}", path.display()),
        };
        run = match w.get("myquests").as_list() {
            Some(lines) => {
                let lines: Vec<&str> = lines.iter().filter_map(Value::as_str).collect();
                run.with_quest_list(
                    &lines,
                    w.get("myquests_gap").as_f64().unwrap_or(0.0),
                    unknown,
                )
            }
            None => run.with_unknown_commands(unknown),
        };
    }
    // The landblocks the world has loaded, where the case says.
    if let Some(blocks) = w.get("loaded").as_list() {
        let blocks = blocks.iter().map(|v| {
            v.as_i64()
                .and_then(|b| u16::try_from(b).ok())
                .unwrap_or_else(|| panic!("{}: loaded holds landblock ids", path.display()))
        });
        run = run.with_loaded(blocks);
    }
    // The game's sounds the world's data holds, each a short tone.
    let sounds: Option<Vec<u32>> = w.get("sounds").as_list().map(|ids| {
        ids.iter()
            .map(|v| {
                v.as_i64()
                    .and_then(|i| u32::try_from(i).ok())
                    .unwrap_or_else(|| panic!("{}: sounds are wave ids", path.display()))
            })
            .collect()
    });
    // A record the host is still reading for its first frames of asking.
    let pending = host.get("data_pending");
    if !pending.is_nil() {
        let id = |k: &str| pending.get(k).as_i64().and_then(|i| u32::try_from(i).ok());
        let record = match (id("landblock"), id("cell")) {
            (Some(lb), None) => (lb << 16) | 0xFFFF,
            (None, Some(cell)) => cell,
            _ => panic!(
                "{}: data_pending names a landblock or a cell",
                path.display()
            ),
        };
        let frames =
            id("frames").unwrap_or_else(|| panic!("{}: data_pending's frames", path.display()));
        run = run.with_game_data(Box::new(PendingData {
            inner: crate::plugins::GameSounds(sounds.unwrap_or_default()),
            record,
            frames,
            first: std::cell::Cell::new(None),
        }));
    } else if let Some(ids) = sounds {
        run = run.with_game_data(Box::new(crate::plugins::GameSounds(ids)));
    }
    if let Some(ambient) = w.get("ambient").as_i64().filter(|_| draws) {
        let ambient = u32::try_from(ambient)
            .ok()
            .filter(|a| *a <= 0x00FF_FFFF)
            .unwrap_or_else(|| panic!("{}: ambient is 0xRRGGBB", path.display()));
        run = run.with_world_light(ambient);
    }
    let contracts = world_contracts(w, path);
    if !contracts.is_empty() {
        run = run.with_contracts(contracts);
    }
    if w.get("repeat_attacks").as_bool() == Some(true) {
        run = run.with_repeating_attacks();
    }
    if w.get("motions").as_bool() == Some(true) {
        run = run.with_pickup_motion().with_stance_motion();
    }
    // A data folder of the plugin's own, kept in memory for the run.
    if host.get("data_folder").as_bool() == Some(true) {
        run = run.with_files(Box::new(dereth_plugin_host::MemoryFiles::default()));
    }
    if !case.net.is_empty() {
        let mut net = dereth_plugin_host::TableNet::default();
        for (url, body) in &case.net {
            net.answers.insert(
                url.clone(),
                dereth_plugin_host::HttpResponse {
                    status: 200,
                    content_type: None,
                    body: body.clone(),
                },
            );
        }
        run = run.with_net(Box::new(net));
    }
    if let Some(doc) = host.get("policy_document").as_str() {
        let p = dereth_plugin_host::policy_doc::parse(doc)
            .unwrap_or_else(|e| panic!("{}: policy_document: {e}", path.display()));
        run.host().set_world_policy(p);
    }
    if let Some(b) = &case.bindings {
        let names = |v: &Value| -> Vec<String> {
            v.as_list()
                .unwrap_or_default()
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect()
        };
        let keys = b
            .get("keys")
            .as_map()
            .into_iter()
            .flatten()
            .map(|(a, k)| (a.clone(), names(k)))
            .collect();
        let kept = names(b.get("kept")).into_iter().collect();
        run.set_keys(keys, kept);
    }
    run
}

/// Enter the scripted world `w`: its portals and recalls, its known places, walls, ceilings,
/// rooms and ledges, its character and objects, and the contracts the character holds.
fn enter_scripted_world(run: &mut PluginRun, w: &Value, path: &Path) {
    let place = |p: &Value| case_place(p, path);
    let portals: Vec<crate::scripted_travel::ScriptedPortal> = w
        .get("portal")
        .as_list()
        .unwrap_or_default()
        .iter()
        .map(|p| crate::scripted_travel::ScriptedPortal {
            name: p.get("name").as_str().unwrap_or("Portal").to_owned(),
            class: p
                .get("class")
                .as_i64()
                .and_then(|c| u32::try_from(c).ok())
                .unwrap_or(1),
            at: place(p.get("at")),
            to: place(p.get("to")),
            source: match p.get("source").as_str().unwrap_or("hint") {
                "learned" => dereth_navigation::EdgeSource::Learned,
                "published" => dereth_navigation::EdgeSource::Published,
                _ => dereth_navigation::EdgeSource::Hint,
            },
            refuses: p.get("refuses").as_bool().unwrap_or(false),
        })
        .collect();
    let recalls = w
        .get("recall")
        .as_list()
        .unwrap_or_default()
        .iter()
        .map(|r| crate::scripted_travel::ScriptedRecall {
            recall: match r.get("recall").as_str() {
                Some("marketplace") => dereth_navigation::Recall::Marketplace,
                _ => dereth_navigation::Recall::Lifestone,
            },
            to: place(r.get("to")),
        })
        .collect();
    run.scripted_portals(&portals, recalls);
    for p in w.get("place").as_list().into_iter().flatten() {
        let kind = p
            .get("kind")
            .as_str()
            .and_then(dereth_navigation::PlaceKind::parse)
            .unwrap_or_else(|| panic!("{}: a place has a kind", path.display()));
        let source = match p.get("source").as_str().unwrap_or("learned") {
            "published" => dereth_navigation::EdgeSource::Published,
            _ => dereth_navigation::EdgeSource::Learned,
        };
        let coords = dereth_plugin_host::places::coords(&place(p.get("at")))
            .unwrap_or_else(|| panic!("{}: a place stands on the land", path.display()));
        run.learn_place(
            kind,
            source,
            p.get("name").as_str().unwrap_or("Place"),
            coords,
        );
    }
    let pair = |v: &Value| -> (f64, f64) {
        let l = v.as_list().unwrap_or_default();
        let n = |i: usize| l.get(i).and_then(Value::as_f64);
        n(0).zip(n(1))
            .unwrap_or_else(|| panic!("{}: a wall's end is [ns, ew]", path.display()))
    };
    for wall in w.get("wall").as_list().into_iter().flatten() {
        match wall.get("height") {
            Value::Nil => run.wall(pair(wall.get("from")), pair(wall.get("to"))),
            h => run.low_wall(
                pair(wall.get("from")),
                pair(wall.get("to")),
                h.as_f64()
                    .filter(|h| *h > 0.0)
                    .unwrap_or_else(|| panic!("{}: a wall's height is meters", path.display())),
            ),
        }
    }
    for c in w.get("ceiling").as_list().into_iter().flatten() {
        let height = c
            .get("height")
            .as_f64()
            .unwrap_or_else(|| panic!("{}: a ceiling has a height", path.display()));
        run.ceiling(pair(c.get("from")), pair(c.get("to")), height);
    }
    for r in w.get("room").as_list().into_iter().flatten() {
        let corner = |k: &str| {
            let (ns, ew) = pair(r.get(k));
            dereth_plugin_host::places::from_coords(ns, ew, 0.0)
                .unwrap_or_else(|| panic!("{}: a room's corner is in the world", path.display()))
        };
        run.room(crate::plugins::ScriptedRoom {
            from: corner("from"),
            to: corner("to"),
            floor: r.get("floor").as_f64().unwrap_or(0.0),
            cell: r.get("cell").as_i64().and_then(|c| u32::try_from(c).ok()),
        });
    }
    for l in w.get("ledge").as_list().into_iter().flatten() {
        let height = l
            .get("height")
            .as_f64()
            .unwrap_or_else(|| panic!("{}: a ledge has a height", path.display()));
        run.ledge(pair(l.get("from")), pair(l.get("to")), height);
    }
    let character = w.get("character").as_str().unwrap_or(DEFAULT_CHARACTER);
    run.scripted_world(character, world_objects(w, path));
    if let Some(held) = w.get("contracts").as_list() {
        let held: Vec<crate::plugins::ScriptedTracker> =
            held.iter().map(|t| scripted_tracker(t, path)).collect();
        run.send_contract_table(&held);
    }
}

/// Play a case on a run of its own: its host set up, its plugin loaded before the world so that it
/// hears the login (the host's other plugins after it), its scenario entered, each step taken at
/// its time, and the run carried on to the case's end.
fn play(
    case: &Case,
    engine: Option<Box<dyn dereth_plugin_api::engine::ScriptEngine>>,
    draws: bool,
) -> Outcome {
    let path = case.dir.join("expect.toml");
    let world = match &case.world {
        World::Scripted(w) | World::Pregame { world: w, .. } => w.clone(),
        World::Any(_) => Value::map().with("character", DEFAULT_CHARACTER),
        World::Frames | World::Replay => Value::Nil,
    };
    let mut run = start(case, &world, engine, draws);
    let id = load(&mut run, &case.dir);
    for other in case.also() {
        load(&mut run, &other);
    }
    match &case.world {
        World::Frames => {}
        World::Replay => {
            let (session, character, _) = case.scenario.as_ref().expect("a recorded session");
            run.login(session, character.as_deref());
        }
        World::Scripted(_) | World::Any(_) => enter_scripted_world(&mut run, &world, &path),
        World::Pregame { pregame, world } => {
            let names = |v: &Value| -> Vec<String> {
                v.as_list()
                    .unwrap_or_default()
                    .iter()
                    .filter_map(|n| n.as_str().map(str::to_owned))
                    .collect()
            };
            run.scripted_pregame(ScriptedPregame {
                characters: names(pregame.get("characters"))
                    .into_iter()
                    .zip(0x5000_0001_u32..)
                    .map(|(n, id)| (id, n))
                    .collect(),
                still_in_world: names(pregame.get("still_in_world")),
                objects: world_objects(world, &path),
            });
        }
    }
    for step in &case.steps {
        advance_to(&mut run, step.after);
        take(&mut run, &id, &step.action);
    }
    advance_to(&mut run, case.seconds);
    collect(&mut run, &id)
}

/// Load a plugin package from its folder, as a player-installed one; answers its id.
fn load(run: &mut PluginRun, dir: &Path) -> String {
    let package: Package = read_package(dir);
    let id = package
        .manifest()
        .map(|m| m.id.to_string())
        .unwrap_or_default();
    run.load(package);
    id
}

/// Run the host's frames until `to` seconds after entering the world (after loading, with no
/// world); nothing where it is there already.
fn advance_to(run: &mut PluginRun, to: f64) {
    let wait = to - run.since_entry();
    if wait > 0.0 {
        run.advance(wait);
    }
}

/// Take a step, the player's or the server's; `id` is the case's own plugin.
fn take(run: &mut PluginRun, id: &str, action: &Action) {
    // `plugin/window.node` names another owner's window (the host's own, `dereth.plugins`).
    let owner = |node: &str| -> (String, String) {
        match node.split_once('/') {
            Some((p, n)) => (p.to_owned(), n.to_owned()),
            None => (id.to_owned(), node.to_owned()),
        }
    };
    match action {
        Action::Say(line) => run.type_line(line),
        Action::Click(node) => {
            let (p, n) = owner(node);
            run.click(&p, &n);
        }
        Action::Set(node, value) => {
            let (p, n) = owner(node);
            run.set(&p, &n, value.clone());
        }
        Action::Teleport(ns, ew) => run.teleport(*ns, *ew),
        Action::Die => run.die(),
        Action::PlayerMoves => run.player_moves(),
        Action::ServerTakesControl => run.server_takes_control(),
        Action::Unload(plugin) => run.unload(plugin),
        Action::Bar(plugin) => run.bar_click(plugin),
        Action::Resize(w, width, height) => run.resize(id, w, *width, *height),
        Action::Minimize(w) => run.minimize(id, w),
        Action::Canvas(at, v) => run.canvas(id, at, *v),
        Action::MoveObject(object, ns, ew) => run.move_object(*object, *ns, *ew),
        Action::OutOfWorld(object, out) => run.out_of_world(*object, *out),
        Action::Hotkey(node) => run.press_hotkey(id, node),
        Action::MapClick(click) => run.map_click(click),
        Action::Pointer(x, y) => run.immediate_pointer(*x, *y),
        Action::Press(x, y, b) => run.immediate_press(*x, *y, *b),
        Action::Hold(x, y) => run.immediate_hold(*x, *y),
        Action::Drop(x, y) => run.drop_at(*x, *y),
        Action::PickUp(object) => run.pick_up(*object),
        Action::CancelDrag => run.cancel_drag(),
        Action::Key(k, m) => run.immediate_key(k, *m),
        Action::Type(t) => run.immediate_type(t),
        Action::Paste(t) => run.immediate_paste(t),
        Action::Select(object) => run.select(*object),
        Action::WorldPick(object) => run.world_pick(*object),
        Action::KeyFor(key) => run.key_for(key),
        Action::PressKey(key) => run.press_key(key),
        Action::Answer { yes, pick } => run.answer(*yes, pick.as_deref()),
        Action::Hear {
            kind,
            from,
            id: from_id,
            text,
        } => run.hear(kind, from, *from_id, text),
        Action::Choose(node, rows) => {
            let (p, n) = owner(node);
            run.choose(&p, &n, rows.clone());
        }
        Action::Spawn(objects) => {
            run.spawn(objects.clone());
            run.frame();
        }
        Action::Remove(object) => {
            run.remove(*object);
            run.frame();
        }
        Action::OfferRecipes => run.offer_recipes(),
        Action::AnswerRecipes(status, matches) => {
            let request = run.recipe_queries().last().map_or(0, |q| q.0);
            run.answer_recipes(request, *status, matches.clone());
        }
        Action::AskCraft(question, text) => run.ask_craft(*question, text),
        Action::Ask(kind, question, text) => run.ask(*kind, *question, text),
        Action::TakeBack(kind, question) => run.take_back(*kind, *question),
        Action::AnswerQuestion(question, yes) => run.answer_question(*question, *yes),
        Action::Contract(t) => run.send_contract(*t),
        Action::QuestList(lines) => run.answer_quest_list(lines),
    }
}

/// What the case produced: its plugin's status and console, the host's own record of the chat and
/// of what it did with the plugins, and what the client did.
fn collect(run: &mut PluginRun, plugin: &str) -> Outcome {
    let notes = run.notes().to_vec();
    let (printed, told, events) = host_record(&notes);
    let host: &mut PluginHost = run.host();
    let status = host
        .plugins()
        .into_iter()
        .find(|p| p.id == plugin)
        .map_or_else(|| "absent".to_owned(), |p| p.status);
    let console = host.console(plugin).unwrap_or_default();
    Outcome {
        status,
        console,
        printed,
        told,
        events,
        hidden: run.hidden(),
        sent: run.sent(),
        moves: run.moves(),
        bar: run.bar(),
        copied: run.immediate_copies(),
        keys: run.keys_log(),
        played: run.played(),
        overlays: run.overlays(),
        ui: run.ui_dump(),
        layout: run.layout_dump(),
        immediate: run.immediate_dump(),
        place: run.player_place().map(|(ns, ew, _)| (ns, ew)),
    }
}

/// From the host's notes, in order: the lines the plugins printed, the lines the host told in its
/// own words, and what it did with the plugins, as an expectation writes each.
fn host_record(notes: &[Note]) -> (Vec<String>, Vec<String>, Vec<String>) {
    let (mut printed, mut told, mut events) = (Vec::new(), Vec::new(), Vec::new());
    for n in notes {
        match n {
            Note::Printed { text, .. } => printed.push(text.clone()),
            Note::Told(text) => told.push(text.clone()),
            Note::Loaded(p) => events.push(format!("loaded {p}")),
            Note::Unloaded(p) => events.push(format!("unloaded {p}")),
            Note::Reloaded(p) => events.push(format!("reloaded {p}")),
            Note::Fault { plugin, message } => events.push(format!("fault {plugin} {message}")),
            Note::StoppedOverBudget(p) => events.push(format!("stopped_over_budget {p}")),
            Note::Suspended { plugin, why } => {
                events.push(format!("suspended {plugin} {}", why.name()));
            }
            Note::Unclaimed { plugin, by, verb } => {
                let kind = if *by == "hotkey" {
                    "hotkey_unclaimed"
                } else {
                    "key_unclaimed"
                };
                events.push(format!("{kind} {plugin} /{verb}"));
            }
        }
    }
    (printed, told, events)
}

// -------------------------------------------------------------------------------------------------
// Checking what a case produced
// -------------------------------------------------------------------------------------------------

/// How near the character's place must be to the expected one, in map coordinates.
pub const PLACE_TOLERANCE: f64 = 0.01;

/// Compare what a case produced with its expectations: each difference, described. Empty where
/// it holds.
///
/// Every key of `[expect]` is optional, and each is compared exactly:
/// - `status`, and the line lists `console`, `printed` (the plugins' lines, not the host's),
///   `events`, `hidden`, `sent`, `moves`, `bar`, `copied`, `keys` and `played`, in order;
/// - `printed_naming`: for each list of words, some printed line, the plugins' or the host's,
///   holds them in order (a line's shape where its words are the host's own);
/// - `overlays`, `ui`, `layout` and `immediate`, as text, trailing space aside;
/// - `place`, to [`PLACE_TOLERANCE`].
#[must_use]
pub fn check(case: &Case, out: &Outcome) -> Vec<String> {
    let mut diffs = Vec::new();
    let e = &case.expect;
    let lines = |key: &str| -> Option<Vec<String>> {
        e.get(key).as_list().map(|l| {
            l.iter()
                .map(|v| v.as_str().unwrap_or_default().to_owned())
                .collect()
        })
    };
    if let Some(s) = e.get("status").as_str() {
        if out.status != s {
            diffs.push(format!(
                "status: expected {s:?}, got {:?} (console: {:?})",
                out.status, out.console
            ));
        }
    }
    for (key, got) in [
        ("console", &out.console),
        ("printed", &out.printed),
        ("events", &out.events),
        ("hidden", &out.hidden),
        ("sent", &out.sent),
        ("moves", &out.moves),
        ("bar", &out.bar),
        ("copied", &out.copied),
        ("keys", &out.keys),
        ("played", &out.played),
    ] {
        if let Some(want) = lines(key) {
            if &want != got {
                diffs.push(format!("{key}:\n  expected {want:?}\n  got      {got:?}"));
            }
        }
    }
    let all_printed: Vec<&str> = out
        .printed
        .iter()
        .chain(&out.told)
        .map(String::as_str)
        .collect();
    for want in e.get("printed_naming").as_list().unwrap_or_default() {
        let words: Vec<&str> = want
            .as_list()
            .unwrap_or_default()
            .iter()
            .filter_map(Value::as_str)
            .collect();
        let names = |line: &str| {
            let mut rest = line;
            words.iter().all(|w| match rest.find(w) {
                Some(i) => {
                    rest = &rest[i + w.len()..];
                    true
                }
                None => false,
            })
        };
        if !all_printed.iter().any(|l| names(l)) {
            diffs.push(format!(
                "printed_naming: no line names {words:?}\n  got {all_printed:?}"
            ));
        }
    }
    for (key, got) in [
        ("overlays", &out.overlays),
        ("ui", &out.ui),
        ("immediate", &out.immediate),
        ("layout", &out.layout),
    ] {
        if let Some(want) = e.get(key).as_str() {
            if want.trim_end() != got.trim_end() {
                diffs.push(format!("{key}:\n--- expected\n{want}\n--- got\n{got}"));
            }
        }
    }
    if let Some(want) = e.get("place").as_list() {
        let want: Vec<f64> = want.iter().filter_map(Value::as_f64).collect();
        let near = out.place.is_some_and(|(ns, ew)| {
            want.len() == 2
                && (ns - want[0]).abs() < PLACE_TOLERANCE
                && (ew - want[1]).abs() < PLACE_TOLERANCE
        });
        if !near {
            diffs.push(format!("place: expected {want:?}, got {:?}", out.place));
        }
    }
    diffs
}

/// Run a case on the driver's host and fail with its differences, or the reason it was not run.
///
/// # Panics
/// Panics when the case's output differs from its expectations, or it was skipped.
pub fn assert_case(profile: &str, name: &str) -> Outcome {
    assert_case_on(profile, name, None)
}

/// [`assert_case`], with `engine` asked first for the case's plugins ([`run_on`]).
///
/// # Panics
/// Panics when the case's output differs from its expectations, or it was skipped.
pub fn assert_case_on(
    profile: &str,
    name: &str,
    engine: Option<Box<dyn dereth_plugin_api::engine::ScriptEngine>>,
) -> Outcome {
    let c = case(profile, name);
    let run = run_on(&c, engine);
    match run.verdict {
        Verdict::Pass => run.outcome.expect("a case run to its end"),
        Verdict::Fail(diffs) => panic!(
            "conformance case {profile}/{name} ({}):\n{}",
            c.says,
            diffs.join("\n")
        ),
        Verdict::Skip(why) => panic!("conformance case {profile}/{name}: skipped ({why})"),
    }
}
