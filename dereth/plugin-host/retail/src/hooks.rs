//! What the host does at each hook, apart from the client: plain functions over a [`Client`] the
//! hooks reach the client through, so a fake client can drive them in a test as the real one does
//! inside the retail client.
//!
//! - [`arm`] runs at start: the client checked against the table, and every detour planned.
//! - [`on_frame`] runs at `frame-presented`, once a frame, on the client's main thread: the
//!   plugin host stepped, the lines the test socket asked to say said, and the lines the plugins
//!   printed shown once the game's chat exists.
//! - [`on_line_typed`] runs at `line-typed`, as the client takes a line entered in the chat bar:
//!   whether a plugin claims it, in which case the client does nothing more with it.
//! - [`on_message`] runs at `message-arrived`, as the client queues a message from the server:
//!   the session takes it at the next frame.
//! - [`on_sent`] runs at `message-sending`, once the client has sent a message of its own: the
//!   model takes it at once, after what the client received before it.
//! - [`on_question`] runs at `confirmation-asked`, as the client takes a question the server asks
//!   the player: whether a plugin answers it, in which case the client opens no dialog for it.
//! - [`on_audit`] runs at `plugin-list-asked` and `plugin-asked`, as the client takes the server's
//!   audit of its plugins: Dereth's own answer goes out in place of the client's.
//! - [`on_player_moved`] runs at `player-moved`, as the client takes an action of the player's
//!   movement keys: the next frame tells the plugins the player moved the character themselves.
//! - [`on_key_hit`] runs as the client hands the host's handler of every key a key or button,
//!   while the host's key prompt has them; [`on_key_press`] and [`on_typed`] as the client's
//!   window hears a key, a button or a typed character the client would get: a plugin command
//!   key's is kept from the client ([`crate::keys`]).
//! - The plugins' windows are drawn at the end of each frame ([`crate::ui::on_frame`]).
//!
//! The frame also carries out what the plugins and the test socket ask of the session: entering
//! the world as a character (`enter-world-as`) and logging off (`leave-world`); and the requests
//! Dereth's interaction step makes of the plugins' actions, through the client's own sender of
//! game actions ([`crate::actions`]).
//!
//! The hooks never call the client while they hold the host: saying a line runs `line-typed`
//! again, on the same thread, and finds the host free.

use std::collections::{BTreeMap, VecDeque};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::Path;
use std::sync::mpsc::{Receiver, Sender};
use std::sync::{Mutex, MutexGuard, PoisonError};

use dereth_client_sdk::model::selection::SelectionSource;
use dereth_client_sdk::primitives::{ObjectId, Position};
use dereth_client_sdk::runtime::frame_hook::{ScreenFacts, SessionRequest};

use crate::actions::{self, Asked, Audit, Out, Paths, Sent};
use crate::conformance::{
    Answer, CaseConfig, FixtureError, Kept, Live, LiveRead, LiveStep, Moves, Op, Request,
};
use crate::detour::{self, Patch};
use crate::game::Game;
use crate::host::{Claims, Host, Line, Seen};
use crate::image::{check, Checked, Image, Refusal};
use crate::table::{Kind, Table};
use crate::test_socket::{SessionOp, SessionOps, TestSocket};
use dereth_client_sdk::plugin_api::HostCapability;
use dereth_client_sdk::plugins::gamedata::PluginGameData;
use dereth_client_sdk::plugins::Package;

/// The lines the main chat's bar keeps to bring back with the up key, as a test's look reads them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChatBar {
    /// The element, by its number, the lines were read from: the main chat, fixed or floating.
    pub element: u32,
    /// How many lines it keeps.
    pub count: u32,
    /// The newest, where it could be read.
    pub newest: Option<String>,
}

/// An item the pack's grid shows, and its slot: `(item, x, y, width, height)` in the pixels the
/// client draws in.
pub type PackSlot = (u32, f32, f32, f32, f32);

/// What a test sees of the client's drag ending, where its release landed: where the client last
/// saw the pointer, and the element it was let go over (its number, and its slot of the pack's grid
/// with the item there, where it is one).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct DropSeen {
    pub client_at: Option<(i32, i32)>,
    pub element: Option<u32>,
    pub slot: Option<(usize, u32)>,
    /// The state of the mark the slot let go on showed while the drag was over it.
    pub mark: Option<u32>,
    /// The client's inventory request waiting on the server: its kind and its item.
    pub waiting: Option<(u32, u32)>,
}

/// The client, as the hooks reach it.
pub trait Client {
    /// The screen the client shows now (`screen-now`), when it can be read.
    fn screen(&self) -> Option<u32>;
    /// Show a line in the chat window (`print-chat-line`); `false` while there is no chat yet.
    fn print(&mut self, text: &str, chat_type: i32) -> bool;
    /// Say a line through the client's own path for a line entered in the chat bar
    /// (`say-line`), which reaches [`on_line_typed`] first.
    fn say(&mut self, text: &str);
    /// Enter the world as the account's character `character` (`enter-world-as`).
    fn enter(&mut self, character: u32);
    /// Log the character off (`leave-world`): after the client's own wait, or at once when `now`.
    fn leave(&mut self, now: bool);
    /// End the client as its own exit does (`end-client`): it closes at the end of the frame.
    fn end_client(&mut self);
    /// Take back the question of kind `kind` and number `context` put to the character, as the
    /// client does when the server withdraws it (`question-taken-back`): the client's own boxes
    /// for it close, and nothing is sent. Whether the client's way to was found; for a fellowship
    /// invitation, whose box the client closes its own way only while it is that question's,
    /// whether it was closed.
    fn take_back_question(&mut self, kind: u32, context: u32) -> bool {
        let _ = (kind, context);
        false
    }
    /// The object the client has selected (`selected-object`), zero for none; none when it can't
    /// be read.
    fn selected(&self) -> Option<u32>;
    /// Select an object, zero for none (`select-object`).
    fn select(&mut self, id: u32);
    /// Use an object as a double click on it does (`use-object`).
    fn use_object(&mut self, id: u32);
    /// Examine an object (`examine-object`): the client asks for its appraisal and shows it.
    fn examine(&mut self, id: u32);
    /// The split slider (`split-amount`): the count it is set to and the selected stack's size;
    /// none when it can't be read.
    fn split_slider(&self) -> Option<(u32, u32)>;
    /// Put an item in a container at a slot (`put-in-container`), with nothing to drop onto and
    /// no merge.
    fn put_in(&mut self, item: u32, container: u32, slot: u32);
    /// Drop an item on the ground (`drop-on-ground`).
    fn drop_item(&mut self, item: u32);
    /// Merge one stack into another (`merge-stacks`).
    fn merge(&mut self, from: u32, to: u32);
    /// Close the vendor the client has open (`close-vendor`), as its panel's close does.
    fn close_vendor(&mut self);
    /// The vendor the client has open (`ui-system`'s `open_vendor`), zero for none; none when it
    /// can't be read.
    fn open_vendor(&self) -> Option<u32>;
    /// Show or hide a panel by its number (`show-panel`).
    fn show_panel(&mut self, panel: u32, shown: bool);
    /// Change the stance, with the stance key's checks (`set-combat-mode`).
    fn set_combat_mode(&mut self, mode: u32);
    /// Attack the selected object: the height set and the attack started (`set-attack-height`),
    /// then let go at a power (`release-attack`).
    fn attack(&mut self, height: u32, power: f32);
    /// Stop the attack (`abort-attack`).
    fn stop_attack(&mut self);
    /// Cast a spell as the spell bar does (`cast-spell`).
    fn cast(&mut self, spell: u32);
    /// The client's stance (`combat-system`'s `stance`): 1 peace, 2 melee, 4 missile, 8 magic;
    /// none when it can't be read.
    fn stance(&self) -> Option<u32>;
    /// The player's place as the client simulates it (`world-view`'s body), none before there is
    /// a body; and whether the run lock is on.
    fn body(&self) -> (Option<Position>, bool);
    /// The physics state of the body the client simulates for object `id` (`find-body`), whose
    /// ethereal bit the body's own animations set and clear, as a door's opening and closing do;
    /// none when the client holds no body for it, or it can't be read.
    fn body_state(&self, id: u32) -> Option<u32> {
        let _ = id;
        None
    }
    /// Turn in place to a heading, in degrees clockwise from north (`turn-to-heading`).
    fn turn_to(&mut self, degrees: f32);
    /// Set the body's heading at once (`set-heading`).
    fn set_heading(&mut self, degrees: f32);
    /// The run lock on or off, as its key does (`set-autorun`).
    fn set_autorun(&mut self, on: bool);
    /// A movement key's motion pressed or let go (`hold-motion`).
    fn hold_motion(&mut self, motion: u32, on: bool);
    /// The walk key pressed or let go (`hold-walk-key`).
    fn hold_walk(&mut self, on: bool);
    /// One of the camera's controls pressed or let go, by its number (`camera-control`).
    fn camera_control(&mut self, control: u32, on: bool);
    /// Start charging a jump (`charge-jump`).
    fn charge_jump(&mut self);
    /// Leap at the charged power (`jump`).
    fn jump(&mut self);
    /// Put a charging jump down without a leap (`put-down-jump`).
    fn put_down_jump(&mut self);
    /// Give the client's handler of the movement keys one of their actions, pressed or let go, as
    /// the player's key does (`press-movement-key`), which reaches [`on_player_moved`] first.
    fn press_movement_key(&mut self, action: u32, pressed: bool);
    /// The character's options as the client keeps them (`set-option`'s two words of bits); none
    /// when they can't be read.
    fn player_options(&self) -> Option<(u32, u32)>;
    /// Turn one of the character's on and off options on or off, by its number (`set-option`).
    fn set_option(&mut self, option: u32, on: bool);
    /// The part of the screen the client draws its world in (`game-viewport`): left, top, width,
    /// height, in pixels; none where it was not found.
    fn game_viewport(&mut self) -> Option<(f32, f32, f32, f32)> {
        None
    }
    /// The client's radar as it stands this frame (`radar-panel`): where it is on the screen, its
    /// field of blips, and whether it is shown; none where it was not found or the interface does
    /// not have it yet.
    fn radar(&mut self) -> Option<crate::radar_marks::RadarPanel> {
        None
    }
    /// The client's map as it stands this frame (`map-panel`): where its markers go on the
    /// screen, and whether it is shown; none where it was not found or the interface does not
    /// have it yet.
    fn map(&mut self) -> Option<crate::map_marks::MapPanel> {
        None
    }
    /// The lines entered in the main chat's bar, which the up key brings back (`main-chat`), as
    /// the chat it found has them; or which step of finding them failed. A test's look, read
    /// only.
    ///
    /// # Errors
    /// The interface has no elements yet, no main chat (fixed or floating) is among them, or one
    /// found is not what it says it is.
    fn chat_history(&mut self) -> Result<ChatBar, String> {
        Err("the host has no look at the main chat".to_owned())
    }
    /// Post a test's mouse message to the client's own game window ([`crate::posted`]), the left
    /// button down after it as `down`: what was posted, to which window and where, for the log.
    ///
    /// # Errors
    /// The window is not the client's own, in its own process, or the message was not posted.
    fn post_mouse(
        &mut self,
        _message: &crate::posted::Posted,
        _down: bool,
    ) -> Result<String, String> {
        Err("this client posts nothing".to_owned())
    }
    /// The items the pack's grid shows and where, each as `(item, x, y, width, height)` in the
    /// pixels the client draws in; none while the interface shows no pack. A test's look.
    fn pack_slots(&mut self) -> Option<Vec<crate::hooks::PackSlot>> {
        None
    }
    /// Whether the client carries a drag now, and the drag's icon (zero for none); none where it
    /// can't be told. A test's look.
    fn client_drag(&mut self) -> Option<(bool, usize)> {
        None
    }
    /// The client's inventory request waiting on the server's answer, its kind and its item
    /// (kind zero for none); none where it can't be told. A test's look.
    fn inventory_request(&mut self) -> Option<(u32, u32)> {
        None
    }
    /// Whether the client's game window has the pointer's capture now; none where it can't be
    /// told.
    fn window_captures(&mut self) -> Option<bool> {
        None
    }
    /// The client's graphics device at this frame, which the plugins' windows are drawn with;
    /// none where there is none to draw with.
    fn device(&mut self) -> Option<Box<dyn crate::draw::Device + '_>> {
        None
    }
    /// The client's sound, as the plugins' sounds reach it ([`crate::sound`]); none where its
    /// places were not all found.
    fn sound(&mut self) -> Option<&mut dyn crate::sound::SoundOut> {
        None
    }
    /// The game's clock, in seconds: the server's time as the client keeps it, set from the
    /// server's time at each synchronization (`game-clock`); none when it can't be read.
    fn game_time(&self) -> Option<f64> {
        None
    }
    /// The game's clock at the player's last key, button or mouse move, as the client keeps it
    /// for its own log-off of an idle character (`input-manager`); none when it can't be read.
    fn last_input(&self) -> Option<f64> {
        None
    }
    /// How many dialogs the client has on screen (`dialogs-on-screen`, `grouped-dialogs-on-screen`),
    /// its question boxes among them; none when it can't be read.
    fn open_dialogs(&self) -> Option<u32> {
        None
    }
    /// Whether the fellowship invitation's box is up (`fellowship-box-made`); none until the
    /// client has made one.
    fn fellowship_box(&self) -> Option<bool> {
        None
    }
    /// Set the game's clock at the player's last key, button or mouse move to `t`, as an input
    /// would (`input-manager`). Whether it was set.
    fn set_last_input(&mut self, t: f64) -> bool {
        let _ = t;
        false
    }
    /// The client's window: whether it is the one the player is using, whether it is minimized,
    /// and its drawing area's size in pixels; none when it can't be read.
    fn window(&self) -> Option<WindowSeen> {
        None
    }
    /// The client's display size and its 3D view's box (`display-width`, `display-height`, and
    /// the view found by `find-ui-element`); none when they can't be read.
    fn world_view(&self) -> Option<crate::viewfit::Seen> {
        None
    }
    /// Put the 3D view at `view` with its own resizing and moving, as the client's layouts do
    /// (`view-resize`, `view-move`); whether it was done.
    fn fit_world_view(&mut self, _view: crate::viewfit::ViewBox) -> bool {
        false
    }
    /// Change the client's display to `size`, or back to the player's own size with none, as the
    /// client itself sizes it between its screens before the world and the world
    /// (`force-display-size`); whether it was done. A test's only, through the test socket.
    fn force_display(&mut self, _size: Option<(u32, u32)>) -> bool {
        false
    }
    /// Crash the client on purpose: a fault on its own thread, with the system's error reporting
    /// kept from showing anything for it (a test's only, through the test socket). Returns only
    /// where there is no client to crash.
    fn crash(&mut self) {}
    /// Take the client's next game-action number (`next-action-number`).
    fn next_action_number(&mut self) -> u32;
    /// Hand a whole game action to the client's sender (`send-game-action`), which keeps a copy
    /// in the client's heap; whether it went.
    fn send_action(&mut self, bytes: &[u8]) -> bool;
    /// Give the last number taken back, for an action that did not go (`return-action-number`).
    fn return_action_number(&mut self);
    /// The client's key map, as the player's keys for the plugins reach it ([`crate::keys`]);
    /// none where its calls were not all found.
    fn keymap(&mut self) -> Option<&mut dyn crate::keys::KeyMap> {
        None
    }
    /// A test's key, at its place on the keyboard, pressed or let go, given to the client's own
    /// key path as its window's message would bring it (`keyboard-message`); whether the path was
    /// found. Never sent to a window.
    fn test_key(&mut self, offset: u32, down: bool) -> bool {
        let _ = (offset, down);
        false
    }
}

