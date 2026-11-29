//! A world's scenery layer and the generator that grows it: a lattice of scenery kinds independent of the terrain grid, its scenes and their placement rules, the trees, rocks and plants they place, and the layer's record format; and the scenery a terrain grid's vertices grow where a world has no layer.
//!
//! A world's terrain and its scenery are separate grids. The terrain says how high the ground is
//! and what it looks like; the scenery layer says what grows on it: each point of its lattice, at
//! a spacing and origin of the layer's own, names a scenery kind, and the kind's scenes place the
//! trees, rocks, bushes and frills about the point by the placement rules of [`model`]. Every
//! choice is a hash of the point's global lattice coordinates, so every client, server and world
//! builder grows the same objects in the same places. A world with no layer grows its scenery from
//! its terrain grid instead ([`grid`]): each vertex of a landblock's grid picks a scene its terrain
//! offers, over the same [`Ground`].
//!
//! **Depends on** `dereth-primitives` (the vectors, rotations and arithmetic policy) alone. **Used
//! by** the worlds whose land it grows: Auberean's (`auberean-world`) by its layer, and Dereth's
//! landscape (`dereth-terrain`), which grows its grid scenery on its landblock meshes.
//!
//! **Must never** read a data file, name a game's own records or touch a device: what it grows is
//! handed in as a [`Source`] and a [`Ground`] (a [`grid::GridScenes`] and a [`grid::GridGround`]
//! for grid scenery), and what leaves is placements and records.
//!
//! - [`grid`]: scenery grown at a terrain grid's vertices, its hashes and its placement filters.
//! - [`model`]: kinds, scenes, members and scatter groups.
//! - [`grow`]: growing one tile of the lattice over a [`Ground`] (the world's own triangles, roads
//!   and heights) from a [`Source`] of kinds and scenes, keeping clear of the world's placed
//!   objects ([`KeptClear`]).
//! - [`layer`]: the layer's records (`docs/formats/50-scenery-layer.md`): the head and one record
//!   per tile, and [`Layer`], a layer read from its head.
//! - [`hash`] and [`math`]: the position hashes and the arithmetic, step for step.

pub mod grid;
pub mod grow;
pub mod hash;
pub mod layer;
pub mod math;
pub mod model;

pub use grow::{
    grow_tile, pick_scene, ClearCylinder, Facet, Ground, KeptClear, SceneryObject, Source,
    TileInput,
};
pub use layer::{Head, Layer, LayerError, Tile};
pub use model::{Group, Member, Scene, SceneLevel, SceneryKind, WeightedScene};

#[cfg(test)]
mod tests;
