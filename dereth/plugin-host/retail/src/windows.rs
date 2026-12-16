//! The 32-bit Windows half: `start`, the hooks the client runs into, the client calls, and the
//! memory writes. Every address comes from the hook table; every call's shape is the table's
//! entry's, which [`crate::table::USED`] holds the table to.
//!
//! Everything here but `start` runs on the client's main thread, inside the client's own calls.

#![allow(unsafe_code)]

pub(crate) mod crash;
mod keymap;
mod screen;
mod sound;
mod watch;

use std::collections::BTreeMap;
use std::ffi::c_void;
use std::io::Write;
use std::panic::catch_unwind;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::Instant;

use windows_sys::Win32::System::Diagnostics::Debug::FlushInstructionCache;
use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
use windows_sys::Win32::System::Memory::{
    VirtualAlloc, VirtualFree, VirtualProtect, MEM_COMMIT, MEM_RELEASE, MEM_RESERVE,
    PAGE_EXECUTE_READWRITE,
};
use windows_sys::Win32::System::Threading::GetCurrentProcess;

use crate::hooks::{
    self, arm, on_audit, on_frame, on_line_typed, on_message, on_player_moved, on_question,
    on_sent, AuditAsked, Client, Hooks,
};
use crate::image::{headers, Image};
use crate::settings::HostSettings;
use crate::table::Table;
use dereth_client_sdk::primitives::{CellId, Frame, Position, Quat, Vec3};

/// The hooks' state, behind its lock.
struct Global(Mutex<Option<Hooks>>);

// SAFETY: the plugin host is not `Send` because what it shares among its plugins and their VMs is
// reference counted without atomics. It is made at the first frame and used only from the hooks,
// which all run on the client's main thread, and only through this lock; `start` puts the state
// here before any hook is written, while the main thread has not yet run.
unsafe impl Sync for Global {}

static HOOKS: Global = Global(Mutex::new(None));
static ADDRESSES: OnceLock<Addresses> = OnceLock::new();
static CLOCK: OnceLock<Instant> = OnceLock::new();
/// The host's log.
static LOG: OnceLock<PathBuf> = OnceLock::new();
/// The settings folder the host was handed, over `DERETH_SETTINGS_DIR` and the user's own.
static NAMED_FOLDER: OnceLock<PathBuf> = OnceLock::new();
/// A test's count of palettes made and let go (`--count-palettes`), the trampolines of its two
/// hooks, and where a palette keeps its count of references; none in a player's client.
static PALETTES: Mutex<Option<crate::fixes::PaletteCount>> = Mutex::new(None);
static PALETTE_MADE_ORIGINAL: std::sync::atomic::AtomicUsize =
    std::sync::atomic::AtomicUsize::new(0);
static PALETTE_LET_GO_ORIGINAL: std::sync::atomic::AtomicUsize =
    std::sync::atomic::AtomicUsize::new(0);
static PALETTE_COUNT_AT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
/// A test's client: whether the calls the client's first log-off went through are yet to be said.
static LOG_OFF_CALLS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// Whether the window watch is to note where the window in front is at the first frame.
static WATCH_FIRST_FRAME: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// A test's crash dumps: the host's filter to be set again at the first frame.
static CRASH_FIRST_FRAME: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// The full-screen fallback's state, when the client's device calls come to the host (the fix
/// on, or a test's refusal); none otherwise.
static FALLBACK: Mutex<Option<crate::fullscreen::Fallback>> = Mutex::new(None);
/// Where each thing the hooks use is, from the table, and the trampolines `start` wrote.
#[derive(Debug, Clone, Copy)]
struct Addresses {
    frame_presented: usize,
    /// The interface's drag ending (`drop-made`), and where the interface keeps the element it is
    /// let go over.
    drop_made: Option<(usize, usize)>,
    /// Where the interface's keeper of elements is (`ui-elements`), and where it keeps whether a
    /// drag is under way and the drag's icon: a test's look.
    drag_state: Option<(usize, usize, usize)>,
    /// For a test's account of each drag's ending: where an element keeps its number, and where
    /// the client's keyboard and mouse handler is and keeps the pointer's place.
    drop_seen: Option<(usize, usize, usize, usize)>,
    /// For the same account: where a list's item keeps the mark a drag over it shows, and where
    /// the mark keeps its state.
    drag_mark: Option<(usize, usize)>,
    /// The client's inventory request waiting on the server (`inventory-request`): where it is,
    /// and where it keeps its kind and its item.
    inventory_request: Option<(usize, usize, usize)>,
    line_typed: usize,
    say_line: usize,
    print_chat_line: usize,
    chat_system: usize,
    last_window: usize,
    ui_system: usize,
    make_text: usize,
    free_text: usize,
    screen_now: usize,
    screen_current: usize,
    message_arrived: usize,
    message_bytes: usize,
    message_length: usize,
    player_system: usize,
    enter_world_as: usize,
    leave_world: usize,
    message_sending: usize,
    /// The client's own sending of a message, where it is (which the hook stands in for).
    message_sending_at: usize,
    /// The client's sender of game actions, with the client's own allocator for the bytes it
    /// keeps; none when any part of it was not found.
    sender: Option<Sender>,
    /// The client's own paths for selecting, using and examining an object, each where found.
    select_object: Option<usize>,
    selected_object: Option<usize>,
    /// The game's clock (`game-clock`), where it was found.
    game_clock: Option<usize>,
    /// The keyboard and mouse handler's place (`input-manager`), and its last input's offset.
    input_manager: Option<(usize, usize)>,
    /// The client's counts of dialogs on screen (`dialogs-on-screen`, `grouped-dialogs-on-screen`).
    dialogs: Option<(usize, usize)>,
    /// The client's close of a dialog by its number (`dialog-closed`).
    dialog_closed: Option<usize>,
    /// The client's own end (`end-client`), where it was found.
    end_client: Option<usize>,
    /// The client's take-back of a question put to the character (`question-taken-back`).
    question_taken_back: Option<usize>,
    use_object: Option<usize>,
    examine_object: Option<usize>,
    /// The client's own paths for items and panels, and its split slider (the count, and the
    /// stack's size after it), each where found.
    put_in_container: Option<usize>,
    drop_on_ground: Option<usize>,
    merge_stacks: Option<usize>,
    split_amount: Option<(usize, usize)>,
    show_panel: Option<usize>,
    close_vendor: Option<usize>,
    /// Where the interface handler keeps the vendor it has open.
    open_vendor: Option<usize>,
    /// The view fit's places, when the fix is on and all were found.
    view: Option<ViewPlaces>,
    /// The client's sound, for the plugins' sounds, where all its places were found.
    sound: Option<sound::SoundPlaces>,
    /// The client's own change of its display's size, for a test's request.
    force_display: Option<usize>,
    /// The client's own combat and spellcasting, each where found.
    combat_system: Option<usize>,
    /// Where the combat handler keeps the stance.
    stance: Option<usize>,
    set_combat_mode: Option<usize>,
    set_attack_height: Option<usize>,
    release_attack: Option<usize>,
    abort_attack: Option<usize>,
    cast_spell: Option<usize>,
    /// The client's world view and the places in it and its body, and its own movement, each where
    /// found.
    world: Option<WorldView>,
    /// The client's finding of the body it simulates for an object, and where a body keeps its
    /// physics state (`find-body`).
    find_body: Option<(usize, usize)>,
    turn_to_heading: Option<usize>,
    set_heading: Option<usize>,
    set_autorun: Option<usize>,
    hold_motion: Option<usize>,
    hold_walk: Option<usize>,
    camera_control: Option<usize>,
    /// The client's own working out of the world's part of the screen (`game-viewport`).
    game_viewport: Option<usize>,
    /// The client's radar, found by its number (`radar-panel`).
    radar: Option<RadarPlaces>,
    /// The client's map, found by its number (`map-panel`).
    map: Option<MapPlaces>,
    /// The pack's grid of items, found by its number (`item-list`): a test's look.
    pack: Option<PackPlaces>,
    /// The client's main chat, found by its number (`main-chat`).
    main_chat: Option<ChatPlaces>,
    /// Where in the camera's controller its handler of actions is, and its current camera set.
    camera_fields: Option<(usize, usize)>,
    charge_jump: Option<usize>,
    jump: Option<usize>,
    put_down_jump: Option<usize>,
    /// The client's handler of the movement keys, through its hook (`press-movement-key`).
    press_movement_key: Option<usize>,
    /// Where in an action of the movement keys its press is; the trampoline of the client's
    /// handler of them (`player-moved`).
    pressed_at: Option<usize>,
    player_moved: Option<usize>,
    /// The client's setter of the character's options, where it holds them in the session
    /// handler, and where in them its two words of bits are.
    set_option: Option<usize>,
    player_options: Option<usize>,
    option_words: Option<(usize, usize)>,
    /// The trampolines of the client's handlers of the server's questions and of its audit of the
    /// plugins, each where hooked.
    confirmation_asked: Option<usize>,
    plugin_list_asked: Option<usize>,
    plugin_asked: Option<usize>,
    /// The client's key map and its handler of every key and button, where all were found.
    keys: Option<keymap::KeyPlaces>,
    /// A test's key path into the client, in a test's client only.
    test_keys: Option<keymap::TestKeys>,
}

/// The world view, and where in it and in the body the movement and the place are.
#[derive(Debug, Clone, Copy)]
struct WorldView {
    at: usize,
    /// The camera's controller, where found.
    camera_manager: Option<usize>,
    command_interp: usize,
    interp_autorun: usize,
    player_body: usize,
    body_cell: usize,
    body_rotation: usize,
    body_origin: usize,
}

/// The client's sender of game actions, and the allocator its bytes come from.
#[derive(Debug, Clone, Copy)]
struct Sender {
    next_number: usize,
    return_number: usize,
    send: usize,
    allocate: usize,
}

type FramePresented = unsafe extern "thiscall" fn(*mut c_void) -> u32;
type LineTyped = unsafe extern "thiscall" fn(*mut c_void, *mut *const u16, u32) -> u32;
type Getter = unsafe extern "C" fn() -> *mut c_void;
type MakeText = unsafe extern "thiscall" fn(*mut *const u16, *const u16) -> *mut c_void;
type FreeText = unsafe extern "thiscall" fn(*mut *const u16);
type PrintChatLine = unsafe extern "thiscall" fn(*mut c_void, *mut *const u16, i32, u32, u32);
type MessageArrived = unsafe extern "thiscall" fn(*mut c_void, *const u8) -> u32;
type MessageSending = unsafe extern "thiscall" fn(*const u8, u32, u32) -> u32;
type OneArgument = unsafe extern "thiscall" fn(*mut c_void, u32) -> u32;
type NextNumber = unsafe extern "C" fn() -> u32;
type ReturnNumber = unsafe extern "C" fn();
type SendGameAction = unsafe extern "C" fn(*mut u8, u32) -> u32;
type Allocate = unsafe extern "C" fn(usize) -> *mut u8;
type SelectObject = unsafe extern "C" fn(u32, u32);
type UseObject = unsafe extern "C" fn(u32, u32, u32);
type FindBody = unsafe extern "C" fn(u32) -> *mut c_void;
type ExamineObject = unsafe extern "C" fn(u32) -> u32;
type PutInContainer = unsafe extern "C" fn(u32, u32, u32, u32, u32) -> u32;
type DropOnGround = unsafe extern "C" fn(u32, u32, u32) -> u32;
type MergeStacks = unsafe extern "C" fn(u32, u32, u32) -> u32;
type ShowPanel = unsafe extern "C" fn(u32, u32) -> u32;
type CloseVendor = unsafe extern "thiscall" fn(*mut c_void, u32);
type SetCombatMode = unsafe extern "thiscall" fn(*mut c_void, u32, u32);
type SetAttackHeight = unsafe extern "thiscall" fn(*mut c_void, u32);
type ReleaseAttack = unsafe extern "thiscall" fn(*mut c_void, u32, f32);
type AbortAttack = unsafe extern "thiscall" fn(*mut c_void);
type CastSpell = unsafe extern "C" fn(u32, u32);
type TurnToHeading = unsafe extern "thiscall" fn(*mut c_void, f32, u32) -> u32;
type SetHeading = unsafe extern "thiscall" fn(*mut c_void, f32, u32);
type SetAutorun = unsafe extern "thiscall" fn(*mut c_void, u32, u32);
type HoldMotion = unsafe extern "thiscall" fn(*mut c_void, u32, u32);
type HoldWalk = unsafe extern "thiscall" fn(*mut c_void, u32);
type CameraControl = unsafe extern "thiscall" fn(*mut c_void, *mut u8) -> u32;
type ChargeJump = unsafe extern "thiscall" fn(*mut c_void);
type Jump = unsafe extern "thiscall" fn(*mut c_void, u32);
type PutDownJump = unsafe extern "thiscall" fn(*mut c_void);
type MovementKey = unsafe extern "thiscall" fn(*mut c_void, *mut u8) -> u32;
type SetOption = unsafe extern "thiscall" fn(*mut c_void, u32, u32);
type QuestionAsked = unsafe extern "thiscall" fn(*mut c_void, u32, u32, *mut c_void) -> u32;
type PluginListAsked = unsafe extern "thiscall" fn(*mut c_void, u32) -> u32;
type PluginAsked = unsafe extern "thiscall" fn(*mut c_void, u32, *mut c_void) -> u32;
type FindElement = unsafe extern "thiscall" fn(*mut c_void, u32) -> *mut c_void;
/// A list's element at a point from its own corner (`list-item-at-point`).
type ItemAtPoint = unsafe extern "thiscall" fn(*mut c_void, i32, i32) -> *mut c_void;
type DisplaySize = unsafe extern "thiscall" fn(*mut c_void) -> i32;
type PlaceView = unsafe extern "thiscall" fn(*mut c_void, i32, i32);
type ForceDisplay = unsafe extern "C" fn(u32, u32, u32);