/// The chat type of the host's own lines: the client's system lines.
const SYSTEM: i32 = 5;

/// The host's line when a fault stops it.
pub const STOPPED: &str =
    "[Plugins] Dereth's plugins stopped on a fault and are off until the client is started again.";

/// What the hooks keep between calls.
#[derive(Debug)]
pub struct Hooks {
    /// The plugin host, made at the first frame.
    host: Option<Host>,
    /// The plugins it runs.
    packages: Vec<Package>,
    claims: Claims,
    /// Lines printed, not yet shown: the chat exists only once the game is on screen.
    held: Vec<Line>,
    /// The lines shown since the test socket last asked.
    shown: Vec<String>,
    socket: Option<TestSocket>,
    /// The screen that is the game.
    in_world: u32,
    /// The screen that is the character list.
    character_list: u32,
    /// The game, from the client's messages.
    game: Game,
    /// A fault stopped the host.
    stopped: bool,
    /// Lines for the host's log, taken by the caller each frame.
    log: Vec<String>,
    /// When the first frame came, on the frame clock.
    first_frame: Option<f64>,
    /// The messages both ways may be logged, by type and length (a live run's `log-messages`).
    messages_logged: bool,
    /// Each message taken in is logged (by type and length) until this is off: for the first
    /// [`LOG_MESSAGES_FOR`] seconds, where messages are logged.
    logging_messages: bool,
    /// The session's phase and character names as last logged.
    logged_phase: Option<String>,
    logged_characters: Vec<String>,
    /// The plugins' windows over the client.
    windows: crate::ui::Windows,
    /// The actions whose way into the client was not found, each with why.
    missing: Vec<(&'static str, String)>,
    /// The table entries of the client's own paths for items that were not found.
    paths_missing: Vec<&'static str>,
    /// The vendor the client had open at the last frame, as read.
    client_vendor: Option<u32>,
    /// Until when (on the frame clock) the server's word on the plugins' requests is logged: for
    /// a while after each action the host hands the client.
    log_outcomes_until: f64,
    /// The messages both ways are logged (by type) while this is on, where messages are logged:
    /// for as long after each action as its answers are.
    watching_messages: bool,
    /// A turn in place the client is making: the heading asked for, and when.
    turning: Option<(f32, f64)>,
    /// The run lock asked for while the client turns, held until the turn all but ends: the
    /// client's run lock would end the turn short of its heading.
    run_lock_held: Option<bool>,
    /// A leap the client was asked for and the character not yet off the ground: when, and the
    /// height the body stood at. The client takes a leap's way from the movement controls held
    /// as the character leaves the ground, at its next update; letting go of them waits for that.
    leaping: Option<(f64, Option<f32>)>,
    /// A leap's flight, logged: until when, the place and time last logged, the height it left
    /// from, whether it has risen, and the lines written.
    flight: Option<Flight>,
    /// The movement controls let go of while a leap waits to leave the ground, in order.
    held_through_leap: Vec<Out>,
    /// The plugin host has been told which actions it can't carry out.
    actions_told: bool,
    /// The requests not sent, logged until this many.
    not_sent_logged: usize,
    /// The client shows every question the server asks itself: its handler of them was not
    /// found, so none is held for a plugin.
    questions_shown: bool,
    /// The plugins the server asked about by name, with each question's number, the newest last.
    asked_plugins: VecDeque<(u32, String)>,
    /// The player moved the character themselves (an action of the movement keys reached the
    /// client's handler of them) since the last frame.
    player_moved: bool,
    /// The object the player's own press (`true` the mouse's, `false` a key's) selected since the
    /// last frame, as the window's procedure saw the client select it.
    player_selected: Option<(u32, bool)>,
    /// The host's own calls into the client are under way: an action of the movement keys that
    /// reaches the client's handler meanwhile is the host's, never the player's.
    own_calls: bool,
    /// The server offered answers to recipe queries: `craft.recipes` offered.
    recipes_offered: bool,
    /// The plugins' own lines are being said: a line that reaches the typed-line hook meanwhile
    /// is never claimed as a command.
    saying_for_plugins: bool,
    /// A test's host runs its plugins unhurried: their calls' time budget out of reach, so that
    /// what a test sees never hangs on how loaded the machine running it is.
    unhurried: bool,
    /// With a test's depth probe, each open plugin window's list as last told: its rows' first
    /// cells, by plugin and list.
    lists_told: BTreeMap<(String, String), String>,
    /// The folder the player's clients on this machine find each other in, for the host made
    /// next; none for no bus.
    peers_dir: Option<std::path::PathBuf>,
    /// With a test's depth probe, the bus's account of its messages, for the host's log.
    peers_told: Option<crate::peers::Telling>,
    /// The trade window's panel number, from the table.
    trade_panel: Option<u32>,
    /// The plugins' sounds' buffers on the client's device.
    voices: crate::sound::Voices,
    /// The settings folder the host keeps the player's plugins, their stores and their data in;
    /// none keeps nothing on disk.
    folder: Option<std::path::PathBuf>,
    /// Folders of plugins the launcher installed, offered to the player.
    offered: Vec<std::path::PathBuf>,
    /// The window's place (behind, and minimized) as last logged.
    window_place: Option<(bool, bool)>,
    /// The game's clock at the player's last input and now, as last read, whether the client's
    /// first log-off was said, and the time its last input is to be set to (a test's client only).
    idle: (Option<f64>, Option<f64>),
    log_off_said: bool,
    idle_past_said: bool,
    touch: Option<f64>,
    /// The questions put to the character the client has shown its own box for, each its kind and
    /// number, while open; and those a plugin answered before the client's box for it came, each
    /// with the time the host stops waiting for it.
    boxes: Vec<(i32, u32)>,
    awaiting_box: Vec<((i32, u32), f64)>,
    /// How many dialogs the client had on screen at the last frame, and whether the fellowship
    /// invitation's box was up, where they can be read.
    dialogs: Option<u32>,
    fellowship_box: Option<bool>,
    /// The kinds of question whose box the client's own making of it tells ([`on_box_made`]),
    /// not its handling of the question, which comes before the box.
    box_made_told: Vec<i32>,
    /// A quit was asked for: the client ends once the character is off.
    quitting: bool,
    /// The screen the client shows when its server is gone, where the table names it.
    disconnected: Option<u32>,
    /// The client fix `close-on-disconnect`: whether it is on, since when the client has shown
    /// that screen, how often the host has ended the client on it, and whether it gave up.
    close_on_disconnect: bool,
    /// The client fix `fellowship-withdrawal`: whether it is on.
    fellowship_withdrawal: bool,
    /// The client fix `view-fit`: whether it is on, the character its view fit is for and its
    /// state, and when it looks next.
    view_fit_on: bool,
    view_fit: Option<(String, crate::viewfit::ViewFit)>,
    view_fit_next: f64,
    /// The test socket's change of the client's display, to a size or back to the player's own,
    /// for the next frame.
    display_asked: Option<Option<(u32, u32)>>,
    /// The test socket's crash, for the next frame.
    crash_asked: bool,
    disconnected_since: Option<f64>,
    disconnect_closes: u8,
    /// Whether the client showed that screen at the last frame.
    showed_disconnected: bool,
    /// The player's keys as the plugins reach them.
    keys: crate::keys::Keys,
    /// A conformance run's requests and its case, for a host started for one.
    conformance: Option<Conformance>,
}

/// A conformance run, at the frame: the runner's requests, the case begun, an advance waiting
/// for its time, and a live world being made ready; what the host keeps across its cases in the
/// live world, and what the making-ready asks of the client at this frame.
#[derive(Debug)]
struct Conformance {
    from_runner: Receiver<Request>,
    case: Option<Case>,
    waiting: Option<(f64, Sender<Answer>)>,
    live: Option<(Live, Sender<Answer>)>,
    kept: Kept,
    outs: Vec<Out>,
    say: Vec<String>,
    /// The movement keys the case's player presses at this frame (each action, and whether it is
    /// pressed), through the client's own handler of them.
    keys: Vec<(u32, bool)>,
}

/// A case begun: its configuration, the packages loaded before its host is made, when its host
/// was made (its zero on the frame clock), the frames its host has run since, and what the host
/// carried out of its plugins' movements.
#[derive(Debug)]
struct Case {
    config: CaseConfig,
    packages: Vec<Package>,
    started: Option<f64>,
    frames: u32,
    /// The frames, as the case's game data counts them.
    clock: std::rc::Rc<std::cell::Cell<u32>>,
    moves: Moves,
}

/// The case's host, made: the host's own configuration as the case configures it, its packages
/// loaded at its first frame, the game's data read through `data` ([`CaseConfig::game_data`]).
fn case_host(
    case: &mut Case,
    base: dereth_client_sdk::plugins::HostConfig,
    data: Option<Box<dyn PluginGameData>>,
) -> Result<Host, String> {
    let mut config = base;
    case.config.configure(&mut config)?;
    let data = case
        .config
        .game_data(data, std::rc::Rc::clone(&case.clock))?;
    let mut shaped = Err(String::new());
    let host = Host::with_config(std::mem::take(&mut case.packages), config, |p| {
        match case.config.shape(p) {
            Ok(p) => {
                shaped = Ok(());
                p.with_game_data(Box::new(data))
            }
            Err(e) => {
                shaped = Err(e);
                // Never run: the case fails before its host does anything.
                dereth_client_sdk::plugins::PluginHost::new(
                    Host::config(),
                    Box::new(dereth_client_sdk::plugin_lua::LuauEngine::dereth()),
                    Box::new(dereth_client_sdk::plugins::StaticSource::default()),
                    Box::new(dereth_client_sdk::plugins::MemoryStorage::default()),
                )
            }
        }
    });
    shaped.map(|()| host)
}

/// A test's host that runs its plugins unhurried ([`Hooks::unhurried`]) gives each entry this many
/// milliseconds.
pub const UNHURRIED_BUDGET_MS: f64 = 10_000.0;

/// The plugins asked about by name remembered, the newest kept.
const ASKED_PLUGINS_KEPT: usize = 8;

/// A leap's flight as the host logs it.
#[derive(Debug, Clone, Copy)]
struct Flight {
    until: f64,
    last: (Position, f64),
    from_z: f32,
    risen: bool,
    lines: u32,
}

/// How long a leap's flight is logged at most, in seconds, and in how many lines.
const FLIGHT_LOGGED_FOR: f64 = 3.0;
const FLIGHT_LINES: u32 = 120;

/// How far, in metres, the body rises before a leap counts as off the ground, and the longest a
/// leap's controls are held for it, in seconds.
const LEAP_RISEN: f32 = 0.02;
const LEAP_LEAVES_WITHIN: f64 = 0.3;

/// How near its heading, in degrees, the client's turn in place has turned when it is done.
const TURNED: f32 = 0.5;
/// How near its heading, in degrees, the client's turn in place counts as all but ended for a run
/// lock held back for it.
const FACED_WITHIN: f32 = 3.0;
/// How near its heading, in degrees, a turn in place is all but faced (a plugin's face settles
/// there): the rest of it is set at once before a control's press, which would end the client's
/// turn where it is.
const FINISH_WITHIN: f32 = 5.0;
/// The longest a turn in place holds the run lock back, in seconds.
const TURN_SECS: f64 = 3.0;

/// A game action's envelope, as the client sends one.
const GAME_ACTION: u32 = 0xF7B1;

/// How long after the host hands the client an action the server's word on requests is logged.
const LOG_OUTCOMES_FOR: f64 = 10.0;

/// What a frame reads of the client before it steps the host.
#[derive(Debug, Clone, Copy)]
struct Read {
    screen: Option<u32>,
    selected: Option<u32>,
    slider: Option<(u32, u32)>,
    open_vendor: Option<u32>,
    stance: Option<u32>,
    body: (Option<Position>, bool),
    options: Option<(u32, u32)>,
    game_time: Option<f64>,
    last_input: Option<f64>,
    dialogs: Option<u32>,
    fellowship_box: Option<bool>,
    window: Option<WindowSeen>,
    /// Whether the client has a sound device the plugins' sounds can be played on; none where its
    /// sound was not all found.
    sound_ready: Option<bool>,
}

/// The client's window as a frame reads it ([`Client::window`]).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct WindowSeen {
    /// The window is the one the player is using.
    pub foreground: bool,
    pub minimized: bool,
    /// Its drawing area, in pixels.
    pub width: u32,
    pub height: u32,
}

/// A screen no client shows: one whose value the table left out.
const NO_SCREEN: u32 = u32::MAX;

/// How long, in seconds, the client shows the screen it shows when its server is gone before the
/// host ends it (the client fix `close-on-disconnect`), and the second time; and when it gives up.
const CLOSE_AFTER: [f64; 2] = [5.0, 25.0];
const GIVE_UP_AFTER: f64 = 60.0;

/// The most lines logged of requests not sent.
const MAX_NOT_SENT_LINES: usize = 200;

/// How long, from the first frame, the host waits for the client's sound device before it is made
/// without one, in seconds.
const SOUND_WAIT: f64 = 20.0;

/// How long, from the first frame, each message taken in is logged.
pub const LOG_MESSAGES_FOR: f64 = 30.0;
/// The most message lines logged.
const MAX_MESSAGE_LINES: usize = 2000;

