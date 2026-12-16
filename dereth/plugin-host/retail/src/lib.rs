//! Dereth's plugins inside the retail client, on hooks of its own: the plugin host as a 32-bit
//! Windows library.
//!
//! The retail client is acclient 00.00.11.6096.
//!
//! **Depends on** the start's settings and the client fixes' table (`dereth-retail-start`), the
//! client SDK (`dereth-client-sdk`) with its Luau engine and the interpreter
//! compiled plugins run in, the plugin host itself for what its plugins see (`dereth-plugin-host`),
//! the plugins' HTTPS and their bus between the player's clients (`dereth-plugin-net`), the travel's stores of a world's portals and places
//! (`dereth-navigation`), and the plugins' windows drawn as the desktop draws them
//! (`dereth-plugin-ui`, `dereth-ui-kit`, `dereth-ui-overlay`) from the game's pictures
//! (`dereth-render-cpu`), the game's action map for the player's keys (`dereth-input`), the
//! plugins' windows of their own drawing lowered as the desktop lowers them
//! (`dereth-plugin-immediate`), and the system's clipboard for what those copy and paste
//! (`dereth-clipboard`, on Windows). **Used by** no crate: the launcher starts the client with
//! the library loaded into it, through the start's library.
//!
//! **How it gets in.** The start starts the client suspended, loads the library into it and
//! calls its `start` before the client runs a single instruction of its own, then lets the client
//! go. `start` checks that this is the client the hook table is for ([`image::check`]), then
//! writes its hooks ([`detour`]); if anything core does not match, it writes nothing and the
//! client runs untouched.
//!
//! **Must never** name a place in the client anywhere but its hook table
//! (`hooks/acclient-00.00.11.6096.toml`, read by [`table`]), whose entries are named for what
//! they do. It opens no window, and no socket but the test socket on loopback, which it offers only
//! when started for a test.
//!
//! | part | what |
//! |---|---|
//! | [`table`] | the hook table |
//! | [`image`] | the check that this is the client |
//! | [`detour`] | the detour writer, over bytes |
//! | [`game`] | the session, kept from the client's messages |
//! | [`hooks`] | what the host does at each hook, over a [`hooks::Client`] |
//! | [`actions`] | the plugins' actions, sent through the client's own sender |
//! | [`host`] | the plugin host, a frame at a time, and the commands it claims |
//! | [`test_socket`] | the loopback socket a test drives the client through |
//! | [`conformance`] | the plugin API's conformance fixture, for a host started for it |
//! | [`fixture`] | the fixture's connection: the conformance runner reaches it as a plugin connects |
//! | [`world_view`] | the client's camera: where a place in the world falls on the screen, and how deep |
//! | [`world_marks`] | the plugins' marks and shapes in the world, as triangles and labels on the screen |
//! | [`immediate`] | the plugins' windows of their own drawing, lowered and drawn with the client's device |
//! | [`map_marks`] | the plugins' points and lines on the client's map, placed as the map places its own |
//! | [`radar_marks`] | the plugins' blips on the client's radar, placed as the radar places its own |
//! | [`world_bands`] | a journey's way and end, the plugins' paths and batches, through the world on the screen |
//! | [`lines`] | the plugin host's own lines, for the host's log |
//! | [`settings`] | the starter's command line and what the host is handed (`dereth-retail-start`'s) |
//! | [`travel`] | the plugins' travel: a world's places and portals, learned, hinted and published; routes and journeys |
//! | [`game_data`] | the game's data for the plugins (landblocks and cells), read off the client's thread and kept within a bound |
//! | [`ui`] | the plugins' windows over the client, and the mouse and keys over them |
//! | [`keys`] | the player's keys as the plugins reach them (`bindings`), on the client's own key map |
//! | [`draw`] | the windows drawn with the client's graphics device, its state kept |
//! | [`skin`] | the game's own window art, read from the install's data files |
//! | [`sound`] | the plugins' sounds, played as the client plays its interface sounds, on its own device and voices |
//! | [`capture`] | a test's picture of the client's frame, as PNG |
//! | [`fixes`] | the client fixes: faults of the client's own mended by changing its code at start, each a switch |
//!
//! The hooks themselves, the client calls and the memory writes are the 32-bit Windows half,
//! compiled only there; everything above builds and is tested on every target.
//!
//! **What it does not do yet.** Its plugins' actions are carried out for objects, items, vendors,
//! trades, combat, spells, movement, the fellowship, raising skills, attributes and vitals, the
//! character's on/off options, and answering the questions that follow a plugin's own act; the
//! rest (friends and recipes) fail at once as `unavailable`. The server's audit of the plugins is answered with the
//! host's own answer.
//!
//! **The game's data** ([`game_data`]) is read off the client's thread, so `data.landblock` and
//! `data.cell` answer pending (`nil, "pending"`) for a landblock or cell not yet read, and the
//! real answer once it is in; plain nil only where the files hold no such thing. Once a plugin
//! has asked, the land round the character is read ahead, so pending is rare where the player is.
//!
//! **The plugins' places** ([`travel`]) are Dereth's own client's travel's: the world's places
//! learned as the character sees them and kept in the settings folder, the era's place package
//! (`--nav-hints <dir>`, else the newest end-of-retail package the launcher built) and what the
//! world's status publishes (`--world-status <url>`). Walking routes and journeys are the same
//! travel's too, planned over the land read from the data files round what the server put in the
//! world, and a journey's steps carried out as the plugins' own movements and actions. The land,
//! the spell table, the Training Academy's landblocks and the bodies' shapes are read off the
//! client's thread the first time a plan is asked for; the plugins' requests wait until they are
//! in. The planner itself is made on its own thread from the same files, and no frame of the
//! client's waits for it. The land keeps its landblocks within a bound
//! ([`game_data::LAND_BYTES`]), and the planner the dungeons it has planned in and the cells it
//! reads ([`game_data::PLANNER_DUNGEON_BYTES`], [`game_data::LAND_CELL_BYTES`]), each let go
//! longest unused first and made again, the same, when next needed.

pub mod actions;
pub mod capture;
pub mod conformance;
pub mod crashdump;
pub mod detour;
pub mod draw;
pub mod fixes;
pub mod fixture;
pub mod fullscreen;
pub mod game;
pub mod game_data;
pub mod hooks;
pub mod host;
pub mod image;
pub mod immediate;
pub mod keys;
pub mod lines;
pub mod map_marks;
pub mod peers;
pub mod posted;
pub mod radar_marks;
pub mod skin;
pub mod sound;
pub mod table;
pub mod test_socket;
pub mod travel;
pub mod ui;
pub mod viewfit;
pub mod world_bands;
pub mod world_marks;
pub mod world_view;

/// The starter's command line and what the host is handed, the start's own.
pub use dereth_retail_start::settings;

#[cfg(all(windows, target_arch = "x86"))]
mod windows;

/// The commit this library is built from: `unknown` where its build could not tell. The library
/// exports it as `build`, which the launcher reads from the file
/// ([`dereth_retail_start::pe::build_of`]).
pub const BUILD: &str = env!("DERETH_BUILD_COMMIT");

/// The host log's first line: the library's build, and how many entries its hook table has.
#[must_use]
pub fn build_line() -> String {
    match table::Table::built_in() {
        Ok(t) => format!(
            "Dereth's plugin host, build {BUILD}: {} hook table entries.",
            t.entries.len()
        ),
        Err(e) => format!("Dereth's plugin host, build {BUILD}: {e}."),
    }
}

pub use host::{Claims, Frame, Host, Line, HOST_NAME};
