//! Not ACE (V574): a world's own rules, from its world repository's `[[rules]]` row, carried in
//! its `world.pack`.
//!
//! The rules a world plays are built in three steps: its era's table ([`crate::era::EraRules`],
//! the `[era] profile`), then the world's rules over it ([`WorldRules::apply`]), then the
//! operator's `[era]` system keys, which win ([`crate::era::EraConfiguration::rules_over`]). A
//! field the world leaves out is the era's.
//!
//! The pack holds the rules as numbers (a skill's, a heritage's); the world repository's row names
//! them, and `empyrean-world-db` turns one into the other.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::era::{
    with_features, EraFeatureOverrides, EraFeatures, EraFormulas, EraRules, LongRangePenalty,
    LootAmounts, LootHeritage, LootRules, LootTables, MagicCriticals, MonsterCorpses,
    PkBattleRecalls, PkLogoff, StartPositions, StarterGearSet, VitaeRecovery,
};

/// What a world's rules say, each field the era's when left out.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct WorldRules {
    /// The highest level a character can reach.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_level: Option<u32>,
    /// Where new characters start.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub start: Option<Start>,
    /// Whether accounts own Throne of Destiny, as the character list tells the client.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub account_has_tod: Option<bool>,
    /// How random loot treats a weenie the loot tables name and the world lacks.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub loot: Option<Loot>,
    /// Which loot tables and mutation scripts random loot is made with.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub loot_rules: Option<LootSet>,
    /// Whose amounts of random loot drop: how many items and pyreals, and what armor is worth.
    /// Those of `loot_rules` where it isn't said.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub loot_amounts: Option<LootAmountSet>,
    /// What becomes of the magic loot the world's `loot_heritage` rows say is for one heritage.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub loot_heritage: Option<LootHeritageSet>,
    /// Whether random weapons can have missile and magic defense bonuses, and casters melee
    /// defense.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub weapon_defense_bonuses: Option<bool>,
    /// The items and spells a new character is given.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub starter_gear: Option<GearSet>,
    /// The world is made for a land that places its own things.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub placements_on_own_land: Option<bool>,
    /// The letter a first login opens (a weenie class), in place of the welcome popup.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub welcome_letter: Option<u32>,
    /// Item classes awarded once per shard by creatures' death create lists.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub one_time_drops: Vec<u32>,
    /// The classes a rare of each tier (1 to 6) is picked from. A tier left out keeps the
    /// server's own list; one with no classes drops nothing.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub rares: BTreeMap<u8, Vec<u32>>,
    /// Replace the starter table's items for each matching skill and heritage. Spells stay.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub starter_items: Vec<StarterGrant>,
    /// How many of each component its first spells need a new character of Launch's kit is given.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub starter_components: Option<u32>,
    /// The skills a new character may train or specialize.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub creation_skills: Option<Allowed>,
    /// The skills a character may train after creation.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub training_skills: Option<Allowed>,
    /// The heritages a new character may be.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub heritages: Option<Allowed>,
    /// The world's systems, by name ([`EraFeatures::NAMES`]).
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub features: BTreeMap<String, bool>,
    /// The era's formula settings, by name ([`FORMULAS`]).
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub formulas: BTreeMap<String, Setting>,
    /// Defaults of the server's properties; a value the operator has set still wins.
    #[serde(skip_serializing_if = "Properties::is_empty")]
    pub properties: Properties,
}

/// An item given to a new character trained or specialized in a skill.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StarterGrant {
    pub skill: u16,
    /// Omitted for an item shared by all heritages.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub heritage: Option<u16>,
    pub class: u32,
    #[serde(default = "one")]
    pub count: u16,
}

fn one() -> u16 {
    1
}

/// Where new characters start.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Start {
    /// At the character-creation table's starter area the player chose.
    #[serde(rename = "chargen")]
    CharGen,
    /// At the world's points of interest named `Start: <area>`.
    #[serde(rename = "world")]
    World,
}

/// How random loot treats a weenie the world lacks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Loot {
    /// As the tables say.
    #[serde(rename = "tables")]
    Tables,
    /// Only what the world holds.
    #[serde(rename = "pack-only")]
    PackOnly,
}

/// The loot tables random loot is made with.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum LootSet {
    #[serde(rename = "eor")]
    EndOfRetail,
    #[serde(rename = "infiltration")]
    Infiltration,
    #[serde(rename = "ac1999")]
    Ac1999,
}

/// Whose amounts of random loot drop. Launch's are its own generator's alone.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum LootAmountSet {
    #[serde(rename = "eor")]
    EndOfRetail,
    #[serde(rename = "infiltration")]
    Infiltration,
}

/// What becomes of the magic loot a world's rows say is for one heritage.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum LootHeritageSet {
    /// Nothing: no loot rolls for it.
    #[serde(rename = "none")]
    None,
    /// Only a character of the heritage can use its magic, for less Arcane Lore.
    #[serde(rename = "requirement")]
    Requirement,
    /// It asks for as much less Arcane Lore, and for no heritage.
    #[serde(rename = "exceptional")]
    Exceptional,
}

/// The starter gear new characters are given.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum GearSet {
    #[serde(rename = "eor")]
    EndOfRetail,
    #[serde(rename = "infiltration")]
    Infiltration,
    #[serde(rename = "launch")]
    Launch,
}

/// Which of a kind a world allows: all the data files have, or only these.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Allowed {
    /// Every one the data files have.
    #[serde(rename = "all")]
    All,
    /// Only these, by number.
    #[serde(rename = "only")]
    Only(Vec<u32>),
}

