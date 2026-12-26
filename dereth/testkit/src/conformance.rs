//! The plugin conformance cases, run on this client's driver ([`crate::plugins`]) through the
//! conformance runner (`dereth-plugin-conformance`).
//!
//! A case is a folder under `docs/plugins/conformance/<profile>/`: a test plugin (`plugin.toml`,
//! its Lua files or a compiled `plugin.wasm`) and an `expect.toml` saying what it proves, what it
//! needs of a host, the scenario it runs in, what happens to it, and what it must produce
//! (`docs/plugins/conformance.md`). The runner reads each case, plays it through a host's fixture
//! and checks what it produced; every host runs the same runner, so none reads a case its own way.
//!
//! [`DerethFixture`] is this client's fixture, in the runner's own process: it sets each case's
//! host and scenario up on a [`PluginRun`] and takes each step as the client takes it. What the
//! host did with its plugins (loaded, a fault, suspended, ...) comes from the host's own record of
//! it, never from its words in the chat. [`assert_case`] runs one case on it, and fails with what
//! differed; [`run`] and [`run_drawing_nothing`] answer how it went.
//!
//! [`case`] and [`cases`] give each case as this driver plays it: the runner's reading of it
//! ([`Case::read`]), with each step's [`Action`] and the case's parts as the plugin interface's
//! values. [`check`] compares an [`Outcome`] another driver of this client collected with what a
//! case expects, as the runner does.

use std::path::{Path, PathBuf};

use dereth_plugin_api::{ApiVersion, AutoDomain, DomainRule, Value};
use dereth_plugin_conformance as runner;
use dereth_plugin_host::{Note, Package, PluginHost};

pub use dereth_plugin_conformance::{
    Budget, CaseRun, Side, Verdict, DEFAULT_CHARACTER, PLACE_TOLERANCE,
};

use crate::plugins::{read_package, PluginRun, ScriptedObject, ScriptedPregame};

/// Where the conformance cases are, relative to the workspace root.
pub const CASES_DIR: &str = runner::CASES_DIR;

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

/// The conformance cases' folder.
#[must_use]
pub fn suite() -> PathBuf {
    workspace_root().join(CASES_DIR)
}

/// What this client's driver claims of the suite (`conformance-claims.toml`): the API version and
/// the profiles it passes.
pub const CLAIMS_FILE: &str = "dereth/testkit/conformance-claims.toml";

/// This driver's claims ([`CLAIMS_FILE`]).
///
/// # Panics
/// Panics when the file is not claims: it is committed with the driver.
#[must_use]
pub fn claims() -> runner::Claims {
    runner::Claims::parse(include_str!("../conformance-claims.toml"))
        .unwrap_or_else(|e| panic!("{CLAIMS_FILE}: {e}"))
}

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

/// The game the driver is a host for.
const GAME: &str = "dereth";

// -------------------------------------------------------------------------------------------------
// A case, as this driver plays it
// -------------------------------------------------------------------------------------------------

/// A case's header (`[case]`): what it is for and what it needs of a host.
#[derive(Debug, Clone, PartialEq)]
pub struct Header {
    /// Its profile, as its folder says.
    pub profile: String,
    /// The first API version whose behavior it pins.
    pub since: ApiVersion,
    /// The game it is for: `dereth`, `auberean` or `any`.
    pub game: String,
    /// What it needs of a host, sorted.
    pub needs: Vec<String>,
    /// The time budget its plugin runs under.
    pub budget: Budget,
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

/// One case, as this driver plays it: the runner's reading of it, with its parts as the plugin
/// interface's values and each step's action.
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
    /// A recorded session it replays: its name, the character (the first one where `None`), and
    /// the seconds run after entering the world.
    pub scenario: Option<(String, Option<String>, f64)>,
    /// The seconds it runs: those of its scenario, or with no world until its last step.
    pub seconds: f64,
    /// The host it runs on (`[host]`).
    pub host: Value,
    /// Its steps, in time order.
    pub steps: Vec<Step>,
    /// What it must produce (`[expect]`).
    pub expect: Value,
    /// The case as the runner read it, which it plays and checks.
    pub case: runner::Case,
}

impl Case {
    /// The case in `dir`, read by the runner.
    ///
    /// # Panics
    /// Panics when it does not read or is not sound: the cases are committed with the docs.
    #[must_use]
    pub fn read(dir: &Path) -> Self {
        Self::of(runner::read_case(dir).unwrap_or_else(|e| panic!("{e}")))
    }