/// What a frame leaves to do once the host is let go.
#[derive(Debug, Default)]
struct Work {
    say: Vec<String>,
    /// The lines the plugins send in the chat on the player's behalf, said after [`Work::say`]:
    /// never taken for a command, as only the player's typing is.
    say_for_plugins: Vec<String>,
    print: Vec<Line>,
    session: Vec<SessionRequest>,
    /// What the client is to do for the plugins' actions, in order.
    actions: Vec<Out>,
    /// The movement keys a conformance case's player presses, after the host's own calls: each
    /// action, and whether it is pressed.
    keys: Vec<(u32, bool)>,
    /// The questions put to the character a plugin answered, each its kind and number: the game's
    /// box for each, to close the client's own way.
    answered: Vec<(i32, u32)>,
    /// The fellowship invitations the server took back, by number: the game's box for each, to
    /// close the client's own way (the client fix `fellowship-withdrawal`).
    withdrawn: Vec<u32>,
    /// A test's client entering the world: its last input set to the game's clock now.
    touch: Option<f64>,
    /// The plugins' sounds, decoded, to play.
    sounds: Vec<dereth_client_sdk::runtime::frame_hook::HookSound>,
}

impl Hooks {
    /// The hooks for a client checked against `table`, with the test socket at `endpoint` when
    /// one is given, running `packages` (a test's own plugins) beside the player's.
    ///
    /// # Errors
    /// The table has no screen for the game, or the test socket did not open.
    pub fn with_packages(
        table: &Table,
        endpoint: Option<&Path>,
        packages: Vec<Package>,
    ) -> Result<Self, String> {
        let screen = |name: &str| {
            table
                .entry("screen-now")
                .and_then(|e| e.value(name))
                .ok_or(format!("the hook table has no {name} screen"))
        };
        // A screen the table's value was left out of (not found where it says) is one the host
        // never sees.
        let in_world = screen("in_world").unwrap_or(NO_SCREEN);
        let character_list = screen("character_list").unwrap_or(NO_SCREEN);
        let disconnected = screen("disconnected").ok();
        let socket = endpoint
            .map(TestSocket::open)
            .transpose()
            .map_err(|e| format!("the test socket did not open: {e}"))?;
        Ok(Self {
            host: None,
            packages,
            claims: Claims::default(),
            held: Vec::new(),
            shown: Vec::new(),
            socket,
            in_world,
            character_list,
            game: Game::new(),
            stopped: false,
            log: Vec::new(),
            first_frame: None,
            messages_logged: false,
            logging_messages: false,
            logged_phase: None,
            logged_characters: Vec::new(),
            windows: crate::ui::Windows::default(),
            missing: Vec::new(),
            paths_missing: Vec::new(),
            client_vendor: None,
            log_outcomes_until: f64::NEG_INFINITY,
            watching_messages: false,
            turning: None,
            run_lock_held: None,
            leaping: None,
            flight: None,
            held_through_leap: Vec::new(),
            actions_told: false,
            not_sent_logged: 0,
            questions_shown: false,
            asked_plugins: VecDeque::new(),
            player_moved: false,
            player_selected: None,
            own_calls: false,
            recipes_offered: false,
            saying_for_plugins: false,
            unhurried: false,
            lists_told: BTreeMap::new(),
            peers_dir: None,
            peers_told: None,
            trade_panel: table.entry("show-panel").and_then(|e| e.value("trade")),
            voices: crate::sound::Voices::default(),
            folder: None,
            offered: Vec::new(),
            window_place: None,
            idle: (None, None),
            log_off_said: false,
            idle_past_said: false,
            touch: None,
            boxes: Vec::new(),
            awaiting_box: Vec::new(),
            dialogs: None,
            fellowship_box: None,
            box_made_told: Vec::new(),
            quitting: false,
            disconnected,
            close_on_disconnect: false,
            fellowship_withdrawal: false,
            view_fit_on: false,
            view_fit: None,
            view_fit_next: 0.0,
            display_asked: None,
            crash_asked: false,
            disconnected_since: None,
            disconnect_closes: 0,
            showed_disconnected: false,
            keys: crate::keys::Keys::default(),
            conformance: None,
        })
    }

    /// The hooks of a host started for the plugin API's conformance runner: no plugins of its
    /// own, each case's made at the runner's request, from `from_runner`.
    ///
    /// # Errors
    /// As [`Hooks::with_packages`].
    pub fn for_conformance(
        table: &Table,
        endpoint: Option<&Path>,
        from_runner: Receiver<Request>,
    ) -> Result<Self, String> {
        let mut hooks = Self::with_packages(table, endpoint, Vec::new())?;
        hooks.conformance = Some(Conformance {
            from_runner,
            case: None,
            waiting: None,
            live: None,
            kept: Kept::default(),
            outs: Vec::new(),
            say: Vec::new(),
            keys: Vec::new(),
        });
        Ok(hooks)
    }

    /// Whether a conformance run waits for the frame clock: to reach its case's time, or for the
    /// live world to be ready.
    #[must_use]
    pub fn advancing(&self) -> bool {
        self.conformance
            .as_ref()
            .is_some_and(|c| c.waiting.is_some() || c.live.is_some())
    }

    /// The client's handler of the server's questions wasn't found, for `why`: the client shows
    /// every question itself, none is held for a plugin, and `act.confirm` fails as
    /// `unavailable (why)`.
    pub fn questions_not_held(&mut self, why: impl Into<String>) {
        self.questions_shown = true;
        self.missing(&["act.confirm"], why);
    }

    /// The client's sender of game actions can't be used, for `why`: the actions that need it
    /// fail at once as `unavailable (why)`.
    pub fn sender_missing(&mut self, why: impl Into<String>) {
        self.missing(actions::SHARED, why);
    }

