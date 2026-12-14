//! The retail host on the host machine: its hook table and the check that this is the client, the
//! hooks driven through a fake client, the test socket, and the starter's command line.
//!
//! - [`actions`]: the plugins' actions, sent through the client's own sender of game actions, and
//!   the server's questions a plugin answers and its audit of the plugins;
//! - [`items`]: items, vendors and trades, by the client's own paths and its sender;
//! - [`combat`]: stances, attacks and spells, by the client's own paths;
//! - [`movement`]: movement by the client's own turn, run lock, keys and jump, and the player's
//!   own movement by the client's movement keys;
//! - [`hello`]: start hooks the client, a plugin says hello and answers its command, what the host
//!   offers on the client's paths it found, and the host's own lines for its log; and the plugins'
//!   sounds, played as the client plays its interface sounds;
//! - [`intake`]: recorded sessions' messages, as the client hands them over, reach the host's session;
//! - [`messages`]: the message stream plugins read, both ways;
//! - [`pregame`]: the session: the character list, entering the world and logging off;
//! - [`socket`]: the loopback socket a test drives the client through;
//! - [`table`]: the hook table's rules and the check of a client image;
//! - [`starter`]: the starter's command line and the settings it hands the host;
//! - [`windows`]: the plugins' windows drawn with the client's device, and the mouse over them;
//!   and the player's keys as the plugins reach them, on the client's own key map.

mod actions;
mod combat;
mod common;
mod hello;
mod intake;
mod items;
mod messages;
mod movement;
mod pregame;
mod socket;
mod starter;
mod table;
mod windows;
