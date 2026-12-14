//! The player's keys as the plugins reach them (`bindings`), on the retail client's own key map.
//!
//! The plugins never see a key. Each frame the plugin host is handed what they may read
//! ([`View`]): the names of the keys on each action the game's key page lists, and on each plugin
//! command key, and for each key the player pressed for a plugin, what giving it to each would take
//! it from. All of it is read from the client's key map through the client's own calls
//! ([`KeyMap`]), and named as its key page names the keys.
//!
//! - **The key prompt.** While a plugin asks for a key, the host's question is up and the host
//!   sets its own handler where the key page sets its own while it waits for a key: every key and
//!   button then goes to it before any of the game's key maps, and none of them reaches the game.
//!   Typed characters reach nothing either. The handler follows the key page's rules: a press is
//!   only noted, its release is the key (with the keys held as it went down); the pointer's moves
//!   and a plain left click are passed over; Esc cancels. Only a key pressed after the prompt is
//!   up counts, so the release of the key that asked for it is never taken. Once the key is taken
//!   the handler is let go, and any frame that finds it set with no key asked for lets it go too.
//! - **Rebinding** is done as the key page does it, map by map: whatever the key clashes with in
//!   the maps that share keys with the action's is taken off, an action already holding as many
//!   keys as a row shows gives up its first, and the key is bound. A key taken off is bound to
//!   nothing rather than left absent, so a key the game's own defaults give comes back no more.
//!   The host writes no file: the client keeps the key map in memory and writes it to the
//!   player's key map file when it ends, as it does the key page's own changes. That file is the
//!   install's, shared by every character on it, which the prompt says. A change is refused while
//!   the game's key page is on the screen or waiting for a key, so the page cannot undo it.
//! - **Plugin command keys** are the host's alone: the client's key map has no actions for them.
//!   A key given to a plugin's command is kept here and in a file in the host's own folder, and
//!   the host takes it from the client's window before the client hears it, unless the player is
//!   typing; so the game's action that has the key hears nothing of it while the host runs, and the
//!   player's key map file never holds it. The plugins read it as taken from that action.
//!
//! Plugin hotkeys hold no key here: this host does not hear them.

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use dereth_client_sdk::contract::actions::{names, ActionId};
use dereth_client_sdk::plugin_api::Value;
use dereth_client_sdk::plugins::bindings::{
    Check, Holder, Request, Target, TokenChecks, View, QUESTION_IDS,
};
use dereth_client_sdk::plugins::PluginHost;

/// The action a key is bound to so that it does nothing: what a key taken off is given, as the
/// key page gives it.
pub const DO_NOTHING: u32 = 1;
/// How many keys a row of the key page shows, and an action keeps when a key is given to it.
pub const KEY_SLOTS: usize = 3;
/// How the key page binds a key: on its press and its release.
pub const CLICK: u32 = 3;
/// A key's or button's press, and a move of an axis, as the client tells them.
const DOWN: u32 = 1;
const ANALOG: u32 = 0x80;
/// The Esc key's place on the keyboard.
const ESCAPE: u32 = 1;
/// The mouse's places: its two axes, and its first (left) button, then the others in order.
const POINTER_X: u32 = 0;
const POINTER_Y: u32 = 4;
const LEFT_BUTTON: u32 = 0xC;
/// The keys held with another, as the client's key maps name them.
pub const SHIFT: u32 = 0x8000_0000;
pub const CTRL: u32 = 0x4000_0000;
pub const ALT: u32 = 0x2000_0000;
/// How often, in seconds, the keys are read again for the plugins when nothing the host did
/// changed them (the player's own changes on the key page).
const LOOK_EVERY: f64 = 0.5;
/// The file in the host's own folder that keeps the plugin command keys.
pub const COMMAND_KEYS_FILE: &str = "command-keys.json";
/// What the host's key prompt says, beside who asks.
pub const PROMPT: &str =
    "Press the key to give it. Esc cancels. Every character on this install shares these keys.";

/// A key as the client's key map holds it: the key or button (its device in the low byte, its
/// place on the device in the top half), the keys held with it, and how it is pressed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Control {
    pub key: u32,
    pub meta: u32,
    pub activation: u32,
}

impl Control {
    /// Its place on its device: a key's scan code (its extended bit as 0x80), a button's number
    /// from the mouse's first.
    #[must_use]
    pub const fn offset(&self) -> u32 {
        self.key >> 16
    }

    /// The same key and held keys, as the key page binds it.
    #[must_use]
    pub const fn bound(&self) -> Self {
        Self {
            key: self.key,
            meta: self.meta,
            activation: CLICK,
        }
    }

    /// Whether binding `other` would clash with this, as the key page tells: the same key, the
    /// same keys held, and a way of pressing in common.
    #[must_use]
    pub const fn clashes(&self, other: &Self) -> bool {
        self.key == other.key && self.meta == other.meta && self.activation & other.activation != 0
    }
}

