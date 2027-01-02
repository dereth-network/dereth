//! What a world changes of its land: the terrain, the statics, the buildings, the rooms and dungeons and the scenery that a pack's edits say, read from its files and made into the records of the files they lie over.
//!
//! A pack's `edits/landblocks/XXYY.toml` and `edits/scenery/XXXYYY.toml` say what is done to a
//! landblock and to a tile of the scenery layer. [`rows`] reads them, and [`land`] makes the records:
//! [`land::compile`] of all the packs of a world at once, over whatever files it is handed
//! ([`land::Below`]), in the layout of their era. [`vertices`], [`cells`], [`drops`] (a building or
//! a dungeon copied, by its [`rooms`]) and [`scenery`] are its parts, and [`grid`] the ground they
//! share. [`lacks`] says what the edits name that those files don't have. [`symbol`], [`named`] and
//! [`era`] are how a pack's rows name things, those of its `records/` too.
//!
//! **Depends on** `dereth-pack` (symbols, the lockfile, conflicts and a source's place),
//! `dereth-dat`, `dereth-primitives`, `dereth-assets` (the records' decoders and encoders),
//! `dereth-landscape` (the grid of vertices), `dereth-terrain` (the ground's height),
//! `dereth-world-data` (what each cell sees) and `dereth-scenery` (the layer's records). **Used by**
//! `lyceum-foundry`, which builds a world's land with it, and by `dereth-artwork`, whose worlds of
//! updates bring land to the months they are played in.
//!
//! **Must never** read or write a file: a pack's text and the records below are handed in.

pub mod cells;
pub mod drops;
pub mod era;
pub mod grid;
pub mod lacks;
pub mod land;
pub mod named;
pub mod rooms;
pub mod rows;
pub mod scenery;
pub mod symbol;
pub mod vertices;
