//! The Foundry, Lyceum's library: compiles content packs into a world's overlay, bakes an overlay
//! into a copy of a player's data files, and packs pictures into Dereth's client layer.
//!
//! **Depends on** `dereth-pack` (the pack format it shares with the other world builders),
//! `lyceum-annals` (a world repository's rows, and the writer of them),
//! `dereth-ac2-convert` (AC2's dungeon kits, made from a player's Asheron's Call 2 install),
//! `dereth-dat` (the containers, the overlay and its writer), `dereth-builder` (the trees a new
//! model or room needs), `dereth-assets` (every
//! record's decoder and the world builder's encoders), `dereth-terrain` (the ground under a static
//! placed on it), `dereth-scenery` (the world's scenery layer, its records
//! and its growth, which the scenery brush paints), `dereth-landscape` (the world's grid of vertices the brushes, the map and the
//! terrain edits work in), `dereth-land-edits` (the edits of landblocks, read and made), `dereth-artwork` (the records a pack brings, read, numbered and made), `dereth-gltf` (the scene a model of one's own is read from), `dereth-primitives` (ids and frames), `dereth-physics` (the collision a model's
//! fit is checked against), `dereth-world-data` (a setup's bounds), `dereth-rules` (what a weenie's
//! look is made from), `dereth-animation` (a setup's parts dressed in it), `dereth-scene` (the map picture
//! drawn again from the world's land on publish), `png`, `toml_edit` (a source
//! edited in place), and `serde_json` (the server's names for the content forms). **Used by**
//! Lyceum: its command line, `lyceum` (`lyceum-cli`), and its editor (`lyceum-editor`), whose
//! editing logic it is, and what shows a world's months (`lyceum-desk`), which
//! changes looks with it.
//!
//! **Must never** write a player's data files: a build writes an overlay folder and SQL files,
//! a bake writes copies, and the originals are only read.
//!
//! A **pack** is a folder of text and pictures ([`source`]): new records described in text, edits
//! to the world's own records as operations (place, move or remove a static; set a terrain
//! vertex), changes to the game's own tables field by field ([`tables`]), and server content as
//! ACE's SQL. Everything new is named by a symbol, never numbered.
//! A **world** ([`world`]) lists its packs in order; [`compile`] reads the data files on this
//! machine, numbers the symbols for that world alone and pins them in its lockfile ([`lock`]),
//! applies the operations, encodes the records, checks the result ([`validate`]) and writes the
//! world's one overlay and its SQL with the ids filled in, the same bytes every time. Where two
//! packs set one thing differently, the world's overrides say which wins ([`conflict`]); a build
//! refuses any conflict they do not settle, and lists them all. [`bake`]
//! writes an overlay into a copy of a player's files for a client that reads only its own files;
//! [`import`] takes any modified set of files apart into an overlay. [`export`] writes a world out
//! whole for a server that runs it elsewhere: Empyrean, ACE or GDLE. [`facts`] counts what a world
//! changes from its sources alone. [`layer`] is the client layer, the container of Dereth's own
//! pictures.
//!
//! The editing half has no interface of its own: [`edit`] holds a world open, turns each change
//! into an edit of a pack's sources, undoes and redoes them, compiles only the landblocks a change
//! reaches (the same bytes a full build makes) and saves; [`scratch`] keeps the overlay an editor
//! draws in step with it, writing only what each edit reached; [`land`] is the world's land grid,
//! and the land of a world set finer than its files; [`brush`] is what a terrain brush sets, [`pick`] what a ray from the camera meets, [`models`] what a model is called, and
//! [`script`] edits written as text, which `lyceum edit` runs. [`content`] is a pack's
//! server content as the editor's forms edit it: ACE SQL held as its statements, and weenies made
//! from the world database's; [`quests`] every quest of the world, where each is named, and a
//! quest copied, renamed or taken away; [`loot`] every loot table of the world, where each is used,
//! and a table changed in the world, made or taken away, with [`wielded`] a wielded treasure's sets
//! read and written as the server draws them. [`footprint`], [`sql_ids`] and [`floor`] are three of
//! the checks: a static placed inside a building, SQL that names records the files do not hold, and
//! a spawn in a room that stands over no floor or under it; [`floor`] also sets a new spawn in a
//! room on its floor.
//! [`buildings`] is every building the world places, gathered from all its copies, and [`drops`] a
//! copy of one dropped somewhere else, its rooms, doors and level ground with it. [`sample`] is the
//! sample world Lyceum carries, and a new world made from it or empty.
//!
//! The pack format's grammar (worlds, pack headers, symbols, the lockfile, format versions and
//! the conflict engine) is shared with the other world builders (`dereth-pack`); [`dialect`] is
//! Lyceum's vocabulary for it, and [`world`], [`lock`], [`symbol`], [`format`](mod@format), [`conflict`] and
//! [`error`] are that format in Lyceum's words.

pub mod ac2_kit;
pub mod bake;
pub mod begin;
pub mod brush;
pub mod follow;
/// The records a pack brings, read, numbered and made: what the world's hosts make them with too.
pub use dereth_artwork::{clothing, model_import, own, pictures, symbol};
pub use dereth_builder::bsp;
pub mod buildings;
pub use dereth_land_edits::cells;
pub mod clothing_edit;
pub mod compile;
pub mod conflict;
pub mod content;
pub mod content_check;
pub mod contract_views;
pub mod dats;
pub mod dialect;
pub mod dresser;
pub mod drops;
pub mod dungeons;
pub mod edit;
pub mod error;
pub mod export;
pub mod facts;
pub mod fit;
pub mod floor;
pub mod footprint;
pub mod format;
pub mod grid;
pub mod heightmap;
pub mod import;
pub mod kit;
pub mod land;
pub mod layer;
pub mod layer_from;
pub use lyceum_annals::rows as layer_rows;
pub mod lock;
pub mod lock_merge;
pub mod looks;
pub mod loot;
pub mod map;
pub mod mirror;
pub mod models;
mod month_records;
pub mod months;
pub mod moves;
pub mod names;
pub mod pick;
pub mod picture_import;
pub mod pieces;
pub mod placement_sql;
pub mod publish;
pub mod pull;
pub mod quests;
pub mod repo;
pub mod repo_world;
pub mod revise;
pub mod room;
pub mod row_sql;
pub mod rules;
pub mod sample;
pub mod scene_import;
pub mod scratch;
pub mod script;
pub mod shared;
pub mod source;
pub mod sql;
pub mod sql_ids;
pub mod stamp;
pub mod standing;
/// The stab lists, made by sight: the rule the land converter shares.
pub use dereth_world_data::stab;
pub mod start_points;
pub mod starter_areas;
pub mod table_edit;
pub mod table_views;
pub mod tables;
pub mod update;
pub mod validate;
pub mod walk;
pub mod wielded;
pub mod world;

pub use error::{Error, Loc};
