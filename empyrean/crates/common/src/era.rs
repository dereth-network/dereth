// Rules ported from ClassicACE (bDekaru), AGPL-3.0: Source/ACE.Server/Factories/PlayerFactory.cs, Source/ACE.Entity/Enum/Skill.cs, Source/ACE.Server/Network/Handlers/CharacterHandler.cs, Source/ACE.Server/Factories/LootGenerationFactory.cs
//! Not ACE: the era a world plays, and the rules that differ by era.
//!
//! A world names its era in `empyrean.toml` (`[era] profile`), and its `world.pack` records the
//! era it was built for; the server refuses to start when the two differ. Every era speaks the
//! same end-of-retail client protocol: an era changes data and rules, never the wire.
//!
//! [`EraId::Eor`] (end of retail) is ACE's behaviour, unchanged, and the default. Each other era
//! is one static [`EraRules`] table. Code asks the table for a rule (a start position, the level
//! cap, the Throne of Destiny flag); it never tests the era's name.
//!
//! [`EraId::Infiltration`] is the February 2005 world (ACE-World-16PY): its start positions are the
//! six outdoor starter areas of that era's character-generation table, and its characters start
//! with recalls enabled. The rule that picks among them (by town, one of the town's two areas at
//! random) is ClassicACE's.
//!
//! [`EraId::Launch`] is November 1999. Its table names each of its formulas
//! ([`EraFormulas::LAUNCH`]) rather than taking a later era's, and every later system, action and
//! rule is off in its feature table, each one a key a world can turn back on.
//!
//! [`EraId::NewDereth`] is New Dereth, Emergence: a new world on the land after the Devastation.
//! Its rules start as the end of retail's; its calendar is its own, AC1's from Leafcull 1, 498 P.Y.
//! at the world's launch ([`crate::calendar`]).

use serde::{Deserialize, Serialize};

use crate::calendar::{self, Calendar};
use crate::dotnet::datetime::DotNetDateTime;

pub use dereth_primitives::era::{EraFeatureOverrides, EraFeatures, EraId, VitaeRecovery};

/// The server's side of an era: its rules, and the code `world.pack` stores for it.
pub trait EraExt: Sized {
    /// The code `world.pack` stores for the era. End of retail is 0, so a pack written before
    /// packs recorded an era reads as end of retail, which is what every such pack was.
    fn pack_code(self) -> u32;
    /// The era a `world.pack` code names; `None` for a code this build does not know.
    fn from_pack_code(code: u32) -> Option<Self>;
    /// The era's rules.
    fn rules(self) -> &'static EraRules;
}

impl EraExt for EraId {
    fn pack_code(self) -> u32 {
        match self {
            Self::Eor => 0,
            Self::Infiltration => 1,
            Self::Launch => 2,
            Self::NewDereth => 3,
        }
    }

    fn from_pack_code(code: u32) -> Option<Self> {
        Self::ALL.into_iter().find(|e| e.pack_code() == code)
    }

    fn rules(self) -> &'static EraRules {
        match self {
            Self::Eor => &EOR,
            Self::Infiltration => &INFILTRATION,
            Self::Launch => &LAUNCH,
            Self::NewDereth => &NEW_DERETH,
        }
    }
}

/// `serde` for an [`EraId`] by its name (`"eor"`, `"infiltration"`).
pub mod era_name {
    use super::EraId;
    use serde::{Deserialize, Deserializer, Serializer};

    /// # Errors
    /// The serializer's.
    pub fn serialize<S: Serializer>(era: &EraId, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(era.name())
    }

    /// # Errors
    /// A name that is no era's.
    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<EraId, D::Error> {
        let name = String::deserialize(d)?;
        EraId::parse(&name).ok_or_else(|| {
            let names: Vec<&str> = EraId::ALL.iter().map(|e| e.name()).collect();
            serde::de::Error::custom(format!(
                "unknown variant `{name}`, expected one of {}",
                names.join(", ")
            ))
        })
    }
}

/// One start position: a cell and a frame (origin, then rotation as x, y, z, w).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StartPosition {
    /// The starter area's name, for logs.
    pub area: &'static str,
    pub cell: u32,
    pub origin: [f32; 3],
    /// The rotation quaternion's x, y, z and w.
    pub rotation: [f32; 4],
}

/// The start positions of one town a new character can choose.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TownStart {
    /// The town, as the character-generation table names its starter area.
    pub town: &'static str,
    /// The town's starter areas; a new character starts in one of them, chosen evenly.
    pub areas: [StartPosition; 2],
}

/// Where a new character starts.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum StartPositions {
    /// The selected character-generation location, with recalls enabled and no academy exit.
    AtCharGenLocation,
    /// ACE's rule: the character-generation table's starter area (the Training Academy), with
    /// recalls disabled until the character leaves it, and the town's "Free Ride" spell as the
    /// instantiation point.
    FromCharGen,
    /// A listed outdoor position per town. The starter area the client chose is matched by name;
    /// any other area starts in the first town. Recalls are enabled, and the instantiation point
    /// is the start position.
    Towns(&'static [TownStart]),
    /// The world's own starting areas, from its data: the points of interest named
    /// [`WORLD_START_PREFIX`] and an area's name, `Start: Arwic`, each point a spot of the area
    /// (`Start: Arwic #2` another of Arwic's). The starter area the client chose starts at a spot
    /// of its name, chosen evenly, any other at the first area by name; a world with none starts
    /// at the character-generation location. The start is a point's destination; recalls are
    /// enabled, and the instantiation point is the start position.
    FromWorld,
}

/// The name a point of interest starts with when it is one of the world's starting areas
/// ([`StartPositions::FromWorld`]): `Start: Arwic`.
pub const WORLD_START_PREFIX: &str = "Start: ";

/// The rules one era changes. Each field is a rule with its end-of-retail value in [`EOR`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EraRules {
    pub id: EraId,
    /// The skills a character may train after creation. `None`: ACE's rule (any the dat skill
    /// table has).
    pub training_skills: Option<&'static [u32]>,
    /// Where new characters start.
    pub start_positions: StartPositions,
    /// Whether accounts own Throne of Destiny, as the character list tells the client. Without it
    /// the client caps the level it shows at 126 and offers only the original heritages.
    pub account_has_tod: bool,
    /// The highest level a character can reach. `None`: the experience table's last level.
    pub max_level: Option<u32>,
    /// How random loot treats a weenie the loot tables name and the world database lacks.
    pub loot: LootTables,
    /// The skills a new character may train or specialise. `None`: ACE's rule (any skill the dat
    /// skill table has, the retired weapon skills added to it).
    pub creation_skills: Option<&'static [u32]>,
    /// The heritages a new character may be. `None`: any the dat character-generation table has.
    pub heritages: Option<&'static [u32]>,
    /// The systems, actions and rules the world has, each a gate at ACE's sites: the era's table
    /// ([`EraId::features`]) with the world's `[era]` settings over it ([`with_features`]).
    pub features: EraFeatures,
    /// The era's world database is made for a land that places its own things (V565): on such a
    /// land its placements are kept rather than hidden. Without it they are hidden.
    pub placements_on_own_land: bool,
    /// The towns and landmarks the era's world database names are the world's own names: the
    /// places the server publishes say so, and a client's maps name those in place of the game's
    /// own map notes. Without it the published places leave the maps their notes.
    pub names_own_places: bool,
    /// Server properties whose default the era changes (ClassicACE's per-ruleset defaults); a
    /// value the operator has set still wins.
    pub property_defaults: &'static [(&'static str, bool)],
    /// The same for the server's integer properties.
    pub long_property_defaults: &'static [(&'static str, i64)],
    /// The same for the server's decimal properties.
    pub double_property_defaults: &'static [(&'static str, f64)],
    /// The same for the server's text properties.
    pub string_property_defaults: &'static [(&'static str, &'static str)],
    /// The combat, death and experience formulas of the era.
    pub formulas: EraFormulas,
    /// The items and spells a new character is given for its trained skills.
    pub starter_gear: StarterGearSet,
    /// A first login opens this letter (a weenie class id the starter gear gives) rather than
    /// showing the training halls' welcome popup; `None`: the popup.
    pub welcome_letter: Option<u32>,
    /// Creature death drops limited to one award of each class over the life of the shard.
    pub one_time_drops: &'static [u32],
    /// The classes a rare of each named tier is picked from, in place of the server's own list.
    pub rares: &'static [(u8, &'static [u32])],
    /// Starting items supplied by this world for individual skills and heritages.
    pub starter_items: &'static [crate::world_rules::StarterGrant],
    /// How many of each component its first spells need a new character of Launch's kit is given:
    /// one, and five from October 2001.
    pub starter_components: u32,
    /// Which loot tables and mutation scripts random loot is made with.
    pub loot_rules: LootRules,
    /// Whose amounts of loot drop, when not those of `loot_rules` ([`Self::drop_amounts`]).
    pub loot_amounts: Option<LootAmounts>,
    /// What becomes of the magic loot a world's rows say is for one heritage.
    pub loot_heritage: LootHeritage,
    /// Whether random weapons can have missile and magic defense bonuses, and casters melee
    /// defense, as they can from April 2004.
    pub weapon_defense_bonuses: bool,
    /// How the era's game time starts.
    pub calendar: Calendar,
}

