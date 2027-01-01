//! Behaviour: none (tooling: the world editor's view on a graphics card)
//! What the view draws and what the pointer finds there, on the hardware GPU and read back: over a
//! small world in memory, where every place is known, and over the retail files, where the game's
//! own faces say what a ray meets.
//!
//! Fixture: a hardware adapter (a software rasterizer is refused), the retail files
//! (`DERETH_TEST_DAT_DIR`) and those of February 2005 (`DERETH_TEST_PRETOD_DAT_DIR`). These tests
//! run with `--features retail-dats`, one GPU run at a time.

mod bench;
#[path = "../game.rs"]
mod game;
#[path = "../toy.rs"]
mod toy;

mod finer;
mod holes;
mod pictures;
mod pointer;
mod shows;
mod world;