/// The view fit's places: the keeper of the interface's elements and its finder, the 3D view's
/// number and where an element keeps its box's edges, the renderer and its display's size, and
/// the view's own resizing and moving with their places among its methods.
#[derive(Debug, Clone, Copy)]
struct ViewPlaces {
    elements: usize,
    find: usize,
    view_id: u32,
    edges: [usize; 4],
    renderer: usize,
    width: usize,
    height: usize,
    resize: (usize, usize),
    moved: (usize, usize),
}

/// The radar's places: the interface's keeper and its finder, the radar's number, the radar's own
/// method and its place among its methods (which tells its element from any other), the calls
/// that say whether an element is shown and where it starts on the screen, and where the radar
/// keeps its field of blips.
#[derive(Debug, Clone, Copy)]
struct RadarPlaces {
    elements: usize,
    find: usize,
    id: u32,
    method: (usize, usize),
    shown: usize,
    left: usize,
    top: usize,
    centre: [usize; 2],
    radius: usize,
}

type ElementAsks = unsafe extern "thiscall" fn(*mut c_void) -> u32;

impl RadarPlaces {
    /// The radar as it stands now; none until the interface has it.
    fn panel(&self) -> Option<crate::radar_marks::RadarPanel> {
        // SAFETY: the table's `ui-elements` read, checked through its anchor: null until the
        // interface exists.
        let elements = unsafe { *(self.elements as *const *mut c_void) };
        if elements.is_null() {
            return None;
        }
        // SAFETY: the table's `find-ui-element`, on the keeper, with the radar's number.
        let radar = unsafe {
            let find: FindElement = std::mem::transmute(self.find);
            find(elements, self.id)
        };
        if radar.is_null() {
            return None;
        }
        // SAFETY: an element of the interface starts with its methods' table; the radar's keeps
        // its own moving at its place.
        let own = unsafe {
            let methods = *(radar as *const *const usize);
            *methods.add(self.method.1)
        };
        if own != self.method.0 {
            return None;
        }
        // SAFETY: the table's `element-shown`, `element-screen-left` and `element-screen-top`, on
        // the radar's element; and the radar's field of blips, where the radar keeps it.
        unsafe {
            let shown: ElementAsks = std::mem::transmute(self.shown);
            let left: ElementAsks = std::mem::transmute(self.left);
            let top: ElementAsks = std::mem::transmute(self.top);
            let at = |o: usize| (radar as usize + o) as *const u8;
            #[allow(clippy::cast_possible_wrap)] // pixels, signed as the client keeps them
            Some(crate::radar_marks::RadarPanel {
                left: left(radar) as i32,
                top: top(radar) as i32,
                centre: (
                    *(at(self.centre[0]) as *const f32),
                    *(at(self.centre[1]) as *const f32),
                ),
                radius: *(at(self.radius) as *const i32),
                shown: shown(radar) & 0xFF != 0,
            })
        }
    }
}

/// The radar's places from `table`, each found (`at`); none when any is missing.
fn radar_places(table: &Table, at: &dyn Fn(&str) -> Option<usize>) -> Option<RadarPlaces> {
    let find = table.entry("find-ui-element")?;
    let radar = table.entry("radar-panel")?;
    let field = |name: &str| radar.field(name).map(|v| v as usize);
    Some(RadarPlaces {
        elements: at("ui-elements")?,
        find: at("find-ui-element")?,
        id: find.value("radar")?,
        method: (at("radar-panel")?, radar.value("method")? as usize),
        shown: at("element-shown")?,
        left: at("element-screen-left")?,
        top: at("element-screen-top")?,
        centre: [field("centre_x")?, field("centre_y")?],
        radius: field("radius")?,
    })
}

/// The map's places: the interface's keeper and its finder, the map's number, the map's own
/// method and its place among its methods (which tells its element from any other), the calls
/// that say whether an element is shown and where it starts on the screen, an element's box's
/// left and top edges, and where the map keeps its player's marker and its markers' area.
#[derive(Debug, Clone, Copy)]
struct MapPlaces {
    elements: usize,
    find: usize,
    id: u32,
    method: (usize, usize),
    shown: usize,
    left: usize,
    top: usize,
    edges: [usize; 2],
    marker: usize,
    area: [usize; 4],
}

impl MapPlaces {
    /// The map as it stands now; none until the interface has it.
    fn panel(&self) -> Option<crate::map_marks::MapPanel> {
        // SAFETY: the table's `ui-elements` read, checked through its anchor: null until the
        // interface exists.
        let elements = unsafe { *(self.elements as *const *mut c_void) };
        if elements.is_null() {
            return None;
        }
        // SAFETY: the table's `find-ui-element`, on the keeper, with the map's number.
        let map = unsafe {
            let find: FindElement = std::mem::transmute(self.find);
            find(elements, self.id)
        };
        if map.is_null() {
            return None;
        }
        // SAFETY: an element of the interface starts with its methods' table; the map's keeps
        // its own hearing of messages at its place.
        let own = unsafe {
            let methods = *(map as *const *const usize);
            *methods.add(self.method.1)
        };
        if own != self.method.0 {
            return None;
        }
        // SAFETY: the map's player's marker and its markers' area, where the map keeps them; the
        // table's `element-shown`, `element-screen-left` and `element-screen-top`, on the map and
        // on its player's marker, and the marker's box's edges, where an element keeps them.
        unsafe {
            let at = |base: *mut c_void, o: usize| *((base as usize + o) as *const i32);
            let marker = *((map as usize + self.marker) as *const *mut c_void);
            if marker.is_null() {
                return None;
            }
            let shown: ElementAsks = std::mem::transmute(self.shown);
            let left: ElementAsks = std::mem::transmute(self.left);
            let top: ElementAsks = std::mem::transmute(self.top);
            // What holds the markers: the player's marker's place on the screen, less its own
            // place in its holder.
            #[allow(clippy::cast_possible_wrap)] // pixels, signed as the client keeps them
            let origin = (
                left(marker) as i32 - at(marker, self.edges[0]),
                top(marker) as i32 - at(marker, self.edges[1]),
            );
            Some(crate::map_marks::MapPanel {
                origin,
                area: (
                    at(map, self.area[0]),
                    at(map, self.area[1]),
                    at(map, self.area[2]),
                    at(map, self.area[3]),
                ),
                shown: shown(map) & 0xFF != 0,
            })
        }
    }
}

/// Where the client keeps its main chat (fixed, or floating) and the lines entered in its bar.
#[derive(Debug, Clone, Copy)]
struct ChatPlaces {
    elements: usize,
    find: usize,
    /// Each chat to look for, in order: its number, and its own method and that method's place.
    chats: [Option<(u32, (usize, usize))>; 3],
    history: usize,
    count: usize,
}

impl ChatPlaces {
    /// How many lines the main chat's bar keeps to bring back, and the newest, from the first of
    /// the chats found; or which step failed for each.
    fn history(&self) -> Result<crate::hooks::ChatBar, String> {
        // SAFETY: the table's `ui-elements` read, checked through its anchor: null until the
        // interface exists.
        let elements = unsafe { *(self.elements as *const *mut c_void) };
        if elements.is_null() {
            return Err("the interface has no elements yet".to_owned());
        }
        let mut why = Vec::new();
        for &(id, (method, place)) in self.chats.iter().flatten() {
            // SAFETY: the table's `find-ui-element`, on the keeper, with the chat's number.
            let chat = unsafe {
                let find: FindElement = std::mem::transmute(self.find);
                find(elements, id)
            };
            if chat.is_null() {
                why.push(format!("no element {id:08X}"));
                continue;
            }
            // SAFETY: an element of the interface starts with its methods' table; the chat's
            // keeps its own hearing of messages at its place.
            let own = unsafe {
                let methods = *(chat as *const *const usize);
                *methods.add(place)
            };
            if own != method {
                why.push(format!(
                    "element {id:08X} is not the chat (its method {place} at {own:08X}, not {method:08X})"
                ));
                continue;
            }
            // SAFETY: the chat's list of lines where the table says: its first line's place and
            // its count; each line its text's first character, its characters ending with a zero.
            return unsafe {
                let count = *((chat as usize + self.count) as *const u32);
                let lines = *((chat as usize + self.history) as *const *const *const u16);
                let mut bar = crate::hooks::ChatBar {
                    element: id,
                    count,
                    newest: None,
                };
                if count > 1000 {
                    return Err(format!(
                        "element {id:08X}'s count of lines reads {count}, which no chat keeps"
                    ));
                }
                if count > 0 && !lines.is_null() {
                    let text = *lines.add(count as usize - 1);
                    if !text.is_null() {
                        let len = (0..400).take_while(|&k| *text.add(k) != 0).count();
                        let chars = std::slice::from_raw_parts(text, len);
                        bar.newest = Some(String::from_utf16_lossy(chars));
                    }
                }
                Ok(bar)
            };
        }
        Err(why.join("; "))
    }
}

/// The main chat's places from `table`, each found (`at`): the fixed main chat and the floating
/// one, each where found; none when neither is.
fn chat_places(table: &Table, at: &dyn Fn(&str) -> Option<usize>) -> Option<ChatPlaces> {
    let find = table.entry("find-ui-element")?;
    let fixed = table.entry("main-chat")?;
    let method = |name: &str| -> Option<(usize, usize)> {
        Some((at(name)?, table.entry(name)?.value("method")? as usize))
    };
    let floating = method("floating-main-chat");
    let chats = [
        find.value("main_chat").zip(method("main-chat")),
        find.value("floating_main_chat").zip(floating),
        find.value("floating_main_chat_2").zip(floating),
    ];
    if chats.iter().all(Option::is_none) {
        return None;
    }
    Some(ChatPlaces {
        elements: at("ui-elements")?,
        find: at("find-ui-element")?,
        chats,
        history: fixed.field("history")? as usize,
        count: fixed.field("history_count")? as usize,
    })
}

/// Where the client keeps the pack's grid of items, its slots and each slot's item.
#[derive(Debug, Clone, Copy)]
struct PackPlaces {
    elements: usize,
    find: usize,
    id: u32,
    method: (usize, usize),
    items: usize,
    count: usize,
    item: usize,
    shown: usize,
    left: usize,
    top: usize,
    edges: [usize; 4],
    /// The list's own finding of the element at a point, as a press finds it.
    at_point: usize,
}

impl PackPlaces {
    /// Which of the grid's slots `element` is, and the item it holds; none where it is none of
    /// them.
    fn slot_of(&self, element: usize) -> Option<(usize, u32)> {
        // SAFETY: as `slots`: the keeper, the grid found by its number and checked by its method,
        // and its list of slots where the table says.
        unsafe {
            let elements = *(self.elements as *const *mut c_void);
            if elements.is_null() {
                return None;
            }
            let find: FindElement = std::mem::transmute(self.find);
            let grid = find(elements, self.id);
            if grid.is_null()
                || *(*(grid as *const *const usize)).add(self.method.1) != self.method.0
            {
                return None;
            }
            let count = (*((grid as usize + self.count) as *const u32)).min(512) as usize;
            let list = *((grid as usize + self.items) as *const *const usize);
            if list.is_null() {
                return None;
            }
            (0..count)
                .find(|&k| *list.add(k) == element)
                .map(|k| (k, *((element + self.item) as *const u32)))
        }
    }

    /// Each item the grid shows, with its slot's place and size; none while there is no grid on
    /// the screen. The item is the one the client finds at the slot's middle, as a press there
    /// finds it, which is not always the one the slot's own record names; a slot where the client
    /// finds nothing is left out.
    fn slots(&self) -> Option<Vec<crate::hooks::PackSlot>> {
        // SAFETY: the table's `ui-elements` read, checked through its anchor: null until the
        // interface exists.
        let elements = unsafe { *(self.elements as *const *mut c_void) };
        if elements.is_null() {
            return None;
        }
        // SAFETY: the table's `find-ui-element`, on the keeper, with the grid's number.
        let grid = unsafe {
            let find: FindElement = std::mem::transmute(self.find);
            find(elements, self.id)
        };
        if grid.is_null() {
            return None;
        }
        // SAFETY: an element starts with its methods' table; a list of items keeps its own hearing
        // of messages at its place.
        let own = unsafe { *(*(grid as *const *const usize)).add(self.method.1) };
        if own != self.method.0 {
            return None;
        }
        // SAFETY: the table's `element-shown`, `element-screen-left` and `element-screen-top` on
        // the grid and its slots; the list of slots and each slot's item and box where the table
        // says.
        unsafe {
            let shown: ElementAsks = std::mem::transmute(self.shown);
            if shown(grid) & 0xFF == 0 {
                return None;
            }
            let left: ElementAsks = std::mem::transmute(self.left);
            let top: ElementAsks = std::mem::transmute(self.top);
            let count = (*((grid as usize + self.count) as *const u32)).min(512) as usize;
            let list = *((grid as usize + self.items) as *const *const *mut c_void);
            if list.is_null() {
                return Some(Vec::new());
            }
            let at = |base: *mut c_void, o: usize| *((base as usize + o) as *const i32);
            let at_point: ItemAtPoint = std::mem::transmute(self.at_point);
            #[allow(clippy::cast_possible_wrap)]
            // LINT-OK: the screen's place is a whole number the client keeps unsigned, read signed.
            let (gx, gy) = (left(grid) as i32, top(grid) as i32);
            let mut out = Vec::new();
            for k in 0..count {
                let slot = *list.add(k);
                if slot.is_null() {
                    continue;
                }
                if *((slot as usize + self.item) as *const u32) == 0 {
                    continue;
                }
                #[allow(clippy::cast_precision_loss, clippy::cast_possible_wrap)]
                // LINT-OK: the screen's place is a whole number the client keeps unsigned, read signed.
                let (x, y) = (left(slot) as i32 as f32, top(slot) as i32 as f32);
                #[allow(clippy::cast_precision_loss)]
                let (w, h) = (
                    (at(slot, self.edges[2]) - at(slot, self.edges[0])) as f32,
                    (at(slot, self.edges[3]) - at(slot, self.edges[1])) as f32,
                );
                // The item a press at the slot's middle takes: the list's own finding there.
                #[allow(clippy::cast_possible_truncation)]
                // LINT-OK: a place on the screen, whole pixels.
                let (mx, my) = ((x + w / 2.0) as i32 - gx, (y + h / 2.0) as i32 - gy);
                let found = at_point(grid, mx, my);
                if found.is_null() {
                    continue;
                }
                let item = *((found as usize + self.item) as *const u32);
                if item == 0 {
                    continue;
                }
                out.push((item, x, y, w, h));
            }
            Some(out)
        }
    }
}