impl EraRules {
    /// Whose amounts of loot drop: how many items a treasure profile gives to what drops it, how
    /// many pyreals, and what armor is worth. They are those of `loot_rules` unless `loot_amounts`
    /// says otherwise. Launch's generator has amounts of its own, whatever that says.
    #[must_use]
    pub fn drop_amounts(&self) -> LootRules {
        match (self.loot_rules, self.loot_amounts) {
            (LootRules::Ac1999, _) | (_, None) => self.loot_rules,
            (_, Some(LootAmounts::EndOfRetail)) => LootRules::EndOfRetail,
            (_, Some(LootAmounts::Infiltration)) => LootRules::Infiltration,
        }
    }
}

/// The loot tables and mutation scripts random loot is made with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LootRules {
    /// The ac1999 world base's versioned six-group generator, carried in the content pack: ACE's
    /// tables roll nothing, and death treasure comes from the base's own profiles.
    Ac1999,
    /// ACE's.
    EndOfRetail,
    /// ClassicACE's for its Infiltration ruleset: weapons from the pre-2013 weapon tables by skill,
    /// heritage and tier (no two-handed weapons) with that era's damage, speed and defense
    /// scripts; that era's pyreal amounts and item values; no aetheria or coalesced mana.
    Infiltration,
}

/// Whose amounts of random loot a world can choose to have ([`EraRules::drop_amounts`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LootAmounts {
    EndOfRetail,
    Infiltration,
}

/// What becomes of the magic loot a world's rows say is for one heritage: until April 2010 only a
/// character of the heritage could use its magic, and it asked for less Arcane Lore; from then on
/// it asked for as much less, and for no heritage.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LootHeritage {
    /// Nothing: the rows aren't read, and no loot rolls for it. Launch's own generator asks for
    /// heritages by its own numbers.
    None,
    Requirement,
    Exceptional,
}

impl LootRules {
    /// The death treasure profile a chest, a container or a treasure generator rolls for `id`
    /// under these rules. The Infiltration era's moves a few profiles too rich for where they
    /// stand down a step (ClassicACE's `GetTweakedDeathTreasureProfile`); every other profile,
    /// and every profile under the other rules, is its own. What a creature drops is never moved.
    #[must_use]
    pub fn moved_profile(self, id: u32) -> u32 {
        if self != Self::Infiltration {
            return id;
        }
        // mismatched high-tier chests and generators in low-level places
        match id {
            4 => 6,
            16 | 15 => 18,
            313 => 453,
            457 => 459,
            463 | 462 => 465,
            460 => 462,
            3 => 4,
            13 => 16,
            454 | 456 => 457,
            1 => 3,
            other => other,
        }
    }
}

/// Which starter-gear table new characters are given from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StarterGearSet {
    /// Launch's: no skill table; the kit, the original skills' equipment and the spells with their
    /// account-formula components are granted at creation.
    Launch,
    /// ACE's `starterGear.json`.
    EndOfRetail,
    /// ClassicACE's `starterGear.infiltration.json`: the old weapon skills' starter weapons (by
    /// heritage), and a Welcome Letter, a Calling Stone and food for everyone.
    Infiltration,
}

/// Formulas that changed during retail's life. [`EOR`]'s are ACE's, but for one. The
/// rules a world may switch on or off are [`EraFeatures`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(clippy::struct_excessive_bools)]
pub struct EraFormulas {
    /// The experience it takes to win back one point of vitae.
    pub vitae: VitaeRecovery,
    /// Weapon-speed enchantments that multiply (Rockslide and its kin) scale a weapon's speed.
    /// Without it only the additive ones (Swift Killer, Leaden Weapon) count.
    pub multiplicative_weapon_speed: bool,
    /// Melee damage before the weapon-skill consolidation: the attribute follows the old weapon
    /// skill rather than Finesse Weapons ([`Self::daggers_use_coordination`]); an unarmed
    /// humanoid scales with Strength at 0.004 per point rather than 0.011 and adds a twentieth of
    /// its Unarmed Combat skill to its maximum damage; a bare punch or kick does 1 (plus the hand
    /// or foot armour's own damage) rather than 2.
    pub older_melee_damage: bool,
    /// With [`Self::older_melee_damage`], dagger damage takes Coordination (from March 2000).
    /// Without it daggers take Strength, as every other melee weapon does.
    pub daggers_use_coordination: bool,
    /// A weapon's hit on a creature leaves out the creature's innate resistances: they are for
    /// magic, and its armor says what a weapon does to it. Protections and vulnerabilities on it
    /// still count.
    pub physical_hits_skip_innate_resistance: bool,
    /// A levelled creature with no experience of its own set pays [`Self::kill_xp_for_level`].
    pub kill_xp_from_level: bool,
    /// Shields before the Shield skill: a shield's armour level counts in full whatever the
    /// skill, in any stance, and absorbs magic in melee stance as a missile launcher does.
    pub shields_without_skill: bool,
    /// A player dropping items at death drops `level / this` of them (and 0 to 2 more), from
    /// level 21 with [`Self::death_loss_exemptions`], from level 1 (at least one) without.
    pub death_items_level_divisor: i32,
    /// The lighter death loss of levels 1 to 35 (May 2002): no loss to level 5, coins only to
    /// level 10, at most one item to level 20, and wielded items kept below level 35. Without it
    /// every death loses half the coins carried and `max(level / divisor, 1)` items, 0 to 2 more
    /// above level 10, wielded items among them.
    pub death_loss_exemptions: bool,
    /// Before January 2000 an item that always drops takes one of the ordinary death losses.
    /// It still drops when there are no ordinary losses left.
    pub slippery_items_count_toward_loss: bool,
    /// The most player corpses a character can have in the world: one more makes the oldest
    /// decay at once and leave its items on the ground. `None`: no limit but ACE's per-landblock
    /// one.
    pub player_corpse_limit: Option<u32>,
    /// How long a monster's corpse lies, and what becomes of the loot left on it.
    pub monster_corpses: MonsterCorpses,
    /// A corpse emptied of items rots in seconds (December 1999). Without it an empty corpse lasts
    /// its full time.
    pub empty_corpses_rot_early: bool,
    /// The most unassigned experience a character can hold; `None`: no cap.
    pub unassigned_xp_cap: Option<i64>,
    /// The most total experience a character can have. `Some`: experience keeps arriving at the
    /// level cap, the total and the unassigned counts each held to their caps, so a character at
    /// the cap who spends its unassigned experience earns again. `None`: nothing arrives past the
    /// level cap's experience.
    pub total_xp_cap: Option<i64>,
    /// The most credits the character can have in specialized skills,
    /// including what it cost to train them.
    pub specialization_credit_limit: i32,
    /// What a missile loses of its attack skill to a far target, measured when it leaves the weapon.
    pub long_range_missile_penalty: LongRangePenalty,
    /// A thrown weapon has no flight speed of its own: speed and reach come from the thrower's
    /// Strength and the weapon's weight.
    pub thrown_reach_by_strength: bool,
    /// Missiles fly at 0.9 of the weapon's speed, or 1.25 with Use Fast Missiles, and on an arc that
    /// covers the distance at that speed, so anything within reach can be hit at either.
    pub missile_flight_by_distance: bool,
    /// A missile costs stamina by its weapon: a bow 2, a crossbow or atlatl 3, a throw the weight of
    /// one item and the shield held with it. A shooter short of it still shoots, with half its skill.
    pub missile_stamina_by_weapon: bool,
    /// A missile with little skill behind it can go wild as it leaves the weapon: it veers to one
    /// side and lands short or long, and the shooter is told it misfired.
    pub missile_scatter: bool,
    /// The spell fixes shipped by February 2000, over the 1999 spell table: longer enchantments by
    /// level, shorter drains and harms, costlier portal spells and a resistable Imperil.
    pub early_2000_spell_fixes: bool,
    /// How often a projectile spell lands a critical hit, what one adds, and how far a caster's
    /// imbue raises them, where [`EraFeatures`]' `war_and_life_projectile_criticals` is on.
    pub magic_criticals: MagicCriticals,
    /// The skill bonus on a projectile spell is a share of the damage rolled (September 2002's
    /// letter). Without it, of the spell's least damage, as ACE.
    pub skill_bonus_of_damage_rolled: bool,
    /// Streaks are cast with no wind-up whatever the spell table says, as from January 2003. A later
    /// table (January 2004's on) says so itself.
    pub streaks_skip_windup: bool,
    /// Natural resistances also reduce the damage of Hollow weapons, as in April and May 2002, the
    /// first two months they were in the game.
    pub natural_resistances_resist_hollow: bool,
    /// Endurance's drain resistance covers health drains only, as it did before June 2003.
    pub drain_resistance_is_for_health: bool,
    /// Tinkering has the smaller effects it began with in July 2002; October 2002 raised them.
    pub first_tinkering_effects: bool,
    /// What a bag of moonstone adds to an item's maximum mana: 100 at first, 250 from August 2003 and
    /// 500 from May 2011.
    pub moonstone_mana: i32,
    /// A target's resistance to a drain counts after the spell's cap, on what is taken and on what
    /// is given back, both cut down to whole points. Without it the resistance lowers the share
    /// first, as in ACE, so a resistant target with a large pool still gives the whole cap.
    pub drain_resistance_after_cap: bool,
    /// What a player's health comes back at, in hundredths of the usual rate. November 2001
    /// "roughly tripled" it.
    pub health_regeneration_percent: i32,
    /// The same for a player's stamina, which November 2001 raised "slightly".
    pub stamina_regeneration_percent: i32,
    /// Someone who takes gifts keeps an item they have no answer for, as before November 2001.
    /// Without it the item stays with the player.
    pub people_keep_unwanted_items: bool,
    /// A thrown weapon and a shield can't be held together, as before December 2001.
    pub thrown_weapons_exclude_shields: bool,
    /// Nine fellows who share evenly get 30% each, as from November 2001 to February 2002. Without
    /// it, 31%.
    pub nine_fellows_share_thirty: bool,
    /// A slayer weapon adds nothing to a projectile spell, as before August 2002.
    pub spells_miss_slayer_bonus: bool,
    /// Fellows share experience over a long way and from dungeon to dungeon, as before January 2004:
    /// all of it to 8 map units, half at 48. Without it all of it to 2.5 and none from 5, and none
    /// between indoors and outdoors or between two dungeons.
    pub fellowship_shares_far: bool,
    /// What a fellow is given for a trophy or a quest is shared by distance like any other experience,
    /// as before February 2004.
    pub fellowship_rewards_by_distance: bool,
    /// A vassal passes up less of what it earns and its patron passes on most of what it receives, as
    /// before February 2004.
    pub chain_passup: bool,
    /// The owner of a mansion can swear to someone else and keep it, as before December 2002.
    pub mansion_owners_may_swear: bool,
    /// Endurance can save the stamina of an evade without Melee or Missile Defense trained, as before
    /// December 2003.
    pub untrained_evades_save_stamina: bool,
    /// Banes can raise a piece of armor's protection past 2.0, as before August 2002.
    pub banes_without_ceiling: bool,
    /// A spell its target resists still trains its caster's skill, as before March 2000.
    pub resisted_spells_train: bool,
    /// The mansion recall reaches no villa, as before June 2003.
    pub mansion_recall_skips_villas: bool,
    /// What a missile loses of its attack skill at the fast end of the bar, in hundredths: 40 since
    /// May 2004, 50 before.
    pub missile_speed_penalty_percent: i32,
    /// How long a player killer takes to leave the world.
    pub pk_logoff: PkLogoff,
    /// Which ways out a player killer has for 20 seconds after a battle.
    pub pk_battle_recalls: PkBattleRecalls,
}