/// The kind of device a key or button is on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Device {
    Keyboard,
    Mouse,
    Other,
}

impl Device {
    fn word(self) -> &'static str {
        match self {
            Self::Keyboard => "keyboard",
            Self::Mouse => "mouse",
            Self::Other => "other",
        }
    }

    fn from_word(w: &str) -> Option<Self> {
        match w {
            "keyboard" => Some(Self::Keyboard),
            "mouse" => Some(Self::Mouse),
            "other" => Some(Self::Other),
            _ => None,
        }
    }
}

/// Who has every key and button before the game's key maps.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Catcher {
    Nobody,
    /// The host's own prompt.
    Host,
    /// Someone else: the game's key page, waiting for a key.
    Other,
    /// It can't be read.
    Unknown,
}

/// The client's key map, as the host reaches it: each its own call into the client.
pub trait KeyMap {
    /// The keys `action` has in input map `map`, in the map's order; none when it can't be read.
    fn keys_of(&mut self, action: u32, map: u32) -> Option<Vec<Control>>;
    /// The key's name, as the key page shows it; none when it can't be told.
    fn key_name(&mut self, key: Control) -> Option<String>;
    /// The bindings of input map `map` that `key` clashes with, each with its action.
    fn clashes(&mut self, key: Control, map: u32) -> Vec<(Control, u32)>;
    /// Give `key` to `action` in `map`; whether the client took it.
    fn bind(&mut self, key: Control, action: u32, map: u32) -> bool;
    /// Take `key` off whatever has it in `map`.
    fn unbind(&mut self, key: Control, map: u32);
    /// Tell the key page's rows that `key` changed.
    fn refreshed(&mut self, key: Control);
    /// Set the host's handler to take every key and button (`on`), or take it back; whether the
    /// handler has them now.
    fn catch_keys(&mut self, on: bool) -> bool;
    /// Who has every key and button now.
    fn catcher(&mut self) -> Catcher;
    /// Whether the game's key page is on the screen; none when it can't be told.
    fn key_page_shown(&mut self) -> Option<bool>;
    /// Whether the player is typing into a line or box of the client's, the chat bar among them.
    fn typing(&mut self) -> bool {
        false
    }
}

/// One row of the game's key page: an action, by the name the key map file gives it, in one
/// input map.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    pub name: String,
    pub action: u32,
    pub map: u32,
}

/// What the game's action map says of the keys: the rows its key page lists (every action a
/// player may give a key, in each input map that allows it), which input maps share keys with
/// which, and every input map.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Catalogue {
    rows: Vec<Row>,
    bindable: BTreeSet<(u32, u32)>,
    sharing: BTreeMap<u32, Vec<u32>>,
    maps: Vec<u32>,
}

impl Catalogue {
    /// The catalogue of `rows` (each one a player may bind), the input maps sharing keys with
    /// each map (a map not named shares with itself alone), and the input maps besides.
    #[must_use]
    pub fn new(rows: Vec<Row>, sharing: BTreeMap<u32, Vec<u32>>, other_maps: &[u32]) -> Self {
        let bindable = rows.iter().map(|r| (r.action, r.map)).collect();
        let mut maps: Vec<u32> = rows.iter().map(|r| r.map).collect();
        maps.extend(other_maps);
        maps.extend(sharing.values().flatten());
        maps.sort_unstable();
        maps.dedup();
        Self {
            rows,
            bindable,
            sharing,
            maps,
        }
    }

    /// The catalogue of the game's action map, as the client reads it from its data files.
    #[must_use]
    pub fn of_action_map(map: &dereth_input::ActionMap) -> Self {
        let rows = map
            .entries()
            .filter(|(m, a, _)| map.is_user_bindable(*m, *a))
            .map(|(m, a, _)| Row {
                name: names::enum_name_for_action(a),
                action: a.0,
                map: m.0,
            })
            .collect();
        let maps: Vec<u32> = map.input_maps().map(|m| m.0).collect();
        let sharing = maps
            .iter()
            .filter_map(|&m| {
                let shared = map.conflicting_input_maps(dereth_input::InputMapId(m));
                (!shared.is_empty()).then(|| (m, shared.iter().map(|s| s.0).collect()))
            })
            .collect();
        Self::new(rows, sharing, &maps)
    }

    /// The rows, in the action map's order.
    #[must_use]
    pub fn rows(&self) -> &[Row] {
        &self.rows
    }

    /// The input maps that share keys with `map`, itself among them.
    #[must_use]
    pub fn sharing(&self, map: u32) -> Vec<u32> {
        self.sharing.get(&map).cloned().unwrap_or_else(|| vec![map])
    }

    /// Whether a player may give `action` a key in `map`.
    #[must_use]
    pub fn bindable(&self, action: u32, map: u32) -> bool {
        self.bindable.contains(&(action, map))
    }

