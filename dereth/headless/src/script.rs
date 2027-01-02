//! The command script: one command per line, the smallest text form that drives a headless client.
//!
//! The grammar is in the crate's `README.md` and this module is its only implementation. It is a
//! *script*, not a language: no expressions, no variables, no nesting. A line is a verb and its
//! arguments separated by runs of whitespace, `#` starts a comment that runs to the end of the
//! line, and a blank line is nothing. `say` is the one exception -- everything after the verb is
//! its text, verbatim, because a chat line may contain spaces and a `#`.
//!
//! Every error carries the one-based line number, because a script is read from a file and a
//! parser that cannot say *where* is a parser the writer of the file cannot use.

use std::fmt;

use dereth_client_sdk::actions::{names, ActionId};
use dereth_client_sdk::primitives::ObjectId;

/// What a character `enter` creates is trained in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    Any,
    /// War Magic.
    Mage,
    /// The bow.
    Archer,
}

/// An object a `request` names: by its id, as the player, or as the first thing in the player's
/// pack, or the nearest thing on the radar, whose name holds a word.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Target {
    Id(ObjectId),
    Me,
    Pack(String),
    Near(String),
}

impl Target {
    fn parse(word: &str) -> Option<Self> {
        if word == "me" {
            return Some(Self::Me);
        }
        if let Some(name) = word.strip_prefix("pack:").filter(|n| !n.is_empty()) {
            return Some(Self::Pack(name.to_owned()));
        }
        if let Some(name) = word.strip_prefix("near:").filter(|n| !n.is_empty()) {
            return Some(Self::Near(name.to_owned()));
        }
        parse_u32(word).map(|v| Self::Id(ObjectId(v)))
    }
}

/// What a panel's button asks.
#[derive(Debug, Clone, PartialEq)]
pub enum Request {
    /// `request select <target>`.
    Select(Target),
    /// `request swear <target>`: raises the question `answer yes` takes.
    Swear(Target),
    /// `request break <target>`: raises the question `answer yes` takes.
    Break(Target),
    /// `request train-skill <skill> <credits>`.
    TrainSkill { skill: u32, credits: u32 },
    /// `request book-add <target>`.
    BookAdd(Target),
    /// `request book-write <target> <page> <text>`.
    BookWrite {
        book: Target,
        page: u32,
        text: String,
    },
    /// `request book-delete <target> <page>`.
    BookDelete { book: Target, page: u32 },
    /// `request research <component class>...`: the selection is the target.
    Research(Vec<u32>),
    /// `request forget-spell <spell>`.
    ForgetSpell(u32),
    /// `request shortcut-add <target>`.
    ShortcutAdd(Target),
    /// `request shortcut-remove <target>`.
    ShortcutRemove(Target),
    /// `request abuse <name> <complaint>`.
    Abuse { name: String, complaint: String },
    /// `request map-teleport <x> <y>`: the privileged player's teleport.
    MapTeleport { x: u32, y: u32 },
    /// `request buy <item> [<count>]`: the open shop's single-item buy, one by default; the
    /// item is its id or its name in the shop (`Dagger`, `Short_Sword` with `_` for spaces).
    Buy { item: String, count: i32 },
    /// `request house-buy <crystal> <item>...` and `request house-rent ...`: the house's price or
    /// its maintenance, paid with those items; here `pack:<word>` is every item so named.
    HousePay {
        slumlord: Target,
        rent: bool,
        items: Vec<Target>,
    },
    /// `request spell-bar <bar> <place> <spell>`: a spell put on a spell bar; both count from 1.
    SpellBar { bar: usize, place: i32, spell: u32 },
    /// `request title <title>`: the title shown, one the character has.
    Title(u32),
    /// `request component <class> <count>`: how many of a spell component to keep in stock.
    Component { wcid: u32, level: i32 },
}

const REQUEST_FORMS: &str = "request takes select <target>, swear <target>, break <target>, \
                             train-skill <skill> <credits>, book-add <target>, \
                             book-write <target> <page> <text>, book-delete <target> <page>, \
                             research <class>..., forget-spell <spell>, shortcut-add <target>, \
                             shortcut-remove <target>, abuse <name> <complaint>, \
                             map-teleport <x> <y>, buy <item> [<count>], \
                             house-buy <target> <target>..., house-rent <target> <target>..., \
                             spell-bar <bar> <place> <spell>, title <title>, or \
                             component <class> <count>; a <target> is an id, me, pack:<word> or near:<word>";