impl EraFormulas {
    /// What a creature of `level` pays for its kill with [`Self::kill_xp_from_level`]:
    /// `7.6356 * level^1.58006`, rounded. This curve is ac1999's fit, not a retail table.
    #[must_use]
    pub fn kill_xp_for_level(level: i32) -> u32 {
        const COEFFICIENT: f64 = 7.6356;
        const EXPONENT: f64 = 1.58006;
        if level <= 0 {
            return 0;
        }
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let xp = (COEFFICIENT * dereth_primitives::num::math::pow(f64::from(level), EXPONENT) + 0.5)
            as u32;
        xp
    }

    /// ACE's, but for [`Self::drain_resistance_after_cap`].
    pub const END_OF_RETAIL: Self = Self {
        vitae: EraId::Eor.vitae_recovery(),
        multiplicative_weapon_speed: false,
        older_melee_damage: false,
        physical_hits_skip_innate_resistance: false,
        kill_xp_from_level: false,
        shields_without_skill: false,
        daggers_use_coordination: true,
        death_items_level_divisor: 20,
        death_loss_exemptions: true,
        slippery_items_count_toward_loss: false,
        player_corpse_limit: None,
        monster_corpses: MonsterCorpses::LootDecaysWithCorpse,
        empty_corpses_rot_early: true,
        unassigned_xp_cap: None,
        total_xp_cap: None,
        specialization_credit_limit: 70,
        long_range_missile_penalty: LongRangePenalty::None,
        thrown_reach_by_strength: false,
        missile_flight_by_distance: false,
        missile_stamina_by_weapon: false,
        missile_scatter: false,
        early_2000_spell_fixes: false,
        magic_criticals: MagicCriticals::EndOfRetail,
        skill_bonus_of_damage_rolled: false,
        streaks_skip_windup: false,
        natural_resistances_resist_hollow: false,
        drain_resistance_is_for_health: false,
        first_tinkering_effects: false,
        moonstone_mana: 500,
        // DIVERGE: V-drain-resistance-after-cap, as the end of retail's sessions show.
        drain_resistance_after_cap: true,
        health_regeneration_percent: 100,
        stamina_regeneration_percent: 100,
        people_keep_unwanted_items: false,
        thrown_weapons_exclude_shields: false,
        nine_fellows_share_thirty: false,
        spells_miss_slayer_bonus: false,
        fellowship_shares_far: false,
        fellowship_rewards_by_distance: false,
        chain_passup: false,
        mansion_owners_may_swear: false,
        untrained_evades_save_stamina: false,
        banes_without_ceiling: false,
        resisted_spells_train: false,
        mansion_recall_skips_villas: false,
        missile_speed_penalty_percent: 40,
        pk_logoff: PkLogoff::DelayedAfterBattle,
        pk_battle_recalls: PkBattleRecalls::Blocked,
    };

    /// February 2005, as ClassicACE plays it but for what period sources say otherwise.
    pub const INFILTRATION: Self = Self {
        vitae: EraId::Infiltration.vitae_recovery(),
        multiplicative_weapon_speed: true,
        older_melee_damage: true,
        physical_hits_skip_innate_resistance: false,
        kill_xp_from_level: false,
        shields_without_skill: true,
        daggers_use_coordination: true,
        death_items_level_divisor: 10,
        death_loss_exemptions: true,
        slippery_items_count_toward_loss: false,
        player_corpse_limit: None,
        monster_corpses: MonsterCorpses::LootDecaysWithCorpse,
        empty_corpses_rot_early: true,
        // Total and unassigned experience were 32-bit counts.
        unassigned_xp_cap: Some(u32::MAX as i64),
        total_xp_cap: Some(u32::MAX as i64),
        specialization_credit_limit: 64,
        // April 2003's; no later note takes it away.
        long_range_missile_penalty: LongRangePenalty::Reduced,
        thrown_reach_by_strength: false,
        missile_flight_by_distance: false,
        missile_stamina_by_weapon: false,
        missile_scatter: false,
        early_2000_spell_fixes: false,
        // July 2004's; no later note changes them.
        magic_criticals: MagicCriticals::EndOfRetail,
        skill_bonus_of_damage_rolled: true,
        streaks_skip_windup: false,
        natural_resistances_resist_hollow: false,
        drain_resistance_is_for_health: false,
        first_tinkering_effects: false,
        moonstone_mana: 500,
        drain_resistance_after_cap: false,
        health_regeneration_percent: 100,
        stamina_regeneration_percent: 100,
        people_keep_unwanted_items: false,
        thrown_weapons_exclude_shields: false,
        nine_fellows_share_thirty: false,
        spells_miss_slayer_bonus: false,
        fellowship_shares_far: false,
        fellowship_rewards_by_distance: false,
        chain_passup: false,
        mansion_owners_may_swear: false,
        untrained_evades_save_stamina: false,
        banes_without_ceiling: false,
        resisted_spells_train: false,
        mansion_recall_skips_villas: false,
        missile_speed_penalty_percent: 40,
        pk_logoff: PkLogoff::DelayedAfterBattle,
        pk_battle_recalls: PkBattleRecalls::Blocked,
    };

