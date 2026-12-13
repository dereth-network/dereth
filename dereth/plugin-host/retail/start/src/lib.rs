//! The retail client started with Dereth's plugin host loaded into it: the settings handed to the
//! host, the client fixes' switches, the check that the client is the one the host is for, and the
//! start itself.
//!
//! **Depends on** no workspace crate: the launcher links it without the plugin host's. **Used by**
//! the plugin host (`dereth-plugin-host-retail`), for the settings it is handed and the client
//! fixes' table, and the launcher, which starts the retail client through it.
//!
//! **Must never** name a place in the client: every address it uses is read from the client or
//! from the host library's file.
//!
//! | part | what |
//! |---|---|
//! | [`settings`] | the starter's command line, and the settings the host is handed |
//! | [`fixes`] | the client fixes, their defaults, and the player's file of them |
//! | [`client`] | the check that the client is acclient 00.00.11.6096, by its SHA-256 |
//! | [`pe`] | Windows programs' export tables, from a file or from memory |
//! | `windows` | the start, on Windows: from a 64-bit program or a 32-bit one |
//!
//! The starter program (`dereth-retail-start`, built with the `test-cli` feature) is the live
//! harness's, over the same start; no package carries it.

pub mod client;
pub mod fixes;
pub mod pe;
pub mod settings;

#[cfg(windows)]
#[allow(unsafe_code)]
mod windows;

#[cfg(windows)]
pub use windows::{start, Started};

/// The host library's file name, as it is built and carried beside the launcher.
pub const HOST_LIBRARY: &str = "dereth_plugin_host_retail.dll";
