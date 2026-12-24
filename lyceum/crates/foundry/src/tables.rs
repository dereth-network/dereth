//! The game's own tables a world changes field by field: the skill table, the experience table, the
//! spell table, character creation, the creature types' names and the contracts. The client reads them, so a world that changes them changes
//! them in its overlay, where the client and the server both read them.
//!
//! A pack's `records/*.toml` may hold rows for them beside its new records. Each row sets only the
//! fields it names; every other field is the table's as it stands below (the world's imports, else
//! the player's own files), as a landblock edit changes only the vertices it names:
//!
//! ```toml
//! [[skill]]
//! skill = "Melee Defense"      # a skill by the files' name, spaces and case aside
//! trained_cost = 4
//! specialized_cost = 8
//!
//! [[skill]]
//! id = 1                       # a skill the table below lacks, by its number
//! like = "Heavy Weapons"       # optional: a new skill starts as a copy of this one
//! name = "Axe"
//! description = "Helps you fight with axes."
//! formula = { attributes = ["Strength", "Coordination"], divisor = 3 }
//! # also: icon, category, chargen_use, min_level, upper_bound, lower_bound, learn_mod;
//! # remove = true takes a skill out
//!
//! [[experience]]
//! max_level = 50               # the highest level: the curve is cut there, or grows to it
//! attribute = [0, 110, 277]    # whole lists of raise costs: attribute, vital, trained, specialized
//!
//! [[level]]
//! level = 2
//! xp = 1000                    # the experience to reach it
//! credits = 1                  # the skill credits it gives
//!
//! [[spell]]
//! id = 6                       # a spell by its number (names are shared: one name, several spells)
//! name = "Mend Self I"
//! mana = 10
//! # also: description, school, icon, category, bitfield, range_constant, range_mod, power,
//! # economy_mod, formula_version, component_loss, duration (seconds, for a spell that runs out),
//! # components (up to eight), caster_effect, target_effect, fizzle_effect, recovery_interval,
//! # recovery_amount, display_order, mana_mod
//!
//! [[starter-area]]
//! name = "Arwic"               # an area by its name; a new name is a new area
//! heritages = "all"            # or a list of heritages; a new area is every heritage's
//! at = [{ cell = 0xC6A90009, at = [84.0, 141.0, "ground"], heading = 90.0 }]
//! # remove = true takes an area out
//!
//! [[heritage]]
//! heritage = "Aluvian"
//! attribute_credits = 330
//! skill_credits = 50           # remove = true takes a heritage out: the game no longer offers it
//!
//! [[heritage-skill]]           # what a skill costs a heritage at creation
//! heritage = "Aluvian"
//! skill = "Axe"
//! trained_cost = 6
//! specialized_cost = 10        # remove = true takes it off the heritage's list
//!                              # second = true: of the heritage's second set, which a server
//!                              # swaps for the skills it starts with; the client's table has none
//!
//! [[heritage-template]]        # a "class" on the creation screen
//! heritage = "Aluvian"
//! name = "Axeman"
//! strength = 100               # also endurance, coordination, quickness, focus, self (10 when new)
//! trained = ["Axe", "Melee Defense", "Healing"]
//! specialized = ["Axe"]        # also icon, title; remove = true takes it out
//!
//! [[creature-type]]
//! id = 103                     # a type by its number; a number the files lack is a new type
//! name = "Fire Elemental"      # the name a player reads (the files write its spaces as `_`)
//! # or creature-type = "Olthoi" for a type by its name; remove = true takes a type out
//!
//! [[contract]]                 # a quest the Journal's Contracts tab follows
//! id = 2811                    # a contract by its number; a number the files lack is a new contract
//! name = "Beetles of Kehan"
//! description = "Orrin Dask pays for ten beetles killed in the fields."
//! progress = "%d of 10 beetles killed"  # the status past the first step, with its count
//! npc_start = "Orrin Dask"     # who gives it, and who it is handed back to (npc_end)
//! npc_start_at = { cell = 0x76970030, at = [84.0, 141.0, "ground"] }
//! started = "kill_beetle"      # the quest flags it follows: stamped, started, finished,
//! counter = "kill_beetle"      # counter (its count is the step), timer and repeat
//! repeat = "beetle_hunt_wait"
//! # also: npc_end, npc_end_at, area_at (where the quest is); remove = true takes a contract out
//! ```
//!
//! Skills are named as the data files name them, spaces and case aside, after the pack's own skill
//! rows (so a heritage can offer a skill a row adds). Heritages, starter areas and creature types
//! are named likewise. A creature's type is a number its weenie holds (`CreatureType`); the names
//! are what the client shows for it.
//!
//! A contract is what the Journal shows of a quest: the server reads its flags from the player's
//! quests and sends the contract's stage, and the client shows the contract's text for it. An NPC
//! hands a contract out with an emote (`AddContract`, its number in `stat`).
//!
//! **Conflicts:** each field of each row is one thing packs can both set (`skill 6 trained-cost`,
//! `level 20 xp`, `starter-area arwic at`, `heritage-template aluvian axeman strength`), settled as
//! every other conflict is ([`crate::conflict`]).
//!
//! **Each era's layout:** a table is written in the layout of the world's files. Character creation
//! is written only in the end of retail's.

use std::collections::BTreeMap;