    /// November 1999. Every rule is named here, none taken from a later table. Where no period
    /// source gives the launch value (the Strength damage coefficient, weapon speeds, the
    /// multiplying speed spells, creature projectile damage), ACE's stays.
    pub const LAUNCH: Self = Self {
        vitae: VitaeRecovery::BeforeThroneOfDestiny,
        multiplicative_weapon_speed: false,
        older_melee_damage: true,
        // "Weapons that use the dagger skill have never used coordination ...; they used
        // strength" (March 2000).
        daggers_use_coordination: false,
        physical_hits_skip_innate_resistance: true,
        kill_xp_from_level: true,
        shields_without_skill: true,
        death_items_level_divisor: 10,
        death_loss_exemptions: false,
        slippery_items_count_toward_loss: true,
        // "You can only have two corpses in the world at a time" (May 2000, as the standing rule).
        player_corpse_limit: Some(2),
        monster_corpses: MonsterCorpses::NinetySecondsLootLeftBehind,
        empty_corpses_rot_early: false,
        unassigned_xp_cap: Some(u32::MAX as i64),
        total_xp_cap: Some(u32::MAX as i64),
        // Applies when the world first enables skill alteration.
        specialization_credit_limit: 50,
        // ac1999's reconstruction: a period endpoint and its own curve.
        long_range_missile_penalty: LongRangePenalty::HalfAtReach,
        // ac1999's fit to the anchors of a period guide.
        thrown_reach_by_strength: true,
        // An emulator's numbers, as ac1999 plays them; no period source gives them.
        missile_flight_by_distance: true,
        // A period guide's figures for the bow, the crossbow and the throw, an emulator's for the
        // atlatl, the shield and the shortfall.
        missile_stamina_by_weapon: true,
        // A period guide's scattered shot, on an emulator's curve.
        missile_scatter: true,
        // ac1999's dat migrations, as rules.
        early_2000_spell_fixes: true,
        // These two apply once a world turns their systems on: August 2002's, the first there were.
        magic_criticals: MagicCriticals::TwoPercent,
        skill_bonus_of_damage_rolled: true,
        streaks_skip_windup: false,
        natural_resistances_resist_hollow: false,
        drain_resistance_is_for_health: false,
        first_tinkering_effects: false,
        moonstone_mana: 500,
        drain_resistance_after_cap: false,
        health_regeneration_percent: 100,
        stamina_regeneration_percent: 100,
        people_keep_unwanted_items: false,
        thrown_weapons_exclude_shields: false,
        nine_fellows_share_thirty: false,
        spells_miss_slayer_bonus: false,
        fellowship_shares_far: false,
        fellowship_rewards_by_distance: false,
        chain_passup: false,
        mansion_owners_may_swear: false,
        untrained_evades_save_stamina: false,
        banes_without_ceiling: false,
        resisted_spells_train: false,
        mansion_recall_skips_villas: false,
        missile_speed_penalty_percent: 40,
        pk_logoff: PkLogoff::DelayedAfterBattle,
        pk_battle_recalls: PkBattleRecalls::Blocked,
    };
}

/// What a missile loses of its attack skill to a far target.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LongRangePenalty {
    /// Nothing, as ACE.
    None,
    /// Launch's: half of it at the limit of the weapon's reach.
    HalfAtReach,
    /// April 2003's: none to half the outdoor radar's range, then more with every meter, to a fifth
    /// at the furthest any missile goes.
    Reduced,
}

/// How long a player killer takes to leave the world.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PkLogoff {
    /// October 2002's, as ACE: 20 seconds more within two minutes of a battle.
    DelayedAfterBattle,
    /// August and September 2002's: 20 seconds more, always.
    AlwaysDelayed,
    /// As anyone does, before August 2002.
    Undelayed,
}

/// The ways out a player killer has soon after a battle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PkBattleRecalls {
    /// June 2003's, as ACE: no portal, recall spell or recall command.
    Blocked,
    /// October 2002's: the recall commands, but no portal or recall spell.
    CommandsOpen,
    /// All of them, before October 2002.
    Open,
}

/// A projectile spell's critical hits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MagicCriticals {
    /// July 2004's, as ACE: 5 hits in 100, each adding half the spell's most damage (against
    /// another player, half its least), and the imbues at their full strength.
    EndOfRetail,
    /// August 2002's: 2 hits in 100, each adding half the spell's least damage. Critical Strike
    /// raises the chance to 25% at most and Crippling Blow doubles what a hit adds; a caster's
    /// imbue grows from 150 base skill to 400.
    TwoPercent,
    /// November 2002's: August's, with 5 hits in 100.
    FivePercent,
}

/// How long a monster's corpse lies, how long it is its killer's, and what becomes of the loot
/// left on it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MonsterCorpses {
    /// The corpse uses its own rot time and ACE's lock. Unclaimed loot decays with it.
    LootDecaysWithCorpse,
    /// Before June 2000 the killer gets the first 15 seconds. Loot drops at 90 seconds.
    NinetySecondsLootLeftBehind,
    /// June 2000 doubles the lock. Loot still drops at 90 seconds.
    NinetySecondsLockedThirty,
    /// November 2002 keeps the lock. Unclaimed loot decays with the corpse at five minutes.
    FiveMinutesLockedThirty,
    /// January 2003 raises the lock to 90 seconds.
    FiveMinutesLockedNinety,
}

impl MonsterCorpses {
    /// The seconds a new monster corpse lies; `None`: the corpse's own.
    #[must_use]
    pub const fn seconds(self) -> Option<f64> {
        match self {
            Self::LootDecaysWithCorpse => None,
            Self::NinetySecondsLootLeftBehind | Self::NinetySecondsLockedThirty => Some(90.0),
            Self::FiveMinutesLockedThirty | Self::FiveMinutesLockedNinety => Some(300.0),
        }
    }

    /// Whether the loot left on a decayed monster corpse stays on the ground.
    #[must_use]
    pub const fn loot_left_behind(self) -> bool {
        matches!(
            self,
            Self::NinetySecondsLootLeftBehind | Self::NinetySecondsLockedThirty
        )
    }

    /// The rot time left below which anyone may loot a monster corpse; `None`: ACE's half life.
    #[must_use]
    pub const fn open_to_all_below(self) -> Option<f64> {
        match self {
            Self::LootDecaysWithCorpse => None,
            Self::NinetySecondsLootLeftBehind => Some(90.0 - 15.0),
            Self::NinetySecondsLockedThirty => Some(90.0 - 30.0),
            Self::FiveMinutesLockedThirty => Some(300.0 - 30.0),
            Self::FiveMinutesLockedNinety => Some(300.0 - 90.0),
        }
    }
}

/// ClassicACE's Infiltration property defaults, without `max_level` (the era's cap) and the data
/// file warning (the era's dats cannot be asked for over the end-of-retail wire).
pub static INFILTRATION_PROPERTY_DEFAULTS: [(&str, bool); 4] = [
    ("corpse_destroy_pyreals", false),
    ("item_dispel", true),
    ("vendor_shop_uses_generator", true),
    ("allow_fast_chug", false),
];

/// The February 2005 skills: exactly the 36 of that era's skill table, which ClassicACE's
/// Infiltration skill list also is: the weapon skills Axe (1) to Unarmed Combat (13) without Sling
/// (8), and none of the 2010-2013 skills (Two Handed Combat, Void Magic, Heavy, Light, Finesse and
/// Missile Weapons, Shield, Dual Wield, Recklessness, Sneak Attack, Dirty Fighting, Summoning).
pub static INFILTRATION_SKILLS: [u32; 36] = [
    1, 2, 3, 4, 5, 6, 7, 9, 10, 11, 12, 13, 14, 15, 16, 18, 19, 20, 21, 22, 23, 24, 27, 28, 29, 30,
    31, 32, 33, 34, 35, 36, 37, 38, 39, 40,
];

/// The February 2005 heritages: Aluvian, Gharu'ndim and Sho.
pub static INFILTRATION_HERITAGES: [u32; 3] = [1, 2, 3];

/// How random loot treats the loot tables' weenies.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LootTables {
    /// ACE's rule: a rolled weenie the world database lacks creates nothing (and is logged as an
    /// error). The end-of-retail world has every weenie the tables name.
    AsTables,
    /// The tables as far as the world database has them: a rolled weenie it lacks is rolled
    /// again, and a mundane add-on it lacks is not dropped. For a world older than the tables.
    PackOnly,
}

/// End of retail: ACE's rules.
pub static EOR: EraRules = EraRules {
    training_skills: None,
    id: EraId::Eor,
    start_positions: StartPositions::FromCharGen,
    account_has_tod: true,
    max_level: None,
    loot: LootTables::AsTables,
    creation_skills: None,
    heritages: None,
    features: EraFeatures::END_OF_RETAIL,
    placements_on_own_land: false,
    names_own_places: false,
    property_defaults: &[],
    long_property_defaults: &[],
    double_property_defaults: &[],
    string_property_defaults: &[],
    formulas: EraFormulas::END_OF_RETAIL,
    starter_gear: StarterGearSet::EndOfRetail,
    welcome_letter: None,
    one_time_drops: &[],
    rares: &[],
    starter_items: &[],
    starter_components: 1,
    loot_rules: LootRules::EndOfRetail,
    loot_amounts: None,
    loot_heritage: LootHeritage::None,
    weapon_defense_bonuses: true,
    calendar: Calendar::SinceRetailClosed,
};

const fn at(area: &'static str, cell: u32, origin: [f32; 3], rotation: [f32; 4]) -> StartPosition {
    StartPosition {
        area,
        cell,
        origin,
        rotation,
    }
}