    /// The way into the client for `actions` wasn't found, for `why`: they fail at once as
    /// `unavailable (why)`.
    pub fn missing(&mut self, actions: &[&'static str], why: impl Into<String>) {
        let why = why.into();
        self.missing
            .extend(actions.iter().map(|&a| (a, why.clone())));
        self.actions_told = false;
    }

    /// The window's place at this frame, said in the host's log as it changes: in front, behind
    /// (not the one the player is using), or behind and minimized.
    fn window_placed(&mut self, window: Option<WindowSeen>) {
        let place = window.map(|w| (!w.foreground || w.minimized, w.minimized));
        if place.is_some() && place != self.window_place {
            self.log.push(
                match place {
                    Some((true, true)) => "window: behind, minimized",
                    Some((true, false)) => "window: behind",
                    _ => "window: in front",
                }
                .to_owned(),
            );
        }
        self.window_place = place.or(self.window_place);
    }

    /// The client tells when it makes its own box for questions of kind `kind` ([`on_box_made`]):
    /// a box is taken as up then, not when the client handles the question.
    pub fn box_made_told(&mut self, kind: i32) {
        self.box_made_told.push(kind);
    }

    /// The plugins' travel: its files kept in the settings folder `dir` (none keeps none), the
    /// era's place package `hints` taken in as hints, the worlds kept under their names on
    /// `server` (`host:port`), and what the world's status at `world_status` publishes read.
    pub fn keep_travel(
        &mut self,
        dir: Option<std::path::PathBuf>,
        hints: Option<std::path::PathBuf>,
        server: Option<String>,
        world_status: Option<&str>,
    ) {
        let shown = |p: &Option<std::path::PathBuf>| {
            p.as_ref()
                .map_or_else(|| "none".to_owned(), |p| p.display().to_string())
        };
        self.log.push(format!(
            "travel: kept in {}; the era's places {}; the server {}; the world's status {}",
            shown(&dir),
            shown(&hints),
            server.as_deref().unwrap_or("unknown"),
            world_status.unwrap_or("none"),
        ));
        let travel = crate::travel::RetailTravel::new(
            crate::travel::RetailTravel::files(dir, hints),
            server,
        );
        if let Some(url) = world_status {
            travel.read_published(url);
        }
        self.game.keep_travel(travel);
    }

    /// Log the messages both ways, by type and length, for the first [`LOG_MESSAGES_FOR`] seconds
    /// and after each of the plugins' requests (`on`), or none of them: a live run's.
    pub fn log_messages(&mut self, on: bool) {
        self.messages_logged = on;
        self.logging_messages = on;
    }

    /// Keep the player's plugins, their stores and their data in the settings folder `folder`
    /// ([`Host::kept_in`]), from the host made at the next frame on.
    pub fn keep_in(&mut self, folder: std::path::PathBuf) {
        // The keys given to the plugins' commands, in the host's own folder.
        self.keys.keep_in(
            folder
                .join(crate::host::OWN_DIR)
                .join(crate::keys::COMMAND_KEYS_FILE),
        );
        self.folder = Some(folder);
    }

    /// Whether the client's key map was found, every call the player's keys for the plugins make
    /// of it: the host offers `bindings` only where it was, once the game's action map is read.
    pub fn keys_found(&mut self, found: bool) {
        self.keys.found(found);
        if !found {
            self.log.push(
                "bindings: the client's key map was not all found: bindings is not offered"
                    .to_owned(),
            );
        }
    }

    /// The game's action map as `catalogue`, at once, as a test's host has it rather than from the
    /// data files.
    pub fn use_key_catalogue(&mut self, catalogue: crate::keys::Catalogue) {
        self.keys.use_catalogue(catalogue);
    }

    /// The player's keys as the plugins reach them.
    #[must_use]
    pub fn keys(&self) -> &crate::keys::Keys {
        &self.keys
    }

    /// The plugin host, once made, while it runs.
    #[must_use]
    pub fn host(&self) -> Option<&Host> {
        self.host.as_ref()
    }

    /// Offer the plugins in `dirs`, the launcher's installs, as the desktop offers them
    /// ([`Host::kept_in`]), from the host made at the next frame on.
    pub fn offer_from(&mut self, dirs: Vec<std::path::PathBuf>) {
        self.offered = dirs;
    }

    /// The plugins' messages to the player's other clients on this machine go over the bus whose
    /// clients list themselves in `dir` ([`crate::peers`]), from the host made at the next frame
    /// on.
    pub fn peers_in(&mut self, dir: std::path::PathBuf) {
        self.peers_dir = Some(dir);
    }

    /// End the client when it has shown the screen it shows when its server is gone for a while
    /// (the client fix `close-on-disconnect`): five seconds in, once more at twenty-five, and at
    /// sixty the host says it gave up.
    pub fn close_on_disconnect(&mut self, on: bool) {
        self.close_on_disconnect = on;
    }

    /// Close the fellowship invitation's box when the server takes its question back (the client
    /// fix `fellowship-withdrawal`): the client leaves it up, so a later click answers a question
    /// that is gone, and the panel makes no box for a later invitation while it is up. The box of
    /// that question alone is closed, and nothing is sent.
    pub fn fellowship_withdrawal(&mut self, on: bool) {
        self.fellowship_withdrawal = on;
    }

    /// Put the 3D view back after a display shrink the host saw (the client fix `view-fit`,
    /// [`crate::viewfit`]).
    pub fn view_fit(&mut self, on: bool) {
        self.view_fit_on = on;
    }

    /// Whether the view fit looks at the client now, on `screen` at `now`: twice a second in the
    /// world with the switch on. Out of the world its state goes, to be read again at the next
    /// login.
    fn view_fit_due(&mut self, screen: Option<u32>, now: f64) -> bool {
        if !self.view_fit_on || self.stopped {
            return false;
        }
        if screen != Some(self.in_world) {
            self.view_fit = None;
            return false;
        }
        if now < self.view_fit_next {
            return false;
        }
        self.view_fit_next = now + 0.5;
        true
    }

    /// The view fit's look at `seen` (none when the client's view can't be read) at `now`: the
    /// character's kept view read from the player's file at its first look, what changed written
    /// back, its lines in the log, and the box to put the view back to, if any.
    fn view_fit_seen(
        &mut self,
        seen: Option<crate::viewfit::Seen>,
        now: f64,
    ) -> Option<crate::viewfit::ViewBox> {
        use crate::viewfit::{kept_text, read_kept, Act, ViewFit, FILE};
        let name = self.game.summary().player.map(|(_, n)| n)?;
        let file = self.folder.as_ref().map(|f| f.join(FILE));
        let read_file = || {
            file.as_ref()
                .and_then(|f| std::fs::read_to_string(f).ok())
                .map(|t| read_kept(&t))
                .unwrap_or_default()
        };
        if self.view_fit.as_ref().is_none_or(|(n, _)| *n != name) {
            let kept = read_file().get(&name).copied();
            if let Some(k) = kept {
                self.log.push(format!(
                    "view fit: {name}'s 3D view {} is kept to put back when the display is {}x{} or more",
                    k.view, k.display.0, k.display.1
                ));
            }
            self.view_fit = Some((name.clone(), ViewFit::new(kept)));
        }
        let (_, fit) = self.view_fit.as_mut()?;
        let out = fit.seen(seen?, now);
        let kept = fit.kept();
        self.log.extend(out.said);
        if out.kept_changed {
            if let Some(f) = &file {
                let mut all = read_file();
                match kept {
                    Some(k) => {
                        all.insert(name, k);
                    }
                    None => {
                        all.remove(&name);
                    }
                }
                if let Err(e) = std::fs::write(f, kept_text(&all)) {
                    self.log.push(format!(
                        "view fit: {} could not be written: {e}",
                        f.display()
                    ));
                }
            }
        }
        match out.act {
            Act::PutBack(b) => Some(b),
            Act::Nothing => None,
        }
    }

    /// Whether the client is to be ended now for having shown the disconnected screen on `screen`
    /// at `now`, with the switch on.
    fn disconnect_due(&mut self, screen: Option<u32>, now: f64) -> bool {
        // The screen itself is told, whether or not the fix is on.
        let on_it = self.disconnected.is_some() && screen == self.disconnected;
        if on_it && !self.showed_disconnected {
            self.log
                .push("the client shows the screen it shows when its server is gone".to_owned());
        }
        self.showed_disconnected = on_it;
        if !self.close_on_disconnect {
            return false;
        }
        if self.disconnected.is_none() || screen != self.disconnected {
            self.disconnected_since = None;
            self.disconnect_closes = 0;
            return false;
        }
        let since = *self.disconnected_since.get_or_insert(now);
        let on_it = now - since;
        match self.disconnect_closes {
            0 if on_it >= CLOSE_AFTER[0] => {
                self.disconnect_closes = 1;
                self.log
                    .push("close-on-disconnect: closing the client, disconnected 5 s".to_owned());
                true
            }
            1 if on_it >= CLOSE_AFTER[1] => {
                self.disconnect_closes = 2;
                self.log.push(
                    "close-on-disconnect: closing the client again, disconnected 25 s".to_owned(),
                );
                true
            }
            2 if on_it >= GIVE_UP_AFTER => {
                self.disconnect_closes = 3;
                self.log
                    .push("close-on-disconnect: the client did not close; giving up".to_owned());
                false
            }
            _ => false,
        }
    }

    /// The client's own path through table entry `entry` wasn't found: the actions that take it
    /// when they can go through the client's sender instead.
    pub fn path_missing(&mut self, entry: &'static str) {
        self.paths_missing.push(entry);
        if entry == "camera-control" {
            self.log.push(
                "the client's camera control was not found: ui.camera is not offered".to_owned(),
            );
        }
        if entry == "scene-drawn" {
            self.log.push(
                "the client's drawing of its interface was not hooked: overlay.arrow is not offered"
                    .to_owned(),
            );
        }
        if entry == "map-panel" {
            self.log
                .push("the client's map was not found: overlay.map is not offered".to_owned());
        }
        if entry == "radar-panel" {
            self.log
                .push("the client's radar was not found: overlay.radar is not offered".to_owned());
        }
        if entry == "game-viewport" {
            self.log.push(
                "the world's part of the screen was not found: overlay.world is not offered"
                    .to_owned(),
            );
        }
    }

    /// Read the game's tables (experience costs, vitals) from the data files in `dir`, away from
    /// the client's thread; the model takes them at a frame once they are in.
    pub fn read_tables(&mut self, dir: std::path::PathBuf) {
        self.game.read_tables(dir);
    }

    /// The game's tables from `store`, at once.
    pub fn use_tables(&mut self, store: &dereth_client_sdk::dat::RetailDatStore) {
        self.game.use_tables(store);
    }

    /// The test socket, when there is one.
    #[must_use]
    pub fn socket(&self) -> Option<&TestSocket> {
        self.socket.as_ref()
    }

    /// Whether a fault stopped the host.
    #[must_use]
    pub fn stopped(&self) -> bool {
        self.stopped
    }

    /// A test's depth probe under the interface each frame, or not.
    pub fn probe_depth(&mut self, on: bool) {
        self.windows.probe_depth(on);
    }

    /// A test's host, made from now on, runs its plugins unhurried: each call's time budget out
    /// of reach.
    pub fn unhurried(&mut self) {
        self.unhurried = true;
    }

    /// A line for the host's log.
    pub fn tell(&mut self, line: String) {
        self.log.push(line);
    }

    /// The plugins' windows, with the plugin host while it runs and the test socket when there is
    /// one.
    pub fn windows(
        &mut self,
    ) -> (
        &mut crate::ui::Windows,
        Option<&mut Host>,
        Option<&mut TestSocket>,
    ) {
        (&mut self.windows, self.host.as_mut(), self.socket.as_mut())
    }

    /// The game, as the client's messages have made it.
    #[must_use]
    pub fn game(&self) -> &Game {
        &self.game
    }

    /// The model of the game, to change.
    pub fn game_mut(&mut self) -> &mut Game {
        &mut self.game
    }

    fn step(&mut self, now: f64, read: Read, body_state: &dyn Fn(u32) -> Option<u32>) -> Work {
        let Read {
            screen,
            selected,
            slider,
            open_vendor,
            stance,
            body,
            options,
            game_time,
            last_input,
            dialogs,
            fellowship_box,
            window,
            sound_ready,
        } = read;
        self.dialogs = dialogs;
        self.fellowship_box = fellowship_box;
        self.idle = (last_input, game_time);
        // A test's client: the first frame in the world past the client's own idle limit, from the
        // frame after it entered (when its last input was set).
        if self.socket.is_some()
            && screen == Some(self.in_world)
            && self.logged_phase.as_deref() == Some("in_world")
        {
            if let (Some(l), Some(c), false) = (last_input, game_time, self.idle_past_said) {
                if c - l > IDLE_LIMIT {
                    self.idle_past_said = true;
                    self.log
                        .push(idle_line("past twenty minutes, in the world", self.idle));
                }
            }
        }
        // Whether the player moved the character since the last frame, by the client's own
        // movement keys.
        let player_input = std::mem::take(&mut self.player_moved);
        // The session first: the frame's messages; then the client's selection, which the player
        // may have changed.
        self.game.apply(now);
        let withdrawn = self.withdrawn_invitations();
        self.window_placed(window);
        if self.questions_shown {
            self.game.forget_plugins_questions();
        }
        // Who changed it: the player, where the client selected it while handling the player's
        // press; the client itself otherwise. A plugin's selection is the plugins' already, made
        // in the model as it was asked.
        let pressed = self.player_selected.take();
        if let Some(id) = selected {
            let by = match pressed {
                Some((p, true)) if p == id => SelectionSource::Mouse,
                Some((p, false)) if p == id => SelectionSource::Keyboard,
                _ => SelectionSource::Client,
            };
            self.game.selected(id, by);
        }
        // The client's stance, which its own stance changes keep and the server may not echo.
        if let Some(mode) = stance {
            self.game.stance(mode);
        }
        // The player's place and run lock as the client has them.
        self.game.body(body.0, body.1);
        // The physics states of the bodies the client simulates, which its animations change: a
        // door opens and closes by its motion alone, and only the client's body of it says so.
        self.game.client_bodies(&|id| body_state(id.0));
        self.game.travel_step(now, player_input);
        let told = self.game.take_travel_told();
        self.log.extend(told);
        // The character's options as the client keeps them, in the game only: elsewhere the client
        // may still hold another character's.
        if let Some((first, second)) = options.filter(|_| screen == Some(self.in_world)) {
            self.game.options(first, second);
        }
        // The client closed its vendor (its panel's close, or the player walked away): the model's
        // vendor is closed too, as the client tells the server nothing of it.
        if self.client_vendor.is_some_and(|v| v != 0) && open_vendor == Some(0) {
            self.game.vendor_closed();
            self.log.push("the client closed the vendor".to_owned());
        }
        if open_vendor.is_some() {
            self.client_vendor = open_vendor;
        }
        if let Some(told) = self.game.take_tables_told() {
            self.log.push(told);
        }
        let told = self.game.take_quests_told();
        self.log.extend(told);
        if let Some(t) = &self.peers_told {
            let told =
                std::mem::take(&mut *t.lock().unwrap_or_else(std::sync::PoisonError::into_inner));
            self.log.extend(told);
        }
        self.log_session(now);
        // A conformance run's requests: its cases' hosts, their steps and what came out.
        let live = LiveRead {
            read: dereth_client_sdk::plugins::live_world::Read {
                in_world: screen == Some(self.in_world) && self.game.world().player.is_some(),
                portal_space: self.game.facts().portal_space,
                body: body.0,
                autorun: body.1,
                stance,
                selected,
                open_vendor,
                options,
                attacking: self.game.attack_underway(),
                trade_open: {
                    let t = &self.game.world().trade;
                    t.open || t.partner.0 != 0
                },
                fellowship: self.game.world().fellowship.is_some(),
            },
            trade_panel: self
                .trade_panel
                .filter(|_| !self.paths_missing.contains(&"show-panel")),
            can_close_vendor: !self.paths_missing.contains(&"close-vendor"),
        };
        self.serve_conformance(now, &live);
        // The game's action map, for the player's keys, once the data files are read.
        match self.game.take_action_map() {
            Some(Ok(map)) => self
                .keys
                .use_catalogue(crate::keys::Catalogue::of_action_map(&map)),
            Some(Err(why)) => self.log.push(format!(
                "bindings: the game's action map was not read: bindings is not offered: {why}"
            )),
            None => {}
        }
        // While the data files are being opened the host waits, so that what it offers of the
        // game's data is known from its first frame; and so it does for the client's sound
        // device, which the client makes once its interface is up, until the character screen
        // (or the world, or a while), so that what it offers of sounds is known too.
        let sound_settled = sound_ready != Some(false)
            || screen == Some(self.character_list)
            || screen == Some(self.in_world)
            || self.first_frame.is_some_and(|f| now - f >= SOUND_WAIT);
        if self.host.is_none()
            && self.conformance.is_none()
            && !self.game.tables_pending()
            && sound_settled
        {
            let mut config = Host::config_with(
                !self.paths_missing.contains(&"camera-control"),
                !self.paths_missing.contains(&"scene-drawn"),
                !self.paths_missing.contains(&"game-viewport"),
                !self.paths_missing.contains(&"radar-panel"),
                !self.paths_missing.contains(&"map-panel"),
            );
            // What the host can't do is known before it is made.
            // Recipe queries only to a server that offered to answer them; none has yet.
            self.log.push(
                "craft.recipes: the server offered no recipe answers (the retail client does not ask for them)"
                    .to_owned(),
            );
            // The player's keys (`bindings`), where the client's key map was found and the game's
            // action map read.
            if self.keys.offered() {
                config.capabilities.push(HostCapability::Bindings);
            }
            // The plugins' sounds (`audio.play`), where the client has a sound device they can be
            // played on as its own interface sounds are.
            if sound_ready == Some(true) {
                config.capabilities.push(HostCapability::AudioPlay);
            } else {
                self.log.push(
                    "audio.play: not offered: the client has no sound device, or its sound was not all found"
                        .to_owned(),
                );
            }
            config.unavailable = actions::not_yet(self.recipes_offered);
            config.unavailable_now = self.missing.clone();
            if self.unhurried {
                config.limits.call_budget_ms = UNHURRIED_BUDGET_MS;
            }
            // The game's data (`game.data`), and its icons in the plugins' windows (`ui.icons`),
            // where the data files were read.
            let data = match self.game.game_data() {
                Some(Ok(data)) => {
                    config.capabilities.push(HostCapability::GameData);
                    config.capabilities.push(HostCapability::UiIcons);
                    Some(Box::new(data.clone()) as Box<dyn PluginGameData>)
                }
                Some(Err(why)) => {
                    self.log.push(format!(
                        "the game's data: data.landblock and data.cell are not offered: {why}"
                    ));
                    None
                }
                None => {
                    self.log.push(
                        "the game's data: data.landblock and data.cell are not offered: the data \
                         files were not read"
                            .to_owned(),
                    );
                    None
                }
            };
            let mut host = Host::kept_in(
                self.packages.clone(),
                config,
                self.folder.as_deref(),
                &self.offered,
                data,
            );
            self.log.extend(players_plugins(
                self.folder.as_deref(),
                &self.offered,
                &host.plugins().found(),
            ));
            // The bus between the player's clients on this machine, where it opens.
            if let Some(dir) = self.peers_dir.clone() {
                match crate::peers::open(&dir) {
                    Ok((bus, port)) => {
                        self.log.push(format!(
                            "peers: the bus between this machine's clients is in {}, this client at loopback port {port}",
                            dir.display()
                        ));
                        let telling = self.windows.probing().then(crate::peers::Telling::default);
                        self.peers_told.clone_from(&telling);
                        host.plugins_mut()
                            .set_peers(Box::new(crate::peers::Told::new(bus, telling)));
                    }
                    Err(e) => self.log.push(format!(
                        "peers: no bus between this machine's clients in {}: {e}",
                        dir.display()
                    )),
                }
            }
            self.host = Some(host);
        }
        let in_world = screen == Some(self.in_world);
        // The session's requests of the test socket, after the frame's messages.
        let mut ops = SessionOps {
            at_character_screen: screen == Some(self.character_list),
            in_world,
            characters: self
                .game
                .facts()
                .characters
                .iter()
                .map(|(id, name)| (id.0, name.clone()))
                .collect(),
            requests: Vec::new(),
            model: summary_json(&self.game, self.dialogs, self.fellowship_box),
        };
        let say = self
            .socket
            .as_mut()
            .map(|s| s.poll(&mut self.shown, &mut ops))
            .unwrap_or_default();
        // The test socket's session requests (enter, log off, a panel) are the client's to carry
        // out whether a plugin host runs or not.
        let (mut session, panels) = socket_session(&ops.requests);
        if ops.requests.contains(&SessionOp::Crash) {
            self.crash_asked = true;
        }
        if let Some(d) = ops.requests.iter().rev().find_map(|op| match *op {
            SessionOp::Display(d) => Some(d),
            _ => None,
        }) {
            self.display_asked = Some(d);
        }
        if let Some(drawn) = ops.requests.iter().rev().find_map(|op| match *op {
            SessionOp::ProbeDrawn(d) => Some(d),
            _ => None,
        }) {
            self.windows.probe_drawn(drawn);
            self.log.push(format!(
                "the depth probe {}, as the test asked",
                if drawn { "drawn" } else { "not drawn" }
            ));
        }
        // Before the host is made the frames run on alone, but for the test socket's requests.
        // Between a conformance run's cases there is no plugin host: the frames run on alone, but
        // for the test socket's requests and what making the live world ready asks of the client.
        let Some(host) = self.host.as_mut() else {
            let (outs, said, keys) = self
                .conformance
                .as_mut()
                .map(|c| {
                    (
                        std::mem::take(&mut c.outs),
                        std::mem::take(&mut c.say),
                        std::mem::take(&mut c.keys),
                    )
                })
                .unwrap_or_default();
            let mut say = say;
            say.extend(said);
            let mut actions = panels;
            actions.extend(outs);
            self.session_asked(&session);
            return Work {
                say,
                session,
                actions,
                keys,
                withdrawn,
                touch: self.touch.take(),
                ..Work::default()
            };
        };
        // The server offered to answer recipe queries: offered from now on.
        if !self.recipes_offered && self.game.recipes_offered() {
            self.recipes_offered = true;
            self.actions_told = false;
            host.plugins_mut().offer(HostCapability::CraftRecipes);
            self.log
                .push("craft.recipes: offered, as the server answers recipe queries".to_owned());
        }
        if !self.actions_told {
            self.actions_told = true;
            host.plugins_mut()
                .set_unavailable(actions::not_yet(self.recipes_offered), self.missing.clone());
        }
        let typed = self.claims.take();
        self.game.keep_messages(host.wants_messages());
        let since = self.game.take_since();
        if now <= self.log_outcomes_until {
            for o in &since.outcomes {
                self.log.push(format!("answer: {o:?}"));
            }
        }
        let view = self.game.view();
        let places = self.game.places();
        let screen_seen = window.map(|w| ScreenFacts {
            foreground: w.foreground,
            minimized: w.minimized,
            width: w.width,
            height: w.height,
            ..ScreenFacts::default()
        });
        // The area the plugins' windows of their own drawing are drawn in: the client's frame, or
        // under a conformance run the runner's own screen, as its cases expect.
        let area = if self.conformance.is_some() {
            Some(crate::immediate::CONFORMANCE_SCREEN)
        } else {
            self.windows.screen_size()
        };
        if let Some((w, h)) = area {
            host.plugins_mut()
                .set_immediate_screen(f64::from(w), f64::from(h), 1.0);
        }
        // With a test's depth probe, what the plugins' share of a frame with commands typed in it
        // cost: the host's frame, the commands' entries among it.
        let began = std::time::Instant::now();
        let mut frame = host.frame(
            now,
            &typed,
            Seen {
                facts: self.game.facts(),
                world: self.game.world(),
                view: &view,
                places: &places,
                world_name: self.game.world_name(),
                account: self.game.account(),
                chat: &since.chat,
                outcomes: &since.outcomes,
                messages: &since.messages,
                player_input,
                server_time: game_time,
                screen: screen_seen.as_ref(),
                travel: Some(self.game.travel()),
            },
        );
        if self.windows.probing() && !typed.is_empty() {
            let verbs: Vec<String> = typed.iter().map(|c| format!("/{}", c.verb)).collect();
            self.log.push(format!(
                "plugins: the host's frame with {} took {:.2} ms",
                verbs.join(", "),
                began.elapsed().as_secs_f64() * 1000.0
            ));
        }
        // With a test's depth probe, what each open window's lists show, told as it changes.
        if self.windows.probing() {
            for (plugin, _, w) in host.plugins().windows() {
                if !w.open {
                    continue;
                }
                for (list, rows) in list_rows(&w.tree) {
                    let key = (plugin.clone(), list);
                    if self.lists_told.get(&key) != Some(&rows) {
                        self.log
                            .push(format!("ui: look: {} list {}: {rows}", key.0, key.1));
                        self.lists_told.insert(key, rows);
                    }
                }
            }
        }
        // What the plugins' own windows copied goes on the clipboard, the last of it; under a
        // conformance run it waits for the case's outcome.
        if self.conformance.is_none() {
            if let Some(text) = host.plugins_mut().take_immediate_copies().pop() {
                crate::immediate::copy(&text);
            }
        }
        if let Some(v) = frame.verbs {
            self.claims.set_verbs(v);
        }
        session.extend(frame.session);
        self.session_asked(&session);
        self.game.travel_requests(std::mem::take(&mut frame.travel));
        // The plugins' journey's steps, carried out as the plugins' own actions and movements,
        // after theirs; its recall commands said in the chat.
        let mut travel_said = Vec::new();
        for c in self.game.take_travel_commands() {
            match actions::travel_out(c) {
                Some(actions::TravelOut::Ui(r)) => {
                    frame.requests.push(r);
                    frame.request_marks.push(None);
                }
                Some(actions::TravelOut::Nav(n)) => frame.nav.extend(n),
                Some(actions::TravelOut::Say(text)) => travel_said.push(text),
                None => {}
            }
        }
        self.held.extend(frame.lines);
        let print = if screen == Some(self.in_world) {
            std::mem::take(&mut self.held)
        } else {
            Vec::new()
        };
        let asked = Asked::of(&frame.requests);
        // The lines the plugins send in the chat on the player's behalf (`chat.say`,
        // `chat.command`, the quest list's ask), held to the plugin's chat allowance by the host,
        // said as the client says a line.
        let say_for_plugins: Vec<String> = frame
            .requests
            .iter()
            .filter_map(|r| match r {
                dereth_client_sdk::contract::UiRequest::ChatLineOnBehalf { text, .. } => {
                    Some(text.clone())
                }
                _ => None,
            })
            .collect();
        let mut actions = panels;
        actions.extend(asked.selects.iter().map(|id| Out::Select(id.0)));
        if asked.close_vendor && !self.paths_missing.contains(&"close-vendor") {
            actions.push(Out::CloseVendor);
        }
        if asked.stop_attack {
            actions.push(Out::StopAttack);
        }
        actions.extend(
            asked
                .options
                .iter()
                .map(|&(option, on)| Out::SetOption { option, on }),
        );
        // A stance change goes to the client's own at once, which waits until the character
        // stands ready as the stance key's does; the stance is the one the toggle goes to now.
        if asked.combat_toggle {
            match self.game.toggled_stance() {
                Ok(mode) => actions.push(Out::CombatMode(mode)),
                Err(why) => self.log.push(format!("stance not changed: {why}")),
            }
        }
        let paths = Paths {
            slider,
            selected: selected.filter(|&id| id != 0).map(ObjectId),
            missing: self.paths_missing.clone(),
            trade_panel: self.trade_panel,
        };
        for r in self.game.interact(frame.requests, frame.request_marks, now) {
            let game = &self.game;
            match actions::route(&r, &asked, &paths, |id| game.stack_of(id)) {
                Some(out) => actions.push(out),
                // What the client's own paths send for themselves (the swing, the stance, the
                // stop) is no refusal, and isn't logged.
                None if actions::clients_own(&r) => {}
                None if self.not_sent_logged < MAX_NOT_SENT_LINES => {
                    self.not_sent_logged += 1;
                    self.log
                        .push(format!("request not sent: {}", actions::kind(&r)));
                }
                None => {}
            }
        }
        // An attack goes to the client's own when Dereth's own step took it (it charges or has
        // sent it): where Dereth's checks refuse it (no combat stance, no attackable target, not
        // standing ready), the client isn't asked, and the plugin hears it refused.
        if let Some((height, power)) = asked.attack {
            if self.game.attack_underway() {
                actions.push(Out::Attack { height, power });
            } else {
                self.log
                    .push("attack not taken: Dereth's own checks refused it".to_owned());
            }
        }
        // The plugins' movements, as the client's own movement keys, run lock and jump take them.
        // A turn in place ends when the client faces its heading; the run lock asked for in the
        // meantime waits until it all but does, and the rest of the turn is set at once.
        if let Some((heading, since)) = self.turning {
            let off = body.0.map(|p| off_heading(&p, heading));
            if off.is_some_and(|o| o <= TURNED) || now - since > TURN_SECS {
                self.turning = None;
                if let Some(on) = self.run_lock_held.take() {
                    actions.push(Out::Autorun(on));
                }
            } else if self.run_lock_held.is_some() && off.is_some_and(|o| o <= FACED_WITHIN) {
                self.finish_turn(body.0, &mut actions);
            }
        }
        // A leap's flight in the log, a line each time the client has moved the body, with its
        // velocity since the last; until it lands, a few seconds pass or enough lines are written.
        if let (Some(f), Some(p)) = (self.flight.as_mut(), body.0) {
            let (last, at) = f.last;
            if p != last && now > at {
                #[allow(clippy::cast_possible_truncation)] // a frame's seconds
                let dt = (now - at) as f32;
                let (o, l) = (p.frame.origin, last.frame.origin);
                let (vx, vy, vz) = ((o.x - l.x) / dt, (o.y - l.y) / dt, (o.z - l.z) / dt);
                f.risen |= o.z > f.from_z + LEAP_RISEN;
                let landed = f.risen && o.z <= f.from_z + LEAP_RISEN && vz <= 0.0;
                self.log.push(format!(
                    "{} at {:08X} {:.2} {:.2} {:.2}, velocity {vx:.2} {vy:.2} {vz:.2} m/s",
                    if landed { "landed" } else { "in the air" },
                    p.cell.0,
                    o.x,
                    o.y,
                    o.z
                ));
                f.last = (p, now);
                f.lines += 1;
                if landed || f.lines >= FLIGHT_LINES {
                    self.flight = None;
                }
            }
        }
        if self.flight.as_ref().is_some_and(|f| now > f.until) {
            self.flight = None;
        }
        // A leap off the ground (its body risen) or long enough asked: the controls held through it
        // are let go now.
        if let Some((since, from)) = self.leaping {
            let risen = body
                .0
                .zip(from)
                .is_some_and(|(p, z)| p.frame.origin.z > z + LEAP_RISEN);
            if risen || now - since >= LEAP_LEAVES_WITHIN {
                self.leaping = None;
                actions.append(&mut self.held_through_leap);
            }
        }
        for r in &frame.nav {
            let out = actions::nav_out(r);
            // A control pressed while the client still turns in place, all but faced (a plugin's
            // jump faces its heading, then charges): the rest of the turn set at once first, as
            // the press ends the client's turn where it is.
            if matches!(
                out,
                Some(Out::ChargeJump | Out::Motion { on: true, .. } | Out::Walk(true))
            ) {
                self.finish_turn(body.0, &mut actions);
            }
            match out {
                // The leap: its controls held until the character is off the ground.
                Some(Out::Jump) => {
                    self.leaping = Some((now, body.0.map(|p| p.frame.origin.z)));
                    if let Some(p) = body.0 {
                        self.flight = Some(Flight {
                            until: now + FLIGHT_LOGGED_FOR,
                            last: (p, now),
                            from_z: p.frame.origin.z,
                            risen: false,
                            lines: 0,
                        });
                    }
                    actions.push(Out::Jump);
                }
                Some(out @ (Out::Motion { on: false, .. } | Out::Walk(false)))
                    if self.leaping.is_some() =>
                {
                    self.held_through_leap.push(out);
                }
                // A control pressed again while its letting go waits: it stays held.
                Some(out @ (Out::Motion { on: true, .. } | Out::Walk(true)))
                    if self.leaping.is_some() =>
                {
                    let again = |o: &Out| match (o, &out) {
                        (Out::Motion { motion: a, .. }, Out::Motion { motion: b, .. }) => a == b,
                        (Out::Walk(_), Out::Walk(_)) => true,
                        _ => false,
                    };
                    self.held_through_leap.retain(|o| !again(o));
                    actions.push(out);
                }
                // The walk key where the client's was not found: not carried out.
                Some(Out::Walk(_)) if self.paths_missing.contains(&"hold-walk-key") => {
                    self.log.push(format!("movement not carried out: {r:?}"));
                }
                Some(Out::Face(h)) => {
                    self.turning = Some((h, now));
                    actions.push(Out::Face(h));
                }
                Some(Out::Autorun(true)) if self.turning.is_some() => {
                    self.run_lock_held = Some(true);
                }
                Some(Out::Autorun(false)) => {
                    self.run_lock_held = None;
                    actions.push(Out::Autorun(false));
                }
                Some(out) => actions.push(out),
                None => self.log.push(format!("movement not carried out: {r:?}")),
            }
        }
        // The plugins' camera controls, as the client's camera keys work them.
        for &(key, on) in &frame.camera {
            if self.paths_missing.contains(&"camera-control") {
                self.log.push(format!("camera not worked: {key:?} {on}"));
            } else {
                actions.push(Out::Camera { key, on });
            }
        }
        let mut say = say;
        say.append(&mut travel_said);
        // A conformance case's record of what the host carried out of its plugins' movements, and
        // what the host keeps across the live world's cases.
        let mut keys = Vec::new();
        if let Some(c) = self.conformance.as_mut() {
            for out in &actions {
                c.kept.carried_out(out);
                if let Some(case) = c.case.as_mut() {
                    case.moves.carried_out(out, now);
                }
            }
            actions.append(&mut c.outs);
            say.append(&mut c.say);
            keys.append(&mut c.keys);
        }
        if !actions.is_empty() {
            self.log_outcomes_until = now + LOG_OUTCOMES_FOR;
        }
        self.watching_messages = self.messages_logged && now <= self.log_outcomes_until;
        Work {
            say,
            say_for_plugins,
            print,
            session,
            actions,
            keys,
            answered: self.boxes_to_close(now),
            withdrawn,
            touch: self.touch.take(),
            sounds: std::mem::take(&mut frame.sounds),
        }
    }

    /// The fellowship invitations the server took back since the last frame, by number, whose game
    /// box is to close now (the client fix `fellowship-withdrawal`; none while it is off). The
    /// client closes its other boxes itself. Each is matched by its number alone, so the server's
    /// word to an inviter that their own invitation ended touches no box of theirs.
    fn withdrawn_invitations(&mut self) -> Vec<u32> {
        let taken_back = self.game.take_confirmation_aborts();
        if !self.fellowship_withdrawal {
            return Vec::new();
        }
        taken_back
            .into_iter()
            .filter(|&(kind, _)| kind == FELLOWSHIP)
            .map(|(_, context)| context)
            .collect()
    }

    /// The questions a plugin answered whose game box is to close now: each once the client's own
    /// box for it is up (the answer can come first, in the frame the question arrives, before the
    /// client has made its box); one whose box hasn't come within [`BOX_WAIT`] is dropped, and
    /// said. The boxes of questions ended otherwise (by the player or the server) are forgotten.
    fn boxes_to_close(&mut self, now: f64) -> Vec<(i32, u32)> {
        for q in self.game.take_question_dismissals() {
            self.awaiting_box.push((q, now + BOX_WAIT));
        }
        let mut ready = Vec::new();
        let (boxes, log) = (&mut self.boxes, &mut self.log);
        self.awaiting_box.retain(|&(q, until)| {
            if let Some(i) = boxes.iter().position(|&b| b == q) {
                boxes.remove(i);
                ready.push(q);
                false
            } else if now > until {
                log.push(format!(
                    "question {} (kind {}): answered by a plugin; the client's box never came",
                    q.1, q.0
                ));
                false
            } else {
                true
            }
        });
        let questions = &self.game.world().character_questions;
        self.boxes.retain(|&(kind, context)| {
            questions
                .get(context)
                .is_some_and(|q| q.confirmation_type == kind)
        });
        ready
    }

    /// The client's turn in place, all but faced ([`FINISH_WITHIN`]), finished at once: the rest of
    /// it set (`set-heading`), and the run lock held back for it let go. A turn further off goes
    /// on as it is.
    fn finish_turn(&mut self, body: Option<Position>, actions: &mut Vec<Out>) {
        let Some((heading, _)) = self.turning else {
            return;
        };
        let Some(off) = body.map(|p| off_heading(&p, heading)) else {
            return;
        };
        if off > FINISH_WITHIN {
            return;
        }
        self.turning = None;
        self.log.push(format!(
            "turn to {heading:.1} finished at once, {off:.1} short"
        ));
        actions.push(Out::Heading(heading));
        if let Some(on) = self.run_lock_held.take() {
            actions.push(Out::Autorun(on));
        }
    }

    /// The client was asked to enter the world or leave it: the session's model goes with it.
    fn session_asked(&mut self, session: &[SessionRequest]) {
        for r in session {
            match r {
                SessionRequest::LogOn(id) => self.game.entering(*id),
                SessionRequest::LogOff | SessionRequest::Quit => self.game.leaving(),
            }
        }
    }

    /// The host's log: the end of the message log, the session's phase when it changed, and the
    /// character list as read when it changed (names only).
    fn log_session(&mut self, now: f64) {
        let first = *self.first_frame.get_or_insert(now);
        if self.logging_messages && now - first >= LOG_MESSAGES_FOR {
            self.logging_messages = false;
            self.log.push(format!(
                "messages: no longer logged ({LOG_MESSAGES_FOR} seconds after the first frame)"
            ));
        }
        let phase = self.game.facts().phase.name().to_owned();
        if self.logged_phase.as_deref() != Some(phase.as_str()) {
            self.log.push(format!("session: {phase}"));
            // A test's client: what its own log-off of an idle character goes by, as it enters.
            // A test's client gets no key, button or mouse move, so its own log-off of an idle
            // character would take it out at once: its last input is set to now, as a player's
            // first touch would, at the end of this frame.
            if self.socket.is_some() && phase == "in_world" {
                self.log.push(idle_line("in the world", self.idle));
                self.touch = self.idle.1;
            }
            self.logged_phase = Some(phase);
        }
        let names: Vec<String> = self
            .game
            .facts()
            .characters
            .iter()
            .map(|(_, n)| n.clone())
            .collect();
        if names != self.logged_characters {
            self.log.push(format!("characters: {}", names.join(", ")));
            self.logged_characters = names;
        }
    }

    /// A conformance run's requests at this frame: an advance answered once its time has come
    /// (and the case's host has run a frame since it was made), then the next request taken, if
    /// any. The runner waits for each answer; the frame never waits for the runner. `live` is what
    /// the frame read of the client for a live world.
    fn serve_conformance(&mut self, now: f64, live: &LiveRead) {
        let Some(c) = self.conformance.as_mut() else {
            return;
        };
        if self.host.is_some() {
            if let Some(case) = c.case.as_mut() {
                case.frames = case.frames.saturating_add(1);
                case.clock.set(case.frames);
            }
        }
        // The live world made ready, a step a frame; nothing else is taken meanwhile.
        if let Some((mut ready, reply)) = c.live.take() {
            match ready.step(now, live, &mut c.kept, &mut c.outs, &mut c.say) {
                LiveStep::Working => c.live = Some((ready, reply)),
                LiveStep::Ready => {
                    self.log
                        .push(format!("conformance: ready at {}", ready.spot.name));
                    let _ = reply.send(Answer::Done);
                }
                LiveStep::Failed(why) => {
                    self.log.push(format!("conformance: no live world: {why}"));
                    let _ = reply.send(Answer::Failed(FixtureError::Failed(why)));
                }
            }
            return;
        }
        if let Some((to, _)) = &c.waiting {
            let ready = c
                .case
                .as_ref()
                .is_some_and(|k| k.frames >= 1 && k.started.is_some_and(|s| now - s >= *to));
            if !ready {
                return;
            }
            if let Some((_, reply)) = c.waiting.take() {
                let _ = reply.send(Answer::Done);
            }
        }
        let Ok((op, reply)) = c.from_runner.try_recv() else {
            return;
        };
        // The case's host, made at the first request that needs it. It offers the game's data:
        // the client's own where its data files were read, else none, and a case's record still
        // being read where it says.
        let mut base = Host::config_with(
            !self.paths_missing.contains(&"camera-control"),
            !self.paths_missing.contains(&"scene-drawn"),
            !self.paths_missing.contains(&"game-viewport"),
            !self.paths_missing.contains(&"radar-panel"),
            !self.paths_missing.contains(&"map-panel"),
        );
        base.capabilities.push(HostCapability::GameData);
        let live = self.game.game_data().and_then(Result::ok).cloned();
        let host = &mut self.host;
        let mut made = |case: &mut Case| -> Result<(), String> {
            if host.is_none() {
                let data = live.clone().map(|d| Box::new(d) as Box<dyn PluginGameData>);
                *host = Some(case_host(case, base.clone(), data)?);
                case.started = Some(now);
                case.frames = 0;
                case.clock.set(0);
            }
            Ok(())
        };
        let failed = |why: String| Answer::Failed(FixtureError::Failed(why));
        let answer = match op {
            Op::Describe => Some(Answer::Described(Box::new(crate::conformance::describe(
                &base,
                !self.paths_missing.contains(&"player-moved"),
            )))),
            Op::Begin(config) => {
                *host = None;
                c.case = Some(Case {
                    config,
                    packages: Vec::new(),
                    started: None,
                    frames: 0,
                    clock: std::rc::Rc::default(),
                    moves: Moves::default(),
                });
                self.windows = crate::ui::Windows::default();
                self.claims = Claims::default();
                self.actions_told = false;
                Some(Answer::Done)
            }
            Op::Load(package) => match c.case.as_mut() {
                None => Some(failed("a plugin loaded before a case began".to_owned())),
                Some(case) => {
                    let id = package
                        .manifest()
                        .map(|m| m.id.to_string())
                        .unwrap_or_default();
                    match host.as_mut() {
                        Some(h) => h.plugins_mut().request_load(package),
                        None => case.packages.push(package),
                    }
                    Some(Answer::Loaded(id))
                }
            },
            Op::Live(ground) => match (c.case.as_ref(), Live::for_ground(ground)) {
                (None, _) => Some(failed("a live world before a case began".to_owned())),
                (Some(_), None) => Some(failed(format!(
                    "no clear spot of this host's has {ground} metres of ground"
                ))),
                (Some(_), Some(ready)) => {
                    // A turn the last case left, the run lock it held back and a leap's held
                    // controls end with it (the making-ready lets go of every control).
                    self.turning = None;
                    self.run_lock_held = None;
                    self.leaping = None;
                    self.held_through_leap.clear();
                    c.live = Some((ready, reply.clone()));
                    None
                }
            },
            Op::Advance(to) => match c.case.as_mut().map(&mut made) {
                None => Some(failed("an advance before a case began".to_owned())),
                Some(Err(e)) => Some(failed(e)),
                Some(Ok(())) => {
                    c.waiting = Some((to, reply.clone()));
                    None
                }
            },
            Op::Input(input) => match c.case.as_mut().map(&mut made) {
                None => Some(failed("a step before a case began".to_owned())),
                Some(Err(e)) => Some(failed(e)),
                Some(Ok(())) => match input {
                    crate::conformance::Input::Say(line) => {
                        // As a line entered in the chat bar: a plugin's command when one claims it.
                        let _ = self.claims.claim(&line);
                        Some(Answer::Done)
                    }
                    // The player's own movement: their key, through the client's own handler of
                    // the movement keys at this frame, which the next frame's plugins hear of.
                    crate::conformance::Input::PlayerMoves => {
                        c.keys.push((crate::conformance::PLAYER_MOVES_KEY, true));
                        Some(Answer::Done)
                    }
                    other => match host.as_mut() {
                        Some(h) => match other.take(h.plugins_mut()) {
                            Ok(()) => Some(Answer::Done),
                            Err(e) => Some(failed(e)),
                        },
                        None => Some(failed("no host for the case".to_owned())),
                    },
                },
            },
            Op::Collect(plugin) => match (host.as_mut(), c.case.as_ref()) {
                (Some(h), Some(case)) => {
                    let notes = h.plugins_mut().take_notes();
                    let copied = h.plugins_mut().take_immediate_copies();
                    let mut out =
                        crate::conformance::collect(h.plugins(), &plugin, &notes, &case.moves);
                    out.copied = copied;
                    Some(Answer::Collected(Box::new(out)))
                }
                _ => Some(failed(
                    "nothing to collect: the case's host was never made".to_owned(),
                )),
            },
            Op::End => {
                *host = None;
                c.case = None;
                c.waiting = None;
                self.windows = crate::ui::Windows::default();
                self.claims = Claims::default();
                self.actions_told = false;
                Some(Answer::Done)
            }
        };
        if let Some(a) = answer {
            let _ = reply.send(a);
        }
    }

    fn stop(&mut self) {
        self.stopped = true;
        self.claims = Claims::default();
        self.host = None;
        self.held = vec![Line {
            text: STOPPED.to_owned(),
            chat_type: SYSTEM,
        }];
    }
}

/// How far, in degrees either way, the body faces from `heading`.
fn off_heading(p: &Position, heading: f32) -> f32 {
    let d = crate::game::heading_of(p.frame.rotation) - heading;
    ((d + 540.0).rem_euclid(360.0) - 180.0).abs()
}

/// The test socket's session requests, as the client carries them out: entering and leaving the
/// world, and the panels shown or hidden.
fn socket_session(requests: &[SessionOp]) -> (Vec<SessionRequest>, Vec<Out>) {
    let mut panels = Vec::new();
    let session = requests
        .iter()
        .filter_map(|op| match *op {
            SessionOp::Enter(id) => Some(SessionRequest::LogOn(ObjectId(id))),
            SessionOp::Logout => Some(SessionRequest::LogOff),
            SessionOp::Quit => Some(SessionRequest::Quit),
            SessionOp::Panel { panel, shown } => {
                panels.push(Out::Panel { panel, shown });
                None
            }
            SessionOp::Display(_) | SessionOp::Crash | SessionOp::ProbeDrawn(_) => None,
        })
        .collect();
    (session, panels)
}

/// The host's log lines on the player's plugins as it starts them: the settings folder they and
/// what the player enabled are kept in (the one the Dereth client keeps its own in), the
/// launcher's installs it offers, and each plugin it found there, on or off.
#[must_use]
pub fn players_plugins(
    folder: Option<&Path>,
    offered: &[std::path::PathBuf],
    found: &[dereth_client_sdk::plugins::FoundInfo],
) -> Vec<String> {
    let mut lines = vec![match folder {
        Some(f) => format!("plugins: the player's plugins are in {}", f.display()),
        None => "plugins: no settings folder, so none of the player's plugins is found".to_owned(),
    }];
    lines.push(if offered.is_empty() {
        "plugins: the launcher offers none".to_owned()
    } else {
        let listed: Vec<String> = offered.iter().map(|p| p.display().to_string()).collect();
        format!("plugins: the launcher offers {}", listed.join(", "))
    });
    lines.extend(found.iter().map(|f| {
        format!(
            "plugins: found {} {} ({}), {}",
            f.name,
            f.version,
            f.id,
            if f.on { "on" } else { "off" }
        )
    }));
    lines
}

fn lock(m: &Mutex<Option<Hooks>>) -> MutexGuard<'_, Option<Hooks>> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// One frame at `now` (seconds on the caller's steady clock).
pub fn on_frame(hooks: &Mutex<Option<Hooks>>, client: &mut dyn Client, now: f64) {
    let screen = client.screen();
    let read = Read {
        screen,
        selected: client.selected(),
        slider: client.split_slider(),
        open_vendor: client.open_vendor(),
        stance: client.stance(),
        body: client.body(),
        options: client.player_options(),
        game_time: client.game_time(),
        last_input: client.last_input(),
        dialogs: client.open_dialogs(),
        fellowship_box: client.fellowship_box(),
        window: client.window(),
        sound_ready: client.sound().map(|s| s.ready()),
    };
    let mut work = {
        let mut held = lock(hooks);
        let Some(h) = held.as_mut() else {
            return;
        };
        if h.stopped {
            // Only the line that says so is left to show.
            let print = if screen == Some(h.in_world) {
                std::mem::take(&mut h.held)
            } else {
                Vec::new()
            };
            Work {
                print,
                ..Work::default()
            }
        } else {
            let body_state = |id: u32| client.body_state(id);
            match catch_unwind(AssertUnwindSafe(|| h.step(now, read, &body_state))) {
                Ok(w) => w,
                Err(_) => {
                    h.stop();
                    Work::default()
                }
            }
        }
    };
    let sounds = std::mem::take(&mut work.sounds);
    // The host's own calls: an action of the movement keys any of them gives the client's handler
    // of the keys is the host's, not the player's.
    let own = OwnCalls::begin(hooks);
    for line in &work.say {
        client.say(line);
    }
    // A plugin's line is never a command, even one a plugin claimed after it was sent.
    if !work.say_for_plugins.is_empty() {
        if let Some(h) = lock(hooks).as_mut() {
            h.saying_for_plugins = true;
        }
        for line in &work.say_for_plugins {
            client.say(line);
        }
        if let Some(h) = lock(hooks).as_mut() {
            h.saying_for_plugins = false;
        }
    }
    for r in &work.session {
        if matches!(r, SessionRequest::LogOff | SessionRequest::Quit) {
            if let Some(h) = lock(hooks).as_mut() {
                h.log
                    .push("session: the host asks the client to log the character off".to_owned());
            }
        }
        match r {
            SessionRequest::LogOn(id) => client.enter(id.0),
            SessionRequest::LogOff => client.leave(false),
            // Logged off first, the client ending once the character is off.
            SessionRequest::Quit => {
                let in_world = lock(hooks)
                    .as_ref()
                    .is_some_and(|h| screen == Some(h.in_world));
                if in_world {
                    client.leave(false);
                }
                if let Some(h) = lock(hooks).as_mut() {
                    h.quitting = true;
                }
            }
        }
    }
    // A plugin answered a question put to the character: its answer went out through the
    // client's sender, and the game's own box for it closes the client's own way, as when the
    // server takes a question back.
    for &(kind, context) in &work.answered {
        let closed = u32::try_from(kind).is_ok_and(|k| client.take_back_question(k, context));
        let line = if closed {
            format!("question {context} (kind {kind}): answered by a plugin, the game's box closed")
        } else {
            format!(
                "question {context} (kind {kind}): answered by a plugin; the game's box stays (the client's take-back was not found)"
            )
        };
        if let Some(h) = lock(hooks).as_mut() {
            h.log.push(line);
        }
    }
    // The client fix `fellowship-withdrawal`: the server took a fellowship invitation back, and
    // the game's box for it, which the client leaves up, closes the client's own way with nothing
    // sent. The client closes it only while its box is that invitation's.
    for &context in &work.withdrawn {
        if client.take_back_question(FELLOWSHIP.unsigned_abs(), context) {
            if let Some(h) = lock(hooks).as_mut() {
                h.log.push(format!(
                    "question {context} (kind {FELLOWSHIP}): taken back by the server, the game's box closed"
                ));
            }
        }
    }
    // A test's client entering the world: its last input set to the game's clock, as a player's
    // first touch would.
    if let Some(t) = work.touch {
        let line = if client.set_last_input(t) {
            format!("idle: a test's client entered the world; its last key, button or mouse move set to the game's clock, {t:.3} s")
        } else {
            "idle: a test's client entered the world; its last key, button or mouse move was not set (the client's input handler was not found)".to_owned()
        };
        if let Some(h) = lock(hooks).as_mut() {
            h.log.push(line);
        }
    }
    // A quit asked for ends the client once no character is in the world.
    let end = lock(hooks).as_mut().is_some_and(|h| {
        let due = h.quitting && screen != Some(h.in_world);
        h.quitting &= !due;
        due
    });
    if end {
        client.end_client();
    }
    // The client fix `close-on-disconnect`: the client ended, as its own close does, a while into
    // the screen it shows when its server is gone.
    let close = lock(hooks)
        .as_mut()
        .is_some_and(|h| h.disconnect_due(screen, now));
    if close {
        client.end_client();
    }
    // A test's crash, through the test socket: the frame's lines written first.
    let crash = lock(hooks)
        .as_mut()
        .is_some_and(|h| std::mem::take(&mut h.crash_asked));
    if crash {
        client.crash();
    }
    // A test's change of the client's display, through the test socket.
    let display = lock(hooks).as_mut().and_then(|h| h.display_asked.take());
    if let Some(size) = display {
        let done = client.force_display(size);
        if let Some(h) = lock(hooks).as_mut() {
            let to = size.map_or_else(
                || "the player's own size".to_owned(),
                |(w, h)| format!("{w}x{h}"),
            );
            h.log.push(if done {
                format!("the display changed to {to}, as the test asked")
            } else {
                format!("the display could not be changed to {to}")
            });
        }
    }
    // The client fix `view-fit`: the 3D view put back after a display shrink the host saw.
    let due = lock(hooks)
        .as_mut()
        .is_some_and(|h| h.view_fit_due(screen, now));
    if due {
        let seen = client.world_view();
        let back = lock(hooks)
            .as_mut()
            .and_then(|h| catch_unwind(AssertUnwindSafe(|| h.view_fit_seen(seen, now))).ok()?);
        if let Some(view) = back {
            let done = client.fit_world_view(view);
            if let Some(h) = lock(hooks).as_mut() {
                h.log.push(if done {
                    format!("view fit: the 3D view put back to {view}")
                } else {
                    format!("view fit: the 3D view could not be put back to {view}")
                });
            }
        }
    }
    // Where the client has the player as the frame began: each movement's line says it, so a log
    // shows how far and which way the character went between a control's press and its release.
    let at = read.body.0.map_or_else(String::new, |p| {
        format!(
            " at {:08X} {:.2} {:.2} {:.2} heading {:.1}",
            p.cell.0,
            p.frame.origin.x,
            p.frame.origin.y,
            p.frame.origin.z,
            crate::game::heading_of(p.frame.rotation)
        )
    });
    let sent: Vec<String> = work
        .actions
        .iter()
        .map(|out| match out {
            Out::Select(id) => {
                client.select(*id);
                format!("selected {id:#010x}")
            }
            Out::Use(id) => {
                client.use_object(*id);
                format!("used {id:#010x}")
            }
            Out::Examine(id) => {
                client.examine(*id);
                format!("examined {id:#010x}")
            }
            Out::Put {
                item,
                container,
                slot,
            } => {
                client.put_in(*item, *container, *slot);
                format!("put {item:#010x} in {container:#010x} at {slot}")
            }
            Out::Drop(item) => {
                client.drop_item(*item);
                format!("dropped {item:#010x}")
            }
            Out::Merge { from, to } => {
                client.merge(*from, *to);
                format!("merged {from:#010x} into {to:#010x}")
            }
            Out::CloseVendor => {
                client.close_vendor();
                "closed the vendor".to_owned()
            }
            Out::Panel { panel, shown } => {
                client.show_panel(*panel, *shown);
                format!("panel {panel} shown {shown}")
            }
            Out::CombatMode(mode) => {
                client.set_combat_mode(*mode);
                format!("stance {mode}")
            }
            Out::Attack { height, power } => {
                client.attack(*height, *power);
                format!("attack at height {height}, power {power}")
            }
            Out::StopAttack => {
                client.stop_attack();
                "stopped the attack".to_owned()
            }
            Out::Cast(spell) => {
                client.cast(*spell);
                format!("cast {spell}")
            }
            Out::Face(h) => {
                client.turn_to(*h);
                format!("turn to {h:.1}{at}")
            }
            // Steering while running sets the heading every frame: not logged.
            Out::Heading(h) => {
                client.set_heading(*h);
                String::new()
            }
            Out::Autorun(on) => {
                client.set_autorun(*on);
                format!("run lock {on}{at}")
            }
            Out::Motion { motion, on } => {
                client.hold_motion(*motion, *on);
                format!("motion {motion:#010x} {on}{at}")
            }
            Out::Camera { key, on } => {
                client.camera_control(key.action().0, *on);
                format!("camera {} {on}", key.name())
            }
            Out::Walk(on) => {
                client.hold_walk(*on);
                format!("walk key {on}{at}")
            }
            Out::ChargeJump => {
                client.charge_jump();
                format!("jump charging{at}")
            }
            Out::Jump => {
                client.jump();
                format!("jump{at}")
            }
            Out::PutDownJump => {
                client.put_down_jump();
                format!("jump put down{at}")
            }
            Out::SetOption { option, on } => {
                client.set_option(*option, *on);
                format!("option {option} {on}")
            }
            Out::Send(r) => match actions::send(client, r) {
                Sent::Went(n) => format!("action sent: {} as {n}: {r:?}", actions::kind(r)),
                Sent::Refused => format!("action refused by the client: {}", actions::kind(r)),
                Sent::NotEncoded => format!("action not encoded: {}", actions::kind(r)),
            },
        })
        .collect();
    drop(own);
    // A conformance case's player, by the client's own handler of the movement keys: the player's,
    // as their own key's would be.
    let mut sent = sent;
    for &(action, pressed) in &work.keys {
        client.press_movement_key(action, pressed);
        sent.push(format!(
            "the player's movement key {action:#04x} {}{at}",
            if pressed { "pressed" } else { "let go" }
        ));
    }
    let mut not_shown = Vec::new();
    let mut shown = Vec::new();
    for line in work.print {
        if client.print(&line.text, line.chat_type) {
            shown.push(line.text);
        } else {
            not_shown.push(line);
        }
    }
    if let Some(h) = lock(hooks).as_mut() {
        h.shown.extend(shown);
        not_shown.append(&mut h.held);
        h.held = not_shown;
        h.log.extend(sent.into_iter().filter(|l| !l.is_empty()));
    }
    serve_keys(hooks, client, now);
    play_sounds(hooks, client, sounds, now);
    crate::ui::on_frame(hooks, client, now);
}

