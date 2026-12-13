//! The player's keys as the plugins reach them (`bindings`): by what a key does, never by the key.
//!
//! The client keeps the keys; this keeps what the plugins may know of them and what they asked
//! for. Each frame the client hands over a [`View`]: the names of the keys on every action the
//! player may give a key, and on every plugin command key, and for each key a plugin holds a token
//! for, what giving it to each would take it from. A plugin reads those (`bindings.of`,
//! `bindings.check`); after the player's gesture it asks for a key (`bindings.capture`: the host's
//! own prompt, answered with the key's name and a token for it) and gives one to an action or to
//! one of its own commands (`bindings.bind`), or takes one off (`bindings.unbind`). The client
//! carries those out and answers ([`Bindings::answer`]).
//!
//! A plugin command key is one of the client's own actions kept for plugins' commands
//! ([`dereth_client_contract::actions::dereth::plugin_command`]): this keeps which plugin's which
//! command line each stands for, in the host's store, and runs that line when the player presses
//! its key, as the player typing it would.

use std::collections::{BTreeMap, VecDeque};

use dereth_client_contract::actions::dereth::PLUGIN_COMMANDS;
use dereth_client_contract::host_question::HostQuestion;
use dereth_plugin_api::Value;

/// The host's store scope the plugin command keys are kept in.
pub const SCOPE: &str = "command-keys";

/// The first id of the capture prompts' questions, apart from the files'.
pub const QUESTION_IDS: u64 = 1 << 61;

/// What has a key now: one of the game's actions by its name, a plugin command key, or a plugin's
/// hotkey (its plugin and the command line it runs).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum Holder {
    Action(String),
    Command(u32),
    Hotkey { plugin: String, command: String },
}

/// What giving a key to a target would do.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum Check {
    /// Nothing has the key.
    #[default]
    Free,
    /// The target has it already.
    Unchanged,
    /// It would come off each of these.
    Taken(Vec<Holder>),
    /// One of these is the game's own and keeps it.
    Refused(Vec<Holder>),
}

/// What giving one key, held by a token, would do: to each action, and to a plugin command key
/// that has no key yet.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TokenChecks {
    pub actions: BTreeMap<String, Check>,
    pub command: Check,
}

/// The client's keys as the plugins may read them, handed over each frame.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct View {
    /// Each of the game's actions the player may give a key, by its name: its keys' names.
    pub actions: BTreeMap<String, Vec<String>>,
    /// Each plugin command key that has a key, by its index: its keys' names.
    pub commands: BTreeMap<u32, Vec<String>>,
    /// For each key a plugin holds a token for, what giving it to each target would do.
    pub tokens: BTreeMap<u64, TokenChecks>,
}

/// What a plugin's key is given to, or taken from, as the client carries it out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Target {
    /// One of the game's actions, by its name.
    Action(String),
    /// A plugin command key, by its index.
    Command(u32),
}

/// What a plugin asked the client to do with a key, after the player's gesture.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Request {
    /// Give the key `token` stands for to `target`, taking it from whatever has it.
    Bind { id: i64, target: Target, token: u64 },
    /// Take the key named `key` off `target`.
    Unbind {
        id: i64,
        target: Target,
        key: String,
    },
}

/// A key a plugin asked the player for: the host's prompt is up until the player presses one or
/// cancels.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Capture {
    /// The action's id, which its promise settles by.
    pub id: i64,
    pub plugin: String,
    /// The plugin's name, version and id, as the prompt names who asks.
    pub asker: String,
    /// The prompt's id among the host's questions.
    pub question: u64,
}