    /// A case the runner read, as this driver plays it.
    ///
    /// # Panics
    /// Panics when it has no header or a step does not read: the runner reads neither as sound.
    #[must_use]
    pub fn of(case: runner::Case) -> Self {
        let path = case.dir.join("expect.toml");
        let h = case
            .header
            .clone()
            .unwrap_or_else(|| panic!("{}: no [case] header", path.display()));
        let since = ApiVersion {
            major: u16::try_from(h.since.major).unwrap_or(u16::MAX),
            minor: h
                .since
                .minor
                .and_then(|m| u16::try_from(m).ok())
                .unwrap_or(u16::MAX),
        };
        let steps = case
            .steps
            .iter()
            .map(|s| Step {
                after: s.after,
                side: s.side,
                kind: s.kind.clone(),
                action: step_action(&value_of(&s.args), &path),
            })
            .collect();
        let scenario = match &case.scenario {
            runner::Scenario::Replay {
                session,
                character,
                seconds,
            } => Some((session.clone(), character.clone(), *seconds)),
            _ => None,
        };
        Self {
            profile: case.profile.clone(),
            name: case.name.clone(),
            dir: case.dir.clone(),
            header: Header {
                profile: h.profile,
                since,
                game: h.game,
                needs: h.needs,
                budget: h.budget,
            },
            says: case.says.clone(),
            scenario,
            seconds: case.seconds(),
            host: value_of(&case.host),
            steps,
            expect: value_of(&case.expect),
            case,
        }
    }

    /// Its id: `profile/name`.
    #[must_use]
    pub fn id(&self) -> String {
        self.case.id()
    }

    /// The other plugins its host loads after its own (`[host] also`): folders in its own.
    #[must_use]
    pub fn also(&self) -> Vec<PathBuf> {
        self.case.also()
    }
}

/// A part of a case (its world, a step, its host), as the plugin interface's values.
fn value_of(map: &serde_json::Map<String, serde_json::Value>) -> Value {
    runner::json::map_to_wire(map)
}

/// The profiles: the folders under [`CASES_DIR`], in name order.
///
/// # Panics
/// Panics when the cases' folder cannot be read.
#[must_use]
pub fn profiles() -> Vec<String> {
    runner::profiles(&suite()).unwrap_or_else(|e| panic!("{e}"))
}

/// Every case of a profile, in name order.
///
/// # Panics
/// Panics when the profile's folder cannot be read, or a case of it is not sound.
#[must_use]
pub fn cases(profile: &str) -> Vec<Case> {
    runner::cases(&suite(), profile)
        .unwrap_or_else(|e| panic!("{e}"))
        .into_iter()
        .map(Case::of)
        .collect()
}