    /// The action named `name`, and the input maps the key page lists it in.
    #[must_use]
    pub fn action(&self, name: &str) -> Option<(u32, Vec<u32>)> {
        let mut maps = Vec::new();
        let mut action = None;
        for r in self.rows.iter().filter(|r| r.name == name) {
            action = Some(r.action);
            if !maps.contains(&r.map) {
                maps.push(r.map);
            }
        }
        action.map(|a| (a, maps))
    }
}

/// A key the player pressed for a plugin, or gave to a plugin's command.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Held {
    pub key: Control,
    pub device: Device,
}

impl Held {
    fn same_key(&self, other: &Self) -> bool {
        self.device == other.device
            && self.key.offset() == other.key.offset()
            && self.key.meta == other.key.meta
    }
}

/// A key or button the client's window heard, as the plugin command keys are matched against it:
/// its device, its place on the device, the keys held with it, and whether it went down.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Press {
    pub device: Device,
    pub offset: u32,
    pub meta: u32,
    pub down: bool,
}

/// A key's place on the keyboard from its window message's details (`lparam`), as the client
/// makes it: the scan code, with the extended bit as 0x80, flipped for Num Lock and Pause, and the
/// right Shift made the left.
#[must_use]
pub fn key_offset(lparam: u32) -> u32 {
    let mut scan = (lparam >> 16) & 0xFF;
    let mut extended = (lparam >> 24) & 1 != 0;
    if scan == 0x45 {
        extended = !extended;
    } else if scan == 0x36 {
        scan = 0x2A;
    }
    scan | if extended { 0x80 } else { 0 }
}

/// A mouse button's place on the mouse, from its number: left, right, middle, then the side
/// buttons.
#[must_use]
pub const fn button_offset(button: u32) -> u32 {
    LEFT_BUTTON + button
}

/// The keys held, as the client's key maps name them.
#[must_use]
pub const fn meta(shift: bool, ctrl: bool, alt: bool) -> u32 {
    (if shift { SHIFT } else { 0 }) | (if ctrl { CTRL } else { 0 }) | (if alt { ALT } else { 0 })
}

/// What the host's handler took while it had the keys.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Caught {
    Key(Held),
    Cancelled,
}

/// What the host keeps of the player's keys for the plugins.
#[derive(Debug, Default)]
pub struct Keys {
    /// The client's key map was found: every call the host makes of it is in the client.
    found: bool,
    /// What the game's action map says of the keys, once read.
    catalogue: Option<Catalogue>,
    /// The keys the player pressed for plugins, by the token each was given.
    held: BTreeMap<u64, Held>,
    next_token: u64,
    /// The key asked for whose prompt the host serves, and whether its handler has the keys.
    capturing: Option<i64>,
    catching: bool,
    /// The prompt waits for the game's key page to let go of the keys, said once.
    waiting_said: bool,
    /// The keys and buttons pressed since the handler took them: only their releases count.
    pressed: BTreeSet<u32>,
    caught: Option<Caught>,
    /// The plugin command keys: by the command's index, the keys given to it.
    commands: BTreeMap<u32, Vec<Held>>,
    /// The command keys held down, kept from the client until let go, and a typed character
    /// after one went down, kept as well.
    down: Vec<(Device, u32)>,
    keep_char: bool,
    /// The keys' names as the client gave them.
    names: BTreeMap<Control, String>,
    /// When the keys were last read for the plugins; whether something the host did changed them.
    looked: Option<f64>,
    changed: bool,
    /// The file the command keys are kept in, none for no file.
    file: Option<PathBuf>,
    /// Lines for the host's log.
    told: Vec<String>,
}

impl Keys {
    /// The client's key map was found (or not): the host offers `bindings` only where it was,
    /// once the game's action map is read.
    pub fn found(&mut self, found: bool) {
        self.found = found;
    }

    /// The game's action map, read.
    pub fn use_catalogue(&mut self, catalogue: Catalogue) {
        self.catalogue = Some(catalogue);
    }

    /// Whether the host can offer `bindings`: the client's key map was found and the game's action
    /// map read.
    #[must_use]
    pub fn offered(&self) -> bool {
        self.found && self.catalogue.is_some()
    }

    /// The plugin command keys kept in `file`, from now on, read from it now.
    pub fn keep_in(&mut self, file: PathBuf) {
        if let Ok(text) = std::fs::read_to_string(&file) {
            self.commands = read_commands(&text);
        }
        self.file = Some(file);
    }

    /// Whether the host's handler has every key and button now: the client's window then hands
    /// each to the client, whose key path brings it to the handler, and keeps typed characters.
    #[must_use]
    pub fn catching(&self) -> bool {
        self.catching
    }

    /// Lines for the host's log, since the last call.
    pub fn take_told(&mut self) -> Vec<String> {
        std::mem::take(&mut self.told)
    }