/// A formula setting's value: a switch, a number, a name (of a choice), or none.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Setting {
    Switch(bool),
    Number(i64),
    Name(String),
}

/// The server properties' defaults a world sets.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Properties {
    pub bool: BTreeMap<String, bool>,
    pub long: BTreeMap<String, i64>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub double: BTreeMap<String, f64>,
    pub string: BTreeMap<String, String>,
}

impl Properties {
    /// Whether no property is set.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.bool.is_empty()
            && self.long.is_empty()
            && self.double.is_empty()
            && self.string.is_empty()
    }
}

/// The formula settings a world can set, by name.
pub const FORMULAS: &[&str] = &[
    "vitae",
    "multiplicative_weapon_speed",
    "older_melee_damage",
    "daggers_use_coordination",
    "physical_hits_skip_innate_resistance",
    "kill_xp_from_level",
    "shields_without_skill",
    "death_items_level_divisor",
    "death_loss_exemptions",
    "slippery_items_count_toward_loss",
    "player_corpse_limit",
    "monster_corpses",
    "empty_corpses_rot_early",
    "unassigned_xp_cap",
    "total_xp_cap",
    "specialization_credit_limit",
    "long_range_missile_penalty",
    "thrown_reach_by_strength",
    "missile_flight_by_distance",
    "missile_stamina_by_weapon",
    "missile_scatter",
    "early_2000_spell_fixes",
    "magic_criticals",
    "skill_bonus_of_damage_rolled",
    "streaks_skip_windup",
    "natural_resistances_resist_hollow",
    "drain_resistance_is_for_health",
    "first_tinkering_effects",
    "moonstone_mana",
    "drain_resistance_after_cap",
    "health_regeneration_percent",
    "stamina_regeneration_percent",
    "people_keep_unwanted_items",
    "thrown_weapons_exclude_shields",
    "nine_fellows_share_thirty",
    "spells_miss_slayer_bonus",
    "fellowship_shares_far",
    "fellowship_rewards_by_distance",
    "chain_passup",
    "mansion_owners_may_swear",
    "untrained_evades_save_stamina",
    "banes_without_ceiling",
    "resisted_spells_train",
    "mansion_recall_skips_villas",
    "missile_speed_penalty_percent",
    "pk_logoff",
    "pk_battle_recalls",
];

fn leak<T>(v: Vec<T>) -> &'static [T] {
    Box::leak(v.into_boxed_slice())
}

fn leak_str(s: &str) -> &'static str {
    Box::leak(s.to_owned().into_boxed_str())
}