/// One case of a profile, by folder name.
///
/// # Panics
/// Panics when the profile has no such case, or it is not sound.
#[must_use]
pub fn case(profile: &str, name: &str) -> Case {
    Case::read(&suite().join(profile).join(name))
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
        armor_levels: None,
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
        blocks: o.get("blocks").as_bool() == Some(true),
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
// This client as the runner's fixture
// -------------------------------------------------------------------------------------------------

/// What one of this client's drivers collected of a case: its plugin's status and console, the
/// lines printed, and what the host and the client did. [`check`] compares it with the case.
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

impl Outcome {
    /// As the runner holds what a case produced: each line printed with who printed it (a
    /// plugin, here without its id, or the host), and each event by its kind.
    #[must_use]
    pub fn for_runner(&self) -> runner::Outcome {
        let printed = self
            .printed
            .iter()
            .map(|t| runner::Printed {
                by: runner::Author::Plugin(String::new()),
                text: t.clone(),
            })
            .chain(self.told.iter().map(|t| runner::Printed {
                by: runner::Author::Host,
                text: t.clone(),
            }))
            .collect();
        let events = self
            .events
            .iter()
            .filter_map(|line| {
                let mut words = line.splitn(3, ' ');
                let kind = runner::EventKind::parse(words.next()?)?;
                let plugin = words.next()?.to_owned();
                Some(runner::Event {
                    kind,
                    plugin,
                    detail: words.next().map(str::to_owned),
                })
            })
            .collect();
        runner::Outcome {
            status: self.status.clone(),
            console: self.console.clone(),
            printed,
            events,
            hidden: self.hidden.clone(),
            sent: self.sent.clone(),
            moves: self.moves.clone(),
            bar: self.bar.clone(),
            copied: self.copied.clone(),
            keys: self.keys.clone(),
            played: self.played.clone(),
            overlays: self.overlays.clone(),
            ui: self.ui.clone(),
            layout: self.layout.clone(),
            immediate: self.immediate.clone(),
            place: self.place,
        }
    }
}

/// Compare what a driver of this client collected with what a case expects, as the runner does
/// ([`runner::check`]): each difference, described. Empty where it holds.
#[must_use]
pub fn check(case: &Case, out: &Outcome) -> Vec<String> {
    runner::check(&case.case, &out.for_runner())
}

/// What the driver's fixture can do, as a case's header names its needs: every scenario but a live
/// world, every step, each key of `[host]` it sets its host up by, a case's HTTPS answers and the
/// client's keys, and the client's movement and the plugins' drawing as it keeps them.
fn fixture_needs(draws: bool) -> Vec<String> {
    let mut out: Vec<String> = [
        "world.scripted*",
        "world.pregame",
        "world.replay",
        "input.*",
        "server.*",
        "host.net",
        "host.bindings",
        "outcome.*",
    ]
    .iter()
    .map(|n| (*n).to_owned())
    .collect();
    out.extend(
        HOST_KEYS
            .iter()
            .filter(|k| draws || **k != "retail_ui")
            .map(|k| format!("host.{k}")),
    );
    out
}

/// A case begun: its host's configuration and its plugins, until its scenario builds the run.
struct Begun {
    /// The case, `profile/name`, to name in a complaint.
    path: PathBuf,
    budget: Budget,
    host: Value,
    net: Vec<(String, Vec<u8>)>,
    bindings: Option<Value>,
    /// The packages loaded before the world, in order.
    packages: Vec<Package>,
}

/// This client as the conformance runner's fixture, in the runner's own process: each case on a
/// [`PluginRun`] of its own, built once the case's plugins are loaded and its scenario is known.
pub struct DerethFixture {
    /// The engine asked first for a case's plugin: a plugin in its own process standing in for
    /// the case's own, the rest of the driver as it is.
    engine: Option<Box<dyn dereth_plugin_api::engine::ScriptEngine>>,
    /// Whether the host draws the game: without, it offers none of the capabilities that need it.
    draws: bool,
    begun: Option<Begun>,
    run: Option<PluginRun>,
    /// The case's own plugin: the first loaded since it began.
    plugin: Option<String>,
}

impl std::fmt::Debug for DerethFixture {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DerethFixture")
            .field("draws", &self.draws)
            .field("plugin", &self.plugin)
            .finish_non_exhaustive()
    }
}

impl Default for DerethFixture {
    fn default() -> Self {
        Self {
            engine: None,
            draws: true,
            begun: None,
            run: None,
            plugin: None,
        }
    }
}

impl DerethFixture {
    /// The client's host, drawing the game.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// With `engine` asked first for the next case's plugins.
    #[must_use]
    pub fn with_engine(engine: Box<dyn dereth_plugin_api::engine::ScriptEngine>) -> Self {
        Self {
            engine: Some(engine),
            ..Self::default()
        }
    }

    /// A host that draws nothing: the driver's host without the capabilities that need the game
    /// drawn ([`dereth_plugin_api::HostCapability::needs_drawing`]), as a headless or a terminal
    /// client offers it, and no world light drawn.
    #[must_use]
    pub fn drawing_nothing() -> Self {
        Self {
            draws: false,
            ..Self::default()
        }
    }

    fn begun(&self) -> Result<&Begun, runner::FixtureError> {
        self.begun
            .as_ref()
            .ok_or_else(|| runner::FixtureError::Failed("no case begun".to_owned()))
    }

    /// The case's run, built with no world where its scenario has not built it.
    fn run(&mut self) -> Result<&mut PluginRun, runner::FixtureError> {
        if self.run.is_none() {
            self.start(&Value::Nil)?;
        }
        self.run
            .as_mut()
            .ok_or_else(|| runner::FixtureError::Failed("no run".to_owned()))
    }

    /// Build the case's run, its scripted world's server set up as `world` says, and load its
    /// plugins, the case's own first, so that it hears the login.
    fn start(&mut self, world: &Value) -> Result<(), runner::FixtureError> {
        let engine = self.engine.take();
        let begun = self.begun()?;
        let mut run = start(begun, world, engine, self.draws);
        for p in &begun.packages {
            run.load(p.clone());
        }
        self.run = Some(run);
        Ok(())
    }

    fn path(&self) -> PathBuf {
        self.begun
            .as_ref()
            .map(|b| b.path.clone())
            .unwrap_or_default()
    }
}

/// The capabilities the driver's host offers, by name.
fn offered(draws: bool) -> Vec<String> {
    crate::plugins::conformance_config()
        .capabilities
        .iter()
        .filter(|c| draws || !c.needs_drawing())
        .map(|c| c.name().to_owned())
        .collect()
}