    /// The client's key path hands the host's handler a key or button, `key`, on `device`:
    /// whether the handler keeps it from the game's key maps, which it does with every one while
    /// it has the keys.
    pub fn key_hit(&mut self, key: Control, device: Device) -> bool {
        if !self.catching {
            return false;
        }
        if key.activation & ANALOG != 0 {
            return true;
        }
        if key.activation & DOWN != 0 {
            self.pressed.insert(key.key);
            return true;
        }
        // A release: the key, once its press came while the prompt was up.
        if !self.pressed.remove(&key.key) || self.caught.is_some() {
            return true;
        }
        let offset = key.offset();
        self.caught = match device {
            Device::Mouse
                if offset == POINTER_X
                    || offset == POINTER_Y
                    || (offset == LEFT_BUTTON && key.meta == 0) =>
            {
                None
            }
            Device::Keyboard if offset == ESCAPE => Some(Caught::Cancelled),
            _ => Some(Caught::Key(Held {
                key: key.bound(),
                device,
            })),
        };
        true
    }

    /// A key or button the client's window heard, `typing` whether the player is typing into a
    /// line or box of the client's: the plugin command key it runs, if any, and whether the host
    /// keeps it from the client (a command key's press, and the release of one it kept).
    pub fn press(&mut self, press: Press, typing: bool) -> (Option<u32>, bool) {
        if self.catching {
            return (None, false);
        }
        let at = (press.device, press.offset);
        if !press.down {
            return match self.down.iter().position(|d| *d == at) {
                Some(i) => {
                    self.down.remove(i);
                    (None, true)
                }
                None => (None, false),
            };
        }
        if typing {
            return (None, false);
        }
        let found = self.commands.iter().find_map(|(i, keys)| {
            keys.iter()
                .any(|h| {
                    h.device == press.device
                        && h.key.offset() == press.offset
                        && h.key.meta == press.meta
                })
                .then_some(*i)
        });
        match found {
            Some(i) => {
                if !self.down.contains(&at) {
                    self.down.push(at);
                }
                self.keep_char = press.device == Device::Keyboard;
                (Some(i), true)
            }
            None => (None, false),
        }
    }

    /// A typed character the client's window heard: whether the host keeps it from the client
    /// (while its handler has the keys, and after a command key's press).
    pub fn typed(&mut self) -> bool {
        self.catching || std::mem::take(&mut self.keep_char)
    }

    /// One frame at `now`: the key a plugin asked for taken, what the plugins asked done, and what
    /// they may read handed over when it changed.
    pub fn serve(&mut self, host: &mut PluginHost, keymap: &mut dyn KeyMap, now: f64) {
        if !self.offered() {
            return;
        }
        self.serve_capture(host, keymap);
        for r in host.take_bindings_requests() {
            let (id, result) = match r {
                Request::Bind { id, target, token } => {
                    (id, self.bind(host, keymap, &target, token))
                }
                Request::Unbind { id, target, key } => (id, self.unbind(keymap, &target, &key)),
            };
            if let Err(why) = &result {
                self.told.push(format!("bindings: refused: {why}"));
            }
            self.changed = true;
            host.bindings_answer(id, result);
        }
        let due = self.changed || self.looked.is_none_or(|t| now - t >= LOOK_EVERY);
        if due {
            self.changed = false;
            self.looked = Some(now);
            let view = self.view(keymap);
            host.set_bindings_view(view);
            // A command no plugin has any more takes its keys with it.
            let known: BTreeSet<u32> = host.command_keys().keys().copied().collect();
            let before = self.commands.len();
            self.commands.retain(|i, _| known.contains(i));
            if self.commands.len() != before {
                self.keep();
            }
        }
    }

    /// The host stopped: its handler lets go of the keys, if it has them.
    pub fn stop(&mut self, keymap: &mut dyn KeyMap) {
        self.capturing = None;
        self.pressed.clear();
        self.caught = None;
        if self.catching || keymap.catcher() == Catcher::Host {
            keymap.catch_keys(false);
        }
        self.catching = false;
    }

    fn let_go(&mut self, keymap: &mut dyn KeyMap) {
        if self.catching {
            keymap.catch_keys(false);
        }
        self.catching = false;
        self.pressed.clear();
        self.caught = None;
    }