/// The formula setting `name` as `f` has it, in the form a world's rules write it; `None` for a
/// name that is no setting's.
#[must_use]
pub fn formula(f: &EraFormulas, name: &str) -> Option<Setting> {
    let limit = |n: Option<i64>| n.map_or(Setting::Switch(false), Setting::Number);
    Some(match name {
        "vitae" => Setting::Name(
            match f.vitae {
                VitaeRecovery::EndOfRetail => "eor",
                VitaeRecovery::BeforeThroneOfDestiny => "before-tod",
            }
            .into(),
        ),
        "monster_corpses" => Setting::Name(
            match f.monster_corpses {
                MonsterCorpses::LootDecaysWithCorpse => "eor",
                MonsterCorpses::NinetySecondsLootLeftBehind => "ninety-seconds",
                MonsterCorpses::NinetySecondsLockedThirty => "ninety-seconds-lock-30",
                MonsterCorpses::FiveMinutesLockedThirty => "five-minutes-lock-30",
                MonsterCorpses::FiveMinutesLockedNinety => "five-minutes-lock-90",
            }
            .into(),
        ),
        "multiplicative_weapon_speed" => Setting::Switch(f.multiplicative_weapon_speed),
        "older_melee_damage" => Setting::Switch(f.older_melee_damage),
        "daggers_use_coordination" => Setting::Switch(f.daggers_use_coordination),
        "physical_hits_skip_innate_resistance" => {
            Setting::Switch(f.physical_hits_skip_innate_resistance)
        }
        "kill_xp_from_level" => Setting::Switch(f.kill_xp_from_level),
        "shields_without_skill" => Setting::Switch(f.shields_without_skill),
        "death_items_level_divisor" => Setting::Number(i64::from(f.death_items_level_divisor)),
        "death_loss_exemptions" => Setting::Switch(f.death_loss_exemptions),
        "slippery_items_count_toward_loss" => Setting::Switch(f.slippery_items_count_toward_loss),
        "player_corpse_limit" => limit(f.player_corpse_limit.map(i64::from)),
        "empty_corpses_rot_early" => Setting::Switch(f.empty_corpses_rot_early),
        "unassigned_xp_cap" => limit(f.unassigned_xp_cap),
        "total_xp_cap" => limit(f.total_xp_cap),
        "specialization_credit_limit" => Setting::Number(i64::from(f.specialization_credit_limit)),
        "long_range_missile_penalty" => Setting::Name(
            match f.long_range_missile_penalty {
                LongRangePenalty::None => "none",
                LongRangePenalty::HalfAtReach => "launch",
                LongRangePenalty::Reduced => "reduced",
            }
            .into(),
        ),
        "thrown_reach_by_strength" => Setting::Switch(f.thrown_reach_by_strength),
        "missile_flight_by_distance" => Setting::Switch(f.missile_flight_by_distance),
        "missile_stamina_by_weapon" => Setting::Switch(f.missile_stamina_by_weapon),
        "missile_scatter" => Setting::Switch(f.missile_scatter),
        "early_2000_spell_fixes" => Setting::Switch(f.early_2000_spell_fixes),
        "magic_criticals" => Setting::Name(
            match f.magic_criticals {
                MagicCriticals::EndOfRetail => "eor",
                MagicCriticals::TwoPercent => "two-percent",
                MagicCriticals::FivePercent => "five-percent",
            }
            .into(),
        ),
        "skill_bonus_of_damage_rolled" => Setting::Switch(f.skill_bonus_of_damage_rolled),
        "streaks_skip_windup" => Setting::Switch(f.streaks_skip_windup),
        "natural_resistances_resist_hollow" => Setting::Switch(f.natural_resistances_resist_hollow),
        "drain_resistance_is_for_health" => Setting::Switch(f.drain_resistance_is_for_health),
        "first_tinkering_effects" => Setting::Switch(f.first_tinkering_effects),
        "moonstone_mana" => Setting::Number(i64::from(f.moonstone_mana)),
        "drain_resistance_after_cap" => Setting::Switch(f.drain_resistance_after_cap),
        "health_regeneration_percent" => Setting::Number(i64::from(f.health_regeneration_percent)),
        "stamina_regeneration_percent" => {
            Setting::Number(i64::from(f.stamina_regeneration_percent))
        }
        "people_keep_unwanted_items" => Setting::Switch(f.people_keep_unwanted_items),
        "thrown_weapons_exclude_shields" => Setting::Switch(f.thrown_weapons_exclude_shields),
        "nine_fellows_share_thirty" => Setting::Switch(f.nine_fellows_share_thirty),
        "spells_miss_slayer_bonus" => Setting::Switch(f.spells_miss_slayer_bonus),
        "fellowship_shares_far" => Setting::Switch(f.fellowship_shares_far),
        "fellowship_rewards_by_distance" => Setting::Switch(f.fellowship_rewards_by_distance),
        "chain_passup" => Setting::Switch(f.chain_passup),
        "mansion_owners_may_swear" => Setting::Switch(f.mansion_owners_may_swear),
        "untrained_evades_save_stamina" => Setting::Switch(f.untrained_evades_save_stamina),
        "banes_without_ceiling" => Setting::Switch(f.banes_without_ceiling),
        "resisted_spells_train" => Setting::Switch(f.resisted_spells_train),
        "mansion_recall_skips_villas" => Setting::Switch(f.mansion_recall_skips_villas),
        "missile_speed_penalty_percent" => {
            Setting::Number(i64::from(f.missile_speed_penalty_percent))
        }
        "pk_logoff" => Setting::Name(
            match f.pk_logoff {
                PkLogoff::DelayedAfterBattle => "after-battle",
                PkLogoff::AlwaysDelayed => "always",
                PkLogoff::Undelayed => "none",
            }
            .into(),
        ),
        "pk_battle_recalls" => Setting::Name(
            match f.pk_battle_recalls {
                PkBattleRecalls::Blocked => "blocked",
                PkBattleRecalls::CommandsOpen => "commands-open",
                PkBattleRecalls::Open => "open",
            }
            .into(),
        ),
        _ => return None,
    })
}