/// How an action of a plugin's ends: its plugin, its id, the action's name and its answer.
pub type Answer = (String, i64, &'static str, Result<Value, String>);

/// The plugins' side of the player's keys.
#[derive(Debug, Default)]
pub struct Bindings {
    /// The client's keys, as it last handed them over.
    pub view: View,
    /// The plugin command keys given out: by index, the plugin and the command line, as typed after
    /// the `/`, it stands for.
    pub commands: BTreeMap<u32, (String, String)>,
    /// The table changed and is to be kept.
    pub dirty: bool,
    /// The plugin each token was given to.
    tokens: BTreeMap<u64, String>,
    /// The keys asked for, the first one's prompt up.
    captures: VecDeque<Capture>,
    /// The serial of the last prompt put.
    serial: u64,
    /// The requests for the client, in the order asked.
    requests: Vec<Request>,
    /// The requests the client has not answered: by id, the plugin, the action's name and the
    /// plugin command key it is about.
    out: BTreeMap<i64, (String, &'static str, Option<u32>)>,
    /// The plugin command keys pressed, by index, to run.
    pressed: Vec<u32>,
    /// How each action the client answered ends, to settle at the next frame.
    answers: Vec<Answer>,
}

/// A command line as kept: without its `/` and spaces round it, its verb in lower case.
#[must_use]
pub fn normal_line(line: &str) -> String {
    let line = line.trim().trim_start_matches(['/', '@']).trim();
    match line.find([' ', '\t']) {
        Some(i) => format!("{} {}", line[..i].to_ascii_lowercase(), line[i..].trim()),
        None => line.to_ascii_lowercase(),
    }
}

impl Bindings {
    /// With the plugin command keys the host's store kept.
    #[must_use]
    pub fn with_commands(commands: BTreeMap<u32, (String, String)>) -> Self {
        Self {
            commands,
            ..Self::default()
        }
    }

    /// The plugin command keys as the host's store keeps them.
    #[must_use]
    pub fn read(text: Option<&str>) -> BTreeMap<u32, (String, String)> {
        let mut out = BTreeMap::new();
        let all = text
            .and_then(|t| Value::from_json(t).ok())
            .and_then(|v| v.as_list().map(<[Value]>::to_vec))
            .unwrap_or_default();
        for v in all {
            let index = v.get("index").as_i64().and_then(|i| u32::try_from(i).ok());
            let plugin = v.get("plugin").as_str().map(str::to_owned);
            let line = v.get("command").as_str().map(normal_line);
            if let (Some(i), Some(p), Some(l)) = (index, plugin, line) {
                if i < PLUGIN_COMMANDS && !l.is_empty() {
                    out.insert(i, (p, l));
                }
            }
        }
        out
    }

    /// The plugin command keys, to keep in the host's store.
    #[must_use]
    pub fn write(&self) -> String {
        Value::List(
            self.commands
                .iter()
                .map(|(i, (p, l))| {
                    Value::map()
                        .with("index", i64::from(*i))
                        .with("plugin", p.as_str())
                        .with("command", l.as_str())
                })
                .collect(),
        )
        .to_json()
    }

    /// The client's keys now. A plugin command key that no longer has a key, with nothing asked
    /// of it, is given up.
    pub fn set_view(&mut self, view: View) {
        let before = self.commands.len();
        let asked: Vec<u32> = self.out.values().filter_map(|(_, _, c)| *c).collect();
        self.commands.retain(|i, _| {
            view.commands.get(i).is_some_and(|k| !k.is_empty()) || asked.contains(i)
        });
        self.dirty |= self.commands.len() != before;
        self.view = view;
    }

    /// The target `v` names for `plugin`: an action's name, or `{ command = "…" }`, one of its own
    /// command lines; with `assign`, a command not yet given a key takes the first free one.
    ///
    /// # Errors
    /// `v` names no action the player may give a key, or no command; or every plugin command key
    /// is taken.
    pub fn target(
        &mut self,
        plugin: &str,
        v: &Value,
        assign: bool,
    ) -> Result<Option<Target>, String> {
        if let Some(name) = v.as_str() {
            return if self.view.actions.contains_key(name) {
                Ok(Some(Target::Action(name.to_owned())))
            } else {
                Err(format!("{name:?} is no action the player may give a key"))
            };
        }
        let Some(line) = v
            .get("command")
            .as_str()
            .map(normal_line)
            .filter(|l| !l.is_empty())
        else {
            return Err("a target is an action's name or { command = \"…\" }".to_owned());
        };
        if let Some((i, _)) = self
            .commands
            .iter()
            .find(|(_, (p, l))| p == plugin && *l == line)
        {
            return Ok(Some(Target::Command(*i)));
        }
        if !assign {
            return Ok(None);
        }
        let free = (0..PLUGIN_COMMANDS)
            .find(|i| !self.commands.contains_key(i) && !self.view.commands.contains_key(i))
            .ok_or_else(|| "every key for plugins' commands is given out".to_owned())?;
        self.commands.insert(free, (plugin.to_owned(), line));
        self.dirty = true;
        Ok(Some(Target::Command(free)))
    }

    /// `bindings.of`: the names of the keys on what `v` names.
    ///
    /// # Errors
    /// As [`Self::target`].
    pub fn of(&mut self, plugin: &str, v: &Value) -> Result<Value, String> {
        let keys = match self.target(plugin, v, false)? {
            Some(Target::Action(name)) => self.view.actions.get(&name).cloned(),
            Some(Target::Command(i)) => self.view.commands.get(&i).cloned(),
            None => None,
        };
        Ok(Value::List(
            keys.unwrap_or_default()
                .into_iter()
                .map(Value::from)
                .collect(),
        ))
    }

    /// `bindings.check`: what giving `target` the key `token` stands for would do.
    ///
    /// # Errors
    /// The token is not one this plugin was given, or the target is none.
    pub fn check(&mut self, plugin: &str, v: &Value, token: u64) -> Result<Value, String> {
        if self.tokens.get(&token).map(String::as_str) != Some(plugin) {
            return Err("that token is no key the player gave this plugin".to_owned());
        }
        let target = self.target(plugin, v, false)?;
        let Some(checks) = self.view.tokens.get(&token) else {
            return Err("that key is no longer held".to_owned());
        };
        let check = match &target {
            Some(Target::Action(name)) => checks.actions.get(name).cloned().unwrap_or_default(),
            Some(Target::Command(i)) => match &checks.command {
                Check::Taken(h) | Check::Refused(h) if h.contains(&Holder::Command(*i)) => {
                    Check::Unchanged
                }
                c => c.clone(),
            },
            None => checks.command.clone(),
        };
        Ok(self.check_value(&check))
    }

    fn holder_value(&self, h: &Holder) -> Option<Value> {
        match h {
            Holder::Action(name) => Some(Value::from(name.as_str())),
            Holder::Command(i) => self.commands.get(i).map(|(p, l)| {
                Value::map()
                    .with("command", l.as_str())
                    .with("plugin", p.as_str())
            }),
            Holder::Hotkey { plugin, command } => Some(
                Value::map()
                    .with("command", normal_line(command).as_str())
                    .with("plugin", plugin.as_str()),
            ),
        }
    }

    /// What a key was, or would be, taken from, as a plugin reads it.
    #[must_use]
    pub fn holders_value(&self, holders: &[Holder]) -> Value {
        Value::List(
            holders
                .iter()
                .filter_map(|h| self.holder_value(h))
                .collect(),
        )
    }

    fn check_value(&self, check: &Check) -> Value {
        let from = |hs: &[Holder]| self.holders_value(hs);
        match check {
            Check::Free => Value::map().with("state", "free"),
            Check::Unchanged => Value::map().with("state", "unchanged"),
            Check::Taken(h) => Value::map().with("state", "taken").with("from", from(h)),
            Check::Refused(h) => Value::map().with("state", "refused").with("from", from(h)),
        }
    }

    /// `bindings.capture`, asked by `plugin` (named `asker` in the prompt) as action `id`.
    pub fn capture(&mut self, id: i64, plugin: &str, asker: String) {
        self.serial += 1;
        self.captures.push_back(Capture {
            id,
            plugin: plugin.to_owned(),
            asker,
            question: QUESTION_IDS + self.serial,
        });
    }

    /// The capture whose prompt is up, the one the client is to take a key for.
    #[must_use]
    pub fn capturing(&self) -> Option<&Capture> {
        self.captures.front()
    }

    /// The prompt the host puts while a key is asked for: who asks, and a Cancel.
    #[must_use]
    pub fn question(&self) -> Option<HostQuestion> {
        let c = self.captures.front()?;
        Some(HostQuestion {
            id: c.question,
            title: "Press a key".to_owned(),
            asker: c.asker.clone(),
            text: "Press the key to give it. Esc cancels.".to_owned(),
            yes: "Cancel".to_owned(),
            ..HostQuestion::default()
        })
    }

    /// The player pressed a key for the capture `id`: its name, and the token the client gave it.
    /// `None`: the player cancelled (Esc, or the prompt's Cancel).
    pub fn captured(&mut self, id: i64, key: Option<(String, u64)>) {
        let Some(at) = self.captures.iter().position(|c| c.id == id) else {
            return;
        };
        let Some(c) = self.captures.remove(at) else {
            return;
        };
        let value = key.map_or(Value::Nil, |(name, token)| {
            self.tokens.insert(token, c.plugin.clone());
            Value::map()
                .with("key", name.as_str())
                .with("token", i64::try_from(token).unwrap_or(i64::MAX))
        });
        self.answers
            .push((c.plugin, c.id, "bindings.capture", Ok(value)));
    }

    /// The prompt `question` was answered: its only answer cancels.
    ///
    /// # Errors
    /// No such prompt is up.
    pub fn reply(&mut self, question: u64) -> Result<(), String> {
        let id = self
            .captures
            .front()
            .filter(|c| c.question == question)
            .map(|c| c.id)
            .ok_or_else(|| "that question is no longer asked".to_owned())?;
        self.captured(id, None);
        Ok(())
    }

    /// `bindings.bind` or `bindings.unbind`, asked by `plugin` as action `id`.
    pub fn request(&mut self, plugin: &str, name: &'static str, request: Request) {
        let (id, target) = match &request {
            Request::Bind { id, target, .. } | Request::Unbind { id, target, .. } => (*id, target),
        };
        let command = match target {
            Target::Command(i) => Some(*i),
            Target::Action(_) => None,
        };
        self.out.insert(id, (plugin.to_owned(), name, command));
        self.requests.push(request);
    }

    /// Whether `token` was given to `plugin`.
    #[must_use]
    pub fn holds(&self, plugin: &str, token: u64) -> bool {
        self.tokens.get(&token).map(String::as_str) == Some(plugin)
    }

    /// The requests for the client, in the order asked.
    pub fn take_requests(&mut self) -> Vec<Request> {
        std::mem::take(&mut self.requests)
    }

    /// The client carried out request `id`: what it answers.
    pub fn answer(&mut self, id: i64, result: Result<Value, String>) {
        if let Some((plugin, name, _)) = self.out.remove(&id) {
            self.answers.push((plugin, id, name, result));
        }
    }

    /// How the actions the client answered end, to settle.
    pub fn take_answers(&mut self) -> Vec<Answer> {
        std::mem::take(&mut self.answers)
    }

    /// The player pressed plugin command key `index`.
    pub fn press(&mut self, index: u32) {
        self.pressed.push(index);
    }

    /// The plugin command keys pressed since the last call, each as its plugin and command line.
    pub fn take_pressed(&mut self) -> Vec<(String, String)> {
        std::mem::take(&mut self.pressed)
            .into_iter()
            .filter_map(|i| self.commands.get(&i).cloned())
            .collect()
    }

    /// The plugin `plugin` stopped: the keys it asked for are cancelled, its tokens are no longer
    /// held, and what it asked of the client settles as it is answered, to nobody.
    pub fn forget(&mut self, plugin: &str) {
        self.captures.retain(|c| c.plugin != plugin);
        self.tokens.retain(|_, p| p != plugin);
    }

    /// The tokens the plugins hold, for the client to say what each key would be taken from.
    #[must_use]
    pub fn tokens(&self) -> Vec<u64> {
        self.tokens.keys().copied().collect()
    }
}

#[cfg(test)]
mod tests {
    //! Behaviour: none (the host's own keeping of the plugin command keys; what a plugin reads and
    //! asks is held by the conformance cases `core/bindings` and `core/command-keys`).
    use super::*;

    #[test]
    fn a_command_line_is_kept_without_its_slash_and_its_verb_in_lower_case() {
        assert_eq!(normal_line("  /Go  2 east "), "go 2 east");
        assert_eq!(normal_line("@RDEF"), "rdef");
        assert_eq!(normal_line(""), "");
    }

    #[test]
    fn the_plugin_command_keys_kept_read_back_as_they_were_and_out_of_range_ones_are_dropped() {
        let mut b = Bindings::default();
        b.commands.insert(0, ("a.plugin".into(), "go 2".into()));
        b.commands.insert(
            PLUGIN_COMMANDS - 1,
            ("b.plugin".into(), "rdef use 2".into()),
        );
        let kept = b.write();
        assert_eq!(Bindings::read(Some(&kept)), b.commands);
        let bad = r#"[{"index": 64, "plugin": "a", "command": "x"}, {"index": 1, "plugin": "a"}]"#;
        assert!(Bindings::read(Some(bad)).is_empty());
        assert!(Bindings::read(None).is_empty());
    }

    #[test]
    fn a_command_key_left_with_no_key_and_nothing_asked_of_it_is_given_up() {
        let mut b = Bindings::with_commands(BTreeMap::from([
            (3, ("a.plugin".to_owned(), "go 1".to_owned())),
            (4, ("a.plugin".to_owned(), "go 2".to_owned())),
        ]));
        let mut view = View::default();
        view.commands.insert(3, vec!["F5".to_owned()]);
        b.request(
            "a.plugin",
            "bindings.bind",
            Request::Bind {
                id: 9,
                target: Target::Command(4),
                token: 1,
            },
        );
        b.set_view(view.clone());
        assert_eq!(
            b.commands.keys().copied().collect::<Vec<_>>(),
            [3, 4],
            "4 is asked for"
        );
        b.answer(9, Ok(Value::Nil));
        b.set_view(view);
        assert_eq!(b.commands.keys().copied().collect::<Vec<_>>(), [3]);
        assert!(b.dirty);
    }
}
