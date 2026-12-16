//! What a case produced, as a host's fixture collects it.

use std::fmt;

/// What a case produced: its plugin's status and console, and what the host did.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Outcome {
    /// The case's plugin's status: `running`, `faulted`, `suspended`, or `absent` where it is not
    /// loaded.
    pub status: String,
    /// The case's plugin's console lines, in order.
    pub console: Vec<String>,
    /// The lines printed to the chat, in order: by the plugins (`chat.print`) and by the host. A
    /// host that echoes a plugin's console into the chat leaves those echoes out.
    pub printed: Vec<Printed>,
    /// What the host did with the plugins, in order ([`Event`]).
    pub events: Vec<Event>,
    /// The incoming chat lines the plugins hid, in order.
    pub hidden: Vec<String>,
    /// The messages the plugins' actions sent, as `conformance.md` writes them.
    pub sent: Vec<String>,
    /// What the character's body and the session were asked, as `conformance.md` writes it.
    pub moves: Vec<String>,
    /// The plugin bar: `id\tstate\topen|closed`.
    pub bar: Vec<String>,
    /// What the plugins copied to the clipboard, in order.
    pub copied: Vec<String>,
    /// What was done with the client's keys, in order.
    pub keys: Vec<String>,
    /// The sounds played, in order: `game 0x0A000001 0.5`, `file alert.wav 1`.
    pub played: Vec<String>,
    /// The markers in the world and on the map, as the host lists them.
    pub overlays: String,
    /// The plugins' declared windows, as `ui.md`'s text form writes them.
    pub ui: String,
    /// Each open window laid out by a host with no display.
    pub layout: String,
    /// The plugins' windows of their own drawing, as kept.
    pub immediate: String,
    /// Where the character ended: map coordinates (north-south, east-west).
    pub place: Option<(f64, f64)>,
}

/// A line printed to the chat.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Printed {
    /// Who printed it.
    pub by: Author,
    /// Its text, as the player reads it.
    pub text: String,
}

/// Who printed a line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Author {
    /// A plugin, by its id.
    Plugin(String),
    /// The host itself, in its own words.
    Host,
}

/// Something the host did with a plugin, as the conformance page names it: the same on every host, where
/// the host's own words for it in the chat are its own.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Event {
    /// What it was.
    pub kind: EventKind,
    /// The plugin's id.
    pub plugin: String,
    /// What more it says: a fault's `<file>:<line>: <message>`, why a plugin was suspended, the
    /// line a hotkey ran.
    pub detail: Option<String>,
}

/// The kinds of [`Event`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EventKind {
    /// The plugin was loaded, or loaded again when the player enabled it, and runs.
    Loaded,
    /// The plugin was unloaded, or disabled.
    Unloaded,
    /// The plugin was reloaded.
    Reloaded,
    /// An entry of the plugin raised an error: the detail is `<file>:<line>: <message>`, the
    /// error's first line as the engine gives it.
    Fault,
    /// An entry of the plugin was stopped for running past its time budget.
    StoppedOverBudget,
    /// The plugin was suspended: the detail is why, `faults` (too many errors within a minute),
    /// `budget` (stopped over its time budget too often), `frame` (over its share of a frame too
    /// often) or `ended` (its engine can run it no more).
    Suspended,
    /// A hotkey of the plugin ran a command it has not claimed: the detail is `/<verb>`.
    HotkeyUnclaimed,
    /// A key the player gave the plugin's command ran a command it has not claimed: the detail is
    /// `/<verb>`.
    KeyUnclaimed,
}

impl EventKind {
    /// Every kind.
    pub const ALL: &'static [Self] = &[
        Self::Loaded,
        Self::Unloaded,
        Self::Reloaded,
        Self::Fault,
        Self::StoppedOverBudget,
        Self::Suspended,
        Self::HotkeyUnclaimed,
        Self::KeyUnclaimed,
    ];

    /// Its name, as an expectation writes it.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Loaded => "loaded",
            Self::Unloaded => "unloaded",
            Self::Reloaded => "reloaded",
            Self::Fault => "fault",
            Self::StoppedOverBudget => "stopped_over_budget",
            Self::Suspended => "suspended",
            Self::HotkeyUnclaimed => "hotkey_unclaimed",
            Self::KeyUnclaimed => "key_unclaimed",
        }
    }

    /// The kind of a name.
    #[must_use]
    pub fn parse(name: &str) -> Option<Self> {
        Self::ALL.iter().copied().find(|k| k.name() == name)
    }
}

impl fmt::Display for Event {
    /// `<kind> <plugin>`, then ` <detail>` where it has one: `fault test.x main.lua:2: always`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} {}", self.kind.name(), self.plugin)?;
        if let Some(d) = &self.detail {
            write!(f, " {d}")?;
        }
        Ok(())
    }
}

impl Event {
    /// An event without a detail.
    #[must_use]
    pub fn new(kind: EventKind, plugin: &str) -> Self {
        Self {
            kind,
            plugin: plugin.to_owned(),
            detail: None,
        }
    }

    /// An event with a detail.
    #[must_use]
    pub fn with(kind: EventKind, plugin: &str, detail: &str) -> Self {
        Self {
            kind,
            plugin: plugin.to_owned(),
            detail: Some(detail.to_owned()),
        }
    }
}

impl Outcome {
    /// The lines the plugins printed, in order, without the host's.
    #[must_use]
    pub fn printed_by_plugins(&self) -> Vec<String> {
        self.printed
            .iter()
            .filter(|p| matches!(p.by, Author::Plugin(_)))
            .map(|p| p.text.clone())
            .collect()
    }

    /// The events as expectations write them.
    #[must_use]
    pub fn event_lines(&self) -> Vec<String> {
        self.events.iter().map(ToString::to_string).collect()
    }
}