/// The February 2005 character-generation table's starter areas, the first position of each.
pub static INFILTRATION_TOWNS: [TownStart; 3] = [
    TownStart {
        town: "Holtburg",
        areas: [
            at(
                "Holtburg South",
                0xA9B0_0014,
                [56.065, 94.537, 64.929],
                [0.0, 0.0, -0.170_630_81, -0.985_335_05],
            ),
            at(
                "Holtburg West",
                0xA5B4_002A,
                [125.1, 30.476, 53.467],
                [0.0, 0.0, -0.183_041_99, 0.983_105_1],
            ),
        ],
    },
    TownStart {
        town: "Shoushi",
        areas: [
            at(
                "Shoushi Southeast",
                0xDE51_001D,
                [76.396, 103.326, 16.005],
                [0.0, 0.0, -0.138_058_23, -0.990_424_1],
            ),
            at(
                "Shoushi West",
                0xD655_0023,
                [97.4, 63.8, 52.005],
                [0.0, 0.0, -0.477_158_8, 0.878_817_1],
            ),
        ],
    },
    TownStart {
        town: "Yaraq",
        areas: [
            at(
                "Yaraq North",
                0x7D68_0012,
                [52.204, 37.99, 16.343],
                [0.0, 0.0, -0.942_092_5, 0.335_353_05],
            ),
            at(
                "Yaraq East",
                0x8164_000D,
                [32.599, 103.123, 30.734],
                [0.0, 0.0, -0.382_118_9, -0.924_113_1],
            ),
        ],
    },
];

/// February 2005 (Infiltration).
pub static INFILTRATION: EraRules = EraRules {
    training_skills: None,
    id: EraId::Infiltration,
    start_positions: StartPositions::Towns(&INFILTRATION_TOWNS),
    account_has_tod: false,
    max_level: Some(126),
    loot: LootTables::PackOnly,
    creation_skills: Some(&INFILTRATION_SKILLS),
    heritages: Some(&INFILTRATION_HERITAGES),
    features: EraFeatures::INFILTRATION,
    placements_on_own_land: false,
    // DIVERGE: V458 the maps name the February 2005 world's own towns and landmarks.
    names_own_places: true,
    property_defaults: &INFILTRATION_PROPERTY_DEFAULTS,
    long_property_defaults: &[],
    double_property_defaults: &[],
    string_property_defaults: &[],
    formulas: EraFormulas::INFILTRATION,
    starter_gear: StarterGearSet::Infiltration,
    // The Welcome Letter.
    welcome_letter: Some(1077),
    one_time_drops: &[],
    rares: &[],
    starter_items: &[],
    starter_components: 1,
    loot_rules: LootRules::Infiltration,
    loot_amounts: None,
    loot_heritage: LootHeritage::None,
    weapon_defense_bonuses: true,
    calendar: Calendar::SinceRetailClosed,
};

/// November 1999 (Launch). Skill costs and the experience curves come from the
/// world's dats, so it wants the 1999 set. Random loot is the world base's: an ac1999 world base
/// carries its own generator ([`LootRules::Ac1999`]).
pub static LAUNCH: EraRules = EraRules {
    id: EraId::Launch,
    training_skills: Some(&LAUNCH_SKILLS),
    start_positions: StartPositions::AtCharGenLocation,
    account_has_tod: false,
    max_level: Some(126),
    loot: LootTables::AsTables,
    creation_skills: Some(&LAUNCH_SKILLS),
    heritages: Some(&INFILTRATION_HERITAGES),
    features: EraFeatures::LAUNCH,
    placements_on_own_land: false,
    // DIVERGE: V458 the maps name the 1999 world's own towns and landmarks.
    names_own_places: true,
    // DIVERGE: V506 an item's only requirements in 1999 are the gates on its magic.
    property_defaults: &[("use_wield_requirements", false)],
    long_property_defaults: &[],
    double_property_defaults: &[],
    // DIVERGE: V499 no greeter to send a new character to.
    string_property_defaults: &[("popup_welcome", "")],
    formulas: EraFormulas::LAUNCH,
    starter_gear: StarterGearSet::Launch,
    // The Welcome Letter, in the pack from release.
    welcome_letter: Some(1077),
    one_time_drops: &[],
    rares: &[],
    starter_items: &[],
    starter_components: 1,
    loot_rules: LootRules::Ac1999,
    loot_amounts: None,
    loot_heritage: LootHeritage::None,
    weapon_defense_bonuses: true,
    calendar: Calendar::SinceRetailClosed,
};

/// New Dereth, Emergence. Its rules are the end of retail's, the starting point the era's own are
/// tuned from; its calendar starts at Leafcull 1, 498 P.Y. when the world launches.
pub static NEW_DERETH: EraRules = EraRules {
    training_skills: None,
    id: EraId::NewDereth,
    // DIVERGE: V570 new characters start where the world's own data puts them.
    start_positions: StartPositions::FromWorld,
    account_has_tod: true,
    max_level: None,
    // DIVERGE: V572 the world holds only the classes it copies, so loot rolls what it has.
    loot: LootTables::PackOnly,
    creation_skills: None,
    // DIVERGE: V573 New Dereth's peoples: Aluvian, Gharu'ndim, Sho, Viamontian and Empyrean.
    heritages: Some(&NEW_DERETH_HERITAGES),
    features: EraFeatures::NEW_DERETH,
    // DIVERGE: V569 the world is made for its land: a land that places its own things keeps the
    // world's placements.
    placements_on_own_land: true,
    names_own_places: false,
    property_defaults: &[],
    long_property_defaults: &[],
    double_property_defaults: &[],
    // DIVERGE: V570 no Training Academy, so no greeter to send a new character to.
    string_property_defaults: &[("popup_welcome", "")],
    formulas: EraFormulas::END_OF_RETAIL,
    starter_gear: StarterGearSet::EndOfRetail,
    welcome_letter: None,
    one_time_drops: &[],
    rares: &[],
    starter_items: &[],
    starter_components: 1,
    loot_rules: LootRules::EndOfRetail,
    loot_amounts: None,
    loot_heritage: LootHeritage::None,
    weapon_defense_bonuses: true,
    // DIVERGE: V568 the world's launch is the first day of Leafcull, 498 P.Y.
    calendar: Calendar::FromLaunch {
        at_launch: NEW_DERETH_FIRST_DAY,
    },
};

/// The heritages a New Dereth character may be: Aluvian, Gharu'ndim, Sho, Viamontian and
/// Empyrean.
pub static NEW_DERETH_HERITAGES: [u32; 5] = [1, 2, 3, 4, 9];

/// New Dereth's first day: Leafcull 1, 498 P.Y., from its first moment.
pub const NEW_DERETH_FIRST_DAY: f64 = calendar::day_begins(498, calendar::LEAFCULL);

/// Launch skills, including the original appraisal skills and excluding Salvaging.
pub static LAUNCH_SKILLS: [u32; 35] = [
    1, 2, 3, 4, 5, 6, 7, 9, 10, 11, 12, 13, 14, 15, 16, 18, 19, 20, 21, 22, 23, 24, 27, 28, 29, 30,
    31, 32, 33, 34, 35, 36, 37, 38, 39,
];

impl StartPositions {
    /// The town a starter area named `name` stands for: the town of that name, else the first.
    #[must_use]
    pub fn town(towns: &'static [TownStart], name: &str) -> &'static TownStart {
        towns
            .iter()
            .find(|t| t.town.eq_ignore_ascii_case(name))
            .unwrap_or(&towns[0])
    }

    /// The listed starter area named `name` exactly, when there is one: on the era's own dats the
    /// character-generation table offers the areas themselves ("Holtburg South", ...) rather than
    /// the towns the later table names.
    #[must_use]
    pub fn area(towns: &'static [TownStart], name: &str) -> Option<&'static StartPosition> {
        towns
            .iter()
            .flat_map(|t| t.areas.iter())
            .find(|a| a.area.eq_ignore_ascii_case(name))
    }
}

/// `empyrean.toml` → `[era]`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct EraConfiguration {
    /// The era this world plays; its `world.pack` must have been built for the same era.
    #[serde(rename = "Profile", with = "era_name")]
    pub profile: EraId,
    /// Start the world even when its data files are not the ones its era expects
    /// ([`EraId::expected_dats`]). The server logs the files it found either way.
    #[serde(rename = "AnyDatFiles")]
    pub any_dat_files: bool,
    /// The characters an account may hold, over ACE's 11.
    #[serde(rename = "MaxCharactersPerAccount")]
    pub max_characters_per_account: Option<u32>,
    /// The moment the world launched, in UTC (`2026-12-01T00:00:00Z`), for an era whose calendar
    /// starts at its launch ([`Calendar::FromLaunch`]). Left out, the start the world's pack
    /// carries ([`calendar::WorldCalendar`]).
    #[serde(rename = "LaunchedAt")]
    pub launched_at: Option<String>,
    /// The systems the world turns on or off over its era's table: one key per system, named as
    /// [`EraFeatures::NAMES`] spells it (`Aetheria`, `SpellResearch`, ... in the serde form).
    #[serde(flatten, with = "feature_settings")]
    pub features: EraFeatureOverrides,
}

impl EraConfiguration {
    /// The world's launch, for an era whose calendar starts at it: the operator's `launched_at`,
    /// else the start the world's pack carries, `world`; `None` for an era whose calendar does not.
    ///
    /// # Errors
    /// An era whose calendar starts at the world's launch with neither, or a start that is not a
    /// moment in UTC.
    pub fn launch(
        &self,
        world: Option<&calendar::WorldCalendar>,
    ) -> Result<Option<DotNetDateTime>, String> {
        if !self.profile.rules().calendar.needs_launch() {
            return Ok(None);
        }
        if let Some(text) = self.launched_at.as_deref() {
            return calendar::parse_utc(text)
                .map(Some)
                .map_err(|why| format!("[era] launched_at: {why}"));
        }
        let world = world.ok_or_else(|| {
            format!(
                "a {} world's calendar starts at its launch, and neither its world pack nor empyrean.toml says when: build the pack from a world whose world.toml gives [calendar] starts_at, or give [era] launched_at in empyrean.toml, the moment in UTC (\"2026-12-01T00:00:00Z\")",
                self.profile.name()
            )
        })?;
        world
            .start()
            .map(Some)
            .map_err(|why| format!("the world pack's calendar: {why}"))
    }