fn parse_request(args: &[&str]) -> Option<Request> {
    let target = Target::parse;
    Some(match args {
        ["select", t] => Request::Select(target(t)?),
        ["swear", t] => Request::Swear(target(t)?),
        ["break", t] => Request::Break(target(t)?),
        ["train-skill", skill, credits] => Request::TrainSkill {
            skill: parse_u32(skill)?,
            credits: parse_u32(credits)?,
        },
        ["book-add", t] => Request::BookAdd(target(t)?),
        ["book-write", t, page, text @ ..] if !text.is_empty() => Request::BookWrite {
            book: target(t)?,
            page: parse_u32(page)?,
            text: text.join(" "),
        },
        ["book-delete", t, page] => Request::BookDelete {
            book: target(t)?,
            page: parse_u32(page)?,
        },
        ["research", classes @ ..] if !classes.is_empty() => Request::Research(
            classes
                .iter()
                .map(|c| parse_u32(c))
                .collect::<Option<Vec<_>>>()?,
        ),
        ["forget-spell", spell] => Request::ForgetSpell(parse_u32(spell)?),
        ["shortcut-add", t] => Request::ShortcutAdd(target(t)?),
        ["shortcut-remove", t] => Request::ShortcutRemove(target(t)?),
        ["abuse", name, complaint @ ..] if !complaint.is_empty() => Request::Abuse {
            name: (*name).to_owned(),
            complaint: complaint.join(" "),
        },
        ["map-teleport", x, y] => Request::MapTeleport {
            x: parse_u32(x)?,
            y: parse_u32(y)?,
        },
        ["buy", item] => Request::Buy {
            item: (*item).to_owned(),
            count: 1,
        },
        ["buy", item, count] => Request::Buy {
            item: (*item).to_owned(),
            count: i32::try_from(parse_u32(count)?).ok()?,
        },
        [what @ ("house-buy" | "house-rent"), t, items @ ..] if !items.is_empty() => {
            Request::HousePay {
                slumlord: target(t)?,
                rent: *what == "house-rent",
                items: items.iter().map(|i| target(i)).collect::<Option<_>>()?,
            }
        }
        ["spell-bar", bar, place, spell] => Request::SpellBar {
            bar: parse_u32(bar).filter(|b| (1..=8).contains(b))? as usize,
            place: i32::try_from(parse_u32(place)?).ok().filter(|p| *p > 0)?,
            spell: parse_u32(spell)?,
        },
        ["title", title] => Request::Title(parse_u32(title)?),
        ["component", wcid, level] => Request::Component {
            wcid: parse_u32(wcid)?,
            level: i32::try_from(parse_u32(level)?).ok()?,
        },
        _ => return None,
    })
}

/// One line of a script.
#[derive(Debug, Clone, PartialEq)]
pub enum Command {
    /// `login <session> [<character>]` -- replay a recorded session's login. Without a character
    /// the replay stops at the character-select screen; with one it selects that character and
    /// keeps replaying.
    Login {
        session: String,
        character: Option<String>,
    },
    /// `tick <n>` -- run `n` whole frames.
    Tick(u64),
    /// `walk <direction> <secs>` -- hold a movement action for `secs` (as [`Command::Hold`]). The
    /// movement shorthand for [`Command::Hold`].
    Walk { direction: Direction, secs: f64 },
    /// `hold <action> <secs>` -- begin an action, run `secs`, end it: simulated time offline,
    /// the wall clock's over a server connection.
    Hold { action: ActionId, secs: f64 },
    /// `press <action>` -- begin an action, run a frame, end it, run a frame: a key tapped.
    Press(ActionId),
    /// `begin <action>` -- the action's begin alone, and one frame.
    Begin(ActionId),
    /// `end <action>` -- the action's end alone, and one frame.
    End(ActionId),
    /// `use <object-id>` -- `UiRequest::Use`, the toolbar's Use button with a selection.
    Use(ObjectId),
    /// `say <text>` -- `UiRequest::ChatLine` on window 0.
    Say(String),
    /// `request ...` -- what a panel's button asks, with no panel to press.
    Request(Request),
    /// `delete <character>` -- the character screen's Delete, once the list is up.
    Delete(String),
    /// `formula <spell>` -- the components of a spell's formula, for this account, as `request
    /// research` takes them.
    Formula(u32),
    /// `dump events` / `dump steps` -- the last frame's event log, or only its fourteen steps.
    Dump(Dump),
    /// `snapshot` -- `GameSnapshot::from_view` over the HUD's view, as text.
    Snapshot,
    /// `era` reports the systems in effect, including the world's overrides.
    Era,
    /// `near [<n> [offsets]]` -- the `n` objects nearest the player (20 when not given), nearest first:
    /// each one's id, distance, kind and name.
    /// With `offsets`, each line ends in where the object stands from the player: right, ahead and up.
    Near { count: usize, offsets: bool },
    /// `shop` -- the open shop's stock: each item's id, name, price and amount.
    Shop,
    /// `world <landblock>` -- load a world offline, with a body, at the middle of the landblock
    /// (a 16-bit id, `0x` hex or decimal). Needs `--world`.
    World(u16),
    /// `position` -- where the body stands: its cell and its block-local origin, or `none`.
    Position,
    /// `settle <cap>` -- frames until the body is out of portal space, shown, and has stopped
    /// moving, or `cap` seconds have gone (a guard against a body that never settles).
    Settle(f64),
    /// `track <secs> [<period>]` -- `run`, writing every `period` seconds (0.1 by default) the
    /// wall-clock time, where the body stands and where each player of another world stands.
    Track { secs: f64, period: f64 },
    /// `quit` -- stop reading the script and shut the client down.
    Quit,
    /// `plugin ...` -- load, unload, reload, list, or show a plugin's console.
    Plugin(PluginCommand),
    /// `ui ...` -- a plugin window's tree, or a player's input on it.
    Ui(UiCommand),
    /// `immediate ...` -- the plugins' windows of their own drawing as kept, or the player's input
    /// on them.
    Immediate(ImmediateCommand),
    /// `chat` -- the lines queued for the chat windows since the last `chat`.
    Chat,
    /// `replay [<secs>]` -- carry on feeding the recording `login` stopped in, at its recorded
    /// pace, for `secs` of recorded time or to its end.
    Replay(Option<f64>),
    /// `run <secs>` -- frames at the wall clock's pace for `secs`, for a connection to a server.
    Run(f64),
    /// `run forever` -- frames at the wall clock's pace until the client is stopped (Ctrl+C) or
    /// its connection is lost.
    RunForever,
    /// `enter <name>` -- over a server connection, enter the world as the character, creating it
    /// first when the account has none of that name.
    Enter(String, Role),
    /// `logoff` -- over a server connection, log the character off, back to the character list.
    Logoff,
    /// `answer yes` / `answer no` -- the player's answer to the oldest question the game has on
    /// screen.
    Answer(bool),
}