    fn serve_capture(&mut self, host: &mut PluginHost, keymap: &mut dyn KeyMap) {
        let asked = host.bindings_capturing();
        if asked != self.capturing {
            // Another prompt in place of the last, or none: only keys pressed from now on count.
            self.let_go(keymap);
            self.capturing = asked;
            self.waiting_said = false;
        }
        if let Some(id) = self.capturing {
            match self.caught.take() {
                Some(Caught::Cancelled) => {
                    self.told
                        .push("bindings: the key prompt was cancelled with Esc".to_owned());
                    self.let_go(keymap);
                    host.bindings_captured(id, None);
                    self.capturing = None;
                }
                Some(Caught::Key(held)) => {
                    let name = self.name(keymap, held.key);
                    self.next_token += 1;
                    let token = self.next_token;
                    self.held.insert(token, held);
                    self.told
                        .push(format!("bindings: the player pressed {name} for a plugin"));
                    self.let_go(keymap);
                    host.bindings_captured(id, Some((name, token)));
                    self.capturing = None;
                    self.changed = true;
                }
                None if !self.catching => {
                    if keymap.catch_keys(true) {
                        self.catching = true;
                        self.told.push(
                            "bindings: the key prompt is up; every key goes to it".to_owned(),
                        );
                    } else if !self.waiting_said {
                        self.waiting_said = true;
                        self.told.push(
                            "bindings: the key prompt waits: the game's key page is taking a key"
                                .to_owned(),
                        );
                    }
                }
                None => {}
            }
        }
        // Never left set: the host's handler with no key asked for lets go.
        if !self.catching && keymap.catcher() == Catcher::Host {
            keymap.catch_keys(false);
            self.told
                .push("bindings: the host's key handler was left set and is let go".to_owned());
        }
    }

    /// The name of `key`, as the key page shows it.
    fn name(&mut self, keymap: &mut dyn KeyMap, key: Control) -> String {
        let key = key.bound();
        if let Some(n) = self.names.get(&key) {
            return n.clone();
        }
        let name = keymap.key_name(key).unwrap_or_default();
        if !name.is_empty() {
            self.names.insert(key, name.clone());
        }
        name
    }

    /// Whether `key` is one of the plugin command keys, which the game's actions don't hear.
    fn commanded(&self, key: &Control) -> bool {
        self.commands
            .values()
            .flatten()
            .any(|h| h.key.key == key.key && h.key.meta == key.meta)
    }

    /// What the plugins may read of the keys now, each of the client's answers asked once.
    fn view(&mut self, keymap: &mut dyn KeyMap) -> View {
        let mut once = Once {
            keymap,
            keys: BTreeMap::new(),
            clashes: BTreeMap::new(),
        };
        self.view_through(&mut once)
    }

    fn view_through(&mut self, keymap: &mut dyn KeyMap) -> View {
        let mut view = View::default();
        let Some(catalogue) = self.catalogue.clone() else {
            return view;
        };
        for row in catalogue.rows() {
            let keys = keymap.keys_of(row.action, row.map).unwrap_or_default();
            let heard: Vec<Control> = keys.into_iter().filter(|k| !self.commanded(k)).collect();
            let mut names = Vec::new();
            for k in heard {
                let n = self.name(keymap, k);
                if !n.is_empty() {
                    names.push(n);
                }
            }
            let entry = view.actions.entry(row.name.clone()).or_default();
            for n in names {
                if !entry.contains(&n) {
                    entry.push(n);
                }
            }
        }
        let commands: Vec<(u32, Vec<Held>)> =
            self.commands.iter().map(|(i, k)| (*i, k.clone())).collect();
        for (i, keys) in commands {
            let names = keys.iter().map(|h| self.name(keymap, h.key)).collect();
            view.commands.insert(i, names);
        }
        let held: Vec<(u64, Held)> = self.held.iter().map(|(t, h)| (*t, *h)).collect();
        for (token, h) in held {
            let mut checks = TokenChecks {
                command: self.check_command(keymap, &catalogue, &h),
                ..TokenChecks::default()
            };
            let names: BTreeSet<&str> = catalogue.rows().iter().map(|r| r.name.as_str()).collect();
            for name in names {
                checks.actions.insert(
                    name.to_owned(),
                    self.check_action(keymap, &catalogue, name, &h),
                );
            }
            view.tokens.insert(token, checks);
        }
        view
    }

    /// The plugin command keys that have `held`'s key.
    fn command_holders(&self, held: &Held) -> Vec<Holder> {
        self.commands
            .iter()
            .filter(|(_, keys)| keys.iter().any(|h| h.same_key(held)))
            .map(|(i, _)| Holder::Command(*i))
            .collect()
    }

    /// The actions of `maps` (and of the maps sharing keys with them) that `held`'s key clashes
    /// with, and whether one of them may not be given a key by the player, which keeps it.
    fn clashing(
        keymap: &mut dyn KeyMap,
        catalogue: &Catalogue,
        maps: &[u32],
        held: &Held,
        holders: &mut Vec<Holder>,
    ) -> bool {
        let mut refused = false;
        for &m in maps {
            for (_, action) in keymap.clashes(held.key, m) {
                if action == DO_NOTHING {
                    continue;
                }
                refused |= !catalogue.bindable(action, m);
                let h = Holder::Action(names::enum_name_for_action(ActionId(action)));
                if !holders.contains(&h) {
                    holders.push(h);
                }
            }
        }
        refused
    }