/// `formulas` with the setting `name` set to `v`.
fn set_formula(f: &mut EraFormulas, name: &str, v: &Setting) -> Result<(), String> {
    let bad = || format!("formula {name}: {v:?} is not a value it takes");
    let switch = |v: &Setting| match v {
        Setting::Switch(b) => Ok(*b),
        _ => Err(bad()),
    };
    let number = |v: &Setting| match v {
        Setting::Number(n) => Ok(*n),
        _ => Err(bad()),
    };
    // A limit: a number, or `false` for none.
    let limit = |v: &Setting| match v {
        Setting::Number(n) => Ok(Some(*n)),
        Setting::Switch(false) => Ok(None),
        _ => Err(bad()),
    };
    match name {
        "vitae" => {
            f.vitae = match v {
                Setting::Name(n) if n == "eor" => VitaeRecovery::EndOfRetail,
                Setting::Name(n) if n == "before-tod" => VitaeRecovery::BeforeThroneOfDestiny,
                _ => {
                    return Err(format!(
                        "formula vitae is \"eor\" or \"before-tod\", not {v:?}"
                    ))
                }
            }
        }
        "monster_corpses" => {
            f.monster_corpses = match v {
                Setting::Name(n) if n == "eor" => MonsterCorpses::LootDecaysWithCorpse,
                Setting::Name(n) if n == "ninety-seconds" => {
                    MonsterCorpses::NinetySecondsLootLeftBehind
                }
                Setting::Name(n) if n == "ninety-seconds-lock-30" => {
                    MonsterCorpses::NinetySecondsLockedThirty
                }
                Setting::Name(n) if n == "five-minutes-lock-30" => {
                    MonsterCorpses::FiveMinutesLockedThirty
                }
                Setting::Name(n) if n == "five-minutes-lock-90" => {
                    MonsterCorpses::FiveMinutesLockedNinety
                }
                _ => {
                    return Err(format!(
                        "formula monster_corpses expects \"eor\", \"ninety-seconds\", \
                         \"ninety-seconds-lock-30\", \"five-minutes-lock-30\" or \
                         \"five-minutes-lock-90\", got {v:?}"
                    ))
                }
            }
        }
        "multiplicative_weapon_speed" => f.multiplicative_weapon_speed = switch(v)?,
        "older_melee_damage" => f.older_melee_damage = switch(v)?,
        "daggers_use_coordination" => f.daggers_use_coordination = switch(v)?,
        "physical_hits_skip_innate_resistance" => {
            f.physical_hits_skip_innate_resistance = switch(v)?;
        }
        "kill_xp_from_level" => f.kill_xp_from_level = switch(v)?,
        "shields_without_skill" => f.shields_without_skill = switch(v)?,
        "death_items_level_divisor" => {
            f.death_items_level_divisor = i32::try_from(number(v)?).map_err(|_| bad())?;
        }
        "death_loss_exemptions" => f.death_loss_exemptions = switch(v)?,
        "slippery_items_count_toward_loss" => f.slippery_items_count_toward_loss = switch(v)?,
        "player_corpse_limit" => {
            f.player_corpse_limit = limit(v)?
                .map(|n| u32::try_from(n).map_err(|_| bad()))
                .transpose()?;
        }
        "empty_corpses_rot_early" => f.empty_corpses_rot_early = switch(v)?,
        "unassigned_xp_cap" => f.unassigned_xp_cap = limit(v)?,
        "total_xp_cap" => f.total_xp_cap = limit(v)?,
        "specialization_credit_limit" => {
            let n = i32::try_from(number(v)?).map_err(|_| bad())?;
            if n < 0 {
                return Err(bad());
            }
            f.specialization_credit_limit = n;
        }
        "long_range_missile_penalty" => {
            f.long_range_missile_penalty = match v {
                Setting::Name(n) if n == "none" => LongRangePenalty::None,
                Setting::Name(n) if n == "launch" => LongRangePenalty::HalfAtReach,
                Setting::Name(n) if n == "reduced" => LongRangePenalty::Reduced,
                // A pack from before the reduced one says on or off.
                Setting::Switch(false) => LongRangePenalty::None,
                Setting::Switch(true) => LongRangePenalty::HalfAtReach,
                _ => {
                    return Err(format!(
                        "formula long_range_missile_penalty is \"none\", \"launch\" or \
                         \"reduced\", not {v:?}"
                    ))
                }
            }
        }
        "thrown_reach_by_strength" => f.thrown_reach_by_strength = switch(v)?,
        "missile_flight_by_distance" => f.missile_flight_by_distance = switch(v)?,
        "missile_stamina_by_weapon" => f.missile_stamina_by_weapon = switch(v)?,
        "missile_scatter" => f.missile_scatter = switch(v)?,
        "early_2000_spell_fixes" => f.early_2000_spell_fixes = switch(v)?,
        "magic_criticals" => {
            f.magic_criticals = match v {
                Setting::Name(n) if n == "eor" => MagicCriticals::EndOfRetail,
                Setting::Name(n) if n == "two-percent" => MagicCriticals::TwoPercent,
                Setting::Name(n) if n == "five-percent" => MagicCriticals::FivePercent,
                _ => {
                    return Err(format!(
                        "formula magic_criticals is \"two-percent\", \"five-percent\" or \"eor\", \
                         not {v:?}"
                    ))
                }
            }
        }
        "skill_bonus_of_damage_rolled" => f.skill_bonus_of_damage_rolled = switch(v)?,
        "streaks_skip_windup" => f.streaks_skip_windup = switch(v)?,
        "natural_resistances_resist_hollow" => f.natural_resistances_resist_hollow = switch(v)?,
        "drain_resistance_is_for_health" => f.drain_resistance_is_for_health = switch(v)?,
        "first_tinkering_effects" => f.first_tinkering_effects = switch(v)?,
        "moonstone_mana" => {
            f.moonstone_mana = i32::try_from(number(v)?)
                .ok()
                .filter(|n| *n >= 0)
                .ok_or_else(bad)?;
        }
        "drain_resistance_after_cap" => f.drain_resistance_after_cap = switch(v)?,
        "health_regeneration_percent" => {
            f.health_regeneration_percent = i32::try_from(number(v)?)
                .ok()
                .filter(|n| *n >= 0)
                .ok_or_else(bad)?;
        }
        "stamina_regeneration_percent" => {
            f.stamina_regeneration_percent = i32::try_from(number(v)?)
                .ok()
                .filter(|n| *n >= 0)
                .ok_or_else(bad)?;
        }
        "people_keep_unwanted_items" => f.people_keep_unwanted_items = switch(v)?,
        "thrown_weapons_exclude_shields" => f.thrown_weapons_exclude_shields = switch(v)?,
        "nine_fellows_share_thirty" => f.nine_fellows_share_thirty = switch(v)?,
        "spells_miss_slayer_bonus" => f.spells_miss_slayer_bonus = switch(v)?,
        "fellowship_shares_far" => f.fellowship_shares_far = switch(v)?,
        "fellowship_rewards_by_distance" => f.fellowship_rewards_by_distance = switch(v)?,
        "chain_passup" => f.chain_passup = switch(v)?,
        "mansion_owners_may_swear" => f.mansion_owners_may_swear = switch(v)?,
        "untrained_evades_save_stamina" => f.untrained_evades_save_stamina = switch(v)?,
        "banes_without_ceiling" => f.banes_without_ceiling = switch(v)?,
        "resisted_spells_train" => f.resisted_spells_train = switch(v)?,
        "mansion_recall_skips_villas" => f.mansion_recall_skips_villas = switch(v)?,
        "missile_speed_penalty_percent" => {
            f.missile_speed_penalty_percent = i32::try_from(number(v)?)
                .ok()
                .filter(|n| (0..=100).contains(n))
                .ok_or_else(bad)?;
        }
        "pk_logoff" => {
            f.pk_logoff = match v {
                Setting::Name(n) if n == "after-battle" => PkLogoff::DelayedAfterBattle,
                Setting::Name(n) if n == "always" => PkLogoff::AlwaysDelayed,
                Setting::Name(n) if n == "none" => PkLogoff::Undelayed,
                _ => return Err(bad()),
            }
        }
        "pk_battle_recalls" => {
            f.pk_battle_recalls = match v {
                Setting::Name(n) if n == "blocked" => PkBattleRecalls::Blocked,
                Setting::Name(n) if n == "commands-open" => PkBattleRecalls::CommandsOpen,
                Setting::Name(n) if n == "open" => PkBattleRecalls::Open,
                _ => return Err(bad()),
            }
        }
        _ => {
            return Err(format!(
                "{name:?} is not a formula setting; they are {FORMULAS:?}"
            ))
        }
    }
    Ok(())
}