    /// The world's rules: the profile's, with the configured systems over its table.
    #[must_use]
    pub fn rules(&self) -> &'static EraRules {
        let rules = self.profile.rules();
        with_features(rules, self.features.apply(rules.features))
    }

    /// Not ACE: the world's rules when its `world.pack` carries rules of its own
    /// ([`crate::world_rules`]): the profile's table, the world's rules over it, then the
    /// configured systems, which win.
    ///
    /// # Errors
    /// A name in the world's rules the server doesn't know.
    pub fn rules_over(
        &self,
        world: Option<&crate::world_rules::WorldRules>,
    ) -> Result<&'static EraRules, String> {
        let rules = match world {
            Some(w) => w.apply(self.profile.rules())?,
            None => self.profile.rules(),
        };
        Ok(with_features(rules, self.features.apply(rules.features)))
    }
}

/// `serde` for the `[era]` system keys: each a bool under its name in `PascalCase`, `null` (or left
/// out) for the profile's value.
pub mod feature_settings {
    use super::{EraFeatureOverrides, EraFeatures};
    use serde::de::{MapAccess, Visitor};
    use serde::ser::SerializeMap;
    use serde::{Deserializer, Serializer};

    /// A system's name in the serde form: `spell_research` is `SpellResearch`.
    #[must_use]
    pub fn key(name: &str) -> String {
        name.split('_')
            .map(|w| {
                let mut c = w.chars();
                c.next()
                    .map(|f| f.to_ascii_uppercase().to_string() + c.as_str())
                    .unwrap_or_default()
            })
            .collect()
    }

    /// The system a serde key names (any case, underscores ignored).
    fn system(key: &str) -> Option<&'static str> {
        let plain = |s: &str| s.replace('_', "").to_ascii_lowercase();
        let k = plain(key);
        EraFeatures::NAMES.iter().copied().find(|n| plain(n) == k)
    }

    /// # Errors
    /// The serializer's.
    pub fn serialize<S: Serializer>(o: &EraFeatureOverrides, s: S) -> Result<S::Ok, S::Error> {
        let mut map = s.serialize_map(Some(EraFeatures::COUNT))?;
        for name in EraFeatures::NAMES {
            map.serialize_entry(&key(name), &o.get(name))?;
        }
        map.end()
    }

    /// # Errors
    /// A system key whose value is not a bool. Keys that are no system's are left alone.
    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<EraFeatureOverrides, D::Error> {
        struct Keys;
        impl<'de> Visitor<'de> for Keys {
            type Value = EraFeatureOverrides;
            fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
                f.write_str("the era's system settings")
            }
            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
                let mut o = EraFeatureOverrides::default();
                while let Some(k) = map.next_key::<String>()? {
                    if let Some(name) = system(&k) {
                        if let Some(on) = map.next_value::<Option<bool>>()? {
                            o.set(name, on);
                        }
                    } else {
                        map.next_value::<serde::de::IgnoredAny>()?;
                    }
                }
                Ok(o)
            }
        }
        d.deserialize_map(Keys)
    }
}

/// `rules` with `features` in place of its own. The same arguments answer the same table, made
/// once for the life of the process.
#[must_use]
pub fn with_features(rules: &'static EraRules, features: EraFeatures) -> &'static EraRules {
    if rules.features == features {
        return rules;
    }
    static MADE: std::sync::Mutex<Vec<&'static EraRules>> = std::sync::Mutex::new(Vec::new());
    let mut made = MADE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let want = EraRules {
        features,
        heritages: heritages_following(rules.heritages, rules.features, features),
        ..*rules
    };
    if let Some(r) = made.iter().find(|r| ***r == want) {
        return r;
    }
    let r: &'static EraRules = Box::leak(Box::new(want));
    made.push(r);
    r
}

/// The heritages a new character may be with `features` (its heritage systems,
/// [`EraFeatures::heritages`]), as rules hold them: `None` for every one the data files have.
#[must_use]
pub fn heritages_of(features: EraFeatures) -> Option<&'static [u32]> {
    static MADE: std::sync::Mutex<Vec<&'static [u32]>> = std::sync::Mutex::new(Vec::new());
    let want = features.heritages()?;
    let mut made = MADE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some(h) = made.iter().find(|h| ***h == *want) {
        return Some(h);
    }
    let h: &'static [u32] = Box::leak(want.into_boxed_slice());
    made.push(h);
    Some(h)
}

/// The heritages of rules whose systems go from `before` to `after`: those of `after` when the
/// rules' heritages are their systems' own, else the rules' own list, which stays.
#[must_use]
pub fn heritages_following(
    heritages: Option<&'static [u32]>,
    before: EraFeatures,
    after: EraFeatures,
) -> Option<&'static [u32]> {
    if heritages == heritages_of(before) {
        heritages_of(after)
    } else {
        heritages
    }
}

/// The configured world's rules: `[era]`, or end of retail before a configuration is loaded.
#[must_use]
pub fn current() -> &'static EraRules {
    crate::config_manager::ConfigManager::try_config().map_or(EraId::Eor.rules(), |c| c.era.rules())
}

#[cfg(test)]
mod tests {
    //! The era table's rules and names.
    //! Divergence: V386 (start positions), V387 (loot), V389 (the Throne of Destiny flag), V392
    //! (creation skills and heritages), V390 (the
    //! level cap)
    use super::*;

    /// Divergence: V471
    #[test]
    fn launch_component_burn_has_no_direct_skill_discount() {
        assert!(!LAUNCH.features.component_burn_skill_discount);
        assert!(INFILTRATION.features.component_burn_skill_discount);
        assert!(EOR.features.component_burn_skill_discount);
    }

    /// Divergence: V469
    #[test]
    fn launch_item_redirection_is_separate_from_item_spell_auras() {
        assert!(!LAUNCH.features.item_enchantment_redirection);
        assert!(INFILTRATION.features.item_enchantment_redirection);
        assert!(EOR.features.item_enchantment_redirection);
        assert!(!INFILTRATION.features.item_spell_auras);
        let mut features = LAUNCH.features;
        features.item_spell_auras = true;
        assert!(
            !with_features(&LAUNCH, features)
                .features
                .item_enchantment_redirection
        );
    }

    /// Divergence: V465
    #[test]
    fn launch_has_no_lifestone_immunity_while_later_eras_keep_it() {
        assert!(!LAUNCH.features.player_corpse_hour_minimum);
        assert!(INFILTRATION.features.player_corpse_hour_minimum);
        assert!(EOR.features.player_corpse_hour_minimum);
        assert!(!LAUNCH.features.lifestone_protection);
        assert!(INFILTRATION.features.lifestone_protection);
        assert!(EOR.features.lifestone_protection);
    }

    /// Divergence: V464
    #[test]
    fn launch_disables_later_original_school_magic_bonuses_independently_of_monster_scaling() {
        assert!(!LAUNCH.features.war_and_life_projectile_criticals);
        assert!(!LAUNCH.features.war_magic_skill_damage_bonus);
        for rules in [&EOR, &INFILTRATION] {
            assert!(rules.features.war_and_life_projectile_criticals);
            assert!(rules.features.war_magic_skill_damage_bonus);
        }
    }

    /// Divergence: V511
    /// Launch's far shots lose up to half their skill, February 2005's a fifth, the end of
    /// retail's nothing.
    #[test]
    fn the_long_range_penalty_is_reduced_by_february_2005_and_gone_at_the_end_of_retail() {
        for (rules, penalty) in [
            (&LAUNCH, LongRangePenalty::HalfAtReach),
            (&INFILTRATION, LongRangePenalty::Reduced),
            (&EOR, LongRangePenalty::None),
        ] {
            assert_eq!(rules.formulas.long_range_missile_penalty, penalty);
        }
    }

    /// Divergence: V-magic-criticals-by-month, V-skill-bonus-of-damage-rolled
    /// A Launch world that turns magic criticals on starts with August 2002's; February 2005 plays
    /// July 2004's, which are ACE's. The skill bonus is of the damage rolled in both.
    #[test]
    fn launch_has_the_first_magic_criticals_and_february_2005_the_last() {
        for (rules, criticals, rolled) in [
            (&LAUNCH, MagicCriticals::TwoPercent, true),
            (&INFILTRATION, MagicCriticals::EndOfRetail, true),
            (&EOR, MagicCriticals::EndOfRetail, false),
        ] {
            assert_eq!(rules.formulas.magic_criticals, criticals);
            assert_eq!(rules.formulas.skill_bonus_of_damage_rolled, rolled);
            assert!(!rules.formulas.streaks_skip_windup);
        }
    }