/// The pack's grid's places from `table`, each found (`at`); none when any is missing.
fn pack_places(table: &Table, at: &dyn Fn(&str) -> Option<usize>) -> Option<PackPlaces> {
    let find = table.entry("find-ui-element")?;
    let list = table.entry("item-list")?;
    let field = |e: &crate::table::Entry, name: &str| e.field(name).map(|v| v as usize);
    Some(PackPlaces {
        elements: at("ui-elements")?,
        find: at("find-ui-element")?,
        id: find.value("pack_grid")?,
        method: (at("item-list")?, list.value("method")? as usize),
        items: field(list, "items")?,
        count: field(list, "items_count")?,
        item: field(list, "item")?,
        shown: at("element-shown")?,
        left: at("element-screen-left")?,
        top: at("element-screen-top")?,
        edges: [
            field(find, "left")?,
            field(find, "top")?,
            field(find, "right")?,
            field(find, "bottom")?,
        ],
        at_point: at("list-item-at-point")?,
    })
}

/// The map's places from `table`, each found (`at`); none when any is missing.
fn map_places(table: &Table, at: &dyn Fn(&str) -> Option<usize>) -> Option<MapPlaces> {
    let find = table.entry("find-ui-element")?;
    let map = table.entry("map-panel")?;
    let field = |e: &crate::table::Entry, name: &str| e.field(name).map(|v| v as usize);
    Some(MapPlaces {
        elements: at("ui-elements")?,
        find: at("find-ui-element")?,
        id: find.value("map")?,
        method: (at("map-panel")?, map.value("method")? as usize),
        shown: at("element-shown")?,
        left: at("element-screen-left")?,
        top: at("element-screen-top")?,
        edges: [field(find, "left")?, field(find, "top")?],
        marker: field(map, "player_marker")?,
        area: [
            field(map, "area_left")?,
            field(map, "area_top")?,
            field(map, "area_right")?,
            field(map, "area_bottom")?,
        ],
    })
}

impl ViewPlaces {
    /// The 3D view's element, checked to be the one whose resizing and moving the table names;
    /// null when there is none, or another.
    fn view(&self) -> *mut c_void {
        // SAFETY: the table's `ui-elements` read, checked through its anchor: null until the
        // interface exists.
        let elements = unsafe { *(self.elements as *const *mut c_void) };
        if elements.is_null() {
            return std::ptr::null_mut();
        }
        // SAFETY: the table's `find-ui-element`, on the keeper, with the 3D view's number.
        let view = unsafe {
            let find: FindElement = std::mem::transmute(self.find);
            find(elements, self.view_id)
        };
        if view.is_null() {
            return view;
        }
        // SAFETY: an element of the interface starts with its methods' table, where the 3D view's
        // keeps its resizing and moving at their places.
        let (resize, moved) = unsafe {
            let methods = *(view as *const *const usize);
            (*methods.add(self.resize.1), *methods.add(self.moved.1))
        };
        if resize != self.resize.0 || moved != self.moved.0 {
            return std::ptr::null_mut();
        }
        view
    }
}

/// The most units of a line read.
const MAX_LINE: usize = 4096;

/// The wide string at `text`, up to its NUL or [`MAX_LINE`] units.
///
/// # Safety
/// `text` is null, or readable up to a NUL.
unsafe fn wide(text: *const u16) -> String {
    if text.is_null() {
        return String::new();
    }
    let mut len = 0;
    // SAFETY: readable up to the NUL, where the loop stops.
    while len < MAX_LINE && unsafe { *text.add(len) } != 0 {
        len += 1;
    }
    // SAFETY: the `len` units before it were just read.
    String::from_utf16_lossy(unsafe { std::slice::from_raw_parts(text, len) })
}

/// An address as the table writes one: in a 32-bit process every address fits.
fn addr(at: usize) -> u32 {
    u32::try_from(at).unwrap_or(u32::MAX)
}

fn to_wide(text: &str) -> Vec<u16> {
    text.encode_utf16()
        .filter(|&u| u != 0)
        .chain(std::iter::once(0))
        .collect()
}

/// The client, reached through the table's calls and reads.
struct Retail(Addresses);

impl Retail {
    /// `f` with a client text value holding `text`, let go after.
    fn with_text(&self, text: &str, f: impl FnOnce(*mut *const u16)) {
        let w = to_wide(text);
        let mut value: *const u16 = std::ptr::null();
        // SAFETY: the table's `make-text` and `free-text`, called as it gives them: they make the
        // client's text value in `value` (one pointer) from `w`, and let it go.
        unsafe {
            let make: MakeText = std::mem::transmute(self.0.make_text);
            let free: FreeText = std::mem::transmute(self.0.free_text);
            make(&mut value, w.as_ptr());
            f(&mut value);
            free(&mut value);
        }
    }

    fn getter(at: usize) -> *mut c_void {
        // SAFETY: a getter of the table's, which takes nothing and returns a pointer or null.
        unsafe {
            let g: Getter = std::mem::transmute(at);
            g()
        }
    }
}

impl Client for Retail {
    fn screen(&self) -> Option<u32> {
        // SAFETY: the table's `screen-now` read, checked through its anchor: a pointer, null
        // until the screens exist, to a value holding the current screen at `current`.
        unsafe {
            let flow = *(self.0.screen_now as *const usize);
            (flow != 0).then(|| *((flow + self.0.screen_current) as *const u32))
        }
    }

    fn print(&mut self, text: &str, chat_type: i32) -> bool {
        let ui = Self::getter(self.0.ui_system);
        if ui.is_null() {
            return false;
        }
        self.with_text(text, |value| {
            // SAFETY: the table's `print-chat-line`, on the interface handler, as the client's
            // own plugin interface calls it: not offered to add-ons, the main window.
            unsafe {
                let print: PrintChatLine = std::mem::transmute(self.0.print_chat_line);
                print(ui, value, chat_type, 0, 0);
            }
        });
        true
    }

    fn say(&mut self, text: &str) {
        let chat = Self::getter(self.0.chat_system);
        if chat.is_null() {
            return;
        }
        // SAFETY: the window the handler's last line came from, at its `last_window` field.
        let window = unsafe { *((chat as usize + self.0.last_window) as *const u32) };
        self.with_text(text, |value| {
            // SAFETY: the table's `say-line`, at its own address, so through `line-typed` as a
            // line from the chat bar goes.
            unsafe {
                let say: LineTyped = std::mem::transmute(self.0.say_line);
                say(chat, value, window);
            }
        });
    }

    fn sound(&mut self) -> Option<&mut dyn crate::sound::SoundOut> {
        if self.0.sound.is_some() {
            Some(self)
        } else {
            None
        }
    }

