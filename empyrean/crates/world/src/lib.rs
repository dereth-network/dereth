//! The port of `Source/ACE.Server`'s gameplay: world objects, managers, factories, game messages,
//! events and actions.
//!
//! **Depends on** every server crate below it (`empyrean-common`, `empyrean-entity`,
//! `empyrean-tables`, `empyrean-content`, `empyrean-store`, `empyrean-dat`, `empyrean-net`) and the
//! shared engines and rules (`dereth-primitives`, `dereth-protocol`, `dereth-assets`,
//! `dereth-physics`, `dereth-animation`, `dereth-world-data`, `dereth-rules`), the client's scenery
//! placement and land mesh for a world on a finer land grid (`dereth-terrain`, `dereth-landscape`)
//! and for a world with a scenery layer (`dereth-scenery`),
//! the Dereth Network's protocol (`dereth-network-protocol`, for [`federation`]) and the world
//! builders' land records (`dereth-pack`, for a land's places in its overlay), and the data files'
//! overlays (`dereth-dat`, for the world's own layer laid over its overlay); its tests
//! cross-check the port against the client's rules (`dereth-client-model`). **Used by** the
//! commands (`empyrean-command`), the server (`empyrean-server`) and the test kit
//! (`empyrean-testkit`).
//!
//! **Must never** open a socket (sessions and their datagrams are `empyrean-net`'s) or depend on a
//! client-only (`dereth/`) crate outside its tests (`cargo xtask separation`). Unported ACE code
//! is marked with `not_ported!`, never silently skipped.
//!
//! [`World`] owns all mutable world state, where ACE's static managers live; [`ObjectStore`] is the
//! single owner of every live object; [`dispatch`] is the generated virtual-method dispatch over
//! ACE's `WorldObject` class tree; [`sessions`] is the game half of ACE's `Session`; and
//! [`federation`] is the Dereth Network's world half (not ACE); [`loot_pools`] draws a world's
//! own loot pools and kind mixes in place of ACE's tables (not ACE). The ported folders keep ACE's
//! layout: [`entity`], [`factories`], [`managers`], [`network`], [`physics`] and
//! [`world_objects`].

pub mod ace_loot_rows;
pub mod dispatch;
pub mod federation;
pub mod loot_pools;
pub mod object_store;
pub mod sessions;
pub mod source_loot;
pub mod world;

pub use object_store::ObjectStore;
pub use world::World;

// @scaffold-mods begin
pub mod entity;
pub mod factories;
pub mod managers;
pub mod network;
pub mod physics;
pub mod world_objects;
// @scaffold-mods end