/// What `plugin` does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PluginCommand {
    /// `plugin load <folder>`: load the package in a folder.
    Load(String),
    /// `plugin unload <id>`.
    Unload(String),
    /// `plugin reload <id>`.
    Reload(String),
    /// `plugin list`.
    List,
    /// `plugin console <id>`: the plugin's console lines.
    Console(String),
    /// `plugin wait <id> [<secs>]`: wait for the plugin to connect of its own accord
    /// (`--plugin-listen`), and load it; at most `secs` whole seconds (30 by default).
    Wait(String, u64),
}

/// `immediate ...`: the plugins' windows of their own drawing, kept on an 800 by 600 screen.
#[derive(Debug, Clone, PartialEq)]
pub enum ImmediateCommand {
    /// `immediate dump`: what is kept of them, as the conformance suite writes it.
    Dump,
    /// `immediate pointer <x> <y>`: the pointer moves there.
    Pointer(f32, f32),
    /// `immediate press <x> <y> [left|right|middle]`: a click there.
    Press(f32, f32, String),
    /// `immediate key <name> [ctrl] [shift] [alt]`: a key pressed and let go, with those held.
    Key(String, bool, bool, bool),
    /// `immediate type <text>`: the player types text.
    Type(String),
    /// `immediate paste <text>`: the paste keystroke, that text on the clipboard.
    Paste(String),
    /// `immediate copied`: what the plugins copied to the clipboard since the last time.
    Copied,
}

/// What `ui` does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UiCommand {
    /// `ui dump`: every plugin window's tree.
    Dump,
    /// `ui layout`: every open plugin window laid out (each character a cell): each node's place
    /// and size.
    Layout,
    /// `ui click <plugin> <window> <node>`.
    Click {
        plugin: String,
        window: String,
        node: String,
    },
    /// `ui set <plugin> <window> <node> <json>`: a toggle or other input changed by the player.
    Set {
        plugin: String,
        window: String,
        node: String,
        value: String,
    },
    /// `ui close <plugin> <window>`.
    Close { plugin: String, window: String },
    /// `ui resize <plugin> <window> <width> <height>`: the player gives a resizable window a size,
    /// in cells and lines.
    Resize {
        plugin: String,
        window: String,
        width: i64,
        height: i64,
    },
    /// `ui hotkey <plugin> <node>`: the player presses a plugin's hotkey.
    Hotkey { plugin: String, node: String },
    /// `ui bar <plugin>`: the player clicks the plugin's button on the plugin bar, which opens its
    /// main window, or closes it when open.
    Bar { plugin: String },
}

/// What `dump` prints.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dump {
    /// Every event of the frame just run, in push order, one per line.
    Events,
    /// Only the `Step` events -- the fourteen frame steps.
    Steps,
}

/// A direction `walk` can hold, and the client action each one is.
///
/// The client has no "walk to heading theta": turning is a rate applied while a key is held, not a
/// target to steer to, so a heading in degrees would have to be a controller this crate invented.
/// These six are `dereth_client_sdk::actions::movement::action`'s own movement ids, named as the script names them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    /// `MOVE_FORWARD`.
    Forward,
    /// `MOVE_BACKWARD`.
    Back,
    /// `TURN_LEFT`.
    Left,
    /// `TURN_RIGHT`.
    Right,
    /// `STRAFE_LEFT`.
    StrafeLeft,
    /// `STRAFE_RIGHT`.
    StrafeRight,
}

impl Direction {
    /// The names the script accepts, in the order the README lists them.
    pub const NAMES: [&'static str; 6] = [
        "forward",
        "back",
        "left",
        "right",
        "strafe-left",
        "strafe-right",
    ];

    fn parse(s: &str) -> Option<Self> {
        Some(match s {
            "forward" => Self::Forward,
            "back" => Self::Back,
            "left" => Self::Left,
            "right" => Self::Right,
            "strafe-left" => Self::StrafeLeft,
            "strafe-right" => Self::StrafeRight,
            _ => return None,
        })
    }

    /// The action id this direction holds down.
    #[must_use]
    pub const fn action(self) -> dereth_client_sdk::actions::ActionId {
        use dereth_client_sdk::actions::movement::action as a;
        match self {
            Self::Forward => a::MOVE_FORWARD,
            Self::Back => a::MOVE_BACKWARD,
            Self::Left => a::TURN_LEFT,
            Self::Right => a::TURN_RIGHT,
            Self::StrafeLeft => a::STRAFE_LEFT,
            Self::StrafeRight => a::STRAFE_RIGHT,
        }
    }

    /// The word the script spells this direction with.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Forward => "forward",
            Self::Back => "back",
            Self::Left => "left",
            Self::Right => "right",
            Self::StrafeLeft => "strafe-left",
            Self::StrafeRight => "strafe-right",
        }
    }
}

/// An action as a script names it: the retail action name the shipped enum table gives it
/// (`MovementForward`, `MovementJump`, `CameraRotateLeft`, ...), or its id in decimal or `0x`-hex.
fn parse_action(tok: &str) -> Option<ActionId> {
    if tok.starts_with("0x") || tok.starts_with("0X") {
        return parse_u32(tok).map(ActionId);
    }
    names::action_for_enum_name(tok)
}

/// The name a script line prints an action with: the table's, or the decimal id.
#[must_use]
pub fn action_name(a: ActionId) -> String {
    names::enum_name_for_action(a)
}

/// A line that is not a command, with the line number that is not one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScriptError {
    /// One-based, as an editor counts.
    pub line: usize,
    /// What was wrong with it.
    pub what: String,
}