    fn device(&mut self) -> Option<Box<dyn crate::draw::Device + '_>> {
        screen::device()
    }

    fn radar(&mut self) -> Option<crate::radar_marks::RadarPanel> {
        self.0.radar?.panel()
    }

    fn map(&mut self) -> Option<crate::map_marks::MapPanel> {
        self.0.map?.panel()
    }

    fn post_mouse(
        &mut self,
        message: &crate::posted::Posted,
        down: bool,
    ) -> Result<String, String> {
        screen::post_mouse(message, down)
    }

    fn window_captures(&mut self) -> Option<bool> {
        screen::window_captures()
    }

    fn inventory_request(&mut self) -> Option<(u32, u32)> {
        let (r, kind, item) = self.0.inventory_request?;
        // SAFETY: the table's `inventory-request` read, checked through its anchor: the client's
        // own two words, always there.
        unsafe { Some((*((r + kind) as *const u32), *((r + item) as *const u32))) }
    }

    fn client_drag(&mut self) -> Option<(bool, usize)> {
        let (elements, started, carried) = self.0.drag_state?;
        // SAFETY: the table's `ui-elements` read, checked through its anchor: null until the
        // interface exists; then the keeper's drag fields where the table says.
        unsafe {
            let keeper = *(elements as *const usize);
            if keeper == 0 {
                return None;
            }
            Some((
                *((keeper + started) as *const u8) != 0,
                *((keeper + carried) as *const usize),
            ))
        }
    }

    fn pack_slots(&mut self) -> Option<Vec<crate::hooks::PackSlot>> {
        self.0.pack?.slots()
    }

    fn chat_history(&mut self) -> Result<crate::hooks::ChatBar, String> {
        match self.0.main_chat {
            Some(c) => c.history(),
            None => Err("the hook table's main chat was not found in this client".to_owned()),
        }
    }

    fn game_viewport(&mut self) -> Option<(f32, f32, f32, f32)> {
        type Viewport = unsafe extern "C" fn(*mut u32, *mut u32, *mut u32, *mut u32);
        let at = self.0.game_viewport?;
        let (mut x, mut y, mut w, mut h) = (0u32, 0u32, 0u32, 0u32);
        // SAFETY: the table's `game-viewport`, a function of the client's that writes four whole
        // numbers where its arguments point.
        unsafe {
            let f: Viewport = std::mem::transmute(at);
            f(&mut x, &mut y, &mut w, &mut h);
        }
        #[allow(clippy::cast_precision_loss)] // a screen's pixels
        (w > 0 && h > 0).then_some((x as f32, y as f32, w as f32, h as f32))
    }

    fn enter(&mut self, character: u32) {
        let player = Self::getter(self.0.player_system);
        if player.is_null() {
            return;
        }
        // SAFETY: the table's `enter-world-as`, on the session handler, with a character of the
        // account's list, as the character screen's Enter World calls it.
        unsafe {
            let enter: OneArgument = std::mem::transmute(self.0.enter_world_as);
            enter(player, character);
        }
    }

    fn take_back_question(&mut self, kind: u32, context: u32) -> bool {
        // A fellowship invitation's box never hears of the take-back: the panel's claim on it let
        // go, then the box closed the client's own way, so the panel's own hearing of the close
        // sends no answer of its own.
        if kind == FELLOWSHIP_KIND {
            let panel = FELLOWSHIP_PANEL.load(std::sync::atomic::Ordering::Relaxed);
            let (Some(close), Some((bx, question)), true) = (
                self.0.dialog_closed,
                FELLOWSHIP_FIELDS.get().copied(),
                panel != 0,
            ) else {
                return false;
            };
            // SAFETY: the fellowship panel the client made its invitation box on, its box and the
            // question's number at the table's `box` and `question`, read and written on the
            // client's own thread; and the table's `dialog-closed`, which takes a dialog's number
            // and leaves the stack to its caller.
            return unsafe {
                crate::hooks::close_fellowship_box(
                    |a| *(a as *const usize),
                    |a, v| *(a as *mut usize) = v,
                    |d| {
                        let close: unsafe extern "C" fn(usize) = std::mem::transmute(close);
                        close(d);
                    },
                    panel,
                    (bx, question),
                    context,
                )
            };
        }
        let Some(at) = self.0.question_taken_back else {
            return false;
        };
        // SAFETY: the table's `question-taken-back`, a function taking the question's kind and
        // number on the stack and taking them off itself, as the client's handling of the
        // server's withdrawal calls it; it reads neither its object nor anything else of ours.
        unsafe {
            let take_back: unsafe extern "system" fn(u32, u32) -> u32 = std::mem::transmute(at);
            take_back(kind, context);
        }
        true
    }

    fn end_client(&mut self) {
        let Some(at) = self.0.end_client else {
            return;
        };
        // SAFETY: the table's `end-client`, a function of no arguments, as the client's own exit
        // calls it.
        unsafe {
            let end: extern "C" fn() = std::mem::transmute(at);
            end();
        }
    }

    fn leave(&mut self, now: bool) {
        let player = Self::getter(self.0.player_system);
        if player.is_null() {
            return;
        }
        // SAFETY: the table's `leave-world`, on the session handler, as the game's log-off calls
        // it (at once when `now`).
        unsafe {
            let leave: OneArgument = std::mem::transmute(self.0.leave_world);
            leave(player, u32::from(now));
        }
    }

    fn last_input(&self) -> Option<f64> {
        let (at, last) = self.0.input_manager?;
        // SAFETY: the table's `input-manager` read, checked through its anchor: a pointer, null
        // until the client's window is made, to the handler, which keeps the time as a double
        // at `last`, on the client's own thread.
        unsafe {
            let handler = *(at as *const usize);
            (handler != 0).then(|| *((handler + last) as *const f64))
        }
    }

    fn open_dialogs(&self) -> Option<u32> {
        let (alone, grouped) = self.0.dialogs?;
        // SAFETY: the table's `dialogs-on-screen` and `grouped-dialogs-on-screen` reads, checked
        // through their anchor: the client's two counts of dialogs on screen, read on its thread.
        unsafe { Some((*(alone as *const u32)).saturating_add(*(grouped as *const u32))) }
    }

    fn fellowship_box(&self) -> Option<bool> {
        let panel = FELLOWSHIP_PANEL.load(std::sync::atomic::Ordering::Relaxed);
        let (bx, _) = FELLOWSHIP_FIELDS.get().copied()?;
        // SAFETY: the fellowship panel the client made its invitation box on (`fellowship-box-made`),
        // which lives as long as the game's interface; its box at the table's `box`.
        (panel != 0).then(|| unsafe { *((panel + bx) as *const usize) } != 0)
    }

    fn set_last_input(&mut self, t: f64) -> bool {
        let Some((at, last)) = self.0.input_manager else {
            return false;
        };
        // SAFETY: as `last_input`: the handler's double at `last`, written on the client's own
        // thread, as its own handling of a key or a mouse move writes it.
        unsafe {
            let handler = *(at as *const usize);
            if handler == 0 {
                return false;
            }
            *((handler + last) as *mut f64) = t;
        }
        true
    }

    fn game_time(&self) -> Option<f64> {
        let at = self.0.game_clock?;
        // SAFETY: the table's `game-clock` read, checked through its anchor: the game's clock, a
        // double the client keeps for the whole of its run.
        let t = unsafe { *(at as *const f64) };
        // Zero until the server first sets it.
        (t > 0.0).then_some(t)
    }

    fn window(&self) -> Option<crate::hooks::WindowSeen> {
        screen::window_seen()
    }

    fn world_view(&self) -> Option<crate::viewfit::Seen> {
        let v = self.0.view?;
        let view = v.view();
        // SAFETY: the table's `render-device` read: the renderer, null before it exists.
        let renderer = unsafe { *(v.renderer as *const *mut c_void) };
        if view.is_null() || renderer.is_null() {
            return None;
        }
        // SAFETY: the table's `display-width` and `display-height`, on the renderer; and the
        // view's box's edges, where an element keeps them.
        unsafe {
            let width: DisplaySize = std::mem::transmute(v.width);
            let height: DisplaySize = std::mem::transmute(v.height);
            let edge = |k: usize| *((view as usize + v.edges[k]) as *const i32);
            Some(crate::viewfit::Seen {
                display: (width(renderer), height(renderer)),
                view: crate::viewfit::ViewBox {
                    x: edge(0),
                    y: edge(1),
                    width: edge(2) - edge(0) + 1,
                    height: edge(3) - edge(1) + 1,
                },
            })
        }
    }

    fn crash(&mut self) {
        if let Some(path) = LOG.get() {
            for line in hooks::take_log(&HOOKS.0) {
                log(path, &line);
            }
            log(
                path,
                "crash: the test asked for a crash; the client crashes now",
            );
        }
        crash::crash_now();
    }

    fn force_display(&mut self, size: Option<(u32, u32)>) -> bool {
        let Some(at) = self.0.force_display else {
            return false;
        };
        let (on, (w, h)) = size.map_or((0, (0, 0)), |s| (1, s));
        // SAFETY: the table's `force-display-size`: whether to force, a width and a height.
        unsafe {
            let force: ForceDisplay = std::mem::transmute(at);
            force(on, w, h);
        }
        true
    }

    fn fit_world_view(&mut self, b: crate::viewfit::ViewBox) -> bool {
        let Some(v) = self.0.view else {
            return false;
        };
        let view = v.view();
        if view.is_null() {
            return false;
        }
        // SAFETY: the 3D view's own resizing and moving (`view-resize`, `view-move`), on the view
        // the table's finder gave and whose methods they are, as the client's layouts call them.
        unsafe {
            let resize: PlaceView = std::mem::transmute(v.resize.0);
            let moved: PlaceView = std::mem::transmute(v.moved.0);
            resize(view, b.width, b.height);
            moved(view, b.x, b.y);
        }
        true
    }

    fn selected(&self) -> Option<u32> {
        let at = self.0.selected_object?;
        // SAFETY: the table's `selected-object` read, checked through its anchor: the selected
        // object's id.
        Some(unsafe { *(at as *const u32) })
    }

    fn select(&mut self, id: u32) {
        let Some(at) = self.0.select_object else {
            return;
        };
        // SAFETY: the table's `select-object`, with an id and not forced.
        unsafe {
            let select: SelectObject = std::mem::transmute(at);
            select(id, 0);
        }
    }

    fn use_object(&mut self, id: u32) {
        let Some(at) = self.0.use_object else {
            return;
        };
        if Self::getter(self.0.ui_system).is_null() {
            return;
        }
        // SAFETY: the table's `use-object`, with an id and no target, as the client's own use of
        // an object from its interface calls it; once the interface exists.
        unsafe {
            let use_it: UseObject = std::mem::transmute(at);
            use_it(id, 0, 0);
        }
    }

    fn examine(&mut self, id: u32) {
        let Some(at) = self.0.examine_object else {
            return;
        };
        if Self::getter(self.0.ui_system).is_null() {
            return;
        }
        // SAFETY: the table's `examine-object`, with an id, as the client's examination of an
        // object calls it; once the interface exists.
        unsafe {
            let examine: ExamineObject = std::mem::transmute(at);
            examine(id);
        }
    }

    fn split_slider(&self) -> Option<(u32, u32)> {
        let (amount, size) = self.0.split_amount?;
        // SAFETY: the table's `split-amount` read, checked through its anchor: the slider's
        // count, and the stack's size at its `size` field.
        Some(unsafe { (*(amount as *const u32), *(size as *const u32)) })
    }

    fn put_in(&mut self, item: u32, container: u32, slot: u32) {
        let Some(at) = self.0.put_in_container else {
            return;
        };
        if Self::getter(self.0.ui_system).is_null() {
            return;
        }
        // SAFETY: the table's `put-in-container`, as the client's own interface for plugins calls
        // it: the item, the container, nothing to drop onto, no merge, the slot.
        unsafe {
            let put: PutInContainer = std::mem::transmute(at);
            put(item, container, 0, 0, slot);
        }
    }

    fn drop_item(&mut self, item: u32) {
        let Some(at) = self.0.drop_on_ground else {
            return;
        };
        if Self::getter(self.0.ui_system).is_null() {
            return;
        }
        // SAFETY: the table's `drop-on-ground`: the item, onto nothing, allowed to drop.
        unsafe {
            let drop_it: DropOnGround = std::mem::transmute(at);
            drop_it(item, 0, 1);
        }
    }

    fn merge(&mut self, from: u32, to: u32) {
        let Some(at) = self.0.merge_stacks else {
            return;
        };
        if Self::getter(self.0.ui_system).is_null() {
            return;
        }
        // SAFETY: the table's `merge-stacks`: the stack merged from, the one merged into, and
        // zero, as a drag of one onto the other passes.
        unsafe {
            let merge: MergeStacks = std::mem::transmute(at);
            merge(from, to, 0);
        }
    }

    fn close_vendor(&mut self) {
        let Some(at) = self.0.close_vendor else {
            return;
        };
        let ui = Self::getter(self.0.ui_system);
        if ui.is_null() {
            return;
        }
        // SAFETY: the table's `close-vendor`, on the interface handler, with zero, as the vendor
        // panel's close calls it.
        unsafe {
            let close: CloseVendor = std::mem::transmute(at);
            close(ui, 0);
        }
    }

    fn open_vendor(&self) -> Option<u32> {
        let field = self.0.open_vendor?;
        let ui = Self::getter(self.0.ui_system);
        if ui.is_null() {
            return None;
        }
        // SAFETY: the interface handler the table's `ui-system` gives, and its `open_vendor`
        // field: the id of the vendor it has open, zero for none.
        Some(unsafe { *((ui as usize + field) as *const u32) })
    }

    fn show_panel(&mut self, panel: u32, shown: bool) {
        let Some(at) = self.0.show_panel else {
            return;
        };
        if Self::getter(self.0.ui_system).is_null() {
            return;
        }
        // SAFETY: the table's `show-panel`: a panel number, and whether to show it.
        unsafe {
            let show: ShowPanel = std::mem::transmute(at);
            show(panel, u32::from(shown));
        }
    }

    fn body(&self) -> (Option<Position>, bool) {
        let Some(w) = self.0.world else {
            return (None, false);
        };
        // SAFETY: the table's `world-view` read, checked through its anchor: a pointer, null until
        // the world exists, to the view; its fields the command interpreter (and its run lock)
        // and the player's body (and its cell, rotation and origin), each null until it exists.
        unsafe {
            let view = *(w.at as *const usize);
            if view == 0 {
                return (None, false);
            }
            let interp = *((view + w.command_interp) as *const usize);
            let autorun = interp != 0 && *((interp + w.interp_autorun) as *const u32) != 0;
            let body = *((view + w.player_body) as *const usize);
            if body == 0 {
                return (None, autorun);
            }
            let f = |at: usize| *((body + at) as *const f32);
            let cell = *((body + w.body_cell) as *const u32);
            let (r, o) = (w.body_rotation, w.body_origin);
            let place = Position::new(
                CellId(cell),
                Frame::new(
                    Vec3::new(f(o), f(o + 4), f(o + 8)),
                    Quat::new(f(r), f(r + 4), f(r + 8), f(r + 12)),
                ),
            );
            (Some(place), autorun)
        }
    }

    fn body_state(&self, id: u32) -> Option<u32> {
        let (at, state) = self.0.find_body?;
        // SAFETY: the table's `find-body`, with an object's id: the body the client simulates for
        // it, null when it holds none; and its physics state word at the table's `state`.
        unsafe {
            let find: FindBody = std::mem::transmute(at);
            let body = find(id);
            if body.is_null() {
                return None;
            }
            Some(*((body as usize + state) as *const u32))
        }
    }

    fn turn_to(&mut self, degrees: f32) {
        let (Some(at), Some(interp)) = (self.0.turn_to_heading, self.interp()) else {
            return;
        };
        // SAFETY: the table's `turn-to-heading`, on the command interpreter, as the client's own
        // interface for plugins calls it.
        unsafe {
            let turn: TurnToHeading = std::mem::transmute(at);
            turn(interp, degrees, 0);
        }
    }

    fn set_heading(&mut self, degrees: f32) {
        let (Some(at), Some(body)) = (self.0.set_heading, self.player_body()) else {
            return;
        };
        // SAFETY: the table's `set-heading`, on the player's body, with the heading and one, as the
        // client's own callers pass it.
        unsafe {
            let set: SetHeading = std::mem::transmute(at);
            set(body, degrees, 1);
        }
    }

    fn set_autorun(&mut self, on: bool) {
        let (Some(at), Some(interp)) = (self.0.set_autorun, self.interp()) else {
            return;
        };
        // SAFETY: the table's `set-autorun`, on the command interpreter, telling the movement, as
        // the client's own interface for plugins calls it.
        unsafe {
            let set: SetAutorun = std::mem::transmute(at);
            set(interp, u32::from(on), 1);
        }
    }

    fn hold_motion(&mut self, motion: u32, on: bool) {
        let (Some(at), Some(interp)) = (self.0.hold_motion, self.interp()) else {
            return;
        };
        // SAFETY: the table's `hold-motion`, on the command interpreter, as a movement key's press
        // and letting go call it.
        unsafe {
            let hold: HoldMotion = std::mem::transmute(at);
            hold(interp, motion, u32::from(on));
        }
    }

    fn hold_walk(&mut self, on: bool) {
        let (Some(at), Some(interp)) = (self.0.hold_walk, self.interp()) else {
            return;
        };
        // SAFETY: the table's `hold-walk-key`, on the command interpreter, as the run and walk
        // key's press and letting go call it.
        unsafe {
            let hold: HoldWalk = std::mem::transmute(at);
            hold(interp, u32::from(on));
        }
    }

    fn camera_control(&mut self, control: u32, on: bool) {
        let (Some(at), Some((callback, current_set))) =
            (self.0.camera_control, self.0.camera_fields)
        else {
            return;
        };
        let say = |line: String| {
            if let Some(path) = LOG.get() {
                log(path, &line);
            }
        };
        let Some(manager) = self
            .0
            .world
            .and_then(|w| w.camera_manager)
            .and_then(|field| self.view_field(|_| field))
        else {
            say(format!(
                "camera {control:#04x} {on}: no camera controller, not worked"
            ));
            return;
        };
        // SAFETY: the controller the client's world view holds, and its current camera set's
        // place in it, from the table.
        let set = unsafe { *((manager as usize + current_set) as *const usize) };
        // Written before the call, so a log that ends here still says what was called on what.
        say(format!(
            "camera {control:#04x} {on}: controller {:#010x}, handler {:#010x}, camera set {set:#010x}",
            manager as usize,
            manager as usize + callback
        ));
        if set == 0 {
            say(format!(
                "camera {control:#04x} {on}: no camera set yet, not worked"
            ));
            return;
        }
        // The event the camera's keys give it: the control's number first, whether it is pressed
        // at byte 0x20; the handler reads nothing else of it for these controls.
        let mut event = [0u8; 0x40];
        event[..4].copy_from_slice(&control.to_le_bytes());
        event[0x20] = u8::from(on);
        // SAFETY: the table's `camera-control`, called on the controller's handler of actions
        // (the part of the controller its keys call it on), with an event of the layout its keys
        // give it, alive for the call; the controller has a camera set for it to work.
        unsafe {
            let control: CameraControl = std::mem::transmute(at);
            control(
                (manager as usize + callback) as *mut c_void,
                event.as_mut_ptr(),
            );
        }
    }

    fn charge_jump(&mut self) {
        let (Some(at), Some(interp)) = (self.0.charge_jump, self.interp()) else {
            return;
        };
        // SAFETY: the table's `charge-jump`, on the command interpreter, as the jump key's press
        // calls it.
        unsafe {
            let charge: ChargeJump = std::mem::transmute(at);
            charge(interp);
        }
    }

    fn jump(&mut self) {
        let (Some(at), Some(interp)) = (self.0.jump, self.interp()) else {
            return;
        };
        // SAFETY: the table's `jump`, on the command interpreter, with one (the client moves the
        // body itself), as the jump key's letting go calls it.
        unsafe {
            let jump: Jump = std::mem::transmute(at);
            jump(interp, 1);
        }
    }

    fn put_down_jump(&mut self) {
        let (Some(at), Some(interp)) = (self.0.put_down_jump, self.interp()) else {
            return;
        };
        // SAFETY: the table's `put-down-jump`, on the command interpreter, as the client's own
        // loss of the character's movement to the server calls it.
        unsafe {
            let put_down: PutDownJump = std::mem::transmute(at);
            put_down(interp);
        }
    }

    fn press_movement_key(&mut self, action: u32, pressed: bool) {
        let (Some(at), Some(pressed_at), Some(interp)) =
            (self.0.press_movement_key, self.0.pressed_at, self.interp())
        else {
            return;
        };
        // The action as the movement keys give it: its number first, whether it is pressed at the
        // table's place; the handler reads nothing else of it for the movement keys.
        let mut event = [0u8; 0x48];
        event[..4].copy_from_slice(&action.to_le_bytes());
        let Some(b) = event.get_mut(pressed_at) else {
            return;
        };
        *b = u8::from(pressed);
        // SAFETY: the table's `press-movement-key`, the client's handler of the movement keys
        // through its hook, called on the command interpreter (the part of it the keys call),
        // with an action of the layout the keys give it, alive for the call.
        unsafe {
            let key: MovementKey = std::mem::transmute(at);
            key(interp, event.as_mut_ptr());
        }
    }

    fn stance(&self) -> Option<u32> {
        let combat = Self::getter(self.0.combat_system?);
        if combat.is_null() {
            return None;
        }
        // SAFETY: the combat handler the table's `combat-system` gives, and its `stance` field.
        Some(unsafe { *((combat as usize + self.0.stance?) as *const u32) })
    }

    fn set_combat_mode(&mut self, mode: u32) {
        let (Some(at), Some(get)) = (self.0.set_combat_mode, self.0.combat_system) else {
            return;
        };
        let combat = Self::getter(get);
        if combat.is_null() {
            return;
        }
        // SAFETY: the table's `set-combat-mode`, on the combat handler, with the stance and its
        // checks on, as the stance key calls it.
        unsafe {
            let set: SetCombatMode = std::mem::transmute(at);
            set(combat, mode, 1);
        }
    }

    fn attack(&mut self, height: u32, power: f32) {
        let (Some(start), Some(release), Some(get)) = (
            self.0.set_attack_height,
            self.0.release_attack,
            self.0.combat_system,
        ) else {
            return;
        };
        let combat = Self::getter(get);
        if combat.is_null() {
            return;
        }
        // SAFETY: the table's `set-attack-height` and `release-attack`, on the combat handler: an
        // attack button's press (the height, and the attack started at the selected target),
        // then its letting go at the power.
        unsafe {
            let start: SetAttackHeight = std::mem::transmute(start);
            start(combat, height);
            let release: ReleaseAttack = std::mem::transmute(release);
            release(combat, height, power);
        }
    }

    fn stop_attack(&mut self) {
        let (Some(at), Some(get)) = (self.0.abort_attack, self.0.combat_system) else {
            return;
        };
        let combat = Self::getter(get);
        if combat.is_null() {
            return;
        }
        // SAFETY: the table's `abort-attack`, on the combat handler.
        unsafe {
            let stop: AbortAttack = std::mem::transmute(at);
            stop(combat);
        }
    }

    fn cast(&mut self, spell: u32) {
        let Some(at) = self.0.cast_spell else {
            return;
        };
        if Self::getter(self.0.ui_system).is_null() {
            return;
        }
        // SAFETY: the table's `cast-spell`, with the spell and one, as the spell bar calls it.
        unsafe {
            let cast: CastSpell = std::mem::transmute(at);
            cast(spell, 1);
        }
    }

    fn player_options(&self) -> Option<(u32, u32)> {
        let (first, second) = self.0.option_words?;
        let at = self.options_at()?;
        // SAFETY: the session handler `player-system` gives, its `player_options` field, and the
        // two words of bits `set-option`'s fields name in it.
        Some(unsafe {
            (
                *((at + first) as *const u32),
                *((at + second) as *const u32),
            )
        })
    }

    fn set_option(&mut self, option: u32, on: bool) {
        let (Some(set), Some(at)) = (self.0.set_option, self.options_at()) else {
            return;
        };
        // SAFETY: the table's `set-option`, on the character's options the session handler
        // holds, with an option's number and on or off, as the options panel's checkbox calls it.
        unsafe {
            let set_option: SetOption = std::mem::transmute(set);
            set_option(at as *mut c_void, option, u32::from(on));
        }
    }

    fn next_action_number(&mut self) -> u32 {
        let Some(s) = self.0.sender else {
            return 0;
        };
        // SAFETY: the table's `next-action-number`, which takes nothing and answers the number.
        unsafe {
            let next: NextNumber = std::mem::transmute(s.next_number);
            next()
        }
    }

    fn send_action(&mut self, bytes: &[u8]) -> bool {
        let (Some(s), Ok(len)) = (self.0.sender, u32::try_from(bytes.len())) else {
            return false;
        };
        // SAFETY: the client's own allocator, the one its senders' bytes come from, so the
        // client lets them go as it lets its own go; `len` bytes, filled before they are handed
        // over. The table's `send-game-action` takes the bytes and their length and keeps the
        // bytes; its answer is in its low byte.
        unsafe {
            let allocate: Allocate = std::mem::transmute(s.allocate);
            let at = allocate(bytes.len());
            if at.is_null() {
                return false;
            }
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), at, bytes.len());
            let send: SendGameAction = std::mem::transmute(s.send);
            send(at, len) & 0xFF != 0
        }
    }

    fn keymap(&mut self) -> Option<&mut dyn crate::keys::KeyMap> {
        if self.0.keys.is_some() {
            Some(self)
        } else {
            None
        }
    }

    fn test_key(&mut self, offset: u32, down: bool) -> bool {
        Retail::test_key(self, offset, down)
    }

    fn return_action_number(&mut self) {
        let Some(s) = self.0.sender else {
            return;
        };
        // SAFETY: the table's `return-action-number`, which takes nothing.
        unsafe {
            let give_back: ReturnNumber = std::mem::transmute(s.return_number);
            give_back();
        }
    }
}