    /// Divergence: V512, V513, V514
    /// The spell fixes taken from ac1999 are Launch's alone.
    #[test]
    fn only_launch_plays_the_early_spell_fixes() {
        assert!(LAUNCH.formulas.early_2000_spell_fixes);
        for rules in [&EOR, &INFILTRATION] {
            assert!(!rules.formulas.early_2000_spell_fixes);
        }
    }

    /// Divergence: V-drain-resistance-after-cap
    /// The end of retail and New Dereth count a drain's resistance after its cap; the earlier
    /// eras before it.
    #[test]
    fn the_end_of_retail_and_new_dereth_count_drain_resistance_after_the_cap() {
        for era in EraId::ALL {
            assert_eq!(
                era.rules().formulas.drain_resistance_after_cap,
                matches!(era, EraId::Eor | EraId::NewDereth),
                "{era:?}"
            );
        }
    }

    /// Divergence: V515
    /// Only Launch throws by Strength and weight.
    #[test]
    fn only_launch_throws_by_strength_and_weight() {
        assert!(LAUNCH.formulas.thrown_reach_by_strength);
        for rules in [&EOR, &INFILTRATION] {
            assert!(!rules.formulas.thrown_reach_by_strength);
        }
    }

    /// Divergence: V568, V569, V570, V572, V573
    /// New Dereth plays the end of retail's rules, with a pack code and a calendar of its own,
    /// whose world names its launch; its starts, loot, heritages and placements are its own, and
    /// its weapon skills are the end of retail's consolidated ones.
    #[test]
    fn new_dereth_starts_from_the_end_of_retails_rules_with_its_own_calendar() {
        assert_eq!(EraId::parse("NewDereth"), Some(EraId::NewDereth));
        assert_eq!(EraId::NewDereth.pack_code(), 3);
        assert_eq!(EraId::from_pack_code(3), Some(EraId::NewDereth));
        let rules = EraId::NewDereth.rules();
        assert_eq!(
            EraRules {
                id: EraId::Eor,
                calendar: Calendar::SinceRetailClosed,
                start_positions: StartPositions::FromCharGen,
                loot: LootTables::AsTables,
                features: EraFeatures::END_OF_RETAIL,
                placements_on_own_land: false,
                heritages: None,
                string_property_defaults: &[],
                ..*rules
            },
            EOR
        );
        assert_eq!(rules.heritages, Some(&[1, 2, 3, 4, 9][..]));
        assert_eq!(rules.string_property_defaults, &[("popup_welcome", "")]);
        assert_eq!(rules.start_positions, StartPositions::FromWorld);
        assert_eq!(rules.loot, LootTables::PackOnly);
        assert!(rules.placements_on_own_land);
        assert!(rules.features.consolidated_weapon_skills);
        assert_eq!(rules.features, EraId::NewDereth.features());
        // Its systems are the end of retail's; only the later heritages differ.
        for name in EraFeatures::NAMES {
            if !name.starts_with("heritage_") {
                assert_eq!(
                    rules.features.get(name),
                    EraFeatures::END_OF_RETAIL.get(name),
                    "{name}"
                );
            }
        }
        assert_eq!(
            rules.calendar,
            Calendar::FromLaunch {
                at_launch: NEW_DERETH_FIRST_DAY
            }
        );
        for era in [EraId::Eor, EraId::Infiltration, EraId::Launch] {
            assert_eq!(era.rules().calendar, Calendar::SinceRetailClosed);
        }

        let mut c = EraConfiguration {
            profile: EraId::NewDereth,
            ..EraConfiguration::default()
        };
        let e = c.launch(None).unwrap_err();
        assert!(e.contains("give [era] launched_at"), "{e}");
        assert!(e.contains("world.toml gives [calendar] starts_at"), "{e}");
        c.launched_at = Some("2026-12-01T18:00:00Z".into());
        assert_eq!(
            c.launch(None),
            Ok(Some(DotNetDateTime::new_hms(2026, 12, 1, 18, 0, 0)))
        );
        c.launched_at = Some("2026-02-30".into());
        assert!(c
            .launch(None)
            .unwrap_err()
            .contains("is not a moment in UTC"));
        // An era on ACE's calendar takes no launch, and ignores one given.
        c.profile = EraId::Eor;
        assert_eq!(c.launch(None), Ok(None));
    }

    /// Divergence: V458
    /// The February 2005 and 1999 worlds' towns and landmarks are the world's own names for the
    /// maps; the end of retail's and New Dereth's are not.
    #[test]
    fn infiltration_and_launch_name_their_own_places_and_the_end_of_retail_does_not() {
        assert!(INFILTRATION.names_own_places);
        assert!(LAUNCH.names_own_places);
        assert!(!EOR.names_own_places);
        assert!(!NEW_DERETH.names_own_places);
    }

    /// Divergence: V516
    /// Only Launch flies missiles by distance at 0.9 and 1.25.
    #[test]
    fn only_launch_flies_missiles_by_distance() {
        assert!(LAUNCH.formulas.missile_flight_by_distance);
        for rules in [&EOR, &INFILTRATION] {
            assert!(!rules.formulas.missile_flight_by_distance);
        }
    }

    /// Divergence: V517
    /// Only Launch charges a missile by its weapon.
    #[test]
    fn only_launch_charges_a_missile_by_its_weapon() {
        assert!(LAUNCH.formulas.missile_stamina_by_weapon);
        for rules in [&EOR, &INFILTRATION] {
            assert!(!rules.formulas.missile_stamina_by_weapon);
        }
    }

    /// Divergence: V518
    /// Only Launch scatters a shot with little skill behind it.
    #[test]
    fn only_launch_scatters_a_missile() {
        assert!(LAUNCH.formulas.missile_scatter);
        for rules in [&EOR, &INFILTRATION] {
            assert!(!rules.formulas.missile_scatter);
        }
    }

    /// Divergence: V473, V474, V475, V476
    /// Launch names every formula it plays rather than taking the end of retail's, and keeps
    /// ACE's where no period source gives the launch value.
    #[test]
    fn launch_plays_its_own_dated_formulas() {
        let f = LAUNCH.formulas;
        assert_eq!(f, EraFormulas::LAUNCH);
        assert!(f.older_melee_damage && !f.daggers_use_coordination);
        assert_eq!(f.death_items_level_divisor, 10);
        assert!(!f.death_loss_exemptions);
        assert!(f.slippery_items_count_toward_loss);
        assert_eq!(f.player_corpse_limit, Some(2));
        assert_eq!(f.monster_corpses.seconds(), Some(90.0));
        assert!(f.monster_corpses.loot_left_behind());
        assert_eq!(f.monster_corpses.open_to_all_below(), Some(75.0));
        assert!(!f.empty_corpses_rot_early);
        let eor = EraFormulas::END_OF_RETAIL;
        assert_eq!(
            f.multiplicative_weapon_speed,
            eor.multiplicative_weapon_speed
        );
        for later in [eor, EraFormulas::INFILTRATION] {
            assert!(later.daggers_use_coordination);
            assert!(later.death_loss_exemptions && later.empty_corpses_rot_early);
            assert!(!later.slippery_items_count_toward_loss);
            assert_eq!(later.player_corpse_limit, None);
            assert_eq!(later.monster_corpses, MonsterCorpses::LootDecaysWithCorpse);
            assert_eq!(later.monster_corpses.seconds(), None);
        }
    }

    /// Divergence: V461
    #[test]
    fn launch_has_its_caps_skills_heritages_and_none_of_the_later_actions() {
        assert!(EraId::Launch < EraId::Infiltration);
        assert_eq!(EraId::Launch.pack_code(), 2);
        assert_eq!(EraId::Infiltration.pack_code(), 1);
        assert_eq!(EraId::Eor.pack_code(), 0);
        assert_eq!(LAUNCH.max_level, Some(126));
        assert_eq!(LAUNCH.creation_skills, Some(&LAUNCH_SKILLS[..]));
        assert_eq!(LAUNCH.heritages, Some(&[1, 2, 3][..]));
        assert_eq!(LAUNCH.training_skills, LAUNCH.creation_skills);
        assert!(!LAUNCH_SKILLS.contains(&40));
        let later_actions = |f: EraFeatures| {
            [
                f.creation_credit_carry_over,
                f.skill_alteration,
                f.augmentations,
                f.pk_lite,
                f.marketplace_recall,
                f.lifestone_recall,
                f.pk_arena_recalls,
            ]
        };
        assert_eq!(later_actions(LAUNCH.features), [false; 7]);
        assert_eq!(LAUNCH.loot_rules, LootRules::Ac1999);
        assert_eq!(LAUNCH.starter_gear, StarterGearSet::Launch);
        assert_eq!(LAUNCH.formulas.vitae, VitaeRecovery::BeforeThroneOfDestiny);
        assert_eq!(LAUNCH.formulas.total_xp_cap, Some(4_294_967_295));
        assert_eq!(LAUNCH.features, EraFeatures::LAUNCH);
        assert_eq!(later_actions(EOR.features), [true; 7]);
        // February 2005 has no gems, which came in July 2005, nor arena recalls, January 2006.
        assert_eq!(
            later_actions(INFILTRATION.features),
            [true, true, false, true, true, true, false]
        );
        for rules in [&EOR, &INFILTRATION] {
            assert_eq!(rules.training_skills, None);
        }
    }