    /// What giving `held`'s key to the action named `name` would do, as the key page tells.
    fn check_action(
        &self,
        keymap: &mut dyn KeyMap,
        catalogue: &Catalogue,
        name: &str,
        held: &Held,
    ) -> Check {
        let Some((action, maps)) = catalogue.action(name) else {
            return Check::Free;
        };
        let mut holders = self.command_holders(held);
        let mut refused = false;
        let mut unchanged = !maps.is_empty();
        for map in maps {
            let keys = keymap.keys_of(action, map).unwrap_or_default();
            if keys.contains(&held.key) {
                continue;
            }
            unchanged = false;
            refused |= Self::clashing(
                keymap,
                catalogue,
                &catalogue.sharing(map),
                held,
                &mut holders,
            );
        }
        if unchanged && holders.is_empty() {
            Check::Unchanged
        } else if refused {
            Check::Refused(holders)
        } else if holders.is_empty() {
            Check::Free
        } else {
            Check::Taken(holders)
        }
    }

    /// What giving `held`'s key to a plugin command would do: it would come off every action of
    /// every map that has it, as the host takes it before them all.
    fn check_command(&self, keymap: &mut dyn KeyMap, catalogue: &Catalogue, held: &Held) -> Check {
        let mut holders = self.command_holders(held);
        let refused = Self::clashing(keymap, catalogue, &catalogue.maps, held, &mut holders);
        if refused {
            Check::Refused(holders)
        } else if holders.is_empty() {
            Check::Free
        } else {
            Check::Taken(holders)
        }
    }

    /// Why the keys can't be changed now, if they can't: the game's key page could undo it.
    fn page_open(keymap: &mut dyn KeyMap) -> Option<String> {
        (keymap.key_page_shown() == Some(true) || keymap.catcher() == Catcher::Other)
            .then(|| "the game's key page is open".to_owned())
    }

    /// Give `target` the key `token` stands for, taken from whatever has it: what it was taken
    /// from.
    fn bind(
        &mut self,
        host: &mut PluginHost,
        keymap: &mut dyn KeyMap,
        target: &Target,
        token: u64,
    ) -> Result<Value, String> {
        let held = *self
            .held
            .get(&token)
            .ok_or_else(|| "that key is no longer held".to_owned())?;
        let catalogue = self
            .catalogue
            .clone()
            .ok_or_else(|| "the game's keys are not read yet".to_owned())?;
        if let Some(why) = Self::page_open(keymap) {
            return Err(why);
        }
        let name = self.name(keymap, held.key);
        match target {
            Target::Action(action_name) => {
                let (action, maps) = catalogue.action(action_name).ok_or_else(|| {
                    format!("{action_name:?} is no action the player may give a key")
                })?;
                let taken = match self.check_action(keymap, &catalogue, action_name, &held) {
                    Check::Refused(h) => {
                        return Err(format!(
                            "refused: {} keeps the key",
                            host.bindings_holders(&h).to_json()
                        ))
                    }
                    Check::Unchanged => return Ok(Value::List(Vec::new())),
                    Check::Free => Vec::new(),
                    Check::Taken(h) => h,
                };
                // A command key that had it gives it up first, so the game hears it again.
                let mut gave_up = false;
                for keys in self.commands.values_mut() {
                    let before = keys.len();
                    keys.retain(|h| !h.same_key(&held));
                    gave_up |= keys.len() != before;
                }
                if gave_up {
                    self.keep();
                }
                for map in maps {
                    let keys = keymap.keys_of(action, map).unwrap_or_default();
                    if keys.contains(&held.key) {
                        continue;
                    }
                    // Whatever the key clashes with, in every map that shares keys with this one.
                    for m in catalogue.sharing(map) {
                        for (c, _) in keymap.clashes(held.key, m) {
                            keymap.unbind(c, m);
                        }
                    }
                    // A full row gives up its first key, bound to nothing unless it is the key.
                    if keys.len() >= KEY_SLOTS {
                        if let Some(first) = keys.first().copied() {
                            keymap.unbind(first, map);
                            if !held.key.clashes(&first) {
                                keymap.bind(first, DO_NOTHING, map);
                            }
                        }
                    }
                    if !keymap.bind(held.key, action, map) {
                        return Err(format!("the client did not take {name} for {action_name}"));
                    }
                    keymap.refreshed(held.key);
                }
                self.told.push(format!(
                    "bindings: {name} given to {action_name}, taken from {}",
                    holders_line(&taken)
                ));
                Ok(host.bindings_holders(&taken))
            }
            Target::Command(i) => {
                if self
                    .commands
                    .get(i)
                    .is_some_and(|k| k.iter().any(|h| h.same_key(&held)))
                {
                    return Ok(Value::List(Vec::new()));
                }
                let taken = match self.check_command(keymap, &catalogue, &held) {
                    Check::Refused(h) => {
                        return Err(format!(
                            "refused: {} keeps the key",
                            host.bindings_holders(&h).to_json()
                        ))
                    }
                    Check::Free | Check::Unchanged => Vec::new(),
                    Check::Taken(h) => h,
                };
                for keys in self.commands.values_mut() {
                    keys.retain(|h| !h.same_key(&held));
                }
                let keys = self.commands.entry(*i).or_default();
                if keys.len() >= KEY_SLOTS {
                    keys.remove(0);
                }
                keys.push(held);
                self.commands.retain(|_, k| !k.is_empty());
                self.keep();
                self.told.push(format!(
                    "bindings: {name} given to a plugin's command {i}, taken from {}",
                    holders_line(&taken)
                ));
                Ok(host.bindings_holders(&taken))
            }
        }
    }

