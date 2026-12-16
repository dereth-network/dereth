//! The retail host on the host machine: its hook table and the check that this is the client, the
//! hooks driven through a fake client, the test socket, and the starter's command line.
//!
//! - [`actions`]: the plugins' actions, sent through the client's own sender of game actions;
//! - [`chat`]: a plugin's chat lines within its allowance, and the main chat's kept lines;
//! - [`combat`]: stances, attacks and spells, by the client's own paths;
//! - [`conformance`]: the fixture a host started for the conformance runner serves, over the
//!   plugin connection;
//! - [`hello`]: start hooks the client, a plugin says hello and answers its command, what the host
//!   offers on the client's paths it found, and the host's own lines for its log;
//! - [`intake`]: recorded sessions' messages, as the client hands them over, reach the host's session;
//! - [`items`]: items, vendors and trades, by the client's own paths and its sender;
//! - [`keys`]: the player's keys as the plugins reach them, on the client's own key map;
//! - [`messages`]: the message stream plugins read, both ways;
//! - [`movement`]: movement by the client's own turn, run lock, keys and jump, and the player's
//!   own movement by the client's movement keys;
//! - [`options`]: the client's options, set through its own setter and read back;
//! - [`overlays`]: what plugins draw in and over the world, through the client's own device;
//! - [`peers`]: the player's other retail clients on the same computer, and the plugins' messages
//!   among them;
//! - [`pregame`]: the session: the character list, entering the world and logging off;
//! - [`questions`]: questions put to the character, the answers plugins give, and the server's
//!   audit;
//! - [`quests`]: the character's contracts and the server's quest list;
//! - [`selection`]: the selection the client and its plugins share, and who changed it;
//! - [`socket`]: the loopback socket a test drives the client through;
//! - [`sound`]: a plugin's sounds, played as the client plays its interface sounds;
//! - [`starter`]: the starter's command line and the settings it hands the host;
//! - [`table`]: the hook table's rules and the check of a client image;
//! - [`view`]: the full-screen fallback, and the 3D view put back after a display shrink;
//! - [`windows`]: the plugins' windows drawn with the client's device, and the mouse over them.

mod actions;
mod chat;
mod combat;
mod common;
mod conformance;
mod hello;
mod intake;
mod items;
mod keys;
mod messages;
mod movement;
mod options;
mod overlays;
mod peers;
mod pregame;
mod questions;
mod quests;
mod selection;
mod socket;
mod sound;
mod starter;
mod table;
mod view;
mod windows;
