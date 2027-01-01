//! How a weenie looks and moves, for whatever shows one: what it is drawn as, what it can wear and
//! do, and pictures of it drawn off screen by the client's own renderer.
//!
//! **Depends on** the tables a look is read from, and what the server's tools make of it
//! (`lyceum-foundry`), what it is made from (`dereth-rules`), its description on the parts of a body that moves (`dereth-animation`), the
//! data files (`dereth-dat`), their records (`dereth-assets`, `dereth-world-data`), the client's
//! previews (`dereth-scene`), a character as it is made (`dereth-chargen`), their light (`dereth-world-render`), their camera
//! (`dereth-client-runtime`), the device under them (`dereth-render`) and ids and textures
//! (`dereth-primitives`). **Used by** Lyceum's editor and the workspace a world's months are
//! changed in.
//!
//! **Must never** know how its host keeps a weenie's properties, open a window, or have a host that
//! asks the thread for a picture wait for it.
//!
//! | | |
//! |---|---|
//! | [`dress`] | what there is to choose a look from: the clothing that fits a setup, the colors of a scheme; and what is drawn of one |
//! | [`start`] | what a look of one's own is made from: a scheme's colors, a model's textures, a body's parts by name |
//! | [`motions`] | the stances and the motions a body has |
//! | [`drawer`] | pictures of it, drawn off screen as the client draws a preview |
//! | [`artist`] | the same on a thread of its own, for a window that never waits: one body to be turned and moved, and small pictures to choose from |
//!
//! A look itself is worked out by [`dereth_rules::appearance`], as a server does, from a weenie's
//! properties however its host keeps them.

pub mod artist;
#[cfg(any(feature = "vulkan", feature = "wgpu", feature = "d3d12"))]
pub mod drawer;
pub mod dress;
pub mod motions;
pub mod start;

pub use artist::{Artist, Picture, Seen, Small, View};
pub use dereth_animation::parts::{ObjDesc, PaletteRange};
pub use dereth_animation::MotionCommand;
pub use dress::{look_key, scheme_colors, Body, ClothingIndex, Wardrobe};
pub use lyceum_foundry::looks::DatFiles;
pub use motions::{Ask, Choices, Stands};
