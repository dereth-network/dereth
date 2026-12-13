//! The client's keys as a scripted run keeps them, for the plugins' `bindings`: each action's keys
//! by name, the keys given to plugins' commands, and the keys the player pressed in the host's
//! prompt. A key here is only its name: what a client's key map does with it is the client's own
//! tests' (the shell's); this holds the plugins to the API.

use std::collections::{BTreeMap, BTreeSet};

use dereth_plugin_api::Value;
use dereth_plugin_host::bindings::{Check, Holder, Request, Target, TokenChecks, View};
use dereth_plugin_host::PluginHost;

/// The scripted client's keys.
#[derive(Debug, Default)]
pub struct ScriptedKeys {
    /// Whether the run keeps keys at all.
    pub on: bool,
    /// Each action a plugin may give a key, by name: its keys.
    pub actions: BTreeMap<String, Vec<String>>,
    /// The actions the player may not give a key: one keeps its keys.
    pub kept: BTreeSet<String>,
    commands: BTreeMap<u32, Vec<String>>,
    held: BTreeMap<u64, String>,
    next: u64,
    /// What was done, in order: `captured <key>`, `cancelled`, `bind <target> <key>`, `unbind
    /// <target> <key>`, `ran <plugin> <command>`.
    pub log: Vec<String>,
}

impl ScriptedKeys {
    /// What has `key`, but `except`.
    fn holders(&self, key: &str, except: Option<&Target>) -> Vec<Holder> {
        let mut out: Vec<Holder> = self
            .actions
            .iter()
            .filter(|(a, keys)| {
                keys.iter().any(|k| k == key) && except != Some(&Target::Action((*a).clone()))
            })
            .map(|(a, _)| Holder::Action(a.clone()))
            .collect();
        out.extend(
            self.commands
                .iter()
                .filter(|(i, keys)| {
                    keys.iter().any(|k| k == key) && except != Some(&Target::Command(**i))
                })
                .map(|(i, _)| Holder::Command(*i)),
        );
        out
    }

    fn keys_of(&self, target: &Target) -> Vec<String> {
        match target {
            Target::Action(a) => self.actions.get(a).cloned().unwrap_or_default(),
            Target::Command(i) => self.commands.get(i).cloned().unwrap_or_default(),
        }
    }

    fn check(&self, key: &str, target: Option<&Target>) -> Check {
        if target.is_some_and(|t| self.keys_of(t).iter().any(|k| k == key)) {
            return Check::Unchanged;
        }
        let holders = self.holders(key, target);
        if holders
            .iter()
            .any(|h| matches!(h, Holder::Action(a) if self.kept.contains(a)))
        {
            Check::Refused(holders)
        } else if holders.is_empty() {
            Check::Free
        } else {
            Check::Taken(holders)
        }
    }

    /// What the plugins may read now.
    fn view(&self) -> View {
        let mut view = View {
            actions: self.actions.clone(),
            commands: self
                .commands
                .iter()
                .filter(|(_, k)| !k.is_empty())
                .map(|(i, k)| (*i, k.clone()))
                .collect(),
            ..View::default()
        };
        for (token, key) in &self.held {
            let checks = TokenChecks {
                actions: self
                    .actions
                    .keys()
                    .map(|a| (a.clone(), self.check(key, Some(&Target::Action(a.clone())))))
                    .collect(),
                command: self.check(key, None),
            };
            view.tokens.insert(*token, checks);
        }
        view
    }

    fn target_name(host: &PluginHost, target: &Target) -> String {
        match target {
            Target::Action(a) => a.clone(),
            Target::Command(i) => host
                .command_keys()
                .get(i)
                .map_or_else(|| format!("command {i}"), |(p, l)| format!("{p} /{l}")),
        }
    }

    /// The player pressed `key` in the host's prompt (`Esc` cancels it).
    pub fn key_for(&mut self, host: &mut PluginHost, key: &str) {
        let Some(id) = host.bindings_capturing() else {
            return;
        };
        if key.eq_ignore_ascii_case("esc") {
            host.bindings_captured(id, None);
            self.log.push("cancelled".to_owned());
            return;
        }
        self.next += 1;
        self.held.insert(self.next, key.to_owned());
        host.bindings_captured(id, Some((key.to_owned(), self.next)));
        self.log.push(format!("captured {key}"));
    }

    /// The player pressed `key`: a plugin command key that has it runs its command.
    pub fn press(&mut self, host: &mut PluginHost, key: &str) {
        if let Some((i, _)) = self
            .commands
            .iter()
            .find(|(_, k)| k.iter().any(|k| k == key))
        {
            host.press_command_key(*i);
        }
    }

    /// Carry out what the plugins asked, and hand them the keys as they now are.
    pub fn serve(&mut self, host: &mut PluginHost) {
        if !self.on {
            return;
        }
        for r in host.take_bindings_requests() {
            match r {
                Request::Bind { id, target, token } => {
                    let Some(key) = self.held.get(&token).cloned() else {
                        host.bindings_answer(id, Err("that key is no longer held".to_owned()));
                        continue;
                    };
                    let answer = match self.check(&key, Some(&target)) {
                        Check::Refused(h) => Err(format!(
                            "refused: {} keeps the key",
                            host.bindings_holders(&h).to_json()
                        )),
                        Check::Unchanged => Ok(Value::List(Vec::new())),
                        c => {
                            let taken = match c {
                                Check::Taken(h) => h,
                                _ => Vec::new(),
                            };
                            for keys in self.actions.values_mut().chain(self.commands.values_mut())
                            {
                                keys.retain(|k| *k != key);
                            }
                            match &target {
                                Target::Action(a) => {
                                    self.actions.entry(a.clone()).or_default().push(key.clone());
                                }
                                Target::Command(i) => {
                                    self.commands.entry(*i).or_default().push(key.clone());
                                }
                            }
                            self.log
                                .push(format!("bind {} {key}", Self::target_name(host, &target)));
                            Ok(host.bindings_holders(&taken))
                        }
                    };
                    host.bindings_answer(id, answer);
                }
                Request::Unbind { id, target, key } => {
                    let keys = match &target {
                        Target::Action(a) => self.actions.get_mut(a),
                        Target::Command(i) => self.commands.get_mut(i),
                    };
                    let answer = match keys {
                        Some(keys) if keys.contains(&key) => {
                            keys.retain(|k| *k != key);
                            self.log
                                .push(format!("unbind {} {key}", Self::target_name(host, &target)));
                            Ok(Value::Nil)
                        }
                        _ => Err(format!("it has no key {key}")),
                    };
                    host.bindings_answer(id, answer);
                }
            }
        }
        host.set_bindings_view(self.view());
    }
}