impl Retail {
    /// The character's options, in the session handler, while it exists.
    fn options_at(&self) -> Option<usize> {
        let at = self.0.player_options?;
        let player = Self::getter(self.0.player_system);
        (!player.is_null()).then(|| player as usize + at)
    }

    /// The world view's field `at`: a pointer, none while it or the view is null.
    fn view_field(&self, at: impl Fn(&WorldView) -> usize) -> Option<*mut c_void> {
        let w = self.0.world?;
        // SAFETY: the table's `world-view` read and its field, as `body` reads them.
        let p = unsafe {
            let view = *(w.at as *const usize);
            if view == 0 {
                return None;
            }
            *((view + at(&w)) as *const usize)
        };
        (p != 0).then_some(p as *mut c_void)
    }

    fn interp(&self) -> Option<*mut c_void> {
        self.view_field(|w| w.command_interp)
    }

    fn player_body(&self) -> Option<*mut c_void> {
        self.view_field(|w| w.player_body)
    }
}

/// Whether the player is typing into a line or box of the client's, where that can be told.
fn typing() -> bool {
    ADDRESSES
        .get()
        .and_then(|a| a.keys)
        .is_some_and(|k| k.typing())
}

/// The client's own allocator: the C runtime's `malloc`, from the runtime library the client
/// loads at its start; none when it is not there.
fn client_allocator() -> Option<usize> {
    let name = to_wide("MSVCR70.dll");
    // SAFETY: a NUL-terminated wide name; the module is not loaded by this call.
    let module = unsafe { GetModuleHandleW(name.as_ptr()) };
    if module.is_null() {
        return None;
    }
    // SAFETY: a loaded module and a NUL-terminated name.
    unsafe { GetProcAddress(module, c"malloc".as_ptr().cast()) }.map(|f| f as usize)
}

/// The bytes of a message the client holds, at the table's fields.
///
/// # Safety
/// `message` is one of the client's messages, alive for the call.
unsafe fn message_bytes<'a>(message: *const u8, a: &Addresses) -> &'a [u8] {
    // SAFETY: as this function's contract says: a pointer and a length at the table's fields.
    unsafe {
        let at = *(message.add(a.message_bytes) as *const *const u8);
        let len = *(message.add(a.message_length) as *const u32) as usize;
        if at.is_null() {
            &[]
        } else {
            std::slice::from_raw_parts(at, len)
        }
    }
}

/// `message-sending`: the message is copied before the client sends it (sending may let it go),
/// and the model takes it once it went.
unsafe extern "thiscall" fn message_sending(message: *const u8, to: u32, flags: u32) -> u32 {
    let Some(a) = ADDRESSES.get().copied() else {
        return 0;
    };
    let copy = if message.is_null() {
        Vec::new()
    } else {
        // SAFETY: the message the client is sending, alive for the call.
        unsafe { message_bytes(message, &a) }.to_vec()
    };
    // SAFETY: the trampoline `start` wrote for this entry, called as the client called us.
    let went = unsafe {
        let original: MessageSending = std::mem::transmute(a.message_sending);
        original(message, to, flags)
    };
    // A test's client: the client's own calls its first log-off went through.
    if copy.get(..4) == Some(&0xF653u32.to_le_bytes()[..])
        && LOG_OFF_CALLS.swap(false, std::sync::atomic::Ordering::Relaxed)
    {
        if let Some(path) = LOG.get() {
            log(
                path,
                &format!(
                    "log-off watch: the client's log-off (F653) sent through {}",
                    watch::calls_into(a.message_sending_at)
                ),
            );
        }
    }
    if went & 0xFF != 0 && !copy.is_empty() {
        let now = CLOCK.get_or_init(Instant::now).elapsed().as_secs_f64();
        let _ = catch_unwind(|| on_sent(&HOOKS.0, &copy, now));
    }
    went
}

/// `message-arrived`: the client queues the message first; one it queued is the session's too.
unsafe extern "thiscall" fn message_arrived(this: *mut c_void, message: *const u8) -> u32 {
    let Some(a) = ADDRESSES.get().copied() else {
        return 0;
    };
    // SAFETY: the trampoline `start` wrote for this entry, called as the client called us.
    let queued = unsafe {
        let original: MessageArrived = std::mem::transmute(a.message_arrived);
        original(this, message)
    };
    if queued != 0 && !message.is_null() {
        // SAFETY: a message the client holds (it just took a reference to it).
        let bytes = unsafe { message_bytes(message, &a) };
        let _ = catch_unwind(|| on_message(&HOOKS.0, bytes));
    }
    queued
}

/// `player-moved`: an action of the movement keys is heard of, then the client's handler takes it.
unsafe extern "thiscall" fn player_moved(this: *mut c_void, event: *mut u8) -> u32 {
    let Some(a) = ADDRESSES.get().copied() else {
        return 0;
    };
    if let (false, Some(pressed_at)) = (event.is_null(), a.pressed_at) {
        // SAFETY: the action the client hands its handler: its number first, the press at the
        // table's place, inside the action.
        let (action, pressed) = unsafe {
            (
                (event as *const u32).read_unaligned(),
                *event.add(pressed_at) != 0,
            )
        };
        let _ = catch_unwind(|| on_player_moved(&HOOKS.0, action, pressed));
    }
    let Some(at) = a.player_moved else {
        return 0;
    };
    // SAFETY: the trampoline `start` wrote for this entry, called as the client called us.
    unsafe {
        let original: MovementKey = std::mem::transmute(at);
        original(this, event)
    }
}

/// `palette-made`, as the client calls its palettes' maker: the palette being made (in `ecx`) and
/// where the maker returns to are counted, then the maker runs as it was called, its registers
/// and stack as they were.
#[unsafe(naked)]
unsafe extern "C" fn palette_made() {
    core::arch::naked_asm!(
        "push ecx",
        "push dword ptr [esp + 4]",
        "push ecx",
        "call {seen}",
        "add esp, 8",
        "pop ecx",
        "jmp dword ptr [{original}]",
        seen = sym palette_made_seen,
        original = sym PALETTE_MADE_ORIGINAL,
    );
}

/// The palette `palette` is being made, its maker to return to `returns_to`.
extern "C" fn palette_made_seen(palette: usize, returns_to: usize) {
    let _ = catch_unwind(|| {
        if let Ok(mut count) = PALETTES.try_lock() {
            if let Some(c) = count.as_mut() {
                c.made(addr(palette), addr(returns_to));
            }
        }
    });
}

/// `palette-let-go`: a palette counted, let go of while its count of references is one, is freed
/// by this call; then the client lets go of it.
unsafe extern "C" fn palette_let_go(palette: *mut u8) {
    let _ = catch_unwind(|| {
        if let Ok(mut count) = PALETTES.try_lock() {
            if let Some(c) = count.as_mut() {
                let p = addr(palette as usize);
                if c.tracked(p) {
                    let at = PALETTE_COUNT_AT.load(std::sync::atomic::Ordering::Relaxed);
                    // SAFETY: a palette the client made and has not let go of (it is counted), at
                    // the table's place of its count.
                    let refs = unsafe { (palette.add(at) as *const u32).read_unaligned() };
                    c.let_go(p, refs);
                }
            }
        }
    });
    let original = PALETTE_LET_GO_ORIGINAL.load(std::sync::atomic::Ordering::Relaxed);
    if original == 0 {
        return;
    }
    // SAFETY: the trampoline `start` wrote for this entry, called as the client called us.
    unsafe {
        let original: unsafe extern "C" fn(*mut u8) = std::mem::transmute(original);
        original(palette);
    }
}

/// Method `index` of the graphics object `object`, as its published interface lays them out.
///
/// # Safety
/// `object` is a live graphics object with at least `index + 1` methods.
unsafe fn method_of(object: *mut c_void, index: usize) -> usize {
    // SAFETY: as the caller promises; an object starts with its table of methods.
    unsafe { *(*(object.cast::<*const usize>())).add(index) }
}

/// The method that makes a device of the graphics object, and the one that resets a device: each
/// the sixteenth of its interface.
const MAKE_DEVICE_METHOD: usize = 16;
const RESET_DEVICE_METHOD: usize = 16;