    /// Take the key named `key` off `target`.
    fn unbind(
        &mut self,
        keymap: &mut dyn KeyMap,
        target: &Target,
        key: &str,
    ) -> Result<Value, String> {
        let catalogue = self
            .catalogue
            .clone()
            .ok_or_else(|| "the game's keys are not read yet".to_owned())?;
        if let Some(why) = Self::page_open(keymap) {
            return Err(why);
        }
        match target {
            Target::Action(action_name) => {
                let (action, maps) = catalogue.action(action_name).ok_or_else(|| {
                    format!("{action_name:?} is no action the player may give a key")
                })?;
                let mut found = false;
                for map in maps {
                    let keys = keymap.keys_of(action, map).unwrap_or_default();
                    let heard: Vec<Control> =
                        keys.into_iter().filter(|k| !self.commanded(k)).collect();
                    for k in heard {
                        if self.name(keymap, k) == key {
                            keymap.unbind(k, map);
                            // Bound to nothing, not left absent, so a key the game's defaults give
                            // it stays off once the key map is written and read back.
                            keymap.bind(k, DO_NOTHING, map);
                            keymap.refreshed(k);
                            found = true;
                        }
                    }
                }
                if !found {
                    return Err(format!("it has no key {key}"));
                }
                self.told
                    .push(format!("bindings: {key} taken off {action_name}"));
                Ok(Value::Nil)
            }
            Target::Command(i) => {
                let keys = self.commands.get(i).cloned().unwrap_or_default();
                let mut kept = Vec::new();
                let mut found = false;
                for h in keys {
                    if self.name(keymap, h.key) == key {
                        found = true;
                    } else {
                        kept.push(h);
                    }
                }
                if !found {
                    return Err(format!("it has no key {key}"));
                }
                if kept.is_empty() {
                    self.commands.remove(i);
                } else {
                    self.commands.insert(*i, kept);
                }
                self.keep();
                self.told
                    .push(format!("bindings: {key} taken off a plugin's command {i}"));
                Ok(Value::Nil)
            }
        }
    }

    /// The plugin command keys written to their file, if there is one.
    fn keep(&mut self) {
        let Some(file) = &self.file else {
            return;
        };
        let text = write_commands(&self.commands);
        if let Some(dir) = file.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if let Err(e) = std::fs::write(file, text) {
            self.told.push(format!(
                "bindings: the plugin command keys could not be kept in {}: {e}",
                file.display()
            ));
        }
    }

    /// The plugin command keys, by index: each key's control and device, for a test's look.
    #[must_use]
    pub fn command_keys(&self) -> &BTreeMap<u32, Vec<Held>> {
        &self.commands
    }
}

/// The client's key map with each of its answers kept for the one view being made: the keys on an
/// action and what a key clashes with in a map, read once however many checks ask.
struct Once<'a> {
    keymap: &'a mut dyn KeyMap,
    keys: BTreeMap<(u32, u32), Option<Vec<Control>>>,
    clashes: BTreeMap<(Control, u32), Vec<(Control, u32)>>,
}

impl KeyMap for Once<'_> {
    fn keys_of(&mut self, action: u32, map: u32) -> Option<Vec<Control>> {
        let keymap = &mut self.keymap;
        self.keys
            .entry((action, map))
            .or_insert_with(|| keymap.keys_of(action, map))
            .clone()
    }

    fn key_name(&mut self, key: Control) -> Option<String> {
        self.keymap.key_name(key)
    }

    fn clashes(&mut self, key: Control, map: u32) -> Vec<(Control, u32)> {
        let keymap = &mut self.keymap;
        self.clashes
            .entry((key, map))
            .or_insert_with(|| keymap.clashes(key, map))
            .clone()
    }

    fn bind(&mut self, key: Control, action: u32, map: u32) -> bool {
        self.keymap.bind(key, action, map)
    }

    fn unbind(&mut self, key: Control, map: u32) {
        self.keymap.unbind(key, map);
    }

    fn refreshed(&mut self, key: Control) {
        self.keymap.refreshed(key);
    }

    fn catch_keys(&mut self, on: bool) -> bool {
        self.keymap.catch_keys(on)
    }

    fn catcher(&mut self) -> Catcher {
        self.keymap.catcher()
    }

    fn key_page_shown(&mut self) -> Option<bool> {
        self.keymap.key_page_shown()
    }

    fn typing(&mut self) -> bool {
        self.keymap.typing()
    }
}