use dereth_assets::contract_rows::{
    ContractRow as SharedContractRow, Place, PLACE_FIELDS, STRING_FIELDS,
};
use dereth_assets::creation_rows::{
    CreationRow, HeritageRow as SharedHeritageRow, HeritageSkillRow as SharedHeritageSkillRow,
    HeritageTemplateRow as SharedHeritageTemplateRow, StarterAreaRow as SharedStarterAreaRow,
};
use dereth_assets::creature_type_rows::CreatureTypeRow as SharedCreatureTypeRow;
use dereth_assets::skill_rows::{numbered_names, Formula, SkillRow as SharedSkillRow};
use dereth_assets::spell_rows::SpellRow as SharedSpellRow;
use dereth_assets::tables::{CharGen, ContractTable, EnumMapper, SkillTable, SpellTable, XpTable};
use dereth_assets::Decode;
use dereth_pack::provenance::Provenance;
use dereth_primitives::{DataId, EraId};
use serde::Deserialize;

use crate::conflict::{self, Claim, Item, Override, Settled};
use crate::error::{Error, Loc};
use crate::source::{Located, Pack};

/// The tables the rows change, by id.
pub const ALL: [u32; 6] = [
    CHARGEN,
    SKILLS,
    SPELLS,
    EXPERIENCE,
    CREATURE_TYPES,
    CONTRACTS,
];

/// The character-creation table.
pub const CHARGEN: u32 = 0x0E00_0002;
/// The skill table.
pub const SKILLS: u32 = 0x0E00_0004;
/// The spell table.
pub const SPELLS: u32 = 0x0E00_000E;
/// The experience table.
pub const EXPERIENCE: u32 = 0x0E00_0018;
/// The creature types' names.
pub const CREATURE_TYPES: u32 = 0x2200_000E;
/// The contracts.
pub const CONTRACTS: u32 = 0x0E00_001D;

/// A row of one of the tables.
#[derive(Clone, Debug)]
pub enum TableRow {
    Skill(SkillRow),
    Experience(ExperienceRow),
    Level(LevelRow),
    Spell(SpellRow),
    StarterArea(StarterAreaRow),
    Heritage(HeritageRow),
    HeritageSkill(HeritageSkillRow),
    HeritageTemplate(HeritageTemplateRow),
    CreatureType(CreatureTypeRow),
    Contract(ContractRow),
}

impl TableRow {
    /// Where the row says it came from; `None` when a person wrote it.
    #[must_use]
    pub fn prov(&self) -> Option<&Provenance> {
        match self {
            Self::Skill(r) => r.prov.as_ref(),
            Self::Experience(r) => r.prov.as_ref(),
            Self::Level(r) => r.prov.as_ref(),
            Self::Spell(r) => r.prov.as_ref(),
            Self::StarterArea(r) => r.prov.as_ref(),
            Self::Heritage(r) => r.prov.as_ref(),
            Self::HeritageSkill(r) => r.prov.as_ref(),
            Self::HeritageTemplate(r) => r.prov.as_ref(),
            Self::CreatureType(r) => r.prov.as_ref(),
            Self::Contract(r) => r.prov.as_ref(),
        }
    }
}

/// `[[skill]]`.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SkillRow {
    pub skill: Option<String>,
    pub id: Option<u32>,
    pub like: Option<String>,
    pub name: Option<String>,
    pub description: Option<String>,
    pub icon: Option<u32>,
    pub trained_cost: Option<i32>,
    pub specialized_cost: Option<i32>,
    pub category: Option<u32>,
    pub chargen_use: Option<i32>,
    pub min_level: Option<u32>,
    pub formula: Option<FormulaRow>,
    pub upper_bound: Option<f64>,
    pub lower_bound: Option<f64>,
    pub learn_mod: Option<f64>,
    #[serde(default)]
    pub remove: bool,
    #[serde(default)]
    pub prov: Option<Provenance>,
}

/// A skill's formula: `(multiplier × first + multiplier × second + add) / divisor`, rounded.
#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct FormulaRow {
    #[serde(default)]
    pub attributes: Vec<String>,
    pub multipliers: Option<Vec<u32>>,
    #[serde(default)]
    pub add: u32,
    pub divisor: u32,
}

/// `[[experience]]`.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExperienceRow {
    pub max_level: Option<u32>,
    pub attribute: Option<Vec<u32>>,
    pub vital: Option<Vec<u32>>,
    pub trained: Option<Vec<u32>>,
    pub specialized: Option<Vec<u32>>,
    #[serde(default)]
    pub prov: Option<Provenance>,
}

/// `[[level]]`.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LevelRow {
    pub level: u32,
    pub xp: Option<u64>,
    pub credits: Option<u32>,
    #[serde(default)]
    pub prov: Option<Provenance>,
}

/// `[[spell]]`.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SpellRow {
    pub id: u32,
    pub name: Option<String>,
    pub description: Option<String>,
    pub school: Option<u32>,
    pub icon: Option<u32>,
    pub category: Option<u32>,
    pub bitfield: Option<u32>,
    pub mana: Option<i32>,
    pub range_constant: Option<f32>,
    pub range_mod: Option<f32>,
    pub power: Option<i32>,
    pub economy_mod: Option<f32>,
    pub formula_version: Option<u32>,
    pub component_loss: Option<f32>,
    pub duration: Option<f64>,
    pub components: Option<Vec<u32>>,
    pub caster_effect: Option<u32>,
    pub target_effect: Option<u32>,
    pub fizzle_effect: Option<u32>,
    pub recovery_interval: Option<f64>,
    pub recovery_amount: Option<f32>,
    pub display_order: Option<i32>,
    pub mana_mod: Option<i32>,
    #[serde(default)]
    pub prov: Option<Provenance>,
}