/// The client's presentation request `asked` passed on by `ask`, through the full-screen fallback
/// when it has state: the client's own request when it is passed on as asked, a copy when it is
/// changed.
fn through_fallback(asked: *mut u32, mut ask: impl FnMut(*mut u32) -> i32) -> i32 {
    if asked.is_null() {
        return ask(asked);
    }
    let Ok(mut held) = FALLBACK.try_lock() else {
        return ask(asked);
    };
    let Some(fallback) = held.as_mut() else {
        return ask(asked);
    };
    // SAFETY: the client's request, the fourteen words the device reads.
    let request: crate::fullscreen::Request =
        unsafe { std::ptr::read_unaligned(asked.cast::<crate::fullscreen::Request>()) };
    let (hr, line) = fallback.present(&request, |r| {
        if *r == request {
            ask(asked)
        } else {
            let mut copy = *r;
            ask(copy.as_mut_ptr())
        }
    });
    drop(held);
    if let (Some(line), Some(path)) = (line, LOG.get()) {
        log(path, &line);
    }
    hr
}

/// `make-device-call`: the client makes its graphics device, through the full-screen fallback.
unsafe extern "system" fn make_device(
    graphics: *mut c_void,
    adapter: u32,
    kind: u32,
    window: *mut c_void,
    flags: u32,
    asked: *mut u32,
    made: *mut *mut c_void,
) -> i32 {
    type MakeDevice = unsafe extern "system" fn(
        *mut c_void,
        u32,
        u32,
        *mut c_void,
        u32,
        *mut u32,
        *mut *mut c_void,
    ) -> i32;
    // SAFETY: the graphics object the client calls this method of.
    let make: MakeDevice = unsafe { std::mem::transmute(method_of(graphics, MAKE_DEVICE_METHOD)) };
    // SAFETY: the client's own call, with the client's arguments and the request as it is passed.
    through_fallback(asked, |r| unsafe {
        make(graphics, adapter, kind, window, flags, r, made)
    })
}

/// `reset-device-call`: the client resets its graphics device, through the full-screen fallback.
unsafe extern "system" fn reset_device(device: *mut c_void, asked: *mut u32) -> i32 {
    type ResetDevice = unsafe extern "system" fn(*mut c_void, *mut u32) -> i32;
    // SAFETY: the device the client calls this method of.
    let reset: ResetDevice = unsafe { std::mem::transmute(method_of(device, RESET_DEVICE_METHOD)) };
    // SAFETY: the client's own call, with its device and the request as it is passed.
    through_fallback(asked, |r| unsafe { reset(device, r) })
}

/// The view fit's places from `table`, each found (`at`); none when any is missing.
fn view_places(table: &Table, at: &dyn Fn(&str) -> Option<usize>) -> Option<ViewPlaces> {
    let find = table.entry("find-ui-element")?;
    let field = |name: &str| find.field(name).map(|v| v as usize);
    let method = |name: &str| Some((at(name)?, table.entry(name)?.value("method")? as usize));
    Some(ViewPlaces {
        elements: at("ui-elements")?,
        find: at("find-ui-element")?,
        view_id: find.value("world_view")?,
        edges: [
            field("left")?,
            field("top")?,
            field("right")?,
            field("bottom")?,
        ],
        renderer: at("render-device")?,
        width: at("display-width")?,
        height: at("display-height")?,
        resize: method("view-resize")?,
        moved: method("view-move")?,
    })
}

/// Where the client's own drawing of its interface goes on (`scene-drawn`'s trampoline), once it
/// is hooked.
static SCENE_DRAWN: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// `scene-drawn`: what goes under the interface, then the client's own interface.
unsafe extern "C" fn scene_drawn() {
    let at = SCENE_DRAWN.load(std::sync::atomic::Ordering::Acquire);
    if at == 0 {
        return;
    }
    if let Some(a) = ADDRESSES.get().copied() {
        let now = CLOCK.get_or_init(Instant::now).elapsed().as_secs_f64();
        let _ = catch_unwind(|| crate::ui::on_scene_drawn(&HOOKS.0, &mut Retail(a), now));
    }
    // SAFETY: the trampoline `start` wrote for this entry, called as the client called us.
    unsafe {
        let original: unsafe extern "C" fn() = std::mem::transmute(at);
        original();
    }
}

/// `frame-presented`: a frame of the host's, then the client's own.
unsafe extern "thiscall" fn frame_presented(this: *mut c_void) -> u32 {
    let Some(a) = ADDRESSES.get().copied() else {
        return 0;
    };
    let now = CLOCK.get_or_init(Instant::now).elapsed().as_secs_f64();
    if WATCH_FIRST_FRAME.swap(false, std::sync::atomic::Ordering::Relaxed) {
        if let Some(path) = LOG.get() {
            log(path, &watch::foreground("the first frame"));
        }
    }
    if CRASH_FIRST_FRAME.swap(false, std::sync::atomic::Ordering::Relaxed) {
        if let (Some(line), Some(path)) = (crash::set_again(), LOG.get()) {
            log(path, &line);
        }
    }
    let _ = catch_unwind(|| on_frame(&HOOKS.0, &mut Retail(a), now));
    if let Some(path) = LOG.get() {
        for line in hooks::take_log(&HOOKS.0) {
            log(path, &line);
        }
        for line in crate::lines::take() {
            log(path, &line);
        }
        // A test's palette count, once a minute.
        if let Ok(mut count) = PALETTES.try_lock() {
            if let Some(line) = count.as_mut().and_then(|c| c.due(now)) {
                log(path, &line);
            }
        }
    }
    // SAFETY: the trampoline `start` wrote for this entry: the moved bytes, then the rest of the
    // client's function, called as the client called us.
    unsafe {
        let original: FramePresented = std::mem::transmute(a.frame_presented);
        original(this)
    }
}

/// `drop-made`: the interface's drag let go where a surface of the plugins stands ends on nothing
/// (the element it was let go over forgotten), whatever of the client's is under the surface; then
/// the client's own ending of the drag.
unsafe extern "thiscall" fn drop_made(this: *mut c_void) -> u32 {
    type DropMade = unsafe extern "thiscall" fn(*mut c_void) -> u32;
    let Some((original, target)) = ADDRESSES.get().and_then(|a| a.drop_made) else {
        return 0;
    };
    // A test's account of where the release landed, every one.
    if let Some(a) = ADDRESSES.get() {
        // SAFETY: the keeper's element let go over, at the table's place; that element's number
        // where an element keeps it; the client's handler of the mouse and where it keeps the
        // pointer's place, read through the table's `input-manager`.
        let seen = unsafe {
            let element = *((this as usize + target) as *const usize);
            let mut seen = crate::hooks::DropSeen::default();
            if let Some((number, im, px, py)) = a.drop_seen {
                if element != 0 {
                    seen.element = Some(*((element + number) as *const u32));
                    seen.slot = a.pack.and_then(|p| p.slot_of(element));
                    if let (Some(_), Some((mark, state))) = (seen.slot, a.drag_mark) {
                        let m = *((element + mark) as *const usize);
                        if m != 0 {
                            seen.mark = Some(*((m + state) as *const u32));
                        }
                    }
                }
                if let Some((r, kind, item)) = a.inventory_request {
                    seen.waiting = Some((*((r + kind) as *const u32), *((r + item) as *const u32)));
                }
                let handler = *(im as *const usize);
                if handler != 0 {
                    seen.client_at = Some((
                        *((handler + px) as *const i32),
                        *((handler + py) as *const i32),
                    ));
                }
            }
            seen
        };
        let _ = catch_unwind(|| crate::ui::on_drop_seen(&HOOKS.0, &seen));
    }
    if catch_unwind(|| crate::ui::on_drop(&HOOKS.0)).unwrap_or(false) {
        // SAFETY: the interface's keeper of elements, as the client called its drag's ending on
        // it: the element the drag was let go over, at the table's place.
        unsafe {
            *((this as usize + target) as *mut usize) = 0;
        }
    }
    // SAFETY: the trampoline `start` wrote for this entry: the moved bytes, then the rest of the
    // client's function, called as the client called us.
    unsafe {
        let original: DropMade = std::mem::transmute(original);
        original(this)
    }
}

/// `line-typed`: a line the plugins claim is the client's no more.
unsafe extern "thiscall" fn line_typed(
    this: *mut c_void,
    text: *mut *const u16,
    window: u32,
) -> u32 {
    let Some(a) = ADDRESSES.get().copied() else {
        return 0;
    };
    // SAFETY: the client hands its text value, one pointer to a NUL-terminated wide string.
    let line = unsafe {
        wide(if text.is_null() {
            std::ptr::null()
        } else {
            *text
        })
    };
    if catch_unwind(|| on_line_typed(&HOOKS.0, &line)).unwrap_or(false) {
        return 1;
    }
    // SAFETY: the trampoline `start` wrote for this entry, called as the client called us.
    unsafe {
        let original: LineTyped = std::mem::transmute(a.line_typed);
        original(this, text, window)
    }
}

/// A fellowship invitation's kind of question.
const FELLOWSHIP_KIND: u32 = 4;
/// The fellowship panel the client made its invitation box on, once it has; and the table's
/// offsets in it of the box and of the question's number.
static FELLOWSHIP_PANEL: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
static FELLOWSHIP_FIELDS: OnceLock<(usize, usize)> = OnceLock::new();
/// Where the client's own making of the fellowship invitation's box goes on.
static FELLOWSHIP_BOX_MADE: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// `fellowship-box-made`: the client makes its fellowship invitation's box, then the host hears
/// it is up (the box comes after the client's handling of the question, which the host hears
/// first).
unsafe extern "thiscall" fn fellowship_box_made(
    this: *mut c_void,
    name: *mut c_void,
    context: u32,
) -> u32 {
    let at = FELLOWSHIP_BOX_MADE.load(std::sync::atomic::Ordering::Acquire);
    if at == 0 {
        return 0;
    }
    // SAFETY: the trampoline `start` wrote for this entry, called as the client called us.
    let made = unsafe {
        let original: unsafe extern "thiscall" fn(*mut c_void, *mut c_void, u32) -> u32 =
            std::mem::transmute(at);
        original(this, name, context)
    };
    if let Some((bx, _)) = FELLOWSHIP_FIELDS.get().copied() {
        let panel = this as usize;
        // SAFETY: the fellowship panel the client made the box on, its box at the table's `box`.
        if !this.is_null() && unsafe { *((panel + bx) as *const usize) } != 0 {
            FELLOWSHIP_PANEL.store(panel, std::sync::atomic::Ordering::Relaxed);
            if made & 0xFF != 0 {
                let _ = catch_unwind(|| hooks::on_box_made(&HOOKS.0, FELLOWSHIP_KIND, context));
            }
        }
    }
    made
}

/// `confirmation-asked`: a question a plugin answers opens no dialog; every other one goes on to
/// the client's own.
unsafe extern "thiscall" fn confirmation_asked(
    this: *mut c_void,
    kind: u32,
    context: u32,
    text: *mut c_void,
) -> u32 {
    let Some(a) = ADDRESSES.get().copied() else {
        return 0;
    };
    let now = CLOCK.get_or_init(Instant::now).elapsed().as_secs_f64();
    if catch_unwind(|| on_question(&HOOKS.0, kind, context, now)).unwrap_or(false) {
        return 0;
    }
    let Some(at) = a.confirmation_asked else {
        return 0;
    };
    // SAFETY: the trampoline `start` wrote for this entry, called as the client called us.
    unsafe {
        let original: QuestionAsked = std::mem::transmute(at);
        original(this, kind, context, text)
    }
}

/// `plugin-list-asked`: Dereth's own answer goes out; the client's, which would say no plugins
/// run, does not.
unsafe extern "thiscall" fn plugin_list_asked(this: *mut c_void, context: u32) -> u32 {
    let Some(a) = ADDRESSES.get().copied() else {
        return 0;
    };
    if !catch_unwind(|| on_audit(&HOOKS.0, &mut Retail(a), AuditAsked::List(context)))
        .unwrap_or(false)
    {
        return 0;
    }
    let Some(at) = a.plugin_list_asked else {
        return 0;
    };
    // SAFETY: the trampoline `start` wrote for this entry, called as the client called us.
    unsafe {
        let original: PluginListAsked = std::mem::transmute(at);
        original(this, context)
    }
}

/// `plugin-asked`: as `plugin-list-asked`, for one plugin by name.
unsafe extern "thiscall" fn plugin_asked(
    this: *mut c_void,
    context: u32,
    name: *mut c_void,
) -> u32 {
    let Some(a) = ADDRESSES.get().copied() else {
        return 0;
    };
    if !catch_unwind(|| on_audit(&HOOKS.0, &mut Retail(a), AuditAsked::One(context)))
        .unwrap_or(false)
    {
        return 0;
    }
    let Some(at) = a.plugin_asked else {
        return 0;
    };
    // SAFETY: the trampoline `start` wrote for this entry, called as the client called us.
    unsafe {
        let original: PluginAsked = std::mem::transmute(at);
        original(this, context, name)
    }
}

/// The host's folder: `%APPDATA%\Dereth\retail`.
/// The host's settings folder ([`crate::settings::settings_folder`]): never inside the retail
/// client's own folder, the folder of the program it is loaded into.
fn folder() -> Option<PathBuf> {
    let program = std::env::current_exe().ok()?;
    let named = NAMED_FOLDER
        .get()
        .map(|f| f.as_os_str().to_owned())
        .or_else(|| std::env::var_os("DERETH_SETTINGS_DIR"));
    crate::settings::settings_folder(
        named.as_deref(),
        std::env::var_os("APPDATA").as_deref(),
        program.parent()?,
    )
}

/// A line of the host's log, stamped with the local time of day.
fn log(path: &Path, line: &str) {
    // SAFETY: fills the structure it is given.
    let now = unsafe {
        let mut t = std::mem::zeroed::<windows_sys::Win32::Foundation::SYSTEMTIME>();
        windows_sys::Win32::System::SystemInformation::GetLocalTime(&mut t);
        t
    };
    let line = hooks::stamped(now.wHour, now.wMinute, now.wSecond, now.wMilliseconds, line);
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
    {
        let _ = writeln!(f, "{line}");
    }
}

