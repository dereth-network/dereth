//! Events: what a plugin hears. Each is named `domain.event` and carries one argument, a map.
//!
//! Events are delivered in the order the client applied the messages behind them, at one fixed
//! point of the frame, so a replayed recording delivers the same events in the same order.

use crate::game::Game;
use crate::value::Value;

/// One event.
#[derive(Debug, Clone, PartialEq)]
pub struct Event {
    pub name: String,
    pub data: Value,
}

impl Event {
    #[must_use]
    pub fn new(name: &str, data: Value) -> Self {
        Self {
            name: name.to_owned(),
            data,
        }
    }
}

/// Dereth's events of API 0.16 a plugin subscribes to, with each one's data ([`Game::events`] gives
/// each game's). The schema declares them
/// ([`crate::schema::events`]), and the spec's event tables (`docs/plugins/events.md`) are generated
/// from it.
pub use crate::schema::events::EVENTS;

/// The events a plugin hears whether or not it is active: its own life, its contexts beginning
/// and ending, and the session's comings and goings. Every other event reaches only a plugin
/// active in the context the session is in.
pub const LIFECYCLE: &[&str] = &[
    "plugin.loaded",
    "context.begin",
    "context.end",
    "session.pregame",
    "session.login",
    "session.login_failed",
    "session.logout",
    "session.disconnect",
    "session.world_policy",
];

/// The version of the message stream (`messages.<name>` events), which follows the protocol's
/// decoders rather than the API: it rises when a decoded message's fields change.
pub const MESSAGES_VERSION: u32 = 1;

/// The prefix of the message stream's events: `messages.<name>` for one message by its name in
/// the master opcode table, `messages.any` for every one. Which names exist is the host's to say.
pub const MESSAGES_PREFIX: &str = "messages.";

/// Whether `name` is an event of the current API for `game`: one of its events, or an event of
/// its message stream where it has one.
#[must_use]
pub fn is_known(game: Game, name: &str) -> bool {
    game.events().any(|e| e.name == name)
        || (!game.stream().is_empty()
            && name
                .strip_prefix(MESSAGES_PREFIX)
                .is_some_and(|rest| !rest.is_empty()))
}
