//! The player's keys as the plugins reach them, carried out under every interface
//! (`bindings`).
//!
//! The plugins never see a key. Each frame the plugin host is handed what they may read
//! ([`View`]): the names of the keys on each action the key pages list and on each plugin command
//! key, and for each key the player pressed for a plugin, what giving it to each would take it
//! from, which the key page's own capture works out. While a plugin asks for a key, its prompt is
//! the host's question; the player's next key reaches nothing else, Esc cancels, and the key is
//! kept here under a token the plugin may give to an action or to one of its commands. A key
//! given goes into the key map the interface uses and is saved as the key pages save it, taken
//! from whatever had it.

use std::collections::BTreeMap;
use std::hash::{Hash, Hasher};

use dereth_client_contract::actions::dereth as own;
use dereth_client_contract::options::interface::Interface;
use dereth_input::binding::{Capture, Conflict, DO_NOTHING};
use dereth_input::dereth::INPUT_MAP as OWN_MAP;
use dereth_input::presentation;
use dereth_input::spec::activation;
use dereth_input::{ActionId, ControlChord, InputMapId};
use dereth_plugin_api::Value;
use dereth_plugin_host::bindings::{Check, Holder, Request, Target, TokenChecks, View};
use dereth_plugin_host::PluginHost;

use super::horizon_keys::{Labels, KEY_SLOTS};
use super::{ClientShell, Cx};
use crate::input::InputShell;
use crate::platform::host::Host;

/// A key as a plugin's hotkey names it: Ctrl, Shift, Alt and the key.
pub(super) type HotkeyChord = (bool, bool, bool, String);

/// One key the player pressed for a plugin.
#[derive(Debug, Clone)]
struct Held {
    chord: ControlChord,
    /// As a plugin's hotkey would name it, when one could.
    hotkey: Option<HotkeyChord>,
}

/// What the shell keeps of the player's keys for the plugins.
#[derive(Debug, Default)]
pub(crate) struct PluginKeys {
    /// The keys the player pressed for plugins, by the token each was given.
    held: BTreeMap<u64, Held>,
    next: u64,
    /// The capture whose key is being taken.
    capturing: Option<i64>,
    /// The last key pressed, as a hotkey names it, for the capture's key.
    pub(super) last_key: Option<HotkeyChord>,
    /// The game's string tables, for the keys' names.
    strings: dereth_horizon::strings::Strings,
    /// What the plugins were last told was made from, to tell them again only when it changes.
    told: Option<u64>,
}

/// The rows of the key page `interface` shows, as the actions a plugin may give a key.
fn rows(interface: Interface) -> Vec<&'static presentation::Row> {
    match interface {
        Interface::Horizon => presentation::horizon_page_rows().collect(),
        i => presentation::ROWS
            .iter()
            .filter(|r| r.listed(i, None))
            .collect(),
    }
}

/// The maps `action` is bound in on `interface`'s key page.
fn maps_of(interface: Interface, action: ActionId) -> Vec<InputMapId> {
    let mut maps: Vec<InputMapId> = rows(interface)
        .into_iter()
        .filter(|r| r.action() == action)
        .map(|r| r.map)
        .collect();
    maps.dedup();
    maps
}

/// What has a key, by a conflict's action: an action's name, or a plugin command key.
fn holder(action: ActionId) -> Holder {
    match own::plugin_command_index(action) {
        Some(i) => Holder::Command(i),
        None => {
            Holder::Action(dereth_client_contract::actions::names::enum_name_for_action(action))
        }
    }
}

/// The plugin command action with no key, to ask what a key given to a new command would do.
fn spare_command(input: &InputShell) -> ActionId {
    (0..own::PLUGIN_COMMANDS)
        .rev()
        .filter_map(own::plugin_command)
        .find(|a| input.keys_for_action(*a, OWN_MAP).is_empty())
        .unwrap_or(own::PLUGIN_COMMAND_FIRST)
}

