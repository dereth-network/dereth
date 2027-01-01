//! An AC1 world as rows: ACE's world tables written as TOML packs, one file per stable key, and
//! read back into the content crate's world.
//!
//! That world (`empyrean_content::WorldContent`) is what a pack is made from.
//!
//! **Depends on** the content crate (`empyrean-content`) for the world's models and the pack, the
//! shared pack format (`dereth-pack`) for reading rows and folding layers, the data-file container
//! (`dereth-dat`) for the records a layer's data files hold, the asset decoders (`dereth-assets`)
//! and shared shapes (`dereth-primitives`) for the rooms and environments in them, what a look is
//! made from (`dereth-rules`) and the description it gives (`dereth-protocol`), the
//! entity crate (`empyrean-entity`) for ACE's names of property types, attributes, skills, body
//! parts, positions and emotes, `empyrean-common` for times and eras, the server's world
//! (`empyrean-world`) for ACE's loot tables and rolls that `loot-rows` writes out, `toml` to read
//! the files and `serde`/`serde_json` for the source loot tables, which are serde models.
//! **Used by** the importer (`empyrean-import world`), which checks and builds a world of layers
//! from its rows.
//!
//! **Must never** write a dump's own ids into a row: they are numbered by rule when the rows are
//! read, so a row says only what a world holds and the same rows always make the same pack.
//!
//! A world is files under a folder per kind ([`files`]):
//!
//! | Folder | One file per | Rows |
//! |---|---|---|
//! | `weenie/` | class (`00509.toml`) | `[[weenie]]`: its class, name and type; its properties by ACE's names (`[weenie.int]`, `[weenie.did]`, ...); its lists (`[[weenie.create_list]]`, `[[weenie.emote]]` with `[[weenie.emote.action]]`, ...) |
//! | `landblock/` | landblock (`A9B4.toml`) | `[[placement]]`: guid, class, cell, spot, turn, the guids it links |
//! | `encounter/` | column of landblocks (`A9xx.toml`) | `[[encounter]]`: landblock, cell, class |
//! | `quest/`, `event/`, `poi/` | name | `[[quest]]` ... |
//! | `spell/`, `recipe/`, `recipe_vital/` | id | |
//! | `cook_book/` | source and target | `[[cook_book]]`: recipe, source, target |
//! | `treasure_death/`, `grouped_treasure/`, `treasure_wielded/` | treasure type | a wielded type's entries in their order (`[[treasure_wielded.entry]]`) |
//! | `treasure_*.toml`, `loot_policy.toml`, `version.toml` | the table | |
//! | `rules.toml` | the world's own rules (`empyrean_common::world_rules`), skills and heritages by name | |
//! | `loot_mutation/` | the script's name (`casters.caster.txt.toml`) | a world's own mutation script (`empyrean_content::loot_pools`): `[[loot_mutation]]` its name as loot asks for it and its text |
//! | `loot_spells/`, `loot_cantrips/` | code (`6.toml`), kind of item (`melee.toml`) | a world's own spell selections and cantrips (`empyrean_content::loot_pools`): `[[loot_spells]]` its code and families (`[[loot_spells.entry]]` levels, eight spells, weight); `[[loot_cantrips]]` its kind and families (four cantrips each) |
//! | `loot_heritage/` | kind of item (`weapon.toml`) | how often a world's magic loot is for one heritage (`empyrean_content::loot_pools`): `[[loot_heritage]]` its kind and chance, and the heritages it draws from (`[[loot_heritage.draw]]` heritage, weight) |
//! | `loot_pool/`, `loot_mix/` | tier and kind (`3-weapon.toml`), number and group (`2601-magicitem.toml`) | a world's own loot pools and kind mixes (`empyrean_content::loot_pools`): `[[loot_pool]]` its kind, tier and classes (`[[loot_pool.entry]]` class, weight, heritage, weapon or armor type); `[[loot_mix]]` its group, number and kinds (`[[loot_mix.entry]]` kind, weight) |
//!
//! A field at its default is left out, and so is `last_modified` when it's the world's stamp
//! ([`files::META`]). Ids a dump numbers freely aren't written: [`canon::number`] puts a world in
//! its one order and numbers them by rule, so the same rows always make the same pack.
//!
//! Rows are read as the shared pack format reads them ([`layers`]): each sets one item, and a
//! world of patch layers folds field by field over its base, at any layer ([`layers::Folding`]),
//! each layer checked for what its fold finds, the references to nothing it makes ([`refs`]),
//! the spawners it places away from their spots ([`spots`]), its loot ([`loot`]: the swap from
//! the source's to ACE's is all three of its parts at once) and, where its data files are given,
//! the records it names that they lack and the rooms it names that change under it ([`closure`]).

pub mod canon;
pub mod checkpoint;
pub mod closure;
pub mod compare;
mod emote_words;
pub mod files;
pub mod kinds;
pub mod layers;
pub mod library;
pub mod looks;
pub mod loot;
mod loot_words;
pub mod meaning;
pub mod month;
pub mod names;
pub mod parity;
pub mod refs;
pub mod row;
pub mod schema;
mod server_marks;
pub mod spots;
pub mod value;
pub mod world;

pub use canon::{from_pack, number};
pub use files::{read, read_dir, write, write_dir};

/// The rows `files` hold, read and numbered: the world a pack is made from.
pub fn world(
    files: &std::collections::BTreeMap<String, String>,
) -> value::R<empyrean_content::WorldContent> {
    let mut c = read(files)?;
    number(&mut c);
    Ok(c)
}

#[cfg(test)]
mod tests;