/// `[[starter-area]]`.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StarterAreaRow {
    pub name: String,
    pub heritages: Option<toml::Value>,
    pub at: Option<Vec<AreaPlaceRow>>,
    #[serde(default)]
    pub remove: bool,
    #[serde(default)]
    pub prov: Option<Provenance>,
}

/// One place a starter area starts characters: a cell, landblock meters (the height a number or
/// `"ground"`) and a heading in degrees clockwise from north.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AreaPlaceRow {
    pub cell: u32,
    pub at: Vec<toml::Value>,
    #[serde(default)]
    pub heading: f32,
}

/// `[[heritage]]`.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HeritageRow {
    pub heritage: String,
    pub attribute_credits: Option<u32>,
    pub skill_credits: Option<u32>,
    #[serde(default)]
    pub remove: bool,
    #[serde(default)]
    pub prov: Option<Provenance>,
}

/// `[[heritage-skill]]`.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HeritageSkillRow {
    pub heritage: String,
    pub skill: String,
    pub trained_cost: Option<i32>,
    pub specialized_cost: Option<i32>,
    /// Whether the skill is of the heritage's second set, which only a server reads.
    #[serde(default)]
    pub second: bool,
    #[serde(default)]
    pub remove: bool,
    #[serde(default)]
    pub prov: Option<Provenance>,
}

/// `[[heritage-template]]`.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HeritageTemplateRow {
    pub heritage: String,
    pub name: String,
    pub icon: Option<u32>,
    pub title: Option<u32>,
    pub strength: Option<u32>,
    pub endurance: Option<u32>,
    pub coordination: Option<u32>,
    pub quickness: Option<u32>,
    pub focus: Option<u32>,
    #[serde(rename = "self")]
    pub self_: Option<u32>,
    pub trained: Option<Vec<String>>,
    pub specialized: Option<Vec<String>>,
    #[serde(default)]
    pub remove: bool,
    #[serde(default)]
    pub prov: Option<Provenance>,
}

/// `[[creature-type]]`.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CreatureTypeRow {
    #[serde(rename = "creature-type")]
    pub creature_type: Option<String>,
    pub id: Option<u32>,
    pub name: Option<String>,
    #[serde(default)]
    pub remove: bool,
    #[serde(default)]
    pub prov: Option<Provenance>,
}

/// `[[contract]]`.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ContractRow {
    pub id: u32,
    pub name: Option<String>,
    pub description: Option<String>,
    pub progress: Option<String>,
    pub npc_start: Option<String>,
    pub npc_end: Option<String>,
    pub stamped: Option<String>,
    pub started: Option<String>,
    pub finished: Option<String>,
    pub counter: Option<String>,
    pub timer: Option<String>,
    pub repeat: Option<String>,
    pub npc_start_at: Option<AreaPlaceRow>,
    pub npc_end_at: Option<AreaPlaceRow>,
    pub area_at: Option<AreaPlaceRow>,
    #[serde(default)]
    pub remove: bool,
    #[serde(default)]
    pub prov: Option<Provenance>,
}

/// The tables as the world below the packs holds them, and the ground under an outdoor place.
pub(crate) trait Below {
    /// A portal-file record and its version.
    fn portal(&self, id: u32) -> Option<(Vec<u8>, u16)>;
    /// The ground's height at landblock meters `x`, `y` of outdoor cell `cell`; `None` indoors or
    /// where the files have no such landblock.
    fn ground(&self, cell: u32, x: f32, y: f32) -> Option<f32>;
}

/// A table written: its id, its bytes in the world's layout and its version.
pub(crate) struct Written {
    pub id: u32,
    pub bytes: Vec<u8>,
    pub version: u16,
    /// What changed, for the build's report.
    pub summary: String,
}

/// One field a row sets: the item packs can both set, what the claim says, and its value.
struct Set<'r, R> {
    item: String,
    at: &'r Loc,
    pack: &'r str,
    value: String,
    row: R,
}

/// The row whose value stands for each item, the items in the order they were first set.
fn winners<'r, R>(
    overrides: &[Override],
    sets: Vec<Set<'r, R>>,
    settled: &mut Settled,
) -> Vec<(String, R, &'r Loc)> {
    let mut order: Vec<String> = Vec::new();
    let mut by: BTreeMap<String, Vec<Set<'r, R>>> = BTreeMap::new();
    for s in sets {
        if !by.contains_key(&s.item) {
            order.push(s.item.clone());
        }
        by.entry(s.item.clone()).or_default().push(s);
    }
    order
        .into_iter()
        .map(|item| {
            let list = by.remove(&item).unwrap_or_default();
            let claims: Vec<Claim> = list
                .iter()
                .map(|s| Claim::new(s.pack, s.at, format!("sets {}", s.item), s.value.clone()))
                .collect();
            let w = conflict::settle(overrides, &Item::new(item.clone()), &claims, settled);
            let mut list = list;
            let s = list.swap_remove(w);
            (item, s.row, s.at)
        })
        .collect()
}