/// What giving `chord` to `action` in each of `maps` would do, as the key page's capture says,
/// and the plugins' hotkeys that hold it.
fn check(
    input: &InputShell,
    maps: &[InputMapId],
    action: ActionId,
    chord: ControlChord,
    hotkeys: &[Holder],
) -> Check {
    let mut holders: Vec<Holder> = hotkeys.to_vec();
    let mut refused = false;
    let mut unchanged = !maps.is_empty();
    // Asked as the key's release, as a key pressed reaches the capture: a held key is kept as a
    // click, which the capture would take for the key going down and pass over.
    let released = ControlChord::new(chord.control, chord.meta_mode, activation::UP);
    for map in maps {
        let conflicts: Vec<Conflict> =
            match input.manager.capture_key_hit(*map, action, released, false) {
                Capture::Unchanged => continue,
                Capture::Refused(c) => {
                    refused |= c.iter().any(|x| x.action != DO_NOTHING);
                    c
                }
                Capture::NeedsConfirmation { conflicts, .. } | Capture::Ready { conflicts, .. } => {
                    conflicts
                }
                Capture::Ignored | Capture::Rejected | Capture::Cancelled => Vec::new(),
            };
        unchanged = false;
        for c in conflicts.iter().filter(|c| c.action != DO_NOTHING) {
            let h = holder(c.action);
            if !holders.contains(&h) {
                holders.push(h);
            }
        }
    }
    if unchanged && hotkeys.is_empty() {
        Check::Unchanged
    } else if refused {
        Check::Refused(holders)
    } else if holders.is_empty() {
        Check::Free
    } else {
        Check::Taken(holders)
    }
}

/// The plugins' hotkeys that hold the key `held` names.
fn hotkeys_holding(host: &PluginHost, held: &Held) -> Vec<(String, String, String)> {
    let Some(chord) = &held.hotkey else {
        return Vec::new();
    };
    host.hotkeys()
        .into_iter()
        .filter(|h| {
            h.key
                .as_deref()
                .and_then(dereth_plugin_api::ui::chord)
                .is_some_and(|c| &c == chord)
        })
        .map(|h| (h.plugin, h.node, h.command))
        .collect()
}

impl PluginKeys {
    /// The names of `keys`, as the key page of `interface` names them: the classic interface's
    /// own names under it, the game's elsewhere.
    fn names(
        &mut self,
        input: &InputShell,
        store: &dereth_dat::RetailDatStore,
        interface: Interface,
        keys: &[ControlChord],
    ) -> Vec<String> {
        let labels = Labels {
            strings: std::cell::RefCell::new(&mut self.strings),
            store,
        };
        let map = &input.manager.keymap;
        keys.iter()
            .filter(|k| k.control != dereth_input::spec::ControlCode::INVALID)
            .map(|k| match interface {
                Interface::Classic => dereth_classic_ui::keybindings::label(map, *k),
                _ => dereth_input::labels::binding_label(map, *k, &labels),
            })
            .collect()
    }

    /// What the plugins may read of the keys now.
    fn view(
        &mut self,
        input: &InputShell,
        host: &PluginHost,
        store: &dereth_dat::RetailDatStore,
        interface: Interface,
    ) -> View {
        let mut view = View::default();
        for r in rows(interface) {
            let keys = input.keys_for_action(r.action(), r.map);
            let names = self.names(input, store, interface, &keys);
            let entry = view.actions.entry(r.action_name.to_owned()).or_default();
            for n in names {
                if !entry.contains(&n) {
                    entry.push(n);
                }
            }
        }
        for action in (0..own::PLUGIN_COMMANDS).filter_map(own::plugin_command) {
            let keys = input.keys_for_action(action, OWN_MAP);
            if let Some(i) = own::plugin_command_index(action).filter(|_| !keys.is_empty()) {
                let names = self.names(input, store, interface, &keys);
                view.commands.insert(i, names);
            }
        }
        let spare = spare_command(input);
        let actions: Vec<(String, ActionId)> = view
            .actions
            .keys()
            .filter_map(|n| {
                dereth_client_contract::actions::names::action_for_enum_name(n)
                    .map(|a| (n.clone(), a))
            })
            .collect();
        for (token, held) in &self.held {
            let hotkeys: Vec<Holder> = hotkeys_holding(host, held)
                .into_iter()
                .map(|(plugin, _, command)| Holder::Hotkey { plugin, command })
                .collect();
            let mut checks = TokenChecks {
                command: check(input, &[OWN_MAP], spare, held.chord, &hotkeys),
                ..TokenChecks::default()
            };
            for (name, action) in &actions {
                let maps = maps_of(interface, *action);
                checks.actions.insert(
                    name.clone(),
                    check(input, &maps, *action, held.chord, &hotkeys),
                );
            }
            view.tokens.insert(*token, checks);
        }
        view
    }