impl WorldRules {
    /// The era's own rules written as a world's: every field a world's rules can say, as `era`
    /// has it. A start a world can't say (a list of towns) is left out.
    #[must_use]
    pub fn of_era(era: &EraRules) -> Self {
        let allowed =
            |a: Option<&[u32]>| Some(a.map_or(Allowed::All, |v| Allowed::Only(v.to_vec())));
        Self {
            max_level: era.max_level,
            start: match era.start_positions {
                StartPositions::FromCharGen => Some(Start::CharGen),
                StartPositions::FromWorld => Some(Start::World),
                _ => None,
            },
            account_has_tod: Some(era.account_has_tod),
            loot: Some(match era.loot {
                LootTables::AsTables => Loot::Tables,
                LootTables::PackOnly => Loot::PackOnly,
            }),
            loot_rules: Some(match era.loot_rules {
                LootRules::EndOfRetail => LootSet::EndOfRetail,
                LootRules::Infiltration => LootSet::Infiltration,
                LootRules::Ac1999 => LootSet::Ac1999,
            }),
            loot_amounts: era.loot_amounts.map(|a| match a {
                LootAmounts::EndOfRetail => LootAmountSet::EndOfRetail,
                LootAmounts::Infiltration => LootAmountSet::Infiltration,
            }),
            loot_heritage: Some(match era.loot_heritage {
                LootHeritage::None => LootHeritageSet::None,
                LootHeritage::Requirement => LootHeritageSet::Requirement,
                LootHeritage::Exceptional => LootHeritageSet::Exceptional,
            }),
            weapon_defense_bonuses: Some(era.weapon_defense_bonuses),
            starter_gear: Some(match era.starter_gear {
                StarterGearSet::EndOfRetail => GearSet::EndOfRetail,
                StarterGearSet::Infiltration => GearSet::Infiltration,
                StarterGearSet::Launch => GearSet::Launch,
            }),
            placements_on_own_land: Some(era.placements_on_own_land),
            welcome_letter: era.welcome_letter,
            one_time_drops: era.one_time_drops.to_vec(),
            rares: era.rares.iter().map(|(t, v)| (*t, v.to_vec())).collect(),
            starter_items: era.starter_items.to_vec(),
            starter_components: Some(era.starter_components),
            creation_skills: allowed(era.creation_skills),
            training_skills: allowed(era.training_skills),
            heritages: allowed(era.heritages),
            features: era
                .features
                .iter()
                .map(|(n, on)| (n.to_owned(), on))
                .collect(),
            formulas: FORMULAS
                .iter()
                .filter_map(|n| formula(&era.formulas, n).map(|v| ((*n).to_owned(), v)))
                .collect(),
            properties: Properties {
                bool: era
                    .property_defaults
                    .iter()
                    .map(|(k, v)| ((*k).to_owned(), *v))
                    .collect(),
                long: era
                    .long_property_defaults
                    .iter()
                    .map(|(k, v)| ((*k).to_owned(), *v))
                    .collect(),
                double: era
                    .double_property_defaults
                    .iter()
                    .map(|(k, v)| ((*k).to_owned(), *v))
                    .collect(),
                string: era
                    .string_property_defaults
                    .iter()
                    .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
                    .collect(),
            },
        }
    }

    /// Whether the rules say nothing.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    /// Every name in the rules is one the server knows: each system and formula setting.
    ///
    /// # Errors
    /// The first name that is not, or a formula value its setting doesn't take.
    pub fn check(&self) -> Result<(), String> {
        if self.starter_components == Some(0) {
            return Err("starter_components needs a positive count".into());
        }
        for (i, grant) in self.starter_items.iter().enumerate() {
            if grant.skill == 0 || grant.heritage == Some(0) || grant.class == 0 || grant.count == 0
            {
                return Err("starter_items needs a skill, a class and a positive count".into());
            }
            if self.starter_items[..i].iter().any(|a| {
                a.skill == grant.skill
                    && a.class == grant.class
                    && (a.heritage.is_none()
                        || grant.heritage.is_none()
                        || a.heritage == grant.heritage)
            }) {
                return Err(format!(
                    "starter_items repeats class {} for skill {}",
                    grant.class, grant.skill
                ));
            }
        }
        for (i, class) in self.one_time_drops.iter().enumerate() {
            if *class == 0 || self.one_time_drops[..i].contains(class) {
                return Err(format!(
                    "one_time_drops needs distinct nonzero classes, got {class}"
                ));
            }
        }
        let mut rares = std::collections::BTreeSet::new();
        for (tier, classes) in &self.rares {
            if !(1..=6).contains(tier) {
                return Err(format!("rares has tiers 1 to 6, not {tier}"));
            }
            if let Some(class) = classes.iter().find(|c| **c == 0 || !rares.insert(**c)) {
                return Err(format!(
                    "rares needs distinct nonzero classes, each in one tier, got {class} in tier {tier}"
                ));
            }
        }
        if let Some((name, v)) = self.properties.double.iter().find(|(_, v)| !v.is_finite()) {
            return Err(format!("property {name} is not a number: {v}"));
        }
        for name in self.features.keys() {
            if !EraFeatures::NAMES.contains(&name.as_str()) {
                return Err(format!("{name:?} is not one of the world's systems"));
            }
        }
        let mut f = crate::era::EOR.formulas;
        for (name, v) in &self.formulas {
            set_formula(&mut f, name, v)?;
        }
        Ok(())
    }