impl runner::Fixture for DerethFixture {
    fn describe(&mut self) -> Result<runner::Description, runner::FixtureError> {
        let api = crate::plugins::conformance_config().api;
        Ok(runner::Description {
            host: "dereth-testkit".to_owned(),
            version: env!("CARGO_PKG_VERSION").to_owned(),
            api: runner::Version {
                major: u32::from(api.major),
                minor: Some(u32::from(api.minor)),
            },
            game: GAME.to_owned(),
            profiles: claims().profiles,
            capabilities: offered(self.draws),
            extensions: std::collections::BTreeMap::new(),
            needs: fixture_needs(self.draws),
            clock: runner::Clock::Virtual,
        })
    }

    fn begin(&mut self, b: &runner::Begin<'_>) -> Result<(), runner::FixtureError> {
        self.end();
        let needs = fixture_needs(self.draws);
        if let Some(key) = b
            .host
            .keys()
            .map(|k| format!("host.{k}"))
            .find(|k| !needs.contains(k))
        {
            return Err(runner::FixtureError::Unsupported(key));
        }
        self.begun = Some(Begun {
            path: PathBuf::from(b.case),
            budget: b.budget,
            host: value_of(b.host),
            net: b.net.to_vec(),
            bindings: b.bindings.map(value_of),
            packages: Vec::new(),
        });
        Ok(())
    }

    fn load(&mut self, package: &Path) -> Result<String, runner::FixtureError> {
        let package: Package = read_package(package);
        let id = package
            .manifest()
            .map(|m| m.id.to_string())
            .unwrap_or_default();
        if self.plugin.is_none() {
            self.plugin = Some(id.clone());
        }
        match self.run.as_mut() {
            // A plugin the player installs in the world: loaded as it would be before it.
            Some(run) => run.load(package),
            None => self
                .begun
                .as_mut()
                .ok_or_else(|| runner::FixtureError::Failed("no case begun".to_owned()))?
                .packages
                .push(package),
        }
        Ok(id)
    }

    fn scripted_world(
        &mut self,
        world: &serde_json::Map<String, serde_json::Value>,
    ) -> Result<(), runner::FixtureError> {
        let w = value_of(world);
        self.start(&w)?;
        let path = self.path();
        enter_scripted_world(self.run()?, &w, &path);
        Ok(())
    }

    fn pregame(
        &mut self,
        pregame: &serde_json::Map<String, serde_json::Value>,
        world: &serde_json::Map<String, serde_json::Value>,
    ) -> Result<(), runner::FixtureError> {
        let (pregame, world) = (value_of(pregame), value_of(world));
        self.start(&world)?;
        let path = self.path();
        let names = |v: &Value| -> Vec<String> {
            v.as_list()
                .unwrap_or_default()
                .iter()
                .filter_map(|n| n.as_str().map(str::to_owned))
                .collect()
        };
        self.run()?.scripted_pregame(ScriptedPregame {
            characters: names(pregame.get("characters"))
                .into_iter()
                .zip(0x5000_0001_u32..)
                .map(|(n, id)| (id, n))
                .collect(),
            still_in_world: names(pregame.get("still_in_world")),
            objects: world_objects(&world, &path),
        });
        Ok(())
    }

    fn replay(
        &mut self,
        session: &str,
        character: Option<&str>,
    ) -> Result<(), runner::FixtureError> {
        self.start(&Value::Nil)?;
        self.run()?.login(session, character);
        Ok(())
    }

    fn advance(&mut self, to: f64) -> Result<(), runner::FixtureError> {
        advance_to(self.run()?, to);
        Ok(())
    }

    fn input(&mut self, step: &runner::Step) -> Result<(), runner::FixtureError> {
        let action = step_action(&value_of(&step.args), &self.path());
        let plugin = self.plugin.clone().unwrap_or_default();
        take(self.run()?, &plugin, &action);
        Ok(())
    }

    fn server(&mut self, step: &runner::Step) -> Result<(), runner::FixtureError> {
        self.input(step)
    }

    fn collect(&mut self, plugin: &str) -> Result<runner::Outcome, runner::FixtureError> {
        Ok(collect(self.run()?, plugin))
    }

    fn end(&mut self) {
        self.run = None;
        self.begun = None;
        self.plugin = None;
    }
}