    /// Divergence: V461
    /// A Launch world's `[era]` keys turn the later actions and rules on one by one, as they turn
    /// systems on.
    #[test]
    fn launch_configuration_turns_later_actions_and_rules_on_one_by_one() {
        let c: EraConfiguration = serde_json::from_str(
            r#"{"Profile":"launch","Trade":true,"MarketplaceRecall":true,"WarMagicSkillDamageBonus":true}"#,
        )
        .unwrap();
        assert_eq!(c.profile, EraId::Launch);
        let f = c.rules().features;
        assert!(f.trade && f.marketplace_recall && f.war_magic_skill_damage_bonus);
        assert!(!f.pk_lite && !f.lifestone_recall && !f.war_and_life_projectile_criticals);
        assert_eq!(
            c.rules().formulas,
            LAUNCH.formulas,
            "the rest is the profile's"
        );
        assert_eq!(
            serde_json::from_str::<EraConfiguration>(&serde_json::to_string(&c).unwrap()).unwrap(),
            c
        );
    }

    #[test]
    fn every_era_round_trips_its_name_and_pack_code() {
        for e in EraId::ALL {
            assert_eq!(EraId::parse(e.name()), Some(e));
            assert_eq!(EraId::from_pack_code(e.pack_code()), Some(e));
            assert_eq!(e.rules().id, e);
        }
        assert_eq!(EraId::parse("INFILTRATION"), Some(EraId::Infiltration));
        assert_eq!(EraId::parse("tod"), None);
        assert_eq!(EraId::from_pack_code(7), None);
        assert_eq!(EraId::default(), EraId::Eor);
        assert_eq!(EraId::Eor.pack_code(), 0);
    }

    /// Divergence: V392
    #[test]
    fn infiltration_creation_rules_are_the_february_2005_tables() {
        let skills = INFILTRATION.creation_skills.expect("a skill set");
        assert_eq!(skills.len(), 36);
        assert!(skills.windows(2).all(|w| w[0] < w[1]));
        for old in [1, 2, 3, 4, 5, 9, 10, 11, 12, 13, 40] {
            assert!(skills.contains(&old), "{old}");
        }
        for later in [
            8, 17, 25, 26, 41, 42, 43, 44, 45, 46, 47, 48, 49, 50, 51, 52, 53, 54,
        ] {
            assert!(!skills.contains(&later), "{later}");
        }
        assert_eq!(INFILTRATION.heritages, Some(&[1, 2, 3][..]));
        assert_eq!((EOR.creation_skills, EOR.heritages), (None, None));
    }

    #[test]
    fn eras_order_as_retail_history() {
        assert!(EraId::Infiltration < EraId::Eor);
    }

    #[test]
    fn end_of_retail_is_aces_rules() {
        assert_eq!(EOR.start_positions, StartPositions::FromCharGen);
        assert!(EOR.account_has_tod);
        assert_eq!(EOR.max_level, None);
        assert_eq!(EOR.loot, LootTables::AsTables);
    }

    #[test]
    fn infiltration_starts_outdoors_by_town_and_caps_at_126() {
        let StartPositions::Towns(towns) = INFILTRATION.start_positions else {
            panic!("listed towns");
        };
        let landblocks = |t: &TownStart| t.areas.map(|a| a.cell >> 16);
        assert_eq!(
            landblocks(StartPositions::town(towns, "Holtburg")),
            [0xA9B0, 0xA5B4]
        );
        assert_eq!(
            landblocks(StartPositions::town(towns, "shoushi")),
            [0xDE51, 0xD655]
        );
        assert_eq!(
            landblocks(StartPositions::town(towns, "Yaraq")),
            [0x7D68, 0x8164]
        );
        // Sanamar, the Olthoi lair and anything else start in Holtburg.
        assert_eq!(StartPositions::town(towns, "Sanamar").town, "Holtburg");
        assert_eq!(StartPositions::town(towns, "OlthoiLair").town, "Holtburg");
        for t in towns {
            for a in t.areas {
                let low = a.cell & 0xFFFF;
                assert!((1..=64).contains(&low), "{} is an outdoor cell", a.area);
                let [x, y, z, w] = a.rotation;
                let norm = (x * x + y * y + z * z + w * w).sqrt();
                assert!(
                    (norm - 1.0).abs() < 1e-4,
                    "{} rotation is a unit quaternion",
                    a.area
                );
            }
        }
        assert!(!INFILTRATION.account_has_tod);
        assert_eq!(INFILTRATION.max_level, Some(126));
        assert_eq!(INFILTRATION.loot, LootTables::PackOnly);
    }

    #[test]
    fn the_era_configuration_reads_the_era_names() {
        let c: EraConfiguration = serde_json::from_str(r#"{"Profile":"infiltration"}"#).unwrap();
        assert_eq!(c.profile, EraId::Infiltration);
        let c: EraConfiguration = serde_json::from_str("{}").unwrap();
        assert_eq!(c.profile, EraId::Eor);
        assert!(serde_json::from_str::<EraConfiguration>(r#"{"Profile":"tod"}"#).is_err());
    }

    /// Divergence: V418
    /// A world's `[era]` system keys replace its profile's values, and the rules it plays are the
    /// profile's with them.
    #[test]
    fn the_era_configuration_turns_systems_on_and_off_over_the_profile() {
        let c: EraConfiguration = serde_json::from_str(
            r#"{"Profile":"infiltration","Aetheria":true,"Trade":false,"SpellResearch":false}"#,
        )
        .unwrap();
        assert_eq!(c.features.get("aetheria"), Some(true));
        assert_eq!(c.features.get("spell_research"), Some(false));
        let r = c.rules();
        assert_eq!(r.id, EraId::Infiltration);
        assert!(r.features.aetheria && !r.features.trade && r.features.housing);
        assert_eq!(r.max_level, Some(126), "the rest is the profile's");
        assert!(std::ptr::eq(r, c.rules()), "made once");
        let back: EraConfiguration =
            serde_json::from_str(&serde_json::to_string(&c).unwrap()).unwrap();
        assert_eq!(back, c);
        // No settings: the profile's own table.
        let c: EraConfiguration = serde_json::from_str(r#"{"Profile":"infiltration"}"#).unwrap();
        assert!(std::ptr::eq(c.rules(), &INFILTRATION));
        assert!(serde_json::from_str::<EraConfiguration>(r#"{"Chess":"no"}"#).is_err());
        assert_eq!(
            feature_settings::key("pre_order_items_and_rares"),
            "PreOrderItemsAndRares"
        );
    }

    /// Divergence: V392
    ///
    /// Each era's heritages are its systems' own; a world turning a heritage system on or off
    /// offers that heritage or not, and a world naming its heritages keeps its list whatever its
    /// systems say.
    #[test]
    fn an_eras_heritages_follow_its_heritage_systems_unless_the_world_names_its_own() {
        for era in EraId::ALL {
            let rules = era.rules();
            assert_eq!(rules.heritages, heritages_of(rules.features), "{era}");
        }
        let c: EraConfiguration =
            serde_json::from_str(r#"{"Profile":"infiltration","HeritageViamontian":true}"#)
                .unwrap();
        assert_eq!(c.rules().heritages, Some(&[1, 2, 3, 4][..]));
        let c: EraConfiguration =
            serde_json::from_str(r#"{"Profile":"newdereth","HeritageEmpyrean":false}"#).unwrap();
        assert_eq!(c.rules().heritages, Some(&[1, 2, 3, 4][..]));
        let c: EraConfiguration = serde_json::from_str(
            r#"{"Profile":"eor","HeritageOlthoi":false,"HeritageOlthoiSpitter":false}"#,
        )
        .unwrap();
        assert_eq!(
            c.rules().heritages,
            Some(&[1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11][..])
        );
        let world = crate::world_rules::WorldRules {
            heritages: Some(crate::world_rules::Allowed::Only(vec![1, 2])),
            ..Default::default()
        };
        let c: EraConfiguration =
            serde_json::from_str(r#"{"Profile":"newdereth","HeritageLugian":true}"#).unwrap();
        let r = c.rules_over(Some(&world)).unwrap();
        assert!(r.features.heritage_lugian);
        assert_eq!(r.heritages, Some(&[1, 2][..]), "the world's own list stays");
        let world = crate::world_rules::WorldRules {
            features: [("heritage_viamontian".to_owned(), false)].into(),
            ..Default::default()
        };
        let r = c.rules_over(Some(&world)).unwrap();
        assert_eq!(r.heritages, Some(&[1, 2, 3, 8, 9][..]));
    }
}