    /// A fingerprint of what the view is made from: the key map in use, the keys held, the
    /// plugins' hotkeys and command keys, and the interface.
    fn fingerprint(&self, input: &InputShell, host: &PluginHost, interface: Interface) -> u64 {
        let mut h = std::collections::hash_map::DefaultHasher::new();
        format!("{interface:?}").hash(&mut h);
        for s in &input.manager.keymap.sections {
            s.input_map_id.hash(&mut h);
            for (chord, action) in s.bindings() {
                chord.hash(&mut h);
                action.0.hash(&mut h);
            }
        }
        for (token, held) in &self.held {
            token.hash(&mut h);
            held.chord.hash(&mut h);
            held.hotkey.hash(&mut h);
        }
        for k in host.hotkeys() {
            (k.plugin, k.node, k.command, k.key).hash(&mut h);
        }
        host.command_keys().hash(&mut h);
        h.finish()
    }

    /// Take the player's key for the capture the host has up, if one came: Esc cancels it, and
    /// anything else becomes a key held under a new token.
    fn serve_capture(
        &mut self,
        input: &mut InputShell,
        host: &mut PluginHost,
        store: &dereth_dat::RetailDatStore,
        interface: Interface,
    ) {
        let Some(id) = host.bindings_capturing() else {
            if self.capturing.take().is_some() {
                input.set_plugin_capture(false);
            }
            return;
        };
        if self.capturing != Some(id) {
            if self.capturing.is_some() {
                // Another capture in place of the last: it takes only keys pressed from now on.
                input.set_plugin_capture(false);
            }
            self.capturing = Some(id);
            self.last_key = None;
        }
        input.set_plugin_capture(true);
        let probe = spare_command(input);
        for hit in input.take_plugin_key_hits() {
            let chord = match input.manager.capture_key_hit(OWN_MAP, probe, hit, false) {
                Capture::Ignored | Capture::Rejected => continue,
                Capture::Cancelled => {
                    host.bindings_captured(id, None);
                    self.capturing = None;
                    input.set_plugin_capture(false);
                    return;
                }
                _ => ControlChord::new(hit.control, hit.meta_mode, activation::CLICK),
            };
            self.next += 1;
            let token = self.next;
            let name = self
                .names(input, store, interface, &[chord])
                .pop()
                .unwrap_or_default();
            self.held.insert(
                token,
                Held {
                    chord,
                    hotkey: self.last_key.take().filter(|k| k.0 || k.2),
                },
            );
            host.bindings_captured(id, Some((name, token)));
            self.capturing = None;
            input.set_plugin_capture(false);
            return;
        }
    }

