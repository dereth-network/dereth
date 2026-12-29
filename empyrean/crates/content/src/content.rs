//! The public world-content API: the [`WorldDatabase`] trait (ACE's `WorldDatabaseWithEntityCache`
//! public surface, method for method) and its two implementations, [`PackContent`] over the
//! memory-mapped `world.pack` and [`MemContent`], an in-memory builder for tests.
//!
//! Both implementations are the same ported code: `MemContent` lays its rows out as a pack in
//! memory on first use, so a test exercises exactly the path production takes.

use std::sync::{Arc, OnceLock};

use empyrean_common::dotnet::DotNetDict;
use empyrean_common::era::EraId;
use empyrean_entity::enums::WeenieType;

use crate::entity::HouseListResults;
use crate::import::WorldContent;
use crate::loot::{DeathLootProfile, GroupedTreasureDeath, SourceLootPolicy};
use crate::models::world::*;
use crate::overlay::ContentOverlay;
use crate::pack::Pack;
use crate::world_database_with_entity_cache::WorldDatabaseWithEntityCache;

type EntityWeenie = empyrean_entity::Weenie;

/// ACE's `WorldDatabaseWithEntityCache` over `world.pack`.
pub type PackContent = WorldDatabaseWithEntityCache;

macro_rules! world_database_api {
    ($( $(#[$m:meta])* fn $name:ident(&self $(, $arg:ident: $ty:ty)*) $(-> $ret:ty)?; )*) => {
        /// ACE's `DatabaseManager.World` (`WorldDatabaseWithEntityCache`, including what it inherits
        /// from `WorldDatabase`), with ACE's method names in snake case. C# overloads get a suffix
        /// (`get_weenie_by_class_name`). Rows are `crate::models::world` types; cached weenies are
        /// converted [`empyrean_entity::Weenie`]s. See the inherent methods of
        /// [`WorldDatabaseWithEntityCache`] for each method's notes.
        pub trait WorldDatabase: Send + Sync + std::fmt::Debug {
            $( $(#[$m])* fn $name(&self $(, $arg: $ty)*) $(-> $ret)?; )*

            /// Not ACE: the editable content overlay in front of the pack, when one is attached.
            /// ACE's developer content commands write through it.
            fn overlay(&self) -> Option<Arc<ContentOverlay>> {
                None
            }

            /// Not ACE: the pack's BLAKE3 content hash, as hex; `None` for content with no pack.
            /// With [`crate::corrections::digest`] it names the world the game sees.
            fn content_hash(&self) -> Option<String> {
                None
            }

            /// Not ACE: the era the content was built for (the pack's header).
            fn era(&self) -> EraId {
                EraId::Eor
            }

            /// Not ACE: the class ids of every weenie of one type, in class id order.
            fn weenie_class_ids_of_type(&self, _weenie_type_id: i32) -> Vec<u32> {
                Vec::new()
            }

            /// Not ACE (V460): death treasure `data_id` forgotten, so the next read of it reads
            /// the database again; ACE keeps a death treasure it has read.
            fn clear_cached_death_treasure(&self, _data_id: u32) {}

            /// Not ACE (V460): every death treasure forgotten.
            fn clear_death_treasure_cache(&self) {}

            /// Not ACE: every landblock instance whose weenie is of `weenie_type`, with its weenie,
            /// in instance guid order, read in one pass without loading any landblock. Empty for
            /// content with no pack.
            fn get_landblock_instances_of_type(
                &self,
                _weenie_type: WeenieType,
            ) -> Vec<(LandblockInstance, Arc<Weenie>)> {
                Vec::new()
            }

            /// Not ACE: every landblock instance, with its links, in guid order, read in one pass
            /// without loading any landblock. Empty for content with no pack.
            fn get_all_landblock_instances(&self) -> Vec<LandblockInstance> {
                Vec::new()
            }

            /// Not ACE (V565): from now on the pack places nothing in the world
            /// ([`crate::world_database::WorldDatabaseBase::hide_placements`]). Called at start-up,
            /// before anything is read.
            fn hide_placements(&self) {}

            /// Not ACE (V565): `instances`, the world's own, are in the world beside what the
            /// content places ([`crate::world_database::WorldDatabaseBase::place_own`]); `false`
            /// when the content cannot take them or already has. Called at start-up, before
            /// anything is read.
            fn place_own(&self, _instances: Vec<LandblockInstance>) -> bool {
                false
            }

            /// Not ACE (V565): the world's own instances of each of `landblocks` are those of
            /// `instances` in it, read again as the world's overlay is
            /// ([`crate::world_database::WorldDatabaseBase::replace_own`]); `false` when the
            /// content cannot take them.
            fn replace_own(&self, _landblocks: &[u16], _instances: Vec<LandblockInstance>) -> bool {
                false
            }

            /// Not ACE (V565): `weenies`, the world's own, are weenies of the world
            /// ([`crate::world_database::WorldDatabaseBase::define_own_weenies`]); how many.
            /// Called at start-up, before anything is read.
            ///
            /// # Errors
            /// Content that cannot take them, a class id it already has or a base it has not.
            fn define_own_weenies(&self, _weenies: &[crate::own_placements::OwnWeenie]) -> Result<usize, String> {
                Err("this content has no world database to give weenies to".to_owned())
            }
        }

        impl WorldDatabase for WorldDatabaseWithEntityCache {
            fn clear_cached_death_treasure(&self, data_id: u32) {
                WorldDatabaseWithEntityCache::clear_cached_death_treasure(self, data_id);
            }

            fn clear_death_treasure_cache(&self) {
                WorldDatabaseWithEntityCache::clear_death_treasure_cache(self);
            }

            $( fn $name(&self $(, $arg: $ty)*) $(-> $ret)? { WorldDatabaseWithEntityCache::$name(self $(, $arg)*) } )*

            fn overlay(&self) -> Option<Arc<ContentOverlay>> {
                self.base().overlay().cloned()
            }

            fn content_hash(&self) -> Option<String> {
                Some(crate::pack::hex(&self.base().pack().header().content_hash))
            }

            fn era(&self) -> EraId {
                self.base().pack().era()
            }

            fn weenie_class_ids_of_type(&self, weenie_type_id: i32) -> Vec<u32> {
                let mut ids: Vec<u32> = self.base()
                    .weenie_index()
                    .into_iter()
                    .filter(|(_, i)| i.r#type == weenie_type_id)
                    .map(|(k, _)| k)
                    .collect();
                ids.sort_unstable();
                ids
            }

            fn get_landblock_instances_of_type(
                &self,
                weenie_type: WeenieType,
            ) -> Vec<(LandblockInstance, Arc<Weenie>)> {
                WorldDatabaseWithEntityCache::get_landblock_instances_of_type(self, weenie_type)
            }
            fn get_all_landblock_instances(&self) -> Vec<LandblockInstance> {
                WorldDatabaseWithEntityCache::get_all_landblock_instances(self)
            }

            fn hide_placements(&self) {
                self.base().hide_placements();
            }

            fn place_own(&self, instances: Vec<LandblockInstance>) -> bool {
                self.base().place_own(instances).is_ok()
            }

            fn replace_own(&self, landblocks: &[u16], instances: Vec<LandblockInstance>) -> bool {
                self.base().replace_own(landblocks, instances);
                true
            }

            fn define_own_weenies(&self, weenies: &[crate::own_placements::OwnWeenie]) -> Result<usize, String> {
                self.base().define_own_weenies(weenies)
            }
        }

        impl WorldDatabase for MemContent {
            $( fn $name(&self $(, $arg: $ty)*) $(-> $ret)? { self.db().$name($($arg),*) } )*

            fn clear_cached_death_treasure(&self, data_id: u32) {
                self.db().clear_cached_death_treasure(data_id);
            }

            fn clear_death_treasure_cache(&self) {
                self.db().clear_death_treasure_cache();
            }

            fn overlay(&self) -> Option<Arc<ContentOverlay>> {
                self.db().base().overlay().cloned()
            }

            fn content_hash(&self) -> Option<String> {
                Some(crate::pack::hex(&self.db().base().pack().header().content_hash))
            }

            fn era(&self) -> EraId {
                self.db().base().pack().era()
            }

            fn weenie_class_ids_of_type(&self, weenie_type_id: i32) -> Vec<u32> {
                let mut ids: Vec<u32> = self.db().base()
                    .weenie_index()
                    .into_iter()
                    .filter(|(_, i)| i.r#type == weenie_type_id)
                    .map(|(k, _)| k)
                    .collect();
                ids.sort_unstable();
                ids
            }

            fn get_landblock_instances_of_type(
                &self,
                weenie_type: WeenieType,
            ) -> Vec<(LandblockInstance, Arc<Weenie>)> {
                self.db().get_landblock_instances_of_type(weenie_type)
            }
            fn get_all_landblock_instances(&self) -> Vec<LandblockInstance> {
                self.db().get_all_landblock_instances()
            }

            fn hide_placements(&self) {
                self.db().base().hide_placements();
            }

            fn place_own(&self, instances: Vec<LandblockInstance>) -> bool {
                self.db().base().place_own(instances).is_ok()
            }

            fn replace_own(&self, landblocks: &[u16], instances: Vec<LandblockInstance>) -> bool {
                self.db().base().replace_own(landblocks, instances);
                true
            }

            fn define_own_weenies(&self, weenies: &[crate::own_placements::OwnWeenie]) -> Result<usize, String> {
                self.db().base().define_own_weenies(weenies)
            }
        }
    };
}

world_database_api! {
    fn exists(&self, retry_until_found: bool) -> bool;

    // Weenie
    fn get_weenie(&self, weenie_class_id: u32) -> Option<Weenie>;
    fn get_weenie_by_class_name(&self, weenie_class_name: &str) -> Option<Weenie>;
    fn get_all_weenies(&self) -> Vec<Weenie>;
    fn cache_all_weenies(&self);
    fn get_weenie_cache_count(&self) -> i32;
    fn clear_weenie_cache(&self);
    fn get_cached_weenie(&self, weenie_class_id: u32) -> Option<Arc<EntityWeenie>>;
    fn get_cached_weenie_by_class_name(&self, weenie_class_name: &str) -> Option<Arc<EntityWeenie>>;
    fn clear_cached_weenie(&self, weenie_class_id: u32) -> bool;
    fn get_random_weenies_of_type(&self, weenie_type_id: i32, count: i32) -> Vec<Option<Arc<EntityWeenie>>>;
    fn get_scroll_weenie(&self, spell_id: u32) -> Option<Arc<EntityWeenie>>;
    fn is_creature_name_in_world_database(&self, name: &str) -> bool;
    fn get_all_weenie_names(&self) -> DotNetDict<u32, String>;
    fn get_all_weenie_class_names(&self) -> DotNetDict<u32, String>;
    fn get_houses_all(&self) -> Vec<HouseListResults>;

    // CookBook and Recipe
    fn get_cookbook(&self, source_weenie_class_id: u32, target_weenie_class_id: u32) -> Option<Arc<CookBook>>;
    fn get_all_cookbooks(&self) -> Vec<Arc<CookBook>>;
    fn cache_all_cookbooks(&self);
    fn get_cookbook_cache_count(&self) -> i32;
    fn clear_cookbook_cache(&self);
    fn get_cached_cookbook(&self, source_weenie_class_id: u32, target_weenie_class_id: u32) -> Option<Arc<CookBook>>;
    fn get_cookbooks_by_recipe_id(&self, recipe_id: u32) -> Vec<Option<Arc<CookBook>>>;
    fn get_cached_recipe(&self, recipe_id: u32) -> Option<Arc<Recipe>>;
    fn get_recipe(&self, recipe_id: u32) -> Option<Arc<Recipe>>;
    /// Optional current-vital preconditions, separate from the recipe costs.
    fn get_recipe_vital_requirement(&self, recipe_id: u32) -> Option<RecipeVitalRequirement>;

    // Encounter
    fn get_encounter_cache_count(&self) -> i32;
    fn get_cached_encounters_by_landblock(&self, landblock: u16) -> Arc<Vec<Encounter>>;
    fn clear_cached_encounters_by_landblock(&self, landblock: u16) -> bool;

    // Event
    fn clear_cached_event(&self, event_name: &str) -> bool;
    fn get_all_events(&self) -> Vec<Arc<Event>>;
    fn get_events_cache_count(&self) -> i32;
    fn get_cached_event(&self, name: &str) -> Option<Arc<Event>>;

    // HousePortal
    fn cache_all_house_portals(&self);
    fn get_cached_house_portals(&self, house_id: u32) -> Arc<Vec<HousePortal>>;
    fn get_cached_house_portals_by_landblock(&self, landblock_id: u32) -> Arc<Vec<HousePortal>>;

    // LandblockInstance
    fn get_landblock_instances_cache_count(&self) -> i32;
    fn clear_cached_landblock_instances(&self);
    fn clear_cached_instances_by_landblock(&self, landblock: u16) -> bool;
    fn get_cached_instances_by_landblock(&self, landblock: u16) -> Arc<Vec<LandblockInstance>>;
    fn get_cached_basement_house_guid(&self, landblock: u16) -> u32;
    fn get_landblock_instance_by_guid(&self, guid: u32) -> Option<LandblockInstance>;
    fn get_landblock_instances_by_wcid(&self, wcid: u32) -> Vec<LandblockInstance>;
    fn is_world_database_guid_range_valid(&self) -> bool;

    // PointsOfInterest
    fn cache_all_points_of_interest(&self);
    fn get_points_of_interest_cache_count(&self) -> i32;
    fn get_points_of_interest_cache(&self) -> Vec<(String, Option<Arc<PointsOfInterest>>)>;
    fn get_cached_point_of_interest(&self, name: &str) -> Option<Arc<PointsOfInterest>>;

    // Quest
    fn clear_cached_quest(&self, quest_name: &str) -> bool;
    fn get_cached_quest(&self, quest_name: &str) -> Option<Arc<Quest>>;

    // Spell
    fn cache_all_spells(&self);
    fn get_spell_cache_count(&self) -> i32;
    fn clear_spell_cache(&self);
    fn get_cached_spell(&self, spell_id: u32) -> Option<Arc<Spell>>;
    fn get_all_spell_names(&self) -> DotNetDict<u32, String>;

    // Treasure
    fn get_grouped_treasure(&self, data_id: u32) -> Option<GroupedTreasureDeath>;
    fn get_source_loot_policy(&self) -> Option<Arc<SourceLootPolicy>>;
    fn get_world_rules(&self) -> Option<Arc<empyrean_common::world_rules::WorldRules>>;
    /// Not ACE (V-server-quests, V-remembered-events): the quests counted for the whole server and
    /// the events remembered over a restart.
    fn get_server_marks(&self) -> Arc<crate::server_marks::ServerMarks>;
    fn get_world_keys(&self) -> Option<Arc<empyrean_common::world_keys::WorldKeys>>;
    fn get_world_calendar(&self) -> Option<Arc<empyrean_common::calendar::WorldCalendar>>;
    /// Not ACE (V596): the world's own table rows, in the order its layers write them
    /// ([`crate::world_tables`]).
    fn get_world_table_rows(&self) -> Vec<crate::world_tables::TableRows>;
    /// Not ACE: what becomes of characters' things the world's layers remove or rename, in
    /// lineage order ([`crate::world_migrations`]).
    fn get_world_migrations(&self) -> Vec<crate::world_migrations::LayerMigrations>;
    /// Not ACE: the world's own loot pools, by kind and tier ([`crate::loot_pools`]).
    fn get_loot_pools(&self) -> Vec<crate::loot_pools::LootPool>;
    /// Not ACE: the world's own kind mixes, by group and number ([`crate::loot_pools`]).
    fn get_loot_mixes(&self) -> Vec<crate::loot_pools::LootMix>;
    /// Not ACE: the world's own spell selections, by code ([`crate::loot_pools`]).
    fn get_loot_spells(&self) -> Vec<crate::loot_pools::LootSpells>;
    /// Not ACE: the world's own cantrips, by kind of item ([`crate::loot_pools`]).
    fn get_loot_cantrips(&self) -> Vec<crate::loot_pools::LootCantrips>;
    /// Not ACE: the world's own mutation scripts, by name ([`crate::loot_pools`]).
    fn get_loot_mutations(&self) -> Vec<crate::loot_pools::LootMutation>;
    /// Not ACE: how often the world's magic loot is for one heritage, by kind of item
    /// ([`crate::loot_pools`]).
    fn get_loot_heritages(&self) -> Vec<crate::loot_pools::LootHeritage>;
    fn get_death_loot_profile(&self, data_id: u32) -> Option<DeathLootProfile>;
    fn cache_all_treasures_death(&self);
    fn get_death_treasure_cache_count(&self) -> i32;
    fn get_cached_death_treasure(&self, data_id: u32) -> Option<Arc<TreasureDeath>>;
    fn get_all_treasure_death(&self) -> DotNetDict<u32, TreasureDeath>;
    fn cache_all_treasure_material_base(&self);
    fn get_cached_treasure_material_base(&self, material_code: i32, tier: i32) -> Option<Arc<Vec<TreasureMaterialBase>>>;
    fn cache_all_treasure_material_color(&self);
    fn get_cached_treasure_material_colors(&self, material_id: i32, tsys_color_code: i32) -> Option<Arc<Vec<TreasureMaterialColor>>>;
    fn cache_all_treasure_material_groups(&self);
    fn get_cached_treasure_material_group(&self, material_group: i32, tier: i32) -> Option<Arc<Vec<TreasureMaterialGroups>>>;
    fn cache_all_treasure_wielded(&self);
    fn get_wielded_treasure_cache_count(&self) -> i32;
    fn get_cached_wielded_treasure(&self, data_id: u32) -> Arc<Vec<TreasureWielded>>;
    fn clear_wielded_treasure_cache(&self);
    fn get_all_treasure_wielded(&self) -> DotNetDict<u32, Vec<TreasureWielded>>;
    /// Not ACE: the `treasure_gem_count` rows `GemCountChance`'s static constructor reads.
    fn get_all_treasure_gem_count(&self) -> Vec<TreasureGemCount>;

    // Version
    fn get_version(&self) -> Option<Version>;
}

/// An in-memory world database for tests:
/// `MemContent::new().weenie(w).landblock_instance(i)`. Rows are laid out as a pack on first use;
/// adding a row afterwards starts a fresh database (and fresh caches).
#[derive(Debug, Default)]
pub struct MemContent {
    content: WorldContent,
    /// Not ACE (V596): the world's own table rows, carried beside its rows as a world of
    /// layers carries them.
    table_rows: Vec<crate::world_tables::TableRows>,
    /// Not ACE: what becomes of characters' things, carried beside its rows as a world of layers
    /// carries it.
    migrations: Vec<crate::world_migrations::LayerMigrations>,
    db: OnceLock<WorldDatabaseWithEntityCache>,
}

macro_rules! adders {
    ($($(#[$m:meta])* $name:ident: $ty:ty => $field:ident;)*) => {
        impl MemContent {
            $(
                $(#[$m])*
                #[must_use]
                pub fn $name(mut self, row: $ty) -> Self {
                    self.content.$field.push(row);
                    self.db = OnceLock::new();
                    self
                }
            )*
        }
    };
}

adders! {
    /// A weenie with its property rows (see [`Weenie::new`] and its `with_*` helpers).
    weenie: Weenie => weenies;
    /// A landblock instance with its links; `landblock` is computed from `obj_cell_id`.
    landblock_instance: LandblockInstance => landblock_instances;
    encounter: Encounter => encounters;
    /// A cook book row; its recipe is joined from [`MemContent::recipe`] rows at query time.
    cook_book: CookBook => cook_books;
    recipe: Recipe => recipes;
    recipe_vital_requirement: RecipeVitalRequirement => recipe_vital_requirements;
    event: Event => events;
    house_portal: HousePortal => house_portals;
    point_of_interest: PointsOfInterest => points_of_interest;
    quest: Quest => quests;
    spell: Spell => spells;
    treasure_death: TreasureDeath => treasure_death;
    grouped_treasure: GroupedTreasureDeath => grouped_treasure;
    source_loot_policy: SourceLootPolicy => loot_policies;
    treasure_gem_count: TreasureGemCount => treasure_gem_count;
    treasure_material_base: TreasureMaterialBase => treasure_material_base;
    treasure_material_color: TreasureMaterialColor => treasure_material_color;
    treasure_material_groups: TreasureMaterialGroups => treasure_material_groups;
    treasure_wielded: TreasureWielded => treasure_wielded;
    version: Version => versions;
    /// Not ACE: a world's own loot pool ([`crate::loot_pools::LootPool`]).
    loot_pool: crate::loot_pools::LootPool => loot_pools;
    /// Not ACE: a world's own kind mix ([`crate::loot_pools::LootMix`]).
    loot_mix: crate::loot_pools::LootMix => loot_mixes;
    /// Not ACE: a world's own spell selection ([`crate::loot_pools::LootSpells`]).
    loot_spells: crate::loot_pools::LootSpells => loot_spells;
    /// Not ACE: a world's own cantrips for a kind of item ([`crate::loot_pools::LootCantrips`]).
    loot_cantrips: crate::loot_pools::LootCantrips => loot_cantrips;
    /// Not ACE: a world's own mutation script ([`crate::loot_pools::LootMutation`]).
    loot_mutation: crate::loot_pools::LootMutation => loot_mutations;
    /// Not ACE: how often a kind of a world's magic loot is for one heritage
    /// ([`crate::loot_pools::LootHeritage`]).
    loot_heritage: crate::loot_pools::LootHeritage => loot_heritages;
}

impl MemContent {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// The era the content is built for (end of retail unless set).
    #[must_use]
    pub fn era(mut self, era: EraId) -> Self {
        self.content.era = era;
        self.db = OnceLock::new();
        self
    }

    /// A database over already-assembled content (the importer's output, for example).
    #[must_use]
    pub fn from_content(content: WorldContent) -> Self {
        Self {
            content,
            table_rows: Vec::new(),
            migrations: Vec::new(),
            db: OnceLock::new(),
        }
    }

    /// Not ACE (V596): one records file's table rows of the world's own, after those added
    /// before.
    #[must_use]
    pub fn table_rows(mut self, rows: crate::world_tables::TableRows) -> Self {
        self.table_rows.push(rows);
        self.db = OnceLock::new();
        self
    }

    /// Not ACE: a quest counted for the whole server; its row is added as any quest's is.
    #[must_use]
    pub fn server_quest(mut self, name: &str, how: crate::server_marks::ServerQuest) -> Self {
        self.content.marks.quests.insert(name.to_lowercase(), how);
        self.db = OnceLock::new();
        self
    }

    /// Not ACE: an event remembered over a restart; its row is added as any event's is.
    #[must_use]
    pub fn remembered_event(mut self, name: &str) -> Self {
        self.content.marks.events.insert(
            name.to_lowercase(),
            crate::server_marks::RememberedEvent::UntilChanged,
        );
        self.db = OnceLock::new();
        self
    }

    /// Not ACE: one layer's migrations of characters' things, after those added before.
    #[must_use]
    pub fn migrations(mut self, layer: crate::world_migrations::LayerMigrations) -> Self {
        self.migrations.push(layer);
        self.db = OnceLock::new();
        self
    }

    #[must_use]
    pub fn content(&self) -> &WorldContent {
        &self.content
    }

    /// The ported database over this content.
    ///
    /// # Panics
    /// When two rows share a key (two weenies with one class id, for example).
    pub fn db(&self) -> &WorldDatabaseWithEntityCache {
        self.db.get_or_init(|| {
            let (bytes, _) = self
                .content
                .to_pack_keyed([0; 16], None, None, &self.table_rows, &self.migrations)
                .unwrap_or_else(|e| panic!("MemContent: {e}"));
            WorldDatabaseWithEntityCache::new(
                Pack::from_bytes(bytes).expect("a pack the writer just laid out"),
            )
        })
    }
}