/// The player's keys for the plugins, at a frame: the key a plugin asked for taken, what they
/// asked done through the client's own key map, and what they may read handed over. With the
/// host stopped, its handler of every key lets go. Then a test's keys, each routed as the
/// client's window would route it: to a plugin command key first, else to the client's own key
/// path. None of the key map's calls runs a hook.
fn serve_keys(hooks: &Mutex<Option<Hooks>>, client: &mut dyn Client, now: f64) {
    let test_keys = lock(hooks)
        .as_mut()
        .and_then(|h| h.socket.as_mut().map(TestSocket::take_test_keys))
        .unwrap_or_default();
    if let Some(keymap) = client.keymap() {
        let mut held = lock(hooks);
        if let Some(h) = held.as_mut() {
            let served = catch_unwind(AssertUnwindSafe(|| match h.host.as_mut() {
                Some(host) if !h.stopped => h.keys.serve(host.plugins_mut(), keymap, now),
                _ => h.keys.stop(keymap),
            }));
            if served.is_err() {
                h.keys.stop(keymap);
                h.stop();
            }
            let told = h.keys.take_told();
            h.log.extend(told);
        }
    }
    for key in test_keys {
        let mut said = Vec::new();
        for (offset, down, meta) in key.steps() {
            let typing = client.keymap().is_some_and(|k| k.typing());
            let press = crate::keys::Press {
                device: crate::keys::Device::Keyboard,
                offset,
                meta,
                down,
            };
            let way = if on_key_press(hooks, press, typing) {
                "kept by the host for a plugin's command"
            } else if client.test_key(offset, down) {
                "given to the client's key path"
            } else {
                "lost: the client's key path was not found"
            };
            said.push(format!(
                "test key {offset:#04x} {}: {way}",
                if down { "down" } else { "up" }
            ));
        }
        if let Some(h) = lock(hooks).as_mut() {
            h.log.extend(said);
        }
    }
}

