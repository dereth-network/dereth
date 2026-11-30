//! The Empyrean server: ACE's `Program` start-up around the world loop, configured by one
//! `empyrean.toml`.
//!
//! **Depends on** the server crates it starts: `empyrean-common`, `empyrean-entity`,
//! `empyrean-content`, `empyrean-store`, `empyrean-dat`, `empyrean-net`, `empyrean-world` and
//! `empyrean-command`, the shared `dereth-dat` for its search of the dat folder, and the game
//! servers' `dereth-server-websocket` for the WebSocket endpoint, and the Dereth Network's protocol
//! (`dereth-network-protocol`) and a world's end of its link (`dereth-network-link`) for its link
//! to the hub; the updater is the shared `dereth-server-updater`; the portal table and places are
//! built by the shared `dereth-world-places`; a world's creation table is written with the shared
//! `dereth-assets` over `dereth-primitives`' types; a land's places are read from its portal
//! overlay with the shared `dereth-pack`. **Used by** nothing: it is the `empyrean-server`
//! binary, and this library half holds what the binary uses that its integration tests also reach.
//!
//! **Must never** be configured by anything but its configuration file and command line: no
//! environment variable configures the server, and ACE's `Config.js` is read only by
//! `--write-config --from`, which converts it once. The guide is `empyrean/SETUP.md`.
//!
//! [`config_file`] finds and loads `empyrean.toml`, [`dat_directory`] and [`world_pack`] locate the
//! data files and the content pack, [`database_manager`] opens the stores, [`guid_manager_boot`]
//! seeds the object-id allocator, [`status_endpoint`] serves the status query (and, when asked, the
//! [`portal_table`]), [`websocket`] is the WebSocket endpoint, beside the UDP listeners, and
//! [`federation_link`] is the Dereth Network's link to its hub. [`admin_channel`] is the console for
//! a program on the same computer. [`update`] finds, checks and installs new releases
//! (`server.update`, `empyrean-server update`). The ported `Program.*` modules stay in
//! the binary.

pub mod admin_channel;
pub mod config_file;
pub mod dat_directory;
pub mod dat_identity;
pub mod database_manager;
pub mod federation_link;
pub mod guid_manager_boot;
pub mod portal_table;
pub mod status_endpoint;
pub mod update;
pub mod websocket;
pub mod world_pack;
pub mod world_starts;