/// What a key was taken from, for the host's log.
fn holders_line(holders: &[Holder]) -> String {
    if holders.is_empty() {
        return "nothing".to_owned();
    }
    holders
        .iter()
        .map(|h| match h {
            Holder::Action(n) => n.clone(),
            Holder::Command(i) => format!("a plugin's command {i}"),
            Holder::Hotkey { plugin, command } => format!("{plugin}'s hotkey for {command}"),
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// The plugin command keys as their file keeps them.
#[must_use]
pub fn write_commands(commands: &BTreeMap<u32, Vec<Held>>) -> String {
    let list: Vec<serde_json::Value> = commands
        .iter()
        .map(|(i, keys)| {
            serde_json::json!({
                "index": i,
                "keys": keys.iter().map(|h| serde_json::json!({
                    "key": h.key.key,
                    "meta": h.key.meta,
                    "activation": h.key.activation,
                    "device": h.device.word(),
                })).collect::<Vec<_>>(),
            })
        })
        .collect();
    serde_json::Value::Array(list).to_string()
}

/// The plugin command keys their file keeps; anything it does not read as one is left out.
#[must_use]
pub fn read_commands(text: &str) -> BTreeMap<u32, Vec<Held>> {
    let mut out = BTreeMap::new();
    let Ok(serde_json::Value::Array(list)) = serde_json::from_str::<serde_json::Value>(text) else {
        return out;
    };
    let word = |v: &serde_json::Value, k: &str| {
        v.get(k)
            .and_then(serde_json::Value::as_u64)
            .and_then(|n| u32::try_from(n).ok())
    };
    for c in &list {
        let Some(index) = word(c, "index") else {
            continue;
        };
        let keys: Vec<Held> = c
            .get("keys")
            .and_then(serde_json::Value::as_array)
            .map(|ks| {
                ks.iter()
                    .filter_map(|k| {
                        Some(Held {
                            key: Control {
                                key: word(k, "key")?,
                                meta: word(k, "meta")?,
                                activation: word(k, "activation")?,
                            },
                            device: Device::from_word(k.get("device")?.as_str()?)?,
                        })
                    })
                    .collect()
            })
            .unwrap_or_default();
        if !keys.is_empty() && index < dereth_client_sdk::contract::actions::dereth::PLUGIN_COMMANDS
        {
            out.insert(index, keys);
        }
    }
    out
}

/// The host's question for a key prompt, as the retail host puts it: it says the keys are the
/// install's, shared by every character on it.
#[must_use]
pub fn retail_question(
    mut q: dereth_client_sdk::contract::host_question::HostQuestion,
) -> dereth_client_sdk::contract::host_question::HostQuestion {
    if q.id >= QUESTION_IDS {
        PROMPT.clone_into(&mut q.text);
    }
    q
}

#[cfg(test)]
mod tests {
    //! Behaviour: none (the host's own reading of a key message and its file of command keys;
    //! what the plugins read and ask is held by the `cpu` binary's `keys` tests).
    use super::*;

    #[test]
    fn a_key_messages_place_is_its_scan_code_with_the_extended_bit_and_the_right_shift_made_the_left(
    ) {
        // A key's message details: its scan code in the third byte, its extended bit in the
        // fourth's lowest, and one press.
        let message = |scan: u32, extended: bool| scan << 16 | u32::from(extended) << 24 | 1;
        // F5, Right Ctrl (extended), Right Shift, Num Lock (which the client flips) and Pause
        // (Num Lock's scan code, extended, flipped back).
        assert_eq!(key_offset(message(0x3F, false)), 0x3F);
        assert_eq!(key_offset(message(0x1D, true)), 0x9D);
        assert_eq!(key_offset(message(0x36, false)), 0x2A);
        assert_eq!(key_offset(message(0x45, false)), 0xC5);
        assert_eq!(key_offset(message(0x45, true)), 0x45);
    }

    #[test]
    fn the_command_keys_kept_read_back_as_they_were_and_what_does_not_read_is_left_out() {
        let mut c = BTreeMap::new();
        c.insert(
            3,
            vec![Held {
                key: Control {
                    key: 0x003F_0001,
                    meta: CTRL,
                    activation: CLICK,
                },
                device: Device::Keyboard,
            }],
        );
        assert_eq!(read_commands(&write_commands(&c)), c);
        assert!(read_commands("not json").is_empty());
        assert!(read_commands(r#"[{"index": 999, "keys": [{"key": 1, "meta": 0, "activation": 3, "device": "keyboard"}]}]"#).is_empty());
        assert!(read_commands(
            r#"[{"index": 1, "keys": [{"key": 1, "meta": 0, "activation": 3, "device": "pen"}]}]"#
        )
        .is_empty());
    }
}