/// Each pack's rows of one kind, with the pack's name and the row's place.
fn rows_of<R>(packs: &[Pack], pick: impl Fn(&TableRow) -> Option<&R>) -> Vec<(&str, &Loc, &R)> {
    packs
        .iter()
        .flat_map(|p| {
            p.tables
                .iter()
                .filter_map(|Located { at, item }| pick(item).map(|r| (p.name.as_str(), at, r)))
        })
        .collect()
}

/// Compile every table the packs change, over the tables `below` holds, in the layout of `era`'s
/// files; each conflict between packs goes into `settled`.
pub(crate) fn compile(
    packs: &[Pack],
    overrides: &[Override],
    era: EraId,
    below: &dyn Below,
    settled: &mut Settled,
) -> Result<Vec<Written>, Error> {
    let mut out = Vec::new();
    let skills = skills(packs, overrides, era, below, settled, &mut out)?;
    experience(packs, overrides, era, below, settled, &mut out)?;
    spells(packs, overrides, era, below, settled, &mut out)?;
    creature_types(packs, overrides, era, below, settled, &mut out)?;
    contracts(packs, overrides, era, below, settled, &mut out)?;
    chargen(
        packs,
        overrides,
        era,
        below,
        settled,
        skills.as_ref(),
        &mut out,
    )?;
    Ok(out)
}

/// The record `id` below, decoded in `era`'s layout, and its version.
fn read<T: Decode>(
    below: &dyn Below,
    era: EraId,
    id: u32,
    what: &str,
    at: &Loc,
) -> Result<(T, u16), Error> {
    let Some((bytes, version)) = below.portal(id) else {
        return Err(Error::source(
            at,
            format!("the files have no {what} ({id:#010X})"),
        ));
    };
    let t = T::decode_payload_for(era, DataId(id), &bytes)
        .map_err(|e| Error::source(at, format!("the {what} ({id:#010X}) does not read: {e}")))?;
    Ok((t, version))
}

fn written(
    at: &Loc,
    id: u32,
    what: &str,
    r: Result<Vec<u8>, dereth_assets::AssetError>,
) -> Result<Vec<u8>, Error> {
    r.map_err(|e| {
        Error::source(
            at,
            format!("the {what} ({id:#010X}) cannot be written: {e}"),
        )
    })
}

// ---------------------------------------------------------------------------------------------
// skills
// ---------------------------------------------------------------------------------------------

impl CreatureTypeRow {
    /// The row as a server reads it too ([`dereth_assets::creature_type_rows`]).
    #[must_use]
    pub fn shared(&self) -> SharedCreatureTypeRow {
        SharedCreatureTypeRow {
            creature_type: self.creature_type.clone(),
            id: self.id,
            name: self.name.clone(),
            remove: self.remove,
        }
    }
}

impl SpellRow {
    /// The row as a server reads it too ([`dereth_assets::spell_rows`]).
    #[must_use]
    pub fn shared(&self) -> SharedSpellRow {
        SharedSpellRow {
            id: self.id,
            name: self.name.clone(),
            description: self.description.clone(),
            school: self.school,
            icon: self.icon,
            category: self.category,
            bitfield: self.bitfield,
            mana: self.mana,
            range_constant: self.range_constant,
            range_mod: self.range_mod,
            power: self.power,
            economy_mod: self.economy_mod,
            formula_version: self.formula_version,
            component_loss: self.component_loss,
            duration: self.duration,
            components: self.components.clone(),
            caster_effect: self.caster_effect,
            target_effect: self.target_effect,
            fizzle_effect: self.fizzle_effect,
            recovery_interval: self.recovery_interval,
            recovery_amount: self.recovery_amount,
            display_order: self.display_order,
            mana_mod: self.mana_mod,
        }
    }
}

impl FormulaRow {
    /// The formula as a server reads it too ([`dereth_assets::skill_rows::Formula`]).
    #[must_use]
    pub fn shared(&self) -> Formula {
        Formula {
            attributes: self.attributes.clone(),
            multipliers: self.multipliers.clone(),
            add: self.add,
            divisor: self.divisor,
        }
    }
}

impl SkillRow {
    /// The row as a server reads it too ([`dereth_assets::skill_rows`]).
    #[must_use]
    pub fn shared(&self) -> SharedSkillRow {
        SharedSkillRow {
            skill: self.skill.clone(),
            id: self.id,
            like: self.like.clone(),
            name: self.name.clone(),
            description: self.description.clone(),
            icon: self.icon,
            trained_cost: self.trained_cost,
            specialized_cost: self.specialized_cost,
            category: self.category,
            chargen_use: self.chargen_use,
            min_level: self.min_level,
            formula: self.formula.as_ref().map(FormulaRow::shared),
            upper_bound: self.upper_bound,
            lower_bound: self.lower_bound,
            learn_mod: self.learn_mod,
            remove: self.remove,
        }
    }
}