/// What the case produced: its plugin's status and console, the host's own record of the chat and
/// of what it did with the plugins, and what the client did.
fn collect(run: &mut PluginRun, plugin: &str) -> runner::Outcome {
    let notes = run.notes().to_vec();
    let (printed, events) = host_record(&notes);
    let host: &mut PluginHost = run.host();
    let status = host
        .plugins()
        .into_iter()
        .find(|p| p.id == plugin)
        .map_or_else(|| "absent".to_owned(), |p| p.status);
    let console = host.console(plugin).unwrap_or_default();
    runner::Outcome {
        status,
        console,
        printed,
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

/// From the host's notes, in order: the lines printed to the chat, each with who printed it, and
/// what the host did with the plugins.
#[must_use]
pub fn host_record(notes: &[Note]) -> (Vec<runner::Printed>, Vec<runner::Event>) {
    let printed = notes
        .iter()
        .filter_map(Note::printed)
        .map(|(by, text)| runner::Printed {
            by: by.map_or(runner::Author::Host, |p| {
                runner::Author::Plugin(p.to_owned())
            }),
            text: text.to_owned(),
        })
        .collect();
    let events = notes
        .iter()
        .filter_map(Note::event)
        .filter_map(|(kind, plugin, detail)| {
            Some(runner::Event {
                kind: runner::EventKind::parse(kind)?,
                plugin: plugin.to_owned(),
                detail,
            })
        })
        .collect();
    (printed, events)
}

// -------------------------------------------------------------------------------------------------
// Running a case
// -------------------------------------------------------------------------------------------------

/// Run a case on `fixture` as the runner selects it: skipped where its host is not the one it asks
/// for (another game's, a newer API's, one not offering what its plugin requires) or the fixture
/// cannot set it up, and otherwise run and checked.
fn run_with(case: &Case, mut fixture: DerethFixture) -> CaseRun {
    use runner::Fixture as _;
    let host = fixture.describe().expect("the driver describes itself");
    match runner::select(&case.case, &host) {
        Some(verdict) => CaseRun {
            case: case.id(),
            verdict,
            outcome: None,
        },
        None => runner::run_case(&mut fixture, &case.case),
    }
}

/// Run a case on the driver's host and check what it produced.
#[must_use]
pub fn run(case: &Case) -> CaseRun {
    run_with(case, DerethFixture::new())
}

/// Run a case with `engine`, when given, asked first for its plugins.
#[must_use]
pub fn run_on(
    case: &Case,
    engine: Option<Box<dyn dereth_plugin_api::engine::ScriptEngine>>,
) -> CaseRun {
    run_with(
        case,
        engine.map_or_else(DerethFixture::new, DerethFixture::with_engine),
    )
}

/// Run a case on a host that draws nothing: the driver's host without the capabilities that need
/// the game drawn ([`dereth_plugin_api::HostCapability::needs_drawing`]), as a headless or a
/// terminal client offers it, and no world light drawn.
#[must_use]
pub fn run_drawing_nothing(case: &Case) -> CaseRun {
    run_with(case, DerethFixture::drawing_nothing())
}

/// Run a case on the driver's host and fail with its differences, or the reason it was not run.
///
/// # Panics
/// Panics when the case's output differs from its expectations, or it was not run.
pub fn assert_case(profile: &str, name: &str) -> runner::Outcome {
    assert_case_on(profile, name, None)
}

/// [`assert_case`], with `engine` asked first for the case's plugins ([`run_on`]).
///
/// # Panics
/// Panics when the case's output differs from its expectations, or it was not run.
pub fn assert_case_on(
    profile: &str,
    name: &str,
    engine: Option<Box<dyn dereth_plugin_api::engine::ScriptEngine>>,
) -> runner::Outcome {
    let c = case(profile, name);
    let run = run_on(&c, engine);
    match run.verdict {
        Verdict::Pass => run.outcome.expect("a case run to its end"),
        Verdict::Fail(diffs) => panic!(
            "conformance case {profile}/{name} ({}):\n{}",
            c.says,
            diffs.join("\n")
        ),
        other => panic!("conformance case {profile}/{name}: not run ({other:?})"),
    }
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

/// The run a case plays on: its host configured as its `[host]` says, the scripted world's server
/// set up as `world` (its flags and tables) says, and the client's keys as its `[bindings]` say.
#[allow(clippy::too_many_lines)] // one block a key of the host or the world
fn start(
    case: &Begun,
    world: &Value,
    engine: Option<Box<dyn dereth_plugin_api::engine::ScriptEngine>>,
    draws: bool,
) -> PluginRun {
    let path = case.path.as_path();
    let host = &case.host;
    let budget = case.budget == Budget::Host;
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

/// Run the host's frames until `to` seconds after entering the world (after loading, with no
/// world); nothing where it is there already.
fn advance_to(run: &mut PluginRun, to: f64) {
    if to > run.since_entry() {
        run.advance_to(to);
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