    /// `era` with these rules over it. The same rules over the same era answer the same table,
    /// made once for the life of the process.
    ///
    /// # Errors
    /// A name the server doesn't know ([`Self::check`]).
    pub fn apply(&self, era: &'static EraRules) -> Result<&'static EraRules, String> {
        self.check()?;
        if self.is_empty() {
            return Ok(era);
        }
        let mut r = *era;
        if let Some(v) = self.max_level {
            r.max_level = Some(v);
        }
        if let Some(v) = self.start {
            r.start_positions = match v {
                Start::CharGen => StartPositions::FromCharGen,
                Start::World => StartPositions::FromWorld,
            };
        }
        if let Some(v) = self.account_has_tod {
            r.account_has_tod = v;
        }
        if let Some(v) = self.loot {
            r.loot = match v {
                Loot::Tables => LootTables::AsTables,
                Loot::PackOnly => LootTables::PackOnly,
            };
        }
        if let Some(v) = self.loot_rules {
            r.loot_rules = match v {
                LootSet::EndOfRetail => LootRules::EndOfRetail,
                LootSet::Infiltration => LootRules::Infiltration,
                LootSet::Ac1999 => LootRules::Ac1999,
            };
        }
        if let Some(v) = self.loot_amounts {
            r.loot_amounts = Some(match v {
                LootAmountSet::EndOfRetail => LootAmounts::EndOfRetail,
                LootAmountSet::Infiltration => LootAmounts::Infiltration,
            });
        }
        if let Some(v) = self.loot_heritage {
            r.loot_heritage = match v {
                LootHeritageSet::None => LootHeritage::None,
                LootHeritageSet::Requirement => LootHeritage::Requirement,
                LootHeritageSet::Exceptional => LootHeritage::Exceptional,
            };
        }
        if let Some(v) = self.weapon_defense_bonuses {
            r.weapon_defense_bonuses = v;
        }
        if let Some(v) = self.starter_components {
            r.starter_components = v;
        }
        if let Some(v) = self.starter_gear {
            r.starter_gear = match v {
                GearSet::EndOfRetail => StarterGearSet::EndOfRetail,
                GearSet::Infiltration => StarterGearSet::Infiltration,
                GearSet::Launch => StarterGearSet::Launch,
            };
        }
        if let Some(v) = self.placements_on_own_land {
            r.placements_on_own_land = v;
        }
        if let Some(v) = self.welcome_letter {
            r.welcome_letter = Some(v);
        }
        if !self.one_time_drops.is_empty() {
            r.one_time_drops = leak(self.one_time_drops.clone());
        }
        if !self.rares.is_empty() {
            let mut tiers: BTreeMap<u8, &'static [u32]> = era.rares.iter().copied().collect();
            tiers.extend(self.rares.iter().map(|(t, v)| (*t, leak(v.clone()))));
            r.rares = leak(tiers.into_iter().collect());
        }
        if !self.starter_items.is_empty() {
            r.starter_items = leak(self.starter_items.clone());
        }
        let allowed = |a: &Allowed| match a {
            Allowed::All => None,
            Allowed::Only(v) => Some(leak(v.clone())),
        };
        if let Some(a) = &self.creation_skills {
            r.creation_skills = allowed(a);
        }
        if let Some(a) = &self.training_skills {
            r.training_skills = allowed(a);
        }
        if let Some(a) = &self.heritages {
            r.heritages = allowed(a);
        }
        let mut features = EraFeatureOverrides::default();
        for (name, on) in &self.features {
            features.set(name, *on);
        }
        let before = r.features;
        r.features = features.apply(r.features);
        if self.heritages.is_none() {
            r.heritages = crate::era::heritages_following(r.heritages, before, r.features);
        }
        for (name, v) in &self.formulas {
            set_formula(&mut r.formulas, name, v)?;
        }
        // A property the world sets replaces the era's default of it; the era's others stay.
        fn over<T: Clone>(
            era: &'static [(&'static str, T)],
            world: &BTreeMap<String, T>,
        ) -> &'static [(&'static str, T)] {
            if world.is_empty() {
                return era;
            }
            let mut v: Vec<(&'static str, T)> = era
                .iter()
                .filter(|(k, _)| !world.contains_key(*k))
                .cloned()
                .collect();
            v.extend(world.iter().map(|(k, x)| (leak_str(k), x.clone())));
            leak(v)
        }
        r.property_defaults = over(era.property_defaults, &self.properties.bool);
        r.long_property_defaults = over(era.long_property_defaults, &self.properties.long);
        r.double_property_defaults = over(era.double_property_defaults, &self.properties.double);
        let strings: BTreeMap<String, &'static str> = self
            .properties
            .string
            .iter()
            .map(|(k, v)| (k.clone(), leak_str(v)))
            .collect();
        r.string_property_defaults = over(era.string_property_defaults, &strings);
        Ok(made(r))
    }
}