/// Bytes `bytes` written at `at`, in code: made writable for the write, then put back.
///
/// # Safety
/// `at` is mapped for `bytes.len()` bytes, and nothing runs there while it is written.
unsafe fn write_code(at: usize, bytes: &[u8]) -> bool {
    let mut old = 0;
    // SAFETY: as this function's contract says.
    unsafe {
        if VirtualProtect(
            at as *const c_void,
            bytes.len(),
            PAGE_EXECUTE_READWRITE,
            &mut old,
        ) == 0
        {
            return false;
        }
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), at as *mut u8, bytes.len());
        VirtualProtect(at as *const c_void, bytes.len(), old, &mut old);
        FlushInstructionCache(GetCurrentProcess(), at as *const c_void, bytes.len());
    }
    true
}

/// The library's build, exported as `build` for the launcher to read from the file: the commit,
/// ended by a NUL.
#[export_name = "build"]
pub static BUILD: [u8; crate::BUILD.len() + 1] = nul_ended(crate::BUILD);

/// `text` and a NUL after it.
const fn nul_ended<const N: usize>(text: &str) -> [u8; N] {
    let bytes = text.as_bytes();
    let mut out = [0u8; N];
    let mut i = 0;
    while i < bytes.len() {
        out[i] = bytes[i];
        i += 1;
    }
    out
}

/// `DWORD start(const wchar_t* settings)`: the starter calls it once the library is loaded, on a
/// thread of its own, before the client's main thread has run. 0 when the hooks are in; any
/// other value when the host stays off and the client runs untouched (the reason is in the log).
///
/// # Safety
/// `settings` is null or a NUL-terminated wide string; the client's main thread has not run.
#[export_name = "start"]
pub unsafe extern "system" fn start(settings: *const u16) -> u32 {
    // SAFETY: as this function's contract says.
    let text = unsafe { wide(settings) };
    let settings = HostSettings::parse(&text);
    if let Some(f) = &settings.settings_folder {
        let _ = NAMED_FOLDER.set(f.clone());
    }
    // No log where there is no settings folder of the user's to keep it in.
    let log_path = settings
        .log
        .clone()
        .or_else(|| folder().map(|f| f.join(crate::host::OWN_DIR).join("host.log")));
    if let Some(p) = &log_path {
        let _ = LOG.set(p.clone());
    }
    let say = |line: &str| {
        if let Some(p) = &log_path {
            log(p, line);
        }
    };
    say(&crate::build_line());
    // A test's crash dumps: the host's filter set before the client runs.
    if settings.crash_dump {
        match folder() {
            Some(f) => {
                crash::quiet();
                say(&crash::set(&f.join(crate::crashdump::DIR)));
                CRASH_FIRST_FRAME.store(true, std::sync::atomic::Ordering::Relaxed);
            }
            None => say("crash dump: no settings folder to keep dumps in, so it is off"),
        }
    }
    match catch_unwind(|| begin(&settings)) {
        Ok(Ok(n)) => {
            say(&format!(
                "Dereth's plugin host started: {n} hook entries in."
            ));
            0
        }
        Ok(Err(why)) => {
            say(&format!("Dereth's plugins are off: {why}"));
            1
        }
        Err(_) => {
            say("Dereth's plugins are off: the host met a fault as it started.");
            2
        }
    }
}

/// Every free stretch of the address space below two gigabytes reserved (never committed, never
/// let go), so that the client is given memory above it from now on: how many, and their bytes.
fn reserve_low_memory() -> (usize, u64) {
    use windows_sys::Win32::System::Memory::{
        VirtualQuery, MEMORY_BASIC_INFORMATION, MEM_FREE, PAGE_NOACCESS,
    };
    use windows_sys::Win32::System::SystemInformation::{GetSystemInfo, SYSTEM_INFO};
    const BELOW: u32 = 0x8000_0000;
    // SAFETY: fills the structure it is given.
    let granularity = unsafe {
        let mut info = std::mem::zeroed::<SYSTEM_INFO>();
        GetSystemInfo(&mut info);
        info.dwAllocationGranularity
    };
    let mut free = Vec::new();
    let mut at = 0x1_0000_usize;
    while at < BELOW as usize {
        // SAFETY: a query of this process's own address space into a structure of its size.
        let m = unsafe {
            let mut m = std::mem::zeroed::<MEMORY_BASIC_INFORMATION>();
            if VirtualQuery(
                at as *const c_void,
                &mut m,
                std::mem::size_of::<MEMORY_BASIC_INFORMATION>(),
            ) == 0
            {
                break;
            }
            m
        };
        let (base, size) = (m.BaseAddress as usize, m.RegionSize);
        if m.State == MEM_FREE {
            if let (Ok(b), Ok(s)) = (u32::try_from(base), u32::try_from(size)) {
                free.push((b, s));
            }
        }
        if size == 0 {
            break;
        }
        at = base + size;
    }
    let mut done = (0, 0);
    for (base, size) in crate::fixes::low_reservations(&free, granularity, BELOW) {
        // SAFETY: a stretch of this process's address space that was free, reserved and never
        // touched.
        let got = unsafe {
            VirtualAlloc(
                base as *const c_void,
                size as usize,
                MEM_RESERVE,
                PAGE_NOACCESS,
            )
        };
        if !got.is_null() {
            done.0 += 1;
            done.1 += u64::from(size);
        }
    }
    done
}

