//! Helpers shared by the modules of this binary.
//!
//! [`paths`] is the `cpu` binary's file, declared here with `#[path]` rather than copied: the
//! binaries need the same helpers, and there is one definition of each.

#[path = "../../cpu/common/paths.rs"]
pub mod paths;

pub use paths::*;

/// The `cpu` binary's corpus-size helpers, declared here the same way.
#[path = "../../cpu/common/corpus_size.rs"]
pub mod corpus_size;

pub use corpus_size::*;

/// Where a recording's client entered the world and as whom, so a replay re-enters on every cycle
/// the recording did. The reader is the workspace's shared one.
pub use dereth_client_net::recording::recorded_enter_world_requests;

/// The binary's single device lock. It is this binary's own file and not a `#[path]`
/// into `cpu`'s: the `cpu` and `dat` binaries create no device and have nothing to serialise.
pub mod gpu;

pub use gpu::gpu_lock;

/// The test device and the retail dats, opened the one way the tier's stations open them.
pub mod device;

pub use device::{dat_store, dats, remaster_backend, test_gpu};

/// One invisible native window for the tests that need a real swap chain.
pub mod window;

pub use window::invisible_window;
#[cfg(windows)]
pub use window::resize_invisible_window;

/// Real application construction and input helpers.
pub mod app;

#[path = "../../common/chat.rs"]
#[allow(dead_code)] // shared with the dat binary, which uses the rest
pub mod chat;

/// A client logged in to the world by a peer with no socket.
#[path = "../../common/logged_in.rs"]
pub mod logged_in;

/// A played-in character's game screen in the fixed panels.
#[path = "../../common/fixed_scene.rs"]
pub mod fixed_scene;

/// A loopback port no server answers on, for the stations that connect.
#[path = "../../common/unanswered.rs"]
pub mod unanswered;

pub use unanswered::unanswered_port;

/// The end-of-retail data folder for a test of a look that needs the older data files, which it
/// takes to hold none: the test fails here, saying so, when the folder holds the older set as well,
/// since the older looks are then not refused.
pub fn end_of_retail_alone() -> std::path::PathBuf {
    let dir = dereth_dat::testing::dat_dir();
    assert!(
        !dereth_dat::locate::holds_classic_dats(&dir),
        "{} holds the older data files (portal.dat and cell.dat) beside the end-of-retail ones, so \
         the older looks are not refused there: this test needs the end-of-retail files alone",
        dir.display()
    );
    dir
}