/// The client's key path hands the host's handler of every key and button a key or button,
/// `key`, on `device`: whether the handler keeps it from the game's key maps. With the host busy
/// on this thread the key is kept and lost, as the handler has the keys only while the host's
/// prompt waits for one.
pub fn on_key_hit(
    hooks: &Mutex<Option<Hooks>>,
    key: crate::keys::Control,
    device: crate::keys::Device,
) -> bool {
    match hooks.try_lock() {
        Ok(mut g) => g.as_mut().is_some_and(|h| h.keys.key_hit(key, device)),
        Err(std::sync::TryLockError::Poisoned(p)) => p
            .into_inner()
            .as_mut()
            .is_some_and(|h| h.keys.key_hit(key, device)),
        Err(std::sync::TryLockError::WouldBlock) => true,
    }
}

/// A key or button the client's window heard and would hand the client, `typing` whether the
/// player is typing into a line or box of the client's: whether the host keeps it from the client,
/// as a plugin command key's (which runs its command at the next frame, as the player typing it
/// would). With the host busy on this thread it goes to the client.
pub fn on_key_press(hooks: &Mutex<Option<Hooks>>, press: crate::keys::Press, typing: bool) -> bool {
    let mut held = match hooks.try_lock() {
        Ok(g) => g,
        Err(std::sync::TryLockError::Poisoned(p)) => p.into_inner(),
        Err(std::sync::TryLockError::WouldBlock) => return false,
    };
    let Some(h) = held.as_mut() else {
        return false;
    };
    if h.stopped {
        return false;
    }
    let (command, kept) = h.keys.press(press, typing);
    if let (Some(i), Some(host)) = (command, h.host.as_mut()) {
        host.plugins_mut().press_command_key(i);
        h.log
            .push(format!("bindings: a plugin's command key pressed ({i})"));
    }
    kept
}