fn begin(settings: &HostSettings) -> Result<usize, String> {
    // A test's client kept above two gigabytes, before anything of the host's is made.
    if settings.high_memory {
        let (stretches, bytes) = reserve_low_memory();
        if let Some(path) = LOG.get() {
            log(
                path,
                &format!(
                    "high memory (a test's only): {stretches} free stretches below two gigabytes reserved, {} MB",
                    bytes / (1024 * 1024)
                ),
            );
        }
    }
    // The plugin host's own lines, for the log, from the first frame on.
    crate::lines::install();
    let mut table = Table::built_in().map_err(|e| e.to_string())?;
    // The palette count's hooks are a test's only: never armed in a player's client.
    if !settings.count_palettes {
        crate::fixes::leave_out_palette_count(&mut table);
    }
    // So is the window watch: only for a test's client kept behind.
    if !settings.start_behind {
        crate::fixes::leave_out_window_watch(&mut table);
    }
    let room = hooks::trampolines_len(&table);
    // SAFETY: fresh memory for the trampolines, readable, writable and runnable.
    let trampolines = unsafe {
        VirtualAlloc(
            std::ptr::null(),
            room,
            MEM_COMMIT | MEM_RESERVE,
            PAGE_EXECUTE_READWRITE,
        )
    } as usize;
    if trampolines == 0 {
        return Err("no memory for the trampolines".to_owned());
    }
    let mut ours: BTreeMap<&str, u32> = [
        (
            "frame-presented",
            addr(frame_presented as *const () as usize),
        ),
        ("line-typed", addr(line_typed as *const () as usize)),
        ("drop-made", addr(drop_made as *const () as usize)),
        ("scene-drawn", addr(scene_drawn as *const () as usize)),
        (
            "message-arrived",
            addr(message_arrived as *const () as usize),
        ),
        (
            "message-sending",
            addr(message_sending as *const () as usize),
        ),
        (
            "confirmation-asked",
            addr(confirmation_asked as *const () as usize),
        ),
        (
            "fellowship-box-made",
            addr(fellowship_box_made as *const () as usize),
        ),
        (
            "plugin-list-asked",
            addr(plugin_list_asked as *const () as usize),
        ),
        ("plugin-asked", addr(plugin_asked as *const () as usize)),
        ("player-moved", addr(player_moved as *const () as usize)),
    ]
    .into_iter()
    .chain(
        settings
            .count_palettes
            .then(|| {
                [
                    ("palette-made", addr(palette_made as *const () as usize)),
                    ("palette-let-go", addr(palette_let_go as *const () as usize)),
                ]
            })
            .into_iter()
            .flatten(),
    )
    .collect();
    // The client fixes switched on: the player's file, then this start's own switches.
    let (mut switches, mut fixes_said) = folder()
        .and_then(|f| std::fs::read_to_string(f.join(crate::fixes::FILE)).ok())
        .map_or_else(
            || (crate::fixes::Switches::default(), Vec::new()),
            |text| crate::fixes::Switches::read(&text),
        );
    for (name, on) in &settings.fixes {
        if let Err(why) = switches.set(name, *on) {
            fixes_said.push(format!("client fixes: --fix {name}: {why}"));
        }
    }
    // The hooks of the fixes switched off are not written; a test's refusal of exclusive full
    // screen needs the device calls even with the fallback off.
    let mut hooked = switches.clone();
    if settings.refuse_exclusive {
        let _ = hooked.set("full-screen-fallback", true);
    }
    crate::fixes::leave_out_switched_off(&mut table, &hooked);
    if hooked.is_on("full-screen-fallback") {
        ours.insert("make-device-call", addr(make_device as *const () as usize));
        ours.insert(
            "reset-device-call",
            addr(reset_device as *const () as usize),
        );
        *FALLBACK.lock().map_err(|_| "the host's lock is broken")? =
            Some(crate::fullscreen::Fallback::new(
                switches.is_on("full-screen-fallback"),
                settings.refuse_exclusive,
            ));
    }
    if settings.start_behind {
        ours.insert(
            crate::fixes::WINDOW_WATCH,
            addr(watch::window_message as *const () as usize),
        );
    }
    // The image is read, and let go, before anything is written into it.
    let (armed, patches, values_off) = {
        // SAFETY: the program's own module handle is its base address.
        let base = unsafe { GetModuleHandleW(std::ptr::null()) } as usize;
        // SAFETY: a program's headers are mapped in their first page.
        let head = unsafe { std::slice::from_raw_parts(base as *const u8, 0x1000) };
        let size = headers(&Image {
            base: addr(base),
            bytes: head,
        })
        .map_err(|e| e.to_string())?
        .image_size as usize;
        // SAFETY: the whole image is mapped, as its headers give its size.
        let bytes = unsafe { std::slice::from_raw_parts(base as *const u8, size) };
        let image = Image {
            base: addr(base),
            bytes,
        };
        let mut patches = crate::fixes::plan(&image, &table, &switches);
        // A test's client kept behind: its own showing and bringing forward of its window
        // changed (never in a player's client).
        if settings.start_behind {
            let behind = crate::fixes::plan_test(&image, &table, crate::fixes::START_BEHIND);
            patches.writes.extend(behind.writes);
            patches.log.extend(behind.log);
        }
        let values_off = crate::image::table_values_not_found(&image, &table);
        (
            arm(&image, &table, &ours, addr(trampolines)),
            patches,
            values_off,
        )
    };
    // A value the client wasn't found to use as the table says is left out, alone.
    let mut values_said = Vec::new();
    for (entry, value) in &values_off {
        table.leave_out_value(entry, value);
        values_said.push(format!(
            "the hook table's {entry} value {value} is not where it says in the client, and is left out"
        ));
    }
    let armed = match armed {
        Ok(a) => a,
        Err(why) => {
            // SAFETY: the memory just allocated, unused.
            unsafe { VirtualFree(trampolines as *mut c_void, 0, MEM_RELEASE) };
            return Err(why.to_string());
        }
    };
    let endpoint = settings
        .test
        .then(|| {
            settings.endpoint.clone().or_else(|| {
                folder().map(|f| f.join(crate::host::OWN_DIR).join("test-endpoint.json"))
            })
        })
        .flatten();
    let packages = crate::host::named(settings)?;
    let mut state = match &settings.conformance {
        // Started for the conformance runner: no plugins of the host's own, each case's made at
        // the runner's request, which a thread of its own takes over the plugin connection.
        Some(file) => {
            let (to_frame, from_runner) = std::sync::mpsc::channel();
            let state = Hooks::for_conformance(&table, endpoint.as_deref(), from_runner)?;
            let file = file.clone();
            std::thread::Builder::new()
                .name("dereth-retail-conformance".to_owned())
                .spawn(move || {
                    let served = crate::fixture::serve(&file, crate::host::HOST_NAME, &to_frame);
                    if let Some(path) = LOG.get() {
                        log(
                            path,
                            &match served {
                                Ok(()) => "conformance: the runner is done".to_owned(),
                                Err(e) => {
                                    format!("conformance: the runner's connection failed: {e}")
                                }
                            },
                        );
                    }
                })
                .map_err(|e| format!("no thread for the conformance runner: {e}"))?;
            state
        }
        None => Hooks::with_packages(&table, endpoint.as_deref(), packages)?,
    };
    // The bus between the player's clients: the folder asked for, else the settings folder's own.
    // A conformance run's cases keep nothing of the player's, and reach no other client.
    if settings.conformance.is_none() {
        if let Some(dir) = settings
            .peers
            .clone()
            .or_else(|| folder().map(|f| f.join(crate::peers::PEERS_DIR_NAME)))
        {
            state.peers_in(dir);
        }
        if let Some(f) = folder() {
            state.keep_in(f);
        }
    }
    state.offer_from(settings.offered.clone());
    state.log_messages(settings.log_messages);
    state.close_on_disconnect(switches.is_on("close-on-disconnect"));
    // The plugins' travel: its files in the settings folder, the era's place package (the one
    // asked for, else the newest the launcher built), the server, and the world's status.
    let hints = settings.nav_hints.clone().or_else(|| {
        std::env::var_os("LOCALAPPDATA")
            .filter(|d| !d.is_empty())
            .and_then(|d| crate::travel::launcher_hints(std::path::Path::new(&d)))
    });
    state.keep_travel(
        folder(),
        hints,
        settings.server.clone(),
        settings.world_status.as_deref(),
    );
    screen::arm(&table, &armed.addresses, &mut state);
    let at = |name: &str| armed.addresses.get(name).map(|&a| a as usize);
    // A test's client: the calls its first log-off goes through, said.
    if settings.test {
        // SAFETY: the program's own module handle is its base address.
        watch::code_at(unsafe { GetModuleHandleW(std::ptr::null()) } as usize);
        LOG_OFF_CALLS.store(true, std::sync::atomic::Ordering::Relaxed);
    }
    // A test's watch on its client's window, before the client runs.
    if let Some(p) = armed.detours.get(crate::fixes::WINDOW_WATCH) {
        // SAFETY: the program's own module handle is its base address.
        let base = unsafe { GetModuleHandleW(std::ptr::null()) } as usize;
        watch::arm(p.trampoline_at as usize, base);
        WATCH_FIRST_FRAME.store(true, std::sync::atomic::Ordering::Relaxed);
        if let Some(path) = LOG.get() {
            log(path, &watch::foreground("at start, before the client runs"));
        }
    }
    let field = |entry: &str, f: &str| {
        table
            .entry(entry)
            .and_then(|e| e.field(f))
            .map(|v| v as usize)
            .ok_or_else(|| format!("the hook table's {entry} has no field {f}"))
    };
    let tramp = |name: &str| {
        armed
            .detours
            .get(name)
            .map(|p| p.trampoline_at as usize)
            .ok_or_else(|| format!("{name} is not hooked"))
    };
    let need = |name: &str| at(name).ok_or_else(|| format!("{name} is not in"));
    let sender = match (
        at("next-action-number"),
        at("return-action-number"),
        at("send-game-action"),
        client_allocator(),
    ) {
        (Some(next_number), Some(return_number), Some(send), Some(allocate)) => Some(Sender {
            next_number,
            return_number,
            send,
            allocate,
        }),
        (Some(_), Some(_), Some(_), None) => {
            state.sender_missing("the client's allocator was not found");
            None
        }
        _ => {
            state.sender_missing("the client's sender of game actions was not found");
            None
        }
    };
    for &(action, entry) in crate::actions::CLIENT_PATH {
        if at(entry).is_none() {
            state.missing(&[action], format!("{entry} was not found in the client"));
        }
    }
    for &(_, entry) in crate::actions::EITHER {
        if at(entry).is_none() {
            state.path_missing(entry);
        }
    }
    if at("close-vendor").is_none() {
        state.path_missing("close-vendor");
    }
    if at("hold-walk-key").is_none() {
        state.path_missing("hold-walk-key");
    }
    // The player's own movement is heard only where the client's handler of the movement keys is
    // hooked.
    let pressed_at = table
        .entry("player-moved")
        .and_then(|e| e.field("pressed"))
        .map(|v| v as usize);
    if !armed.detours.contains_key("player-moved") || pressed_at.is_none() {
        state.path_missing("player-moved");
    }
    let camera_manager = table
        .entry("world-view")
        .and_then(|e| e.field("camera_manager"));
    let camera_fields = table
        .entry("camera-control")
        .and_then(|e| Some((e.field("callback")?, e.field("current_set")?)));
    if at("camera-control").is_none()
        || at("world-view").is_none()
        || camera_manager.is_none()
        || camera_fields.is_none()
    {
        state.path_missing("camera-control");
    }
    if at("show-panel").is_none() {
        state.path_missing("show-panel");
    }
    if !armed.detours.contains_key("confirmation-asked") {
        state.questions_not_held("confirmation-asked was not hooked in the client");
    }
    // What goes under the interface, once its drawing is hooked; without it no overlay is offered.
    match armed.detours.get("scene-drawn") {
        Some(p) => SCENE_DRAWN.store(
            p.trampoline_at as usize,
            std::sync::atomic::Ordering::Release,
        ),
        None => state.path_missing("scene-drawn"),
    }
    if at("game-viewport").is_none() {
        state.path_missing("game-viewport");
    }
    if radar_places(&table, &at).is_none() {
        state.path_missing("radar-panel");
    }
    if map_places(&table, &at).is_none() {
        state.path_missing("map-panel");
    }
    state.probe_depth(settings.depth_probe);
    // The fellowship invitation's box, told as it is made.
    if let (Some(p), Some(e)) = (
        armed.detours.get("fellowship-box-made"),
        table.entry("fellowship-box-made"),
    ) {
        if let (Some(bx), Some(question)) = (e.field("box"), e.field("question")) {
            let _ = FELLOWSHIP_FIELDS.set((bx as usize, question as usize));
            FELLOWSHIP_BOX_MADE.store(
                p.trampoline_at as usize,
                std::sync::atomic::Ordering::Release,
            );
            state.box_made_told(i32::try_from(FELLOWSHIP_KIND).unwrap_or(4));
        }
    }
    // The client fix `fellowship-withdrawal`: the invitation's box closed the client's own way,
    // which needs the panel's places (told as the box is made) and the client's close of a dialog.
    if switches.is_on("fellowship-withdrawal") {
        let places = FELLOWSHIP_FIELDS.get().is_some() && at("dialog-closed").is_some();
        state.fellowship_withdrawal(places);
        if !places {
            if let Some(path) = LOG.get() {
                log(
                    path,
                    "client fix fellowship-withdrawal: its places were not all found in the client, so it is off",
                );
            }
        }
    }
    if at("selected-object").is_none() {
        state.missing(
            &["act.select"],
            "selected-object was not found in the client",
        );
    }
    if let Some(dir) = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(PathBuf::from))
    {
        state.read_tables(dir);
    }
    // The player's keys for the plugins, where the client's key map was found.
    let keys = keymap::key_places(&table, &at);
    state.keys_found(keys.is_some());
    let addresses = Addresses {
        frame_presented: tramp("frame-presented")?,
        drop_made: tramp("drop-made")
            .ok()
            .zip(field("drop-made", "target").ok()),
        drop_seen: at("input-manager").and_then(|im| {
            Some((
                field("find-ui-element", "number").ok()?,
                im,
                field("input-manager", "pointer_x").ok()?,
                field("input-manager", "pointer_y").ok()?,
            ))
        }),
        drag_mark: field("find-ui-element", "drag_mark")
            .ok()
            .zip(field("find-ui-element", "mark_state").ok()),
        inventory_request: at("inventory-request").and_then(|r| {
            Some((
                r,
                field("inventory-request", "kind").ok()?,
                field("inventory-request", "item").ok()?,
            ))
        }),
        drag_state: at("ui-elements").and_then(|e| {
            Some((
                e,
                field("drop-made", "started").ok()?,
                field("drop-made", "carried").ok()?,
            ))
        }),
        line_typed: tramp("line-typed")?,
        say_line: need("say-line")?,
        print_chat_line: need("print-chat-line")?,
        chat_system: need("chat-system")?,
        last_window: field("chat-system", "last_window")?,
        ui_system: need("ui-system")?,
        make_text: need("make-text")?,
        free_text: need("free-text")?,
        screen_now: need("screen-now")?,
        screen_current: field("screen-now", "current")?,
        message_arrived: tramp("message-arrived")?,
        message_bytes: field("message-arrived", "bytes")?,
        message_length: field("message-arrived", "length")?,
        player_system: need("player-system")?,
        enter_world_as: need("enter-world-as")?,
        leave_world: need("leave-world")?,
        message_sending: tramp("message-sending")?,
        message_sending_at: table
            .entry("message-sending")
            .map_or(0, |e| e.address as usize),
        sender,
        select_object: at("select-object"),
        selected_object: {
            let selected = at("selected-object");
            // Read again round each of the player's presses the client handles, to tell the
            // player's own change of the selection.
            screen::SELECTED_AT.store(selected.unwrap_or(0), std::sync::atomic::Ordering::Relaxed);
            selected
        },
        game_clock: at("game-clock"),
        input_manager: at("input-manager").zip(field("input-manager", "last_input").ok()),
        dialogs: at("dialogs-on-screen").zip(at("grouped-dialogs-on-screen")),
        dialog_closed: at("dialog-closed"),
        end_client: at("end-client"),
        question_taken_back: at("question-taken-back"),
        use_object: at("use-object"),
        examine_object: at("examine-object"),
        put_in_container: at("put-in-container"),
        drop_on_ground: at("drop-on-ground"),
        merge_stacks: at("merge-stacks"),
        split_amount: at("split-amount").and_then(|a| {
            let size = table.entry("split-amount")?.field("size")? as usize;
            Some((a, a + size))
        }),
        show_panel: at("show-panel"),
        close_vendor: at("close-vendor"),
        combat_system: at("combat-system"),
        stance: table
            .entry("combat-system")
            .and_then(|e| e.field("stance"))
            .map(|v| v as usize),
        set_combat_mode: at("set-combat-mode"),
        set_attack_height: at("set-attack-height"),
        release_attack: at("release-attack"),
        abort_attack: at("abort-attack"),
        cast_spell: at("cast-spell"),
        world: at("world-view").and_then(|a| {
            let f = |name: &str| {
                table
                    .entry("world-view")
                    .and_then(|e| e.field(name))
                    .map(|v| v as usize)
            };
            Some(WorldView {
                at: a,
                camera_manager: f("camera_manager"),
                command_interp: f("command_interp")?,
                interp_autorun: f("interp_autorun")?,
                player_body: f("player_body")?,
                body_cell: f("body_cell")?,
                body_rotation: f("body_rotation")?,
                body_origin: f("body_origin")?,
            })
        }),
        find_body: at("find-body").and_then(|a| {
            let state = table.entry("find-body")?.field("state")? as usize;
            Some((a, state))
        }),
        turn_to_heading: at("turn-to-heading"),
        set_heading: at("set-heading"),
        set_autorun: at("set-autorun"),
        hold_motion: at("hold-motion"),
        hold_walk: at("hold-walk-key"),
        camera_control: at("camera-control"),
        game_viewport: at("game-viewport"),
        radar: radar_places(&table, &at),
        map: map_places(&table, &at),
        pack: pack_places(&table, &at),
        main_chat: chat_places(&table, &at),
        camera_fields: table.entry("camera-control").and_then(|e| {
            Some((
                e.field("callback")? as usize,
                e.field("current_set")? as usize,
            ))
        }),
        charge_jump: at("charge-jump"),
        jump: at("jump"),
        put_down_jump: at("put-down-jump"),
        press_movement_key: at("press-movement-key"),
        pressed_at,
        player_moved: tramp("player-moved").ok(),
        set_option: at("set-option"),
        player_options: table
            .entry("player-system")
            .and_then(|e| e.field("player_options"))
            .map(|v| v as usize),
        option_words: table
            .entry("set-option")
            .and_then(|e| Some((e.field("options")? as usize, e.field("options2")? as usize))),
        confirmation_asked: tramp("confirmation-asked").ok(),
        plugin_list_asked: tramp("plugin-list-asked").ok(),
        plugin_asked: tramp("plugin-asked").ok(),
        open_vendor: table
            .entry("ui-system")
            .and_then(|e| e.field("open_vendor"))
            .map(|v| v as usize),
        view: switches
            .is_on("view-fit")
            .then(|| view_places(&table, &at))
            .flatten(),
        sound: sound::sound_places(&table, &at),
        force_display: if settings.test {
            at("force-display-size")
        } else {
            None
        },
        keys,
        test_keys: if settings.test {
            keymap::test_keys(&at)
        } else {
            None
        },
    };
    state.view_fit(addresses.view.is_some());
    if switches.is_on("view-fit") && addresses.view.is_none() {
        if let Some(path) = LOG.get() {
            log(
                path,
                "client fix view-fit: its places were not all found in the client, so it is off",
            );
        }
    }
    // A test's palette count: its hooks' trampolines, the count's place, and the two makers'
    // return points, before the hooks are written.
    if settings.count_palettes {
        let made = table.entry("palette-made");
        let value = |name: &str| made.and_then(|e| e.value(name));
        let count_at = table.entry("palette-let-go").and_then(|e| e.field("count"));
        match (
            tramp("palette-made"),
            tramp("palette-let-go"),
            value("copy_return"),
            value("swaps_return"),
            count_at,
        ) {
            (Ok(m), Ok(l), Some(copy), Some(swaps), Some(at)) => {
                use std::sync::atomic::Ordering::Relaxed;
                PALETTE_MADE_ORIGINAL.store(m, Relaxed);
                PALETTE_LET_GO_ORIGINAL.store(l, Relaxed);
                PALETTE_COUNT_AT.store(at as usize, Relaxed);
                *PALETTES
                    .lock()
                    .map_err(|_| "the palette count's lock is broken")? =
                    Some(crate::fixes::PaletteCount::new(copy, swaps));
            }
            _ => return Err("the palette count's hooks were not found in the client".to_owned()),
        }
    }
    *HOOKS.0.lock().map_err(|_| "the host's lock is broken")? = Some(state);
    ADDRESSES
        .set(addresses)
        .map_err(|_| "the host was started twice")?;
    // SAFETY: the trampolines' own fresh memory, `room` bytes, as many as `arm` planned.
    if !unsafe { write_code(trampolines, &armed.trampolines) } {
        return Err("the trampolines could not be written".to_owned());
    }
    for (name, p) in &armed.detours {
        // SAFETY: a site in the client's code that `arm` checked, while its main thread has not
        // run.
        if !unsafe { write_code(p.site as usize, &p.at_site) } {
            return Err(format!("{name} could not be written"));
        }
    }
    let mut said = fixes_said;
    for (name, p) in &armed.redirects {
        // SAFETY: a call in the client's code that `arm` found as the table gives it, while its
        // main thread has not run.
        if !unsafe { write_code(p.site as usize, &p.at_site) } {
            said.push(format!("client fixes: {name} could not be written"));
        }
    }
    if hooked.is_on("full-screen-fallback") {
        for name in ["make-device-call", "reset-device-call"] {
            if !armed.redirects.contains_key(name) {
                said.push(format!(
                    "client fix full-screen-fallback: {name} was not found as the table gives it, and is left alone"
                ));
            }
        }
    }
    // The client fixes' patches, each a site `plan` found holding the client's own bytes.
    said.extend(values_said);
    said.extend(patches.log);
    for (at, bytes) in &patches.writes {
        // SAFETY: bytes of the client's code its fix's signature matched, while its main thread
        // has not run.
        if !unsafe { write_code(*at as usize, bytes) } {
            said.push(format!(
                "client fixes: a patch could not be written ({} bytes)",
                bytes.len()
            ));
        }
    }
    if let Some(path) = LOG.get() {
        for line in &said {
            log(path, line);
        }
    }
    Ok(armed.checked.matched.len())
}
