//! What the host did with its plugins, as records: kept only when asked
//! ([`crate::PluginHost::keep_notes`]), as a conformance fixture asks, beside the lines the host
//! tells the chat in its own words.

/// Something the host did with a plugin, or a line printed to the chat.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Note {
    /// A plugin printed a line to the chat (`chat.print`).
    Printed {
        /// The plugin's id.
        plugin: String,
        /// The line, as given.
        text: String,
    },
    /// The host told the chat a line of its own, as told.
    Told(String),
    /// A plugin was loaded: on its own, when the player enabled it, or once its program started.
    Loaded(String),
    /// A plugin was unloaded, or disabled.
    Unloaded(String),
    /// A plugin was reloaded.
    Reloaded(String),
    /// An entry of a plugin raised an error.
    Fault {
        /// The plugin's id.
        plugin: String,
        /// The error's first line, as its engine gives it (Lua's: `main.lua:2: always`).
        message: String,
    },
    /// An entry of a plugin was stopped for running past its time budget.
    StoppedOverBudget(String),
    /// A plugin was suspended.
    Suspended {
        /// The plugin's id.
        plugin: String,
        /// Why.
        why: Suspension,
    },
    /// A plugin's window of its own drawing copied text for the clipboard.
    Copied {
        /// The plugin's id.
        plugin: String,
        /// The text, as copied.
        text: String,
    },
    /// A line of the frame's chat was hidden at a plugin's word (`chat.hide`, or a filter's), as
    /// the line read.
    Hidden(String),
    /// A hotkey, or a key the player gave a command, ran a command its plugin has not claimed.
    Unclaimed {
        /// The plugin's id.
        plugin: String,
        /// `hotkey` or `key`.
        by: &'static str,
        /// The command's verb, without its slash.
        verb: String,
    },
}

/// Why a plugin was suspended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Suspension {
    /// Too many errors within a minute.
    Faults,
    /// Stopped over its time budget too often within a minute.
    Budget,
    /// Over its share of a frame too often within a minute.
    Frame,
    /// Its engine can run it no more.
    Ended,
}

impl Suspension {
    /// Its name, as the conformance suite writes it.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Faults => "faults",
            Self::Budget => "budget",
            Self::Frame => "frame",
            Self::Ended => "ended",
        }
    }
}

impl Note {
    /// Text a plugin copied, as the conformance suite records it: the text, whoever took it from
    /// the clipboard after. `None` for any other note.
    #[must_use]
    pub fn copied(&self) -> Option<&str> {
        match self {
            Self::Copied { text, .. } => Some(text.as_str()),
            _ => None,
        }
    }

    /// A line hidden from the chat, as the conformance suite records it. `None` for any other note.
    #[must_use]
    pub fn hidden(&self) -> Option<&str> {
        match self {
            Self::Hidden(text) => Some(text.as_str()),
            _ => None,
        }
    }

    /// A line printed to the chat, as the conformance suite records it: who printed it (a
    /// plugin's id, or `None` for the host in its own words) and the line. `None` for a note of
    /// what the host did.
    #[must_use]
    pub fn printed(&self) -> Option<(Option<&str>, &str)> {
        match self {
            Self::Printed { plugin, text } => Some((Some(plugin.as_str()), text.as_str())),
            Self::Told(text) => Some((None, text.as_str())),
            _ => None,
        }
    }

    /// What the host did with a plugin, as the conformance suite names it: the kind, the plugin's
    /// id, and what more it says (a fault's `<file>:<line>: <message>`, why a plugin was
    /// suspended, the `/<verb>` an unclaimed key ran). `None` for a printed line.
    #[must_use]
    pub fn event(&self) -> Option<(&'static str, &str, Option<String>)> {
        Some(match self {
            Self::Printed { .. } | Self::Told(_) | Self::Copied { .. } | Self::Hidden(_) => {
                return None
            }
            Self::Loaded(p) => ("loaded", p.as_str(), None),
            Self::Unloaded(p) => ("unloaded", p.as_str(), None),
            Self::Reloaded(p) => ("reloaded", p.as_str(), None),
            Self::Fault { plugin, message } => ("fault", plugin.as_str(), Some(message.clone())),
            Self::StoppedOverBudget(p) => ("stopped_over_budget", p.as_str(), None),
            Self::Suspended { plugin, why } => {
                ("suspended", plugin.as_str(), Some(why.name().to_owned()))
            }
            Self::Unclaimed { plugin, by, verb } => (
                if *by == "hotkey" {
                    "hotkey_unclaimed"
                } else {
                    "key_unclaimed"
                },
                plugin.as_str(),
                Some(format!("/{verb}")),
            ),
        })
    }
}