/// A character typed in the client's window: whether the host keeps it from the client (while
/// its key prompt has every key, and after a plugin command key's press).
pub fn on_typed(hooks: &Mutex<Option<Hooks>>) -> bool {
    match hooks.try_lock() {
        Ok(mut g) => g.as_mut().is_some_and(|h| h.keys.typed()),
        Err(std::sync::TryLockError::Poisoned(p)) => {
            p.into_inner().as_mut().is_some_and(|h| h.keys.typed())
        }
        Err(std::sync::TryLockError::WouldBlock) => false,
    }
}

/// The plugins' sounds at a frame, each played as the client plays an interface sound
/// ([`crate::sound`]), and the plugins' voices watched while any of their buffers is kept. None
/// of the client's sound calls runs a hook.
fn play_sounds(
    hooks: &Mutex<Option<Hooks>>,
    client: &mut dyn Client,
    sounds: Vec<dereth_client_sdk::runtime::frame_hook::HookSound>,
    now: f64,
) {
    let Some(out) = client.sound() else {
        return;
    };
    let mut held = lock(hooks);
    let Some(h) = held.as_mut() else {
        return;
    };
    let played = catch_unwind(AssertUnwindSafe(|| {
        h.voices.play(out, sounds, now);
        h.voices.watch(out);
    }));
    if played.is_err() {
        h.log
            .push("sound: playing the plugins' sounds met a fault".to_owned());
    }
    let told = h.voices.take_told();
    h.log.extend(told);
}

/// The host's own calls into the client, under way until this is dropped (a call that panics
/// included).
struct OwnCalls<'a>(&'a Mutex<Option<Hooks>>);

impl<'a> OwnCalls<'a> {
    fn begin(hooks: &'a Mutex<Option<Hooks>>) -> Self {
        Self::set(hooks, true);
        Self(hooks)
    }

    fn set(hooks: &Mutex<Option<Hooks>>, on: bool) {
        if let Some(h) = lock(hooks).as_mut() {
            h.own_calls = on;
        }
    }
}

impl Drop for OwnCalls<'_> {
    fn drop(&mut self) {
        Self::set(self.0, false);
    }
}

/// The client's handler of the movement keys takes action `action`, pressed or let go
/// (`player-moved`), before it moves the character. One of the movement keys' own (forward,
/// backward, stop, the side steps, the turns, the run lock, the jump and the walk key) is the
/// player moving the character themselves, and the next frame tells the plugins so; one given
/// while the host's own calls into the client are under way is the host's, and is not, as is one
/// given while the host itself is busy on this thread. The host's own movements never go through
/// this handler (they call the movement beneath it), so that holds even were one of them to reach
/// it. An emote's action is no movement.
pub fn on_player_moved(hooks: &Mutex<Option<Hooks>>, action: u32, pressed: bool) {
    use dereth_client_sdk::contract::actions::movement::{MOVE_FORWARD, TOGGLE_RUN_WALK};
    let mut held = match hooks.try_lock() {
        Ok(g) => g,
        Err(std::sync::TryLockError::Poisoned(p)) => p.into_inner(),
        Err(std::sync::TryLockError::WouldBlock) => return,
    };
    let Some(h) = held.as_mut() else {
        return;
    };
    if h.own_calls || !(MOVE_FORWARD.0..=TOGGLE_RUN_WALK.0).contains(&action) {
        return;
    }
    h.player_moved = true;
    if h.conformance.is_some() {
        h.log.push(format!(
            "the player moved: movement key {action:#04x} {}",
            if pressed { "pressed" } else { "let go" }
        ));
    }
}

/// The client selected object `id` (zero: nothing) while it handled a press of the player's: the
/// mouse's (`mouse`) or a key's. The next frame tells the change as the player's.
pub fn on_player_selected(hooks: &Mutex<Option<Hooks>>, id: u32, mouse: bool) {
    if let Some(h) = lock(hooks).as_mut() {
        if !h.own_calls {
            h.player_selected = Some((id, mouse));
        }
    }
}

/// A message the client queued from the server, whole, its type first: the session takes it at
/// the next frame.
pub fn on_message(hooks: &Mutex<Option<Hooks>>, blob: &[u8]) {
    if let Some(h) = lock(hooks).as_mut() {
        if h.logging_messages && h.log.len() < MAX_MESSAGE_LINES {
            h.log.push(message_line(blob));
        } else if h.watching_messages && h.log.len() < MAX_MESSAGE_LINES {
            h.log.push(format!("received {}", message_line(blob)));
        }
        if let Some((context, name)) = plugin_asked(blob) {
            h.asked_plugins.push_back((context, name));
            while h.asked_plugins.len() > ASKED_PLUGINS_KEPT {
                h.asked_plugins.pop_front();
            }
        }
        if !h.stopped {
            h.game.received(blob);
        }
    }
}

/// The question's number and the plugin's name of a message that asks about one plugin
/// (`Admin_QueryPlugin`, `0x02B1`), as a game event or on its own.
fn plugin_asked(blob: &[u8]) -> Option<(u32, String)> {
    use dereth_client_sdk::protocol::admin::AdminQueryPlugin;
    use dereth_client_sdk::protocol::Message as _;
    let word = |at: usize| {
        blob.get(at..at + 4)
            .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    };
    let at = if word(0)? == dereth_client_sdk::protocol::order::OrderedEventHeader::MAGIC {
        12
    } else {
        0
    };
    if word(at)? != AdminQueryPlugin::OPCODE.0 {
        return None;
    }
    let mut r = dereth_client_sdk::protocol::archive::Reader::new(blob.get(at + 4..)?);
    let m = AdminQueryPlugin::read(&mut r).ok()?;
    Some((m.context, m.plugin_name))
}