impl fmt::Display for ScriptError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "line {}: {}", self.line, self.what)
    }
}

impl std::error::Error for ScriptError {}

fn err(line: usize, what: impl Into<String>) -> ScriptError {
    ScriptError {
        line,
        what: what.into(),
    }
}

/// Strip a trailing `#` comment. Not applied to `say`, whose text may contain one.
fn uncomment(line: &str) -> &str {
    match line.find('#') {
        Some(at) => &line[..at],
        None => line,
    }
}

/// An unsigned integer, decimal or `0x`-prefixed hex -- the two spellings an object id is written
/// in anywhere else in this tree.
pub(crate) fn parse_u32(tok: &str) -> Option<u32> {
    tok.strip_prefix("0x")
        .or_else(|| tok.strip_prefix("0X"))
        .map_or_else(
            || tok.parse::<u32>().ok(),
            |hex| u32::from_str_radix(hex, 16).ok(),
        )
}

/// Parse a whole script.
///
/// # Errors
/// [`ScriptError`] on the first line that is neither blank, a comment, nor a command this module
/// knows with the right number of arguments.
pub fn parse(text: &str) -> Result<Vec<Command>, ScriptError> {
    let mut out = Vec::new();
    for (i, raw) in text.lines().enumerate() {
        let n = i + 1;
        // `say` keeps everything after its verb, so the comment strip has to happen after the verb
        // is known rather than before it.
        let head = raw.trim_start();
        let verb_end = head.find(char::is_whitespace).unwrap_or(head.len());
        let (verb, rest) = head.split_at(verb_end);
        if verb.is_empty() || verb.starts_with('#') {
            continue;
        }
        let cmd = if verb == "say" {
            let text = rest
                .strip_prefix(' ')
                .unwrap_or(rest)
                .trim_end_matches(['\r', '\n']);
            if text.is_empty() {
                return Err(err(n, "say needs text"));
            }
            Command::Say(text.to_owned())
        } else {
            let args: Vec<&str> = uncomment(rest).split_whitespace().collect();
            parse_args(n, verb, &args)?
        };
        out.push(cmd);
    }
    Ok(out)
}