/// `r`, kept for the life of the process: the same table is made once.
fn made(r: EraRules) -> &'static EraRules {
    static MADE: std::sync::Mutex<Vec<&'static EraRules>> = std::sync::Mutex::new(Vec::new());
    let mut made = MADE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some(m) = made.iter().find(|m| ***m == r) {
        return m;
    }
    let m: &'static EraRules = Box::leak(Box::new(r));
    made.push(m);
    // The systems are the table's own; `with_features` answers the same table for them.
    with_features(m, m.features)
}

#[cfg(test)]
mod tests {
    //! Divergence: V574
    use super::*;
    use crate::era::{EraConfiguration, EraExt, EraId, NEW_DERETH};

    fn rules() -> WorldRules {
        WorldRules {
            max_level: Some(50),
            start: Some(Start::CharGen),
            loot: Some(Loot::Tables),
            heritages: Some(Allowed::Only(vec![1, 2])),
            creation_skills: Some(Allowed::All),
            features: BTreeMap::from([
                ("housing".to_owned(), false),
                ("aetheria".to_owned(), false),
            ]),
            formulas: BTreeMap::from([
                ("older_melee_damage".to_owned(), Setting::Switch(true)),
                ("total_xp_cap".to_owned(), Setting::Number(1_000_000)),
                ("vitae".to_owned(), Setting::Name("before-tod".into())),
            ]),
            properties: Properties {
                string: BTreeMap::from([("popup_welcome".to_owned(), "Welcome!".to_owned())]),
                bool: BTreeMap::from([("pk_server".to_owned(), true)]),
                ..Properties::default()
            },
            ..WorldRules::default()
        }
    }

    /// A world's rules lie over its era's: each field they set is theirs, each they leave out the
    /// era's; a property they set replaces the era's default of it and keeps the era's others.
    #[test]
    fn a_worlds_rules_lie_over_its_eras_and_leave_the_rest_as_the_era_has_it() {
        let era = &NEW_DERETH;
        let r = rules().apply(era).expect("applies");
        assert_eq!(r.max_level, Some(50));
        assert_eq!(r.start_positions, StartPositions::FromCharGen);
        assert_eq!(r.loot, LootTables::AsTables);
        assert_eq!(r.heritages, Some(&[1, 2][..]));
        assert_eq!(r.creation_skills, None);
        assert!(!r.features.housing && !r.features.aetheria);
        assert_eq!(
            r.features.consolidated_weapon_skills,
            era.features.consolidated_weapon_skills
        );
        assert!(r.formulas.older_melee_damage);
        assert_eq!(r.formulas.total_xp_cap, Some(1_000_000));
        assert_eq!(r.formulas.vitae, VitaeRecovery::BeforeThroneOfDestiny);
        assert_eq!(
            r.formulas.kill_xp_from_level,
            era.formulas.kill_xp_from_level
        );
        assert_eq!(r.string_property_defaults, &[("popup_welcome", "Welcome!")]);
        assert_eq!(r.property_defaults, &[("pk_server", true)]);
        assert_eq!(
            (r.id, r.calendar, r.welcome_letter),
            (era.id, era.calendar, era.welcome_letter)
        );
        assert!(std::ptr::eq(r, rules().apply(era).unwrap()), "made once");
        assert!(std::ptr::eq(WorldRules::default().apply(era).unwrap(), era));
    }

    /// The operator's `[era]` keys win over the world's rules; without the world's, the rules are
    /// the era's with the keys over them, as before.
    #[test]
    fn the_operators_era_keys_win_over_the_worlds_rules() {
        let mut config = EraConfiguration {
            profile: EraId::NewDereth,
            ..EraConfiguration::default()
        };
        config.features.set("housing", true);
        let r = config.rules_over(Some(&rules())).expect("applies");
        assert!(r.features.housing, "the operator's key");
        assert!(!r.features.aetheria, "the world's");
        assert_eq!(r.max_level, Some(50));
        assert!(std::ptr::eq(
            config.rules_over(None).unwrap(),
            config.rules()
        ));
        assert_eq!(config.rules().max_level, EraId::NewDereth.rules().max_level);
    }

    /// The long-range missile penalty is chosen by name. Packs from before the reduced one say on
    /// (Launch's) or off.
    #[test]
    fn the_long_range_penalty_is_named_and_the_older_on_and_off_still_read() {
        let set = |v: Setting| {
            WorldRules {
                formulas: BTreeMap::from([("long_range_missile_penalty".to_owned(), v)]),
                ..WorldRules::default()
            }
            .apply(&NEW_DERETH)
            .map(|r| r.formulas.long_range_missile_penalty)
        };
        let name = |n: &str| Setting::Name(n.into());
        for (v, want) in [
            (name("none"), LongRangePenalty::None),
            (name("launch"), LongRangePenalty::HalfAtReach),
            (name("reduced"), LongRangePenalty::Reduced),
            (Setting::Switch(false), LongRangePenalty::None),
            (Setting::Switch(true), LongRangePenalty::HalfAtReach),
        ] {
            assert_eq!(set(v.clone()), Ok(want), "{v:?}");
        }
        assert!(set(name("some")).is_err() && set(Setting::Number(20)).is_err());
    }