/// The skill table as the packs leave it (`None` when no pack changes it, or `Some` with the
/// table below when they don't but character creation needs its names).
fn skills(
    packs: &[Pack],
    overrides: &[Override],
    era: EraId,
    below: &dyn Below,
    settled: &mut Settled,
    out: &mut Vec<Written>,
) -> Result<Option<SkillTable>, Error> {
    let rows = rows_of(packs, |r| match r {
        TableRow::Skill(s) => Some(s),
        _ => None,
    });
    // Character creation names skills too: the table is read for their names even when no
    // row changes it.
    let named_by = packs.iter().flat_map(|p| p.tables.iter()).find(|r| {
        matches!(
            r.item,
            TableRow::HeritageSkill(_) | TableRow::HeritageTemplate(_)
        )
    });
    let Some(first) = rows
        .first()
        .map(|(_, at, _)| *at)
        .or(named_by.map(|r| &r.at))
    else {
        return Ok(None);
    };
    let (mut t, version): (SkillTable, u16) = read(below, era, SKILLS, "skill table", first)?;
    if rows.is_empty() {
        return Ok(Some(t));
    }
    // Each row's skill: its number, or its name among the table's and the numbered rows' names.
    let shared: Vec<SharedSkillRow> = rows.iter().map(|(_, _, r)| r.shared()).collect();
    let named = numbered_names(&shared.iter().collect::<Vec<_>>());
    let mut sets = Vec::new();
    for ((pack, at, r), row) in rows.iter().zip(&shared) {
        let id = t
            .skill_of_row(row, &named)
            .map_err(|e| Error::source(at, e))?;
        let mut set = |field: &str, value: String| {
            sets.push(Set {
                item: format!("skill {id} {field}"),
                at,
                pack,
                value,
                row: (id, *r),
            });
        };
        if r.remove {
            set("remove", "true".into());
        }
        if let Some(v) = &r.like {
            set("like", format!("{v:?}"));
        }
        if let Some(v) = &r.name {
            set("name", format!("{v:?}"));
        }
        if let Some(v) = &r.description {
            set("description", format!("{v:?}"));
        }
        if let Some(v) = r.icon {
            set("icon", v.to_string());
        }
        if let Some(v) = r.trained_cost {
            set("trained-cost", v.to_string());
        }
        if let Some(v) = r.specialized_cost {
            set("specialized-cost", v.to_string());
        }
        if let Some(v) = r.category {
            set("category", v.to_string());
        }
        if let Some(v) = r.chargen_use {
            set("chargen-use", v.to_string());
        }
        if let Some(v) = r.min_level {
            set("min-level", v.to_string());
        }
        if let Some(v) = &r.formula {
            set("formula", format!("{v:?}"));
        }
        if let Some(v) = r.upper_bound {
            set("upper-bound", v.to_string());
        }
        if let Some(v) = r.lower_bound {
            set("lower-bound", v.to_string());
        }
        if let Some(v) = r.learn_mod {
            set("learn-mod", v.to_string());
        }
    }
    let below_t = t.clone();
    let mut changed = 0;
    for (item, (id, r), at) in winners(overrides, sets, settled) {
        changed += 1;
        let field = item.rsplit(' ').next().unwrap_or_default();
        if field == "remove" {
            t.skills.remove(&id);
            continue;
        }
        t.set_skill_field(id, field, &r.shared(), &below_t)
            .map_err(|e| Error::source(at, e))?;
    }
    let bytes = written(first, SKILLS, "skill table", t.encode_for(era))?;
    out.push(Written {
        id: SKILLS,
        bytes,
        version,
        summary: format!("skill table: {changed} field(s) set"),
    });
    Ok(Some(t))
}

// ---------------------------------------------------------------------------------------------
// experience
// ---------------------------------------------------------------------------------------------

