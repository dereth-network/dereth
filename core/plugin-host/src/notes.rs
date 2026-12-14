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