/// The server asks the player question `context` of kind `kind` (`confirmation-asked`), at `now`:
/// whether a plugin answers it, so the client is not to open a dialog for it. A question is a
/// plugin's by Dereth's own rule (a craft question about the plugin's own combine, or a Yes/No
/// question right after its own give or use): the plugin hears it, and its answer, or the host's
/// No once it has waited too long, goes through the client's sender. Every other question is the
/// client's own.
pub fn on_question(hooks: &Mutex<Option<Hooks>>, kind: u32, context: u32, now: f64) -> bool {
    let mut held = lock(hooks);
    let Some(h) = held.as_mut() else {
        return false;
    };
    if h.stopped || h.questions_shown {
        return false;
    }
    match catch_unwind(AssertUnwindSafe(|| {
        h.game.plugins_question(kind, context, now)
    })) {
        Ok(kept) => {
            // The client's own box for it: one a plugin answers is closed once it is up. A kind
            // whose box's making is told is recorded then, not here.
            if !kept {
                if let Ok(kind) = i32::try_from(kind) {
                    if !h.box_made_told.contains(&kind) {
                        h.boxes.push((kind, context));
                    }
                }
            }
            h.log.push(format!(
                "question of kind {kind} ({context}): {}",
                if kept {
                    "a plugin's to answer, no dialog"
                } else {
                    "the client's own dialog"
                }
            ));
            kept
        }
        Err(_) => {
            h.stop();
            false
        }
    }
}

/// Close the fellowship invitation's box for question `context` on the panel at `panel`, whose
/// box and question's number are at `fields` (`box`, `question`), reading and writing the client's memory through `read`
/// and `write` and closing a dialog the client's own way through `close`. The panel answers the
/// question itself when it hears its box closed while it still keeps it, with the box's own
/// answer (No, as no Yes was pressed): so its claim is let go first, box and number cleared, and
/// only then is the box closed, and nothing more is sent. A box the panel keeps for another
/// question is left up. Whether the box was closed.
pub fn close_fellowship_box(
    read: impl Fn(usize) -> usize,
    mut write: impl FnMut(usize, usize),
    mut close: impl FnMut(usize),
    panel: usize,
    (bx, question): (usize, usize),
    context: u32,
) -> bool {
    let dialog = read(panel + bx);
    if dialog == 0 || u32::try_from(read(panel + question)) != Ok(context) {
        return false;
    }
    write(panel + bx, 0);
    write(panel + question, 0);
    close(dialog);
    true
}

/// The client made its own box for the question of kind `kind` and number `context` put to the
/// character (`fellowship-box-made` for a fellowship invitation): one a plugin answered is closed
/// from the next frame on.
pub fn on_box_made(hooks: &Mutex<Option<Hooks>>, kind: u32, context: u32) {
    if let (Some(h), Ok(kind)) = (lock(hooks).as_mut(), i32::try_from(kind)) {
        h.boxes.push((kind, context));
        h.log.push(format!(
            "question {context} (kind {kind}): the client's box is up"
        ));
    }
}

/// The server's audit of the plugins (`plugin-list-asked`, `plugin-asked`): Dereth's own answer
/// for the plugins the host runs goes out through the client's sender. Whether the client's own
/// answer is to go out too: never, as it would say no plugins run.
pub fn on_audit(hooks: &Mutex<Option<Hooks>>, client: &mut dyn Client, asked: AuditAsked) -> bool {
    let answer = {
        let held = lock(hooks);
        let Some(h) = held.as_ref() else {
            return false;
        };
        let asked = match asked {
            AuditAsked::List(context) => Audit::List { context },
            AuditAsked::One(context) => Audit::One {
                context,
                name: h
                    .asked_plugins
                    .iter()
                    .rev()
                    .find(|(c, _)| *c == context)
                    .map(|(_, n)| n.clone())
                    .unwrap_or_default(),
            },
        };
        // Stopped, the host runs no plugins.
        let entries = h
            .host
            .as_ref()
            .filter(|_| !h.stopped)
            .map(|host| host.plugins().audit_entries())
            .unwrap_or_default();
        (asked.clone(), actions::audit_answer(&asked, &entries))
    };
    let sent = actions::send_audit(client, &answer.1);
    if let Some(h) = lock(hooks).as_mut() {
        h.log.push(format!(
            "the server's audit {:?}: {}",
            answer.0,
            match sent {
                Sent::Went(n) => format!("answered as {n}"),
                Sent::Refused => "not answered: the client's sender refused it".to_owned(),
                Sent::NotEncoded => "not answered: the answer would not encode".to_owned(),
            }
        ));
    }
    false
}

/// What the server's audit asked, with its question's number.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AuditAsked {
    /// Which plugins the client runs.
    List(u32),
    /// One plugin, named in the message.
    One(u32),
}

/// A message's log line: its type (and a game event's or a game action's own type), and its
/// length; never its bytes.
#[must_use]
pub fn message_line(blob: &[u8]) -> String {
    let word = |at: usize| {
        blob.get(at..at + 4)
            .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    };
    match word(0) {
        Some(op) if op == dereth_client_sdk::protocol::order::OrderedEventHeader::MAGIC => {
            match word(12) {
                Some(event) => format!("message {op:04X} event {event:04X}, {} bytes", blob.len()),
                None => format!("message {op:04X}, {} bytes", blob.len()),
            }
        }
        Some(GAME_ACTION) => match word(8) {
            Some(action) => format!(
                "message {GAME_ACTION:04X} action {action:04X}, {} bytes",
                blob.len()
            ),
            None => format!("message {GAME_ACTION:04X}, {} bytes", blob.len()),
        },
        Some(op) => format!("message {op:04X}, {} bytes", blob.len()),
        None => format!("message of {} bytes", blob.len()),
    }
}

/// A line of the host's log as it is written, after the time of day it was written at:
/// `HH:MM:SS.mmm line`.
#[must_use]
pub fn stamped(hour: u16, minute: u16, second: u16, millis: u16, line: &str) -> String {
    format!("{hour:02}:{minute:02}:{second:02}.{millis:03} {line}")
}

/// The host's log lines since the last call.
pub fn take_log(hooks: &Mutex<Option<Hooks>>) -> Vec<String> {
    lock(hooks)
        .as_mut()
        .map(|h| std::mem::take(&mut h.log))
        .unwrap_or_default()
}

/// `Character_LogOff` (`0xF653`): the client asks to log its character off.
const LOG_OFF: u32 = 0xF653;

/// How long the host waits for the client's own box of a question a plugin answered before it
/// came, to close it, in seconds.
const BOX_WAIT: f64 = 10.0;

/// A fellowship invitation's kind of question.
const FELLOWSHIP: i32 = 4;

/// How long the client lets a character in the world go without a key, button or mouse move
/// before it logs it off by itself: twenty minutes, in seconds.
const IDLE_LIMIT: f64 = 1200.0;

/// What the client's own log-off of an idle character goes by, `when`: the game's clock at the
/// player's last key, button or mouse move, the clock now, and how far apart they are (the client
/// logs a character off once it is past twenty minutes).
fn idle_line(when: &str, (last_input, clock): (Option<f64>, Option<f64>)) -> String {
    let s = |t: Option<f64>| t.map_or_else(|| "unread".to_owned(), |t| format!("{t:.3} s"));
    let since = match (last_input, clock) {
        (Some(l), Some(c)) => format!("{:.3} s", c - l),
        _ => "unknown".to_owned(),
    };
    format!(
        "idle ({when}): the last key, button or mouse move at {}, the game's clock {}, {since} since",
        s(last_input),
        s(clock)
    )
}

/// A message the client sent, whole, its type first, at `now` (seconds on the caller's steady
/// clock).
pub fn on_sent(hooks: &Mutex<Option<Hooks>>, blob: &[u8], now: f64) {
    if let Some(h) = lock(hooks).as_mut() {
        // A test's client: the first log-off it asks for, with what its idle log-off goes by.
        if h.socket.is_some()
            && !h.log_off_said
            && blob.get(..4).is_some_and(|w| w == LOG_OFF.to_le_bytes())
        {
            h.log_off_said = true;
            let idle = h.idle;
            h.log.push(idle_line("the client asked to log off", idle));
        }
        if h.watching_messages && h.log.len() < MAX_MESSAGE_LINES {
            h.log.push(format!("sent {}", message_line(blob)));
        }
        if !h.stopped {
            h.game.sent(blob, now);
        }
    }
}

/// The model's short account, as the test socket answers it.
fn summary_json(
    game: &Game,
    dialogs: Option<u32>,
    fellowship_box: Option<bool>,
) -> serde_json::Value {
    let s = game.summary();
    serde_json::json!({
        "phase": format!("{:?}", s.phase),
        "objects": s.objects,
        "player": s.player.map(|(id, name)| serde_json::json!({ "id": id, "name": name })),
        "cell": s.cell,
        "place": s.place.map(|(x, y, z, heading)| serde_json::json!({ "x": x, "y": y, "z": z, "heading": heading })),
        "received": s.received,
        "sent": s.sent,
        "dialogs": dialogs,
        "fellowship_box": fellowship_box,
        "portal_space": game.facts().portal_space,
    })
}

/// Each list in a window's tree (a node with rows), by its id: how many rows it has and each
/// row's first cell, its text.
fn list_rows(tree: &dereth_client_sdk::plugin_api::UiNode) -> Vec<(String, String)> {
    use dereth_client_sdk::plugin_api::Value;
    let text = |v: &Value| match v {
        Value::Str(s) => s.clone(),
        Value::Map(m) => match m.get("text") {
            Some(Value::Str(s)) => s.clone(),
            _ => String::new(),
        },
        Value::Int(i) => i.to_string(),
        _ => String::new(),
    };
    let mut out = Vec::new();
    let mut nodes = vec![tree];
    while let Some(n) = nodes.pop() {
        if let Some(Value::List(rows)) = n.props.get("rows") {
            let firsts: Vec<String> = rows
                .iter()
                .map(|r| match r {
                    Value::List(cells) => cells.first().map(text).unwrap_or_default(),
                    other => text(other),
                })
                .collect();
            out.push((
                n.id.clone().unwrap_or_default(),
                format!("{} rows: {}", rows.len(), firsts.join("; ")),
            ));
        }
        nodes.extend(n.children.iter().rev());
    }
    out
}

/// A line entered in the chat bar: whether a plugin claims it, in which case the client does
/// nothing more with it. A line the plugins sent, said through the same path, is never claimed.
pub fn on_line_typed(hooks: &Mutex<Option<Hooks>>, line: &str) -> bool {
    let mut held = lock(hooks);
    let Some(h) = held.as_mut() else {
        return false;
    };
    if h.stopped || h.saying_for_plugins {
        return false;
    }
    match catch_unwind(AssertUnwindSafe(|| h.claims.claim(line))) {
        Ok(claimed) => claimed,
        Err(_) => {
            h.stop();
            false
        }
    }
}

/// What start found and plans to write.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Armed {
    pub checked: Checked,
    /// Each detour, by name.
    pub detours: BTreeMap<String, Patch>,
    /// The trampolines, one after another, to write at the address `arm` was given.
    pub trampolines: Vec<u8>,
    /// Each function the host calls and each value it reads, by name: its address.
    pub addresses: BTreeMap<String, u32>,
    /// Each call of the client's sent to the host's code instead, by name.
    pub redirects: BTreeMap<String, Patch>,
}

/// How far apart the trampolines are.
const TRAMPOLINE_STRIDE: usize = 32;

/// The room the trampolines take.
#[must_use]
pub fn trampolines_len(table: &Table) -> usize {
    table
        .entries
        .iter()
        .filter(|e| e.kind == Kind::Detour)
        .count()
        * TRAMPOLINE_STRIDE
}

/// Start's work before it writes anything: `image` checked against `table`, then a detour planned
/// for each detour entry, to the hook `hooks` gives for its name, its trampoline at
/// `trampolines_at` on, and a redirect for each redirect entry `hooks` gives a function for (one
/// it doesn't is left out).
///
/// # Errors
/// The image is not the client, or a core entry does not match or cannot be hooked.
pub fn arm(
    image: &Image<'_>,
    table: &Table,
    hooks: &BTreeMap<&str, u32>,
    trampolines_at: u32,
) -> Result<Armed, Refusal> {
    let checked = check(image, table)?;
    let mut armed = Armed {
        checked,
        detours: BTreeMap::new(),
        trampolines: Vec::new(),
        addresses: BTreeMap::new(),
        redirects: BTreeMap::new(),
    };
    for e in &table.entries {
        if !armed.checked.matched.contains(&e.name) {
            continue;
        }
        if e.kind == Kind::Redirect {
            // A fix's, never core: one that can't be written is left out.
            let planned = match (hooks.get(e.name.as_str()), &e.patch) {
                (Some(&hook), Some(p)) => {
                    let site = e.address.wrapping_add(p.at);
                    image
                        .at(site, p.from.len())
                        .ok_or(detour::DetourError::NotTheSignature)
                        .and_then(|current| detour::redirect(site, current, &p.from, &p.to, hook))
                        .ok()
                }
                _ => None,
            };
            match planned {
                Some(p) => {
                    armed.redirects.insert(e.name.clone(), p);
                }
                None => {
                    armed.checked.matched.retain(|n| n != &e.name);
                    armed.checked.left_out.push(e.name.clone());
                }
            }
            continue;
        }
        if e.kind != Kind::Detour {
            armed.addresses.insert(e.name.clone(), e.address);
            continue;
        }
        let at =
            trampolines_at.wrapping_add(u32::try_from(armed.trampolines.len()).unwrap_or(u32::MAX));
        let Some(&hook) = hooks.get(e.name.as_str()) else {
            return Err(Refusal::Site {
                name: e.name.clone(),
                why: "the host has no hook for it".to_owned(),
            });
        };
        let planned = image
            .at(e.address, e.signature.len())
            .ok_or(detour::DetourError::NotTheSignature)
            .and_then(|current| detour::plan(e.address, current, &e.signature, e.steal, hook, at));
        match planned {
            Ok(p) => {
                let mut t = p.trampoline.clone();
                t.resize(TRAMPOLINE_STRIDE, 0xCC);
                armed.trampolines.extend_from_slice(&t);
                armed.detours.insert(e.name.clone(), p);
            }
            Err(why) if e.is_core() => {
                return Err(Refusal::Site {
                    name: e.name.clone(),
                    why: why.to_string(),
                })
            }
            Err(_) => {
                armed.checked.matched.retain(|n| n != &e.name);
                armed.checked.left_out.push(e.name.clone());
            }
        }
    }
    Ok(armed)
}