    /// Give `target` the key `token` stands for, taken from whatever has it: what it was taken
    /// from.
    fn bind(
        &self,
        input: &mut InputShell,
        host: &mut PluginHost,
        interface: Interface,
        target: &Target,
        token: u64,
    ) -> Result<Value, String> {
        let held = self
            .held
            .get(&token)
            .ok_or_else(|| "that key is no longer held".to_owned())?;
        let (maps, action) = target_maps(interface, target)?;
        let hotkeys = hotkeys_holding(host, held);
        let holders: Vec<Holder> = hotkeys
            .iter()
            .map(|(plugin, _, command)| Holder::Hotkey {
                plugin: plugin.clone(),
                command: command.clone(),
            })
            .collect();
        let taken = match check(input, &maps, action, held.chord, &holders) {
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
        for (plugin, node, _) in hotkeys {
            host.set_player_key(&plugin, &node, "none");
        }
        let mut bound = false;
        for map in &maps {
            let keys = input.keys_for_action(action, *map);
            if keys.iter().any(|k| k.is_exactly_equal(&held.chord)) {
                continue;
            }
            if keys.len() >= KEY_SLOTS {
                if let Some(head) = keys.first().copied() {
                    input.manager.unbind_by_key(&head, *map);
                    if !held.chord.is_conflicting(&head) {
                        input.manager.bind_action(head, DO_NOTHING, *map);
                    }
                }
            }
            bound |= input.set_binding(*map, action, None, held.chord);
        }
        if bound {
            if let Err(e) = input.save_active_keymap() {
                tracing::warn!("the keymap was not saved: {e}");
            }
        }
        Ok(host.bindings_holders(&taken))
    }

    /// Take the key named `key` off `target`.
    fn unbind(
        &mut self,
        input: &mut InputShell,
        store: &dereth_dat::RetailDatStore,
        interface: Interface,
        target: &Target,
        key: &str,
    ) -> Result<Value, String> {
        let (maps, action) = target_maps(interface, target)?;
        let mut found = false;
        for map in &maps {
            let keys = input.keys_for_action(action, *map);
            let names = self.names(input, store, interface, &keys);
            for (k, n) in keys.iter().zip(names) {
                if n == key {
                    input.manager.unbind_by_key(k, *map);
                    // Freed, not left absent, so a key the shipped map gives it stays off after
                    // the map is saved and read back.
                    input.manager.bind_action(*k, DO_NOTHING, *map);
                    found = true;
                }
            }
        }
        if !found {
            return Err(format!("it has no key {key}"));
        }
        if let Err(e) = input.save_active_keymap() {
            tracing::warn!("the keymap was not saved: {e}");
        }
        Ok(Value::Nil)
    }
}

/// The maps a target is bound in on `interface`'s key page, and its action.
fn target_maps(
    interface: Interface,
    target: &Target,
) -> Result<(Vec<InputMapId>, ActionId), String> {
    match target {
        Target::Action(name) => {
            let action = dereth_client_contract::actions::names::action_for_enum_name(name)
                .ok_or_else(|| format!("there is no action {name:?}"))?;
            let maps = maps_of(interface, action);
            if maps.is_empty() {
                return Err(format!("{name} has no key under this interface"));
            }
            Ok((maps, action))
        }
        Target::Command(i) => own::plugin_command(*i)
            .map(|a| (vec![OWN_MAP], a))
            .ok_or_else(|| "no such key for plugins' commands".to_owned()),
    }
}

impl<H: Host> ClientShell<H> {
    /// The plugins' side of the player's keys, each frame: the key a plugin asked for taken, what
    /// they asked done, the keys pressed for their commands run, and what they may read handed
    /// over when it changed.
    pub(super) fn serve_plugin_keys(&mut self, cx: &mut Cx<'_, H>) {
        let interface = self.shown_interface();
        let store = std::sync::Arc::clone(cx.store());
        let pressed = cx.take_plugin_command_keys();
        let Some(host) = super::plugins::host_mut(cx) else {
            return;
        };
        for index in pressed {
            host.press_command_key(index);
        }
        let Some(input) = self.shared.input.as_mut() else {
            return;
        };
        let keys = &mut self.plugins.keys;
        keys.serve_capture(input, host, &store, interface);
        for r in host.take_bindings_requests() {
            let (id, result) = match r {
                Request::Bind { id, target, token } => {
                    (id, keys.bind(input, host, interface, &target, token))
                }
                Request::Unbind { id, target, key } => {
                    (id, keys.unbind(input, &store, interface, &target, &key))
                }
            };
            host.bindings_answer(id, result);
        }
        let now = keys.fingerprint(input, host, interface);
        if keys.told != Some(now) {
            keys.told = Some(now);
            let view = keys.view(input, host, &store, interface);
            host.set_bindings_view(view);
        }
    }
}
