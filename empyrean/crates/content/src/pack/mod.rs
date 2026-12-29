//! The `world.pack` container (our own format, carried from the v1 server) and its table ids.
//!
//! Which records live in which table, and under which key, is [`TableId`]'s documentation; the
//! record layouts are the World-DB models in [`crate::models::world`], encoded by
//! [`crate::records`].

pub mod cursor;
pub mod format;
pub mod index;
pub mod reader;
pub mod writer;

pub use cursor::{decode, encode, Codec, Cursor, PackWrite};
pub use format::{IndexEntry, PackHeader, TableDirEntry};
pub use reader::{hex, Pack};
pub use writer::{write_atomically, BuildStats, PackWriter};

/// A pack table.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TableId(pub u16);

impl std::fmt::Debug for TableId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}({:#x})", self.name(), self.0)
    }
}

macro_rules! tables {
    ($($(#[$doc:meta])* $name:ident = $id:literal, $text:literal;)*) => {
        impl TableId {
            $( $(#[$doc])* pub const $name: TableId = TableId($id); )*

            /// Every table this build writes, ascending.
            pub const ALL: &'static [TableId] = &[$(TableId::$name),*];

            /// The table's name (16 bytes at most, stored in the directory).
            #[must_use]
            pub fn name(self) -> &'static str {
                match self.0 {
                    $( $id => $text, )*
                    _ => "unknown",
                }
            }
        }
    };
}

tables! {
    /// `weenie` with all 23 `weenie_properties_*` child tables embedded (emote actions inside their
    /// emotes); key: class id. Children are in primary-key (dump) order.
    WEENIE = 1, "weenie";
    /// Derived: one small [`crate::records::WeenieIndex`] per weenie (class name, type, `Name`,
    /// scroll spell) for the queries that scan every weenie; key: class id.
    WEENIE_INDEX = 2, "weenie_index";
    /// `landblock_instance` with `landblock_instance_link` embedded, grouped by landblock; key:
    /// landblock (`obj_Cell_Id >> 16`). A `Vec` in guid order.
    LANDBLOCK_INSTANCE = 3, "landblock_inst";
    /// `encounter` grouped by landblock; key: landblock as `u32`. A `Vec` in id order.
    ENCOUNTER = 4, "encounter";
    /// `cook_book` grouped by `(source_W_C_I_D << 32) | target_W_C_I_D`. A `Vec` in id order.
    COOK_BOOK = 5, "cook_book";
    /// `recipe` with its mods (and their six stat tables) and six requirement tables; key: id.
    RECIPE = 6, "recipe";
    /// `event`; key: id.
    EVENT = 7, "event";
    /// `house_portal`; key: id.
    HOUSE_PORTAL = 8, "house_portal";
    /// `points_of_interest`; key: id.
    POINTS_OF_INTEREST = 9, "poi";
    /// `quest`; key: id.
    QUEST = 10, "quest";
    /// `spell`; key: id.
    SPELL = 11, "spell";
    /// `treasure_death`; key: id.
    TREASURE_DEATH = 12, "treasure_death";
    /// `treasure_gem_count`; key: id.
    TREASURE_GEM_COUNT = 13, "treasure_gem";
    /// `treasure_material_base`; key: id.
    TREASURE_MATERIAL_BASE = 14, "tmat_base";
    /// `treasure_material_color`; key: id.
    TREASURE_MATERIAL_COLOR = 15, "tmat_color";
    /// `treasure_material_groups`; key: id.
    TREASURE_MATERIAL_GROUPS = 16, "tmat_groups";
    /// `treasure_wielded`; key: id.
    TREASURE_WIELDED = 17, "treasure_wielded";
    /// `version`; key: id.
    VERSION = 18, "version";
    /// Optional current-vital preconditions; key: recipe id. Requires the recipe-vitals flag.
    RECIPE_VITAL = 19, "recipe_vital";
    /// Six-group source treasure, keyed by treasure type.
    GROUPED_TREASURE = 20, "grouped_treasure";
    /// Versioned source loot inputs, singleton key 1.
    LOOT_POLICY = 21, "loot_policy";
    /// The world's own rules (`empyrean_common::world_rules`), singleton key 1; declared only by
    /// a world that has them.
    RULES = 22, "rules";
    /// The keys the world's newest checkpoint gives its dump's placements
    /// (`empyrean_common::world_keys`), singleton key 1; declared only by a world whose checkpoint
    /// re-keys some.
    WORLD_KEYS = 23, "world_keys";
    /// When the world's calendar starts (`empyrean_common::calendar::WorldCalendar`), singleton
    /// key 1; declared only by a world whose era's calendar starts at its launch and that says
    /// when.
    CALENDAR = 24, "calendar";
    /// A world's own loot pools ([`crate::loot_pools::LootPool`]), keyed by kind and tier
    /// ([`crate::loot_pools::LootPool::key`]); declared only by a world that has them.
    LOOT_POOL = 25, "loot_pool";
    /// A world's own kind mixes ([`crate::loot_pools::LootMix`]), keyed by group and number
    /// ([`crate::loot_pools::LootMix::key`]); declared only by a world that has them.
    LOOT_MIX = 26, "loot_mix";
    /// A world's own spell selections ([`crate::loot_pools::LootSpells`]), keyed by code;
    /// declared only by a world that has them.
    LOOT_SPELLS = 27, "loot_spells";
    /// A world's own cantrips ([`crate::loot_pools::LootCantrips`]), keyed by kind of item;
    /// declared only by a world that has them.
    LOOT_CANTRIPS = 28, "loot_cantrips";
    /// A world's own mutation scripts ([`crate::loot_pools::LootMutation`]), keyed by name;
    /// declared only by a world that has them.
    LOOT_MUTATION = 29, "loot_mutation";
    /// A world's own table rows ([`crate::world_tables::TableRows`]), one record for each
    /// records file that writes any, keyed from 1 in the order its layers and their packs write
    /// them; declared only by a world that has them.
    TABLE_ROWS = 30, "table_rows";
    /// What becomes of characters' things a world's layers remove or rename
    /// ([`crate::world_migrations::LayerMigrations`]), one record for each layer up to the
    /// pack's own, with its lines or none, keyed from 1 in lineage order; declared only by a world
    /// of layers.
    MIGRATIONS = 31, "migrations";
    /// How often a world's magic loot is for one heritage ([`crate::loot_pools::LootHeritage`]),
    /// keyed by kind of item; declared only by a world that says it.
    LOOT_HERITAGE = 32, "loot_heritage";
    /// The quests counted for the whole server and the events remembered over a restart
    /// ([`crate::server_marks::ServerMarks`]), singleton key 1; declared only by a world that
    /// marks any. Requires the server-marks flag.
    SERVER_MARKS = 33, "server_marks";
}