fn parse_args(n: usize, verb: &str, args: &[&str]) -> Result<Command, ScriptError> {
    match (verb, args) {
        ("login", [session]) => Ok(Command::Login {
            session: (*session).to_owned(),
            character: None,
        }),
        ("login", [session, character]) => Ok(Command::Login {
            session: (*session).to_owned(),
            character: Some((*character).to_owned()),
        }),
        ("login", _) => Err(err(n, "login takes <session> and an optional <character>")),
        ("tick", [count]) => count
            .parse::<u64>()
            .map(Command::Tick)
            .map_err(|_| err(n, format!("tick needs a frame count, not {count:?}"))),
        ("tick", _) => Err(err(n, "tick takes <n>")),
        ("walk", [dir, secs]) => {
            let direction = Direction::parse(dir).ok_or_else(|| {
                err(
                    n,
                    format!("{dir:?} is not one of {}", Direction::NAMES.join(", ")),
                )
            })?;
            let secs = secs
                .parse::<f64>()
                .ok()
                .filter(|s| s.is_finite() && *s >= 0.0)
                .ok_or_else(|| err(n, format!("walk needs seconds, not {secs:?}")))?;
            Ok(Command::Walk { direction, secs })
        }
        ("walk", _) => Err(err(n, "walk takes <direction> <secs>")),
        ("hold", [action, secs]) => {
            let action = parse_action(action)
                .ok_or_else(|| err(n, format!("{action:?} is not an action name or id")))?;
            let secs = secs
                .parse::<f64>()
                .ok()
                .filter(|s| s.is_finite() && *s >= 0.0)
                .ok_or_else(|| err(n, format!("hold needs seconds, not {secs:?}")))?;
            Ok(Command::Hold { action, secs })
        }
        ("hold", _) => Err(err(n, "hold takes <action> <secs>")),
        (verb @ ("press" | "begin" | "end"), [action]) => {
            let action = parse_action(action)
                .ok_or_else(|| err(n, format!("{action:?} is not an action name or id")))?;
            Ok(match verb {
                "press" => Command::Press(action),
                "begin" => Command::Begin(action),
                _ => Command::End(action),
            })
        }
        ("press" | "begin" | "end", _) => Err(err(n, format!("{verb} takes <action>"))),
        ("use", [id]) => parse_u32(id)
            .map(|v| Command::Use(ObjectId(v)))
            .ok_or_else(|| err(n, format!("use needs an object id, not {id:?}"))),
        ("use", _) => Err(err(n, "use takes <object-id>")),
        ("dump", ["events"]) => Ok(Command::Dump(Dump::Events)),
        ("dump", ["steps"]) => Ok(Command::Dump(Dump::Steps)),
        ("dump", _) => Err(err(n, "dump takes events or steps")),
        ("world", [block]) => parse_u32(block)
            .and_then(|v| u16::try_from(v).ok())
            .map(Command::World)
            .ok_or_else(|| err(n, format!("world needs a landblock id, not {block:?}"))),
        ("world", _) => Err(err(n, "world takes <landblock>")),
        ("position", []) => Ok(Command::Position),
        ("settle", [cap]) => cap
            .parse::<f64>()
            .ok()
            .filter(|s| s.is_finite() && *s > 0.0)
            .map(Command::Settle)
            .ok_or_else(|| err(n, format!("settle needs a cap in seconds, not {cap:?}"))),
        ("settle", _) => Err(err(n, "settle takes <cap seconds>")),
        ("position", _) => Err(err(n, "position takes no arguments")),
        ("track", [secs, rest @ ..]) if rest.len() <= 1 => {
            let secs = secs.parse::<f64>().ok().filter(|s| s.is_finite() && *s >= 0.0);
            let period = rest
                .first()
                .map_or(Some(0.1), |p| p.parse::<f64>().ok())
                .filter(|p| p.is_finite() && *p > 0.0);
            match (secs, period) {
                (Some(secs), Some(period)) => Ok(Command::Track { secs, period }),
                _ => Err(err(n, "track takes <secs> [<period>]")),
            }
        }
        ("track", _) => Err(err(n, "track takes <secs> [<period>]")),
        ("snapshot", []) => Ok(Command::Snapshot),
        ("era", []) => Ok(Command::Era),
        ("era", _) => Err(err(n, "era takes no arguments")),
        ("shop", []) => Ok(Command::Shop),
        ("shop", _) => Err(err(n, "shop takes no arguments")),
        ("near", []) => Ok(Command::Near {
            count: 20,
            offsets: false,
        }),
        ("near", [count] | [count, "offsets"]) => count
            .parse()
            .map(|count| Command::Near {
                count,
                offsets: args.len() == 2,
            })
            .map_err(|_| err(n, format!("near takes a count, not {count:?}"))),
        ("near", _) => Err(err(n, "near takes at most a count and `offsets`")),
        ("snapshot", _) => Err(err(n, "snapshot takes no arguments")),
        ("quit", []) => Ok(Command::Quit),
        ("quit", _) => Err(err(n, "quit takes no arguments")),
        ("logoff", []) => Ok(Command::Logoff),
        ("logoff", _) => Err(err(n, "logoff takes no arguments")),
        ("replay", []) => Ok(Command::Replay(None)),
        ("replay", [secs]) => secs
            .parse::<f64>()
            .ok()
            .filter(|s| s.is_finite() && *s >= 0.0)
            .map(|s| Command::Replay(Some(s)))
            .ok_or_else(|| err(n, format!("replay needs seconds, not {secs:?}"))),
        ("replay", _) => Err(err(n, "replay takes an optional <secs>")),
        ("run", ["forever"]) => Ok(Command::RunForever),
        ("run", [secs]) => secs
            .parse::<f64>()
            .ok()
            .filter(|s| s.is_finite() && *s >= 0.0)
            .map(Command::Run)
            .ok_or_else(|| err(n, format!("run needs seconds, not {secs:?}"))),
        ("run", _) => Err(err(n, "run takes <secs> or forever")),
        ("enter", [name]) => Ok(Command::Enter((*name).to_owned(), Role::Any)),
        ("enter", [name, "mage"]) => Ok(Command::Enter((*name).to_owned(), Role::Mage)),
        ("enter", [name, "archer"]) => Ok(Command::Enter((*name).to_owned(), Role::Archer)),
        ("enter", _) => Err(err(n, "enter takes <character> [mage|archer]")),
        ("request", args) => parse_request(args)
            .map(Command::Request)
            .ok_or_else(|| err(n, REQUEST_FORMS)),
        ("delete", [name]) => Ok(Command::Delete((*name).to_owned())),
        ("delete", _) => Err(err(n, "delete takes <character>")),
        ("formula", [spell]) => parse_u32(spell)
            .map(Command::Formula)
            .ok_or_else(|| err(n, format!("formula needs a spell id, not {spell:?}"))),
        ("formula", _) => Err(err(n, "formula takes <spell>")),
        ("chat", []) => Ok(Command::Chat),
        ("chat", _) => Err(err(n, "chat takes no arguments")),
        ("answer", ["yes"]) => Ok(Command::Answer(true)),
        ("answer", ["no"]) => Ok(Command::Answer(false)),
        ("answer", _) => Err(err(n, "answer takes yes or no")),
        ("plugin", ["load", dir]) => Ok(Command::Plugin(PluginCommand::Load((*dir).to_owned()))),
        ("plugin", ["unload", id]) => Ok(Command::Plugin(PluginCommand::Unload((*id).to_owned()))),
        ("plugin", ["reload", id]) => Ok(Command::Plugin(PluginCommand::Reload((*id).to_owned()))),
        ("plugin", ["list"]) => Ok(Command::Plugin(PluginCommand::List)),
        ("plugin", ["console", id]) => Ok(Command::Plugin(PluginCommand::Console((*id).to_owned()))),
        ("plugin", ["wait", id, rest @ ..]) if rest.len() <= 1 => {
            let secs = match rest.first() {
                None => 30,
                Some(s) => s
                    .parse::<u64>()
                    .ok()
                    .filter(|s| *s > 0)
                    .ok_or_else(|| err(n, "plugin wait takes <id> [<secs>]"))?,
            };
            Ok(Command::Plugin(PluginCommand::Wait((*id).to_owned(), secs)))
        }
        ("plugin", _) => Err(err(n, "plugin takes load <folder>, unload <id>, reload <id>, list, console <id> or wait <id> [<secs>]")),
        ("immediate", ["dump"]) => Ok(Command::Immediate(ImmediateCommand::Dump)),
        ("immediate", ["copied"]) => Ok(Command::Immediate(ImmediateCommand::Copied)),
        ("immediate", ["pointer" | "press", x, y, rest @ ..]) if rest.len() <= 1 => {
            let num = |v: &str| {
                v.parse::<f32>()
                    .map_err(|_| err(n, format!("immediate: {v:?} is not a number")))
            };
            let (x, y) = (num(x)?, num(y)?);
            if args[0] == "pointer" {
                if !rest.is_empty() {
                    return Err(err(n, "immediate pointer takes <x> <y>"));
                }
                Ok(Command::Immediate(ImmediateCommand::Pointer(x, y)))
            } else {
                let button = rest.first().copied().unwrap_or("left");
                if !matches!(button, "left" | "right" | "middle") {
                    return Err(err(n, format!("immediate press: no button {button:?}")));
                }
                Ok(Command::Immediate(ImmediateCommand::Press(x, y, button.to_owned())))
            }
        }
        ("immediate", ["key", key, mods @ ..]) => {
            let held = |m: &str| mods.contains(&m);
            if let Some(m) = mods.iter().find(|m| !matches!(**m, "ctrl" | "shift" | "alt")) {
                return Err(err(n, format!("immediate key: {m:?} is not ctrl, shift or alt")));
            }
            Ok(Command::Immediate(ImmediateCommand::Key(
                (*key).to_owned(),
                held("ctrl"),
                held("shift"),
                held("alt"),
            )))
        }
        ("immediate", ["type", text @ ..]) if !text.is_empty() => {
            Ok(Command::Immediate(ImmediateCommand::Type(text.join(" "))))
        }
        ("immediate", ["paste", text @ ..]) if !text.is_empty() => {
            Ok(Command::Immediate(ImmediateCommand::Paste(text.join(" "))))
        }
        ("immediate", _) => Err(err(n, "immediate takes dump, copied, pointer <x> <y>, press <x> <y> [button], key <name> [ctrl] [shift] [alt], type <text> or paste <text>")),
        ("ui", ["dump"]) => Ok(Command::Ui(UiCommand::Dump)),
        ("ui", ["layout"]) => Ok(Command::Ui(UiCommand::Layout)),
        ("ui", ["click", plugin, window, node]) => Ok(Command::Ui(UiCommand::Click {
            plugin: (*plugin).to_owned(),
            window: (*window).to_owned(),
            node: (*node).to_owned(),
        })),
        ("ui", ["set", plugin, window, node, value @ ..]) if !value.is_empty() => Ok(Command::Ui(UiCommand::Set {
            plugin: (*plugin).to_owned(),
            window: (*window).to_owned(),
            node: (*node).to_owned(),
            value: value.join(" "),
        })),
        ("ui", ["close", plugin, window]) => Ok(Command::Ui(UiCommand::Close {
            plugin: (*plugin).to_owned(),
            window: (*window).to_owned(),
        })),
        ("ui", ["resize", plugin, window, width, height]) => {
            let cells = |v: &str| {
                v.parse::<i64>()
                    .map_err(|_| err(n, format!("ui resize: {v:?} is not a whole number")))
            };
            Ok(Command::Ui(UiCommand::Resize {
                plugin: (*plugin).to_owned(),
                window: (*window).to_owned(),
                width: cells(width)?,
                height: cells(height)?,
            }))
        }
        ("ui", ["hotkey", plugin, node]) => Ok(Command::Ui(UiCommand::Hotkey {
            plugin: (*plugin).to_owned(),
            node: (*node).to_owned(),
        })),
        ("ui", ["bar", plugin]) => Ok(Command::Ui(UiCommand::Bar {
            plugin: (*plugin).to_owned(),
        })),
        ("ui", _) => Err(err(n, "ui takes dump, layout, bar <plugin>, click <plugin> <window> <node>, set <plugin> <window> <node> <json>, close <plugin> <window>, resize <plugin> <window> <width> <height> or hotkey <plugin> <node>")),
        _ => Err(err(n, format!("unknown command {verb:?}"))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plugin_ui_and_chat_commands_parse() {
        assert_eq!(
            parse(
                "plugin load plugins/xp\nui set example.xp main auto true\nui click a b c\nui layout\nchat\n"
            )
            .expect("parses"),
            vec![
                Command::Plugin(PluginCommand::Load("plugins/xp".into())),
                Command::Ui(UiCommand::Set {
                    plugin: "example.xp".into(),
                    window: "main".into(),
                    node: "auto".into(),
                    value: "true".into()
                }),
                Command::Ui(UiCommand::Click {
                    plugin: "a".into(),
                    window: "b".into(),
                    node: "c".into()
                }),
                Command::Ui(UiCommand::Layout),
                Command::Chat,
            ]
        );
        assert_eq!(
            parse("answer yes\nanswer no\n").expect("parses"),
            vec![Command::Answer(true), Command::Answer(false)]
        );
        assert!(parse("answer maybe").is_err());
        assert!(parse("plugin").is_err());
        assert_eq!(
            parse("plugin wait test.sidecar\nplugin wait test.sidecar 5\n").expect("parses"),
            vec![
                Command::Plugin(PluginCommand::Wait("test.sidecar".into(), 30)),
                Command::Plugin(PluginCommand::Wait("test.sidecar".into(), 5)),
            ]
        );
        assert!(parse("plugin wait test.sidecar soon").is_err());
        assert!(parse("ui set a b c").is_err());
    }

    #[test]
    fn the_commands_on_plugins_own_windows_parse() {
        assert_eq!(
            parse(
                "immediate press 150 150\nimmediate press 1.5 2 right\nimmediate pointer 3 4\n\
                 immediate key escape\nimmediate key c ctrl shift\nimmediate type hello there\n\
                 immediate paste x\nimmediate dump\nimmediate copied\n"
            )
            .expect("parses"),
            vec![
                Command::Immediate(ImmediateCommand::Press(150.0, 150.0, "left".into())),
                Command::Immediate(ImmediateCommand::Press(1.5, 2.0, "right".into())),
                Command::Immediate(ImmediateCommand::Pointer(3.0, 4.0)),
                Command::Immediate(ImmediateCommand::Key("escape".into(), false, false, false)),
                Command::Immediate(ImmediateCommand::Key("c".into(), true, true, false)),
                Command::Immediate(ImmediateCommand::Type("hello there".into())),
                Command::Immediate(ImmediateCommand::Paste("x".into())),
                Command::Immediate(ImmediateCommand::Dump),
                Command::Immediate(ImmediateCommand::Copied),
            ]
        );
        for bad in [
            "immediate",
            "immediate press 1",
            "immediate press a b",
            "immediate press 1 2 thumb",
            "immediate pointer 1 2 left",
            "immediate key c meta",
            "immediate type",
        ] {
            assert!(parse(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn world_and_position_parse() {
        assert_eq!(
            parse("world 0xA9B4\nposition\n").expect("parses"),
            vec![Command::World(0xA9B4), Command::Position]
        );
        assert!(parse("world 0x1A9B4").is_err(), "a landblock id is 16 bits");
        assert!(parse("position 1").is_err());
        assert_eq!(
            parse(
                "settle 30
"
            )
            .expect("parses"),
            vec![Command::Settle(30.0)]
        );
        assert!(parse("settle").is_err(), "a cap is required");
        assert!(parse("settle 0").is_err());
    }

    #[test]
    fn track_takes_its_seconds_and_a_period_that_defaults_to_a_tenth() {
        assert_eq!(
            parse("track 5\ntrack 2.5 0.5\n").expect("parses"),
            vec![
                Command::Track {
                    secs: 5.0,
                    period: 0.1
                },
                Command::Track {
                    secs: 2.5,
                    period: 0.5
                }
            ]
        );
        assert!(parse("track").is_err());
        assert!(parse("track 1 0").is_err(), "a period of nothing");
        assert!(parse("track 1 0.1 2").is_err());
    }

    #[test]
    fn a_request_names_its_target_and_keeps_its_text_whole() {
        assert_eq!(
            parse("request select me\nrequest book-write pack:Book 2 two words\n").expect("parses"),
            vec![
                Command::Request(Request::Select(Target::Me)),
                Command::Request(Request::BookWrite {
                    book: Target::Pack("Book".into()),
                    page: 2,
                    text: "two words".into(),
                }),
            ]
        );
        assert_eq!(
            parse("request research 0x10 17\nrequest abuse Name a b\ndelete Old\n")
                .expect("parses"),
            vec![
                Command::Request(Request::Research(vec![16, 17])),
                Command::Request(Request::Abuse {
                    name: "Name".into(),
                    complaint: "a b".into(),
                }),
                Command::Delete("Old".into()),
            ]
        );
        assert_eq!(
            parse("request swear near:Rtester\nformula 0x1B\n").expect("parses"),
            vec![
                Command::Request(Request::Swear(Target::Near("Rtester".into()))),
                Command::Formula(27),
            ]
        );
        assert_eq!(
            parse("shop\nrequest buy Short_Sword\nrequest buy 0x800000AD 3\n").expect("parses"),
            vec![
                Command::Shop,
                Command::Request(Request::Buy {
                    item: "Short_Sword".into(),
                    count: 1,
                }),
                Command::Request(Request::Buy {
                    item: "0x800000AD".into(),
                    count: 3,
                }),
            ]
        );
        assert_eq!(
            parse("request house-buy near:Crystal pack:Writ 7\nrequest house-rent 1 2\n")
                .expect("parses"),
            vec![
                Command::Request(Request::HousePay {
                    slumlord: Target::Near("Crystal".into()),
                    rent: false,
                    items: vec![Target::Pack("Writ".into()), Target::Id(ObjectId(7))],
                }),
                Command::Request(Request::HousePay {
                    slumlord: Target::Id(ObjectId(1)),
                    rent: true,
                    items: vec![Target::Id(ObjectId(2))],
                }),
            ]
        );
        assert_eq!(
            parse("request spell-bar 2 1 0x1B\nrequest title 5\nrequest component 691 20\n")
                .expect("parses"),
            vec![
                Command::Request(Request::SpellBar {
                    bar: 2,
                    place: 1,
                    spell: 27,
                }),
                Command::Request(Request::Title(5)),
                Command::Request(Request::Component {
                    wcid: 691,
                    level: 20,
                }),
            ]
        );
        assert!(parse("shop now").is_err());
        assert!(parse("request buy").is_err());
        for wrong in [
            "request",
            "request swear",
            "request swear pack:",
            "request swear near:",
            "request research",
            "request abuse Name",
            "request train-skill 1",
            "request house-buy near:Crystal",
            "request spell-bar 0 1 27",
            "request spell-bar 9 1 27",
            "request spell-bar 1 0 27",
            "request title",
            "delete",
            "delete a b",
            "formula",
            "formula Flame",
            "formula 1 2",
        ] {
            assert!(parse(wrong).is_err(), "{wrong}");
        }
    }

    #[test]
    fn a_server_run_enters_a_character_and_runs_for_seconds() {
        assert_eq!(
            parse("enter Hunterbot\nrun 2.5\n").expect("parses"),
            vec![
                Command::Enter("Hunterbot".into(), Role::Any),
                Command::Run(2.5)
            ]
        );
        assert_eq!(
            parse("run forever").expect("parses"),
            vec![Command::RunForever]
        );
        assert_eq!(
            parse("enter Pell archer").expect("parses"),
            vec![Command::Enter("Pell".into(), Role::Archer)]
        );
        assert!(parse("enter Pell cook").is_err());
        assert!(parse("enter").is_err());
        assert_eq!(
            parse("enter Pell\nlogoff\nenter Pell\n").expect("parses"),
            vec![
                Command::Enter("Pell".into(), Role::Any),
                Command::Logoff,
                Command::Enter("Pell".into(), Role::Any)
            ]
        );
        assert!(parse("logoff now").is_err());
        assert!(parse("run").is_err());
        assert!(parse("run -1").is_err());
    }

    #[test]
    fn the_acceptance_script_parses_to_the_three_commands_it_reads_as() {
        let script = "\
# first-login-walk-jump, to the character-select screen.
login first-login-walk-jump
dump steps
quit
";
        assert_eq!(
            parse(script).expect("the acceptance script"),
            vec![
                Command::Login {
                    session: "first-login-walk-jump".to_owned(),
                    character: None
                },
                Command::Dump(Dump::Steps),
                Command::Quit,
            ]
        );
    }

    #[test]
    fn blank_lines_comments_and_indentation_are_not_commands() {
        let script = "\n   \n# just a comment\n\t\n  quit  # and a trailing one\n";
        assert_eq!(
            parse(script).expect("a script of nothing and a quit"),
            vec![Command::Quit]
        );
    }

    #[test]
    fn say_keeps_its_whole_line_including_spaces_and_hashes() {
        // The one command whose argument is not tokenised: a chat line is what the player typed.
        let cmds = parse("say hello from the capture proxy #2").expect("a chat line");
        assert_eq!(
            cmds,
            vec![Command::Say("hello from the capture proxy #2".to_owned())]
        );
    }

    #[test]
    fn an_object_id_is_decimal_or_hex_and_they_are_the_same_id() {
        assert_eq!(
            parse("use 0x50000001\nuse 1342177281").expect("both spellings"),
            vec![
                Command::Use(ObjectId(0x5000_0001)),
                Command::Use(ObjectId(0x5000_0001))
            ]
        );
    }

    #[test]
    fn every_direction_the_readme_lists_parses_to_its_own_action() {
        let script: String = Direction::NAMES
            .iter()
            .map(|d| format!("walk {d} 0.5\n"))
            .collect();
        let cmds = parse(&script).expect("six directions");
        assert_eq!(cmds.len(), Direction::NAMES.len());
        let mut actions = Vec::new();
        for (c, want) in cmds.iter().zip(Direction::NAMES) {
            let Command::Walk { direction, secs } = c else {
                panic!("{c:?} is not a walk")
            };
            assert_eq!(direction.name(), want);
            assert!((secs - 0.5).abs() < f64::EPSILON);
            actions.push(direction.action());
        }
        actions.sort_by_key(|a| a.0);
        actions.dedup();
        assert_eq!(
            actions.len(),
            Direction::NAMES.len(),
            "two directions share an action id"
        );
    }

    #[test]
    fn an_action_is_named_by_the_retail_table_or_by_its_id() {
        let cmds =
            parse("hold MovementForward 2\npress MovementJump\nbegin 0x35\nend 53\nhold 0x29 0.5")
                .expect("five action lines");
        assert_eq!(
            cmds,
            vec![
                Command::Hold {
                    action: ActionId(0x29),
                    secs: 2.0
                },
                Command::Press(ActionId(0x31)),
                Command::Begin(ActionId(0x35)),
                Command::End(ActionId(0x35)),
                Command::Hold {
                    action: ActionId(0x29),
                    secs: 0.5
                },
            ]
        );
        assert_eq!(action_name(ActionId(0x31)), "MovementJump");
    }

    #[test]
    fn walk_is_the_hold_of_its_directions_movement_action() {
        for d in Direction::NAMES {
            let Command::Walk { direction, .. } = &parse(&format!("walk {d} 1")).expect("walk")[0]
            else {
                panic!("not a walk")
            };
            let hold = parse(&format!("hold {} 1", action_name(direction.action())))
                .expect("the same action by name");
            assert_eq!(
                hold,
                vec![Command::Hold {
                    action: direction.action(),
                    secs: 1.0
                }]
            );
        }
    }

    #[test]
    fn login_takes_a_character_or_leaves_the_replay_at_character_select() {
        assert_eq!(
            parse("login first-login-walk-jump Frostfell").expect("a named character"),
            vec![Command::Login {
                session: "first-login-walk-jump".to_owned(),
                character: Some("Frostfell".to_owned()),
            }]
        );
    }

    #[test]
    fn a_bad_line_names_its_own_number_and_nothing_is_returned() {
        let e = parse("quit\ntick\nquit").expect_err("tick with no count");
        assert_eq!(e.line, 2);
        assert!(e.to_string().starts_with("line 2: "), "{e}");

        assert_eq!(parse("fly 3").expect_err("no such verb").line, 1);
        assert_eq!(
            parse("quit\n\nwalk sideways 1")
                .expect_err("no such direction")
                .line,
            3
        );
        assert_eq!(parse("dump everything").expect_err("no such dump").line, 1);
        assert_eq!(
            parse("snapshot now").expect_err("snapshot is nullary").line,
            1
        );
        assert_eq!(parse("use nine").expect_err("not an id").line, 1);
        assert_eq!(
            parse("walk forward -1").expect_err("negative seconds").line,
            1
        );
        assert_eq!(parse("press Flap").expect_err("no such action").line, 1);
        assert_eq!(
            parse("hold MovementForward").expect_err("no seconds").line,
            1
        );
        assert_eq!(parse("begin").expect_err("no action").line, 1);
    }

    #[test]
    fn near_takes_an_optional_count_and_offsets() {
        assert_eq!(
            parse(
                "near
near 5
near 5 offsets
"
            )
            .expect("parses"),
            [(20, false), (5, false), (5, true)]
                .map(|(count, offsets)| Command::Near { count, offsets })
                .to_vec()
        );
        assert!(parse(
            "near five
"
        )
        .is_err());
        assert!(parse(
            "near 1 2
"
        )
        .is_err());
    }
}
