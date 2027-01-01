//! Behaviour: none (tooling: the world editor's workspace on a graphics card)
//! What a person does on the map of a real place is seen in the next picture, read back; the icons
//! a month's files have are the ones that are drawn; and a thing is seen as its rows say it looks.
//!
//! Fixture: a graphics card, never one that is imitated by the processor, and the retail files
//! (`DERETH_TEST_DAT_DIR`). These tests run with `--features retail-dats`, one GPU run at a time.

#[path = "../cpu/land/dressed.rs"]
mod dressed;
#[path = "../cpu/land/files.rs"]
mod files;
mod icons;
mod looks;
mod map;
mod own_looks;
#[path = "../cpu/land/own_models.rs"]
mod own_models;
#[path = "../cpu/land/own_textures.rs"]
mod own_textures;
#[path = "../cpu/common/small.rs"]
mod small;
#[path = "../../../stage/tests/toy.rs"]
mod toy;