/// What an `[[experience]]` or `[[level]]` row sets.
enum XpRow<'r> {
    Table(&'r ExperienceRow),
    Level(&'r LevelRow),
}

fn experience(
    packs: &[Pack],
    overrides: &[Override],
    era: EraId,
    below: &dyn Below,
    settled: &mut Settled,
    out: &mut Vec<Written>,
) -> Result<(), Error> {
    let mut rows: Vec<(&str, &Loc, XpRow<'_>)> = Vec::new();
    for p in packs {
        for r in &p.tables {
            match &r.item {
                TableRow::Experience(e) => rows.push((&p.name, &r.at, XpRow::Table(e))),
                TableRow::Level(l) => rows.push((&p.name, &r.at, XpRow::Level(l))),
                _ => {}
            }
        }
    }
    let Some(first) = rows.first().map(|(_, at, _)| *at) else {
        return Ok(());
    };
    let (mut t, version): (XpTable, u16) = read(below, era, EXPERIENCE, "experience table", first)?;
    let mut sets = Vec::new();
    for (pack, at, r) in &rows {
        let mut set = |item: String, value: String| {
            sets.push(Set {
                item,
                at,
                pack,
                value,
                row: r,
            });
        };
        match r {
            XpRow::Table(e) => {
                if let Some(v) = e.max_level {
                    set("experience max-level".into(), v.to_string());
                }
                for (name, list) in [
                    ("attribute", &e.attribute),
                    ("vital", &e.vital),
                    ("trained", &e.trained),
                    ("specialized", &e.specialized),
                ] {
                    if let Some(v) = list {
                        set(format!("experience {name}"), format!("{v:?}"));
                    }
                }
            }
            XpRow::Level(l) => {
                if l.level == 0 {
                    return Err(Error::source(at, "levels count from 1"));
                }
                if let Some(v) = l.xp {
                    set(format!("level {} xp", l.level), v.to_string());
                }
                if let Some(v) = l.credits {
                    set(format!("level {} credits", l.level), v.to_string());
                }
            }
        }
    }
    let won = winners(overrides, sets, settled);
    let changed = won.len();
    // The cap first, so that a level row may set a level the cap adds.
    let mut set_xp: BTreeMap<usize, &Loc> = BTreeMap::new();
    let old_len = t.level_xp.len();
    for (item, r, _) in &won {
        if let (XpRow::Table(e), "experience max-level") = (r, item.as_str()) {
            t.set_max_level(e.max_level.expect("set"));
        }
    }
    for (item, r, at) in &won {
        match r {
            XpRow::Table(e) => {
                for (name, list) in [
                    ("attribute", &e.attribute),
                    ("vital", &e.vital),
                    ("trained", &e.trained),
                    ("specialized", &e.specialized),
                ] {
                    if item == &format!("experience {name}") {
                        t.set_costs(name, list.as_ref().expect("set"));
                    }
                }
            }
            XpRow::Level(l) => {
                let xp = item.ends_with(" xp");
                t.set_level(l.level, l.xp.filter(|_| xp), l.credits.filter(|_| !xp))
                    .map_err(|e| Error::source(at, e))?;
                if xp {
                    set_xp.insert(usize::try_from(l.level).unwrap_or(usize::MAX), at);
                }
            }
        }
    }
    // Every level the cap adds is given its experience, and the curve never falls.
    let given: std::collections::BTreeSet<usize> = set_xp.keys().copied().collect();
    if let Err((n, e)) = t.check_curve(old_len, &given) {
        // A level the cap added with no experience is the world's to give: said at its first row.
        let new = n >= old_len && !given.contains(&n);
        let at = set_xp
            .get(&n)
            .or_else(|| set_xp.get(&(n.saturating_sub(1))))
            .copied()
            .filter(|_| !new)
            .unwrap_or(first);
        return Err(Error::source(at, e));
    }
    let bytes = written(first, EXPERIENCE, "experience table", t.encode_for(era))?;
    out.push(Written {
        id: EXPERIENCE,
        bytes,
        version,
        summary: format!(
            "experience table: {changed} field(s) set, {} levels",
            t.level_xp.len().saturating_sub(1)
        ),
    });
    Ok(())
}

// ---------------------------------------------------------------------------------------------
// spells
// ---------------------------------------------------------------------------------------------

fn spells(
    packs: &[Pack],
    overrides: &[Override],
    era: EraId,
    below: &dyn Below,
    settled: &mut Settled,
    out: &mut Vec<Written>,
) -> Result<(), Error> {
    let rows = rows_of(packs, |r| match r {
        TableRow::Spell(s) => Some(s),
        _ => None,
    });
    let Some(first) = rows.first().map(|(_, at, _)| *at) else {
        return Ok(());
    };
    let (mut t, version): (SpellTable, u16) = read(below, era, SPELLS, "spell table", first)?;
    let mut sets = Vec::new();
    for (pack, at, r) in &rows {
        r.shared().check(&t).map_err(|e| Error::source(at, e))?;
        let mut set = |field: &str, value: String| {
            sets.push(Set {
                item: format!("spell {} {field}", r.id),
                at,
                pack,
                value,
                row: *r,
            });
        };
        macro_rules! fields {
            ($($f:ident => $name:literal),* $(,)?) => {
                $(if let Some(v) = &r.$f { set($name, format!("{v:?}")); })*
            };
        }
        fields!(
            name => "name", description => "description", school => "school", icon => "icon",
            category => "category", bitfield => "bitfield", mana => "mana",
            range_constant => "range-constant", range_mod => "range-mod", power => "power",
            economy_mod => "economy-mod", formula_version => "formula-version",
            component_loss => "component-loss", duration => "duration", components => "components",
            caster_effect => "caster-effect", target_effect => "target-effect",
            fizzle_effect => "fizzle-effect", recovery_interval => "recovery-interval",
            recovery_amount => "recovery-amount", display_order => "display-order",
            mana_mod => "mana-mod",
        );
    }
    let won = winners(overrides, sets, settled);
    let changed = won.len();
    for (item, r, _) in won {
        t.set_spell_field(item.rsplit(' ').next().unwrap_or_default(), &r.shared());
    }
    let bytes = written(first, SPELLS, "spell table", t.encode_for(era))?;
    out.push(Written {
        id: SPELLS,
        bytes,
        version,
        summary: format!("spell table: {changed} field(s) set"),
    });
    Ok(())
}

// ---------------------------------------------------------------------------------------------
// creature types
// ---------------------------------------------------------------------------------------------

pub use dereth_assets::creature_type_rows::{creature_type_shown, creature_type_stored};

fn creature_types(
    packs: &[Pack],
    overrides: &[Override],
    era: EraId,
    below: &dyn Below,
    settled: &mut Settled,
    out: &mut Vec<Written>,
) -> Result<(), Error> {
    let rows = rows_of(packs, |r| match r {
        TableRow::CreatureType(s) => Some(s),
        _ => None,
    });
    let Some(first) = rows.first().map(|(_, at, _)| *at) else {
        return Ok(());
    };
    let (mut m, version): (EnumMapper, u16) =
        read(below, era, CREATURE_TYPES, "creature types' names", first)?;
    let mut sets = Vec::new();
    for (pack, at, r) in &rows {
        let id = m
            .creature_type_of_row(&r.shared())
            .map_err(|e| Error::source(at, e))?;
        if let Some(n) = &r.name {
            sets.push(Set {
                item: format!("creature-type {id} name"),
                at,
                pack,
                value: format!("{:?}", creature_type_stored(n)),
                row: (id, *r),
            });
        }
        if r.remove {
            sets.push(Set {
                item: format!("creature-type {id} remove"),
                at,
                pack,
                value: "true".into(),
                row: (id, *r),
            });
        }
    }
    let won = winners(overrides, sets, settled);
    let changed = won.len();
    let gone: Vec<u32> = won
        .iter()
        .filter(|(item, _, _)| item.ends_with(" remove"))
        .map(|(_, (id, _), _)| *id)
        .collect();
    let names: BTreeMap<u32, String> = won
        .iter()
        .filter(|(item, _, _)| item.ends_with(" name"))
        .map(|(_, (id, r), _)| (*id, r.name.clone().expect("set")))
        .collect();
    m.set_creature_types(&names, &gone.into_iter().collect());
    let bytes = written(
        first,
        CREATURE_TYPES,
        "creature types' names",
        m.encode_for(era),
    )?;
    out.push(Written {
        id: CREATURE_TYPES,
        bytes,
        version,
        summary: format!("creature types: {changed} field(s) set"),
    });
    Ok(())
}

// ---------------------------------------------------------------------------------------------
// contracts
// ---------------------------------------------------------------------------------------------

impl ContractRow {
    /// The row's string for each of [`STRING_FIELDS`].
    fn strings(&self) -> [Option<&String>; 11] {
        [
            self.name.as_ref(),
            self.description.as_ref(),
            self.progress.as_ref(),
            self.npc_start.as_ref(),
            self.npc_end.as_ref(),
            self.stamped.as_ref(),
            self.started.as_ref(),
            self.finished.as_ref(),
            self.counter.as_ref(),
            self.timer.as_ref(),
            self.repeat.as_ref(),
        ]
    }

    /// The row's place for each of [`PLACE_FIELDS`]: who starts it, who ends it, and where.
    fn places(&self) -> [Option<&AreaPlaceRow>; 3] {
        [
            self.npc_start_at.as_ref(),
            self.npc_end_at.as_ref(),
            self.area_at.as_ref(),
        ]
    }

    /// The row as a server reads it too ([`dereth_assets::contract_rows`]).
    ///
    /// # Errors
    /// A place that is not `[x, y, z]` with numbers, `z` perhaps `"ground"`.
    pub fn shared(&self) -> Result<SharedContractRow, String> {
        let mut row = SharedContractRow {
            id: self.id,
            remove: self.remove,
            ..SharedContractRow::default()
        };
        for (to, s) in row.strings.iter_mut().zip(self.strings()) {
            *to = s.cloned();
        }
        for (to, p) in row.places.iter_mut().zip(self.places()) {
            if let Some(p) = p {
                *to = Some(p.place()?);
            }
        }
        Ok(row)
    }
}

impl AreaPlaceRow {
    /// The place as a contract row's ([`Place`]).
    ///
    /// # Errors
    /// `at` that is not `[x, y, z]` with numbers, `z` perhaps `"ground"`.
    pub fn place(&self) -> Result<Place, String> {
        Place::new(self.cell, &self.at, self.heading)
    }
}

#[allow(clippy::too_many_lines)]
fn contracts(
    packs: &[Pack],
    overrides: &[Override],
    era: EraId,
    below: &dyn Below,
    settled: &mut Settled,
    out: &mut Vec<Written>,
) -> Result<(), Error> {
    let rows = rows_of(packs, |r| match r {
        TableRow::Contract(s) => Some(s),
        _ => None,
    });
    let Some(first) = rows.first().map(|(_, at, _)| *at) else {
        return Ok(());
    };
    let (mut t, version): (ContractTable, u16) =
        read(below, era, CONTRACTS, "contract table", first)?;
    let mut sets = Vec::new();
    for (pack, at, r) in &rows {
        let shared = r.shared().map_err(|e| Error::source(at, e))?;
        shared.check(&t).map_err(|e| Error::source(at, e))?;
        let mut set = |field: &str, value: String| {
            sets.push(Set {
                item: format!("contract {} {field}", r.id),
                at,
                pack,
                value,
                row: *r,
            });
        };
        for (field, v) in STRING_FIELDS.iter().zip(r.strings()) {
            if let Some(v) = v {
                set(field, format!("{v:?}"));
            }
        }
        for (field, p) in PLACE_FIELDS.iter().zip(r.places()) {
            if let Some(p) = p {
                set(field, format!("{:?} {:?} {}", p.cell, p.at, p.heading));
            }
        }
        if r.remove {
            set("remove", "true".into());
        }
    }
    let won = winners(overrides, sets, settled);
    let changed = won.len();
    let gone: Vec<u32> = won
        .iter()
        .filter(|(item, _, _)| item.ends_with(" remove"))
        .map(|(_, r, _)| r.id)
        .collect();
    let ground = |cell: u32, x: f32, y: f32| below.ground(cell, x, y);
    for (item, r, at) in won {
        if gone.contains(&r.id) {
            continue;
        }
        // The field that won, alone, as a row of its own.
        let field = item.rsplit(' ').next().unwrap_or_default();
        let whole = r.shared().map_err(|e| Error::source(at, e))?;
        let mut one = SharedContractRow {
            id: r.id,
            ..SharedContractRow::default()
        };
        if let Some(i) = STRING_FIELDS.iter().position(|f| *f == field) {
            one.strings[i].clone_from(&whole.strings[i]);
        } else if let Some(i) = PLACE_FIELDS.iter().position(|f| *f == field) {
            one.places[i] = whole.places[i];
        } else {
            continue;
        }
        t.apply(&one, &ground).map_err(|e| Error::source(at, e))?;
    }
    t.contracts.retain(|k, _| !gone.contains(k));
    let bytes = written(first, CONTRACTS, "contract table", t.encode_for(era))?;
    out.push(Written {
        id: CONTRACTS,
        bytes,
        version,
        summary: format!("contracts: {changed} field(s) set"),
    });
    Ok(())
}

// ---------------------------------------------------------------------------------------------
// character creation
// ---------------------------------------------------------------------------------------------

/// A row of character creation as a server reads it too ([`dereth_assets::creation_rows`]); `None`
/// for a row of another table.
fn creation_row(r: &TableRow) -> Option<Result<CreationRow, String>> {
    let places = |at: &Option<Vec<AreaPlaceRow>>| -> Result<Option<Vec<Place>>, String> {
        at.as_ref()
            .map(|list| list.iter().map(AreaPlaceRow::place).collect())
            .transpose()
    };
    Some(match r {
        TableRow::StarterArea(a) => places(&a.at).map(|at| {
            CreationRow::Area(SharedStarterAreaRow {
                name: a.name.clone(),
                heritages: a.heritages.clone(),
                at,
                remove: a.remove,
            })
        }),
        TableRow::Heritage(h) => Ok(CreationRow::Heritage(SharedHeritageRow {
            heritage: h.heritage.clone(),
            attribute_credits: h.attribute_credits,
            skill_credits: h.skill_credits,
            remove: h.remove,
        })),
        TableRow::HeritageSkill(s) => Ok(CreationRow::HeritageSkill(SharedHeritageSkillRow {
            heritage: s.heritage.clone(),
            skill: s.skill.clone(),
            trained_cost: s.trained_cost,
            specialized_cost: s.specialized_cost,
            second: s.second,
            remove: s.remove,
        })),
        TableRow::HeritageTemplate(t) => Ok(CreationRow::Template(SharedHeritageTemplateRow {
            heritage: t.heritage.clone(),
            name: t.name.clone(),
            icon: t.icon,
            title: t.title,
            attributes: [
                t.strength,
                t.endurance,
                t.coordination,
                t.quickness,
                t.focus,
                t.self_,
            ],
            trained: t.trained.clone(),
            specialized: t.specialized.clone(),
            remove: t.remove,
        })),
        _ => return None,
    })
}

fn chargen<'r>(
    packs: &'r [Pack],
    overrides: &[Override],
    era: EraId,
    below: &dyn Below,
    settled: &mut Settled,
    skills: Option<&SkillTable>,
    out: &mut Vec<Written>,
) -> Result<(), Error> {
    let mut rows: Vec<(&'r str, &'r Loc, &'r TableRow)> = Vec::new();
    for p in packs {
        for r in &p.tables {
            if matches!(
                r.item,
                TableRow::StarterArea(_)
                    | TableRow::Heritage(_)
                    | TableRow::HeritageSkill(_)
                    | TableRow::HeritageTemplate(_)
            ) {
                rows.push((&p.name, &r.at, &r.item));
            }
        }
    }
    let Some(first) = rows.first().map(|(_, at, _)| *at) else {
        return Ok(());
    };
    if !matches!(era, EraId::Eor | EraId::NewDereth) {
        return Err(Error::source(
            first,
            "character creation is written only in the end of retail's files",
        ));
    }
    let (mut cg, version): (CharGen, u16) =
        read(below, era, CHARGEN, "character-creation table", first)?;
    let skill = |name: &str| skills.and_then(|t| t.skill_named(name));
    let mut shared = Vec::new();
    for (pack, at, r) in &rows {
        if let Some(row) = creation_row(r) {
            shared.push((*pack, *at, row.map_err(|e| Error::source(at, e))?));
        }
    }
    let all: Vec<CreationRow> = shared.iter().map(|(_, _, row)| row.clone()).collect();
    cg.second_skills(&all, &skill)
        .map_err(|(n, e)| Error::source(shared[n].1, e))?;
    let mut sets = Vec::new();
    for (n, (pack, at, row)) in shared.iter().enumerate() {
        for (item, value) in row.items(&cg, &skill).map_err(|e| Error::source(at, e))? {
            sets.push(Set {
                item,
                at,
                pack,
                value,
                row: n,
            });
        }
    }
    let won = winners(overrides, sets, settled);
    let changed = won.len();
    let ground = |cell: u32, x: f32, y: f32| below.ground(cell, x, y);
    let fields: Vec<(&str, &CreationRow)> = won
        .iter()
        .map(|(i, n, _)| (i.as_str(), &shared[*n].2))
        .collect();
    cg.apply_creation_fields(&fields, &skill, &ground)
        .map_err(|(n, e)| Error::source(won[n].2, e))?;
    // Second sets alone change nothing the client reads.
    if all
        .iter()
        .all(|r| matches!(r, CreationRow::HeritageSkill(s) if s.second))
    {
        return Ok(());
    }
    out.push(Written {
        id: CHARGEN,
        bytes: cg.encode(),
        version,
        summary: format!(
            "character creation: {changed} field(s) set, {} starter area(s)",
            cg.starter_areas.len()
        ),
    });
    Ok(())
}