    /// A system or formula setting the server doesn't know, or a value its setting doesn't take,
    /// is refused, by name.
    #[test]
    fn a_name_the_server_doesnt_know_is_refused() {
        let mut r = WorldRules::default();
        r.features.insert("teleporting_cows".into(), true);
        assert!(r
            .apply(&NEW_DERETH)
            .unwrap_err()
            .contains("teleporting_cows"));
        let mut r = WorldRules::default();
        r.formulas
            .insert("older_melee_damage".into(), Setting::Number(3));
        assert!(r.check().unwrap_err().contains("older_melee_damage"));
        let mut r = WorldRules::default();
        r.formulas
            .insert("vitae".into(), Setting::Name("gentle".into()));
        assert!(r.check().unwrap_err().contains("vitae"));
    }

    /// Launch's amounts of loot are its own generator's, so no other world can ask for them; a
    /// world with that generator has them whatever another of its layers says.
    #[test]
    fn launchs_amounts_of_loot_go_with_its_loot_tables_alone() {
        use crate::era::{EOR, INFILTRATION, LAUNCH};
        let of = |amounts: &str| {
            serde_json::from_value::<WorldRules>(serde_json::json!({ "loot_amounts": amounts }))
        };
        assert!(of("ac1999").unwrap_err().to_string().contains("ac1999"));
        for (name, amounts) in [
            ("eor", LootRules::EndOfRetail),
            ("infiltration", LootRules::Infiltration),
        ] {
            let r = of(name).unwrap();
            for era in [&EOR, &INFILTRATION] {
                assert_eq!(r.apply(era).unwrap().drop_amounts(), amounts);
            }
            assert_eq!(r.apply(&LAUNCH).unwrap().drop_amounts(), LootRules::Ac1999);
        }
    }

    /// No era has loot for one heritage of its own accord; a world says so, or that it has none.
    #[test]
    fn loot_for_one_heritage_is_a_worlds_choice() {
        use crate::era::{EOR, INFILTRATION, LAUNCH, NEW_DERETH};
        for era in [&EOR, &INFILTRATION, &LAUNCH, &NEW_DERETH] {
            assert_eq!(era.loot_heritage, LootHeritage::None);
            for (name, set) in [
                ("requirement", LootHeritage::Requirement),
                ("exceptional", LootHeritage::Exceptional),
                ("none", LootHeritage::None),
            ] {
                let r: WorldRules =
                    serde_json::from_value(serde_json::json!({ "loot_heritage": name })).unwrap();
                assert_eq!(r.apply(era).unwrap().loot_heritage, set);
            }
        }
    }

    #[test]
    fn the_specialization_limit_is_a_nonnegative_count_of_credits() {
        use crate::era::{EOR, INFILTRATION, LAUNCH};
        let key = "specialization_credit_limit";
        for (era, count) in [(&LAUNCH, 50), (&INFILTRATION, 64), (&EOR, 70)] {
            assert_eq!(formula(&era.formulas, key), Some(Setting::Number(count)));
        }
        let mut r = WorldRules::default();
        for value in [
            Setting::Number(-1),
            Setting::Number(i64::MAX),
            Setting::Switch(false),
        ] {
            r.formulas.insert(key.into(), value);
            assert!(r.check().unwrap_err().contains(key));
        }
        for value in [0, 50, 71] {
            r.formulas.insert(key.into(), Setting::Number(value));
            let applied = r.apply(&EOR).unwrap();
            assert_eq!(
                formula(&applied.formulas, key),
                Some(Setting::Number(value))
            );
        }
    }

    /// An era's rules written as a world's say every field the era has, each as it has it, so laid
    /// over any other era they make that era again, but for what a world's rules can't say: no
    /// level cap, a start of towns and no welcome letter (each keeps the era's below), and an era's
    /// property default taken away (the era's others stay). Every formula setting reads back as one
    /// the server takes, and every one of the era's formulas is said.
    #[test]
    fn an_eras_rules_written_as_a_worlds_make_the_era_again() {
        for era in EraId::ALL {
            let rules = era.rules();
            let written = WorldRules::of_era(rules);
            written.check().unwrap();
            assert_eq!(written.formulas.len(), FORMULAS.len());
            assert_eq!(written.features.len(), EraFeatures::COUNT);
            for over in EraId::ALL {
                let laid = written.apply(over.rules()).unwrap();
                // Every formula, not only those the written rules name, is the era's again.
                assert_eq!(
                    laid.formulas, rules.formulas,
                    "{era:?}'s formulas over {over:?}"
                );
                let mut made = WorldRules::of_era(laid);
                if written.max_level.is_none() {
                    made.max_level = None;
                }
                if written.start.is_none() {
                    made.start = None;
                }
                if written.welcome_letter.is_none() {
                    made.welcome_letter = None;
                }
                let p = &written.properties;
                made.properties.bool.retain(|k, _| p.bool.contains_key(k));
                made.properties.long.retain(|k, _| p.long.contains_key(k));
                made.properties
                    .double
                    .retain(|k, _| p.double.contains_key(k));
                made.properties
                    .string
                    .retain(|k, _| p.string.contains_key(k));
                assert_eq!(made, written, "{era:?} over {over:?}");
            }
        }
        let eor = WorldRules::of_era(&crate::era::EOR);
        assert!(eor.features["consolidated_weapon_skills"]);
        assert_eq!(eor.formulas["vitae"], Setting::Name("eor".into()));
        assert_eq!(formula(&crate::era::EOR.formulas, "teleporting_cows"), None);
    }
}
