//! The records of the client's files a world brings of its own: pictures, textures, palettes, clothing, models and dungeon pieces, read from a pack's rows, numbered, and made in the layout of an era's files.
//!
//! A pack describes them in its `records/*.toml`, with the pictures and glTF scenes they are made
//! from in its `art/`. [`records`] reads the rows, [`symbol`] is what their names stand for,
//! [`make`] numbers them and makes each a record, over the files as the world has them under it.
//! [`clothing`], [`pictures`], [`dyes`] (the pictures dyes color) and [`model_import`] are the kinds
//! that take more than a line, and [`era`] is how a sentence names an era's files. [`own`] is all of
//! it for a world that is a list of updates: what they bring, its ids, and the records of a month.
//! [`borrow`] is what it takes from another month of the game, and [`land`] what it changes of the
//! land.
//!
//! **Depends on** `dereth-land-edits` (the land, and the symbols and eras both share), `dereth-pack` (symbols, the lockfile, a source's place), `dereth-dat`,
//! `dereth-primitives`, `dereth-assets` (the records' decoders and encoders), `dereth-world-data`
//! (how each month numbers motions), `dereth-render-cpu` (pictures unpacked and packed),
//! `dereth-gltf` (the scenes) and `dereth-builder` (a mesh's trees). **Used by** `lyceum-foundry`, which compiles a
//! world's packs with it, and by `empyrean-import`, `lyceum-dats` and `lyceum-desk`, which lay what a
//! world brings over the files of its months, and by `lyceum-annals`, which numbers it in the changes
//! people send.
//!
//! **Must never** write a file, or read one but those a pack's rows name.

pub use dereth_land_edits::{era, symbol};

mod areas;
pub mod borrow;
pub mod clothing;
pub mod dyes;
pub mod land;
pub mod make;
pub mod model_import;
pub mod own;
pub mod pictures;
mod ramp;
pub mod records;
mod reduce;
