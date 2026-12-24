//! Not ACE: a world's own loot pools and kind mixes, for ACE's end-of-retail loot generation.
//!
//! A treasure type (`treasure_death`) says how many items of each group drop (items, magic items,
//! mundane items) and, for each group, names a *mix* by number: the kinds of item the group draws
//! from (weapons, armor, gems, ...) and how likely each is. An item of a kind is then drawn from a
//! *pool*: the classes it can be at the type's tier, each with a weight. ACE's mixes and pools are
//! tables in the server, by class number. A world may hold its own:
//!
//! - a [`LootMix`] replaces ACE's mix of the same group and number;
//! - a [`LootPool`] replaces ACE's pool of the same kind and tier.
//!
//! A mix's kind may name the tier its items are drawn at (`tier`), and by whose column of its
//! mutation scripts a weapon is made. Everything else about the item goes by the treasure type's
//! tier. So a chest and a creature of one tier can drop different weapons.
//!
//! What a world leaves out stays ACE's, so a world with neither drops exactly as ACE does. An item
//! drawn from a world's pool is made as ACE makes an item of its kind: a weapon by its weapon
//! type's mutations, armor by its armor type's. A scroll is made from its spell, so scrolls have
//! no pool. As rows:
//!
//! ```toml
//! [[loot_pool]]
//! kind = "Weapon"
//! tier = 3
//! [[loot_pool.entry]]
//! class = 1000123
//! weapon_type = "Sword"
//! weight = 3
//! [[loot_pool.entry]]
//! class = 1000124
//! weapon_type = "Bow"
//! heritage = "Sho"
//!
//! [[loot_mix]]
//! group = "MagicItem"
//! selection = 2601
//! [[loot_mix.entry]]
//! kind = "Weapon"
//! weight = 2
//! [[loot_mix.entry]]
//! kind = "Jewelry"
//! ```
//!
//! A world may also hold the spells its loot is enchanted with:
//!
//! - a [`LootSpells`] replaces ACE's spell selection of the same code, the spell families an item
//!   whose spell selection code it is draws its enchantments from, each family's spell at each of
//!   its eight levels;
//! - a [`LootCantrips`] replaces ACE's cantrips for one kind of item (armor and clothing, melee
//!   weapons, missile weapons, casters, jewelry), each family's cantrip at its four levels;
//! - a pool's entry may name the spell selection code its items take (`spell_code`), in place of
//!   the code ACE works out from the item.
//!
//! ```toml
//! [[loot_spells]]
//! code = 6
//! [[loot_spells.entry]]
//! levels = [1000, 1001, 1002, 1003, 1004, 1005, 1006, 1007]
//! weight = 2
//!
//! [[loot_cantrips]]
//! kind = "Melee"
//! [[loot_cantrips.entry]]
//! levels = [2000, 2001, 2002, 2003]
//! ```
//!
//! A weapon's entry may name the mutation script its items are made with (`script`), one of
//! [`ERA_SCRIPTS`]: the scripts of the weapons before the skills of 2012, by kind of weapon rather
//! than by skill. Without one a weapon takes the end-of-retail script of its skill and type.
//!
//! ```toml
//! [[loot_pool.entry]]
//! class = 350
//! weapon_type = "Sword"
//! script = "sword"
//! ```
//!
//! And the mutation scripts its loot is made with: a [`LootMutation`] replaces ACE's script of the
//! same name.
//!
//! A world whose rules say so (`loot_heritage`) may hold how often its magic loot is for one
//! heritage: a [`LootHeritage`] for each kind of item it happens to, with the chance in percent, the
//! heritages it draws from. An item drawn from an entry or a table of one heritage's is for that one
//! instead. A kind without a row is never for a heritage.
//!
//! ```toml
//! [[loot_heritage]]
//! kind = "Weapon"
//! chance = 33
//! [[loot_heritage.draw]]
//! heritage = "Aluvian"
//! [[loot_heritage.draw]]
//! heritage = "Sho"
//! weight = 2
//! ```
//!
//! A weight left out is 1. An entry with a heritage is drawn only when the item's heritage, rolled
//! from the treasure type's heritage chances as ACE rolls it for its own heritage tables, is that
//! one; an entry without one is drawn whatever the heritage; and when no entry fits the heritage
//! rolled, any entry of the pool is.

use std::collections::BTreeSet;

use empyrean_tables::enums::{
    TreasureArmorType, TreasureHeritageGroup, TreasureItemCategory, TreasureItemType,
    TreasureWeaponType,
};
use serde::{Deserialize, Serialize};

use crate::error::{ImportError, PackError};
use crate::import::mysqldump::Row;
use crate::pack::{Codec, Cursor};
use crate::records::FromRow;

/// The most entries a pool holds.
pub const MAX_POOL_ENTRIES: usize = 4096;
/// The most an entry of a pool or a mix weighs, so a pool's whole weight is one draw.
pub const MAX_WEIGHT: u32 = 100_000;
/// The highest tier a pool is for, as ACE's tiers go.
pub const MAX_TIER: u32 = 8;
/// The most bytes one pool or mix takes as a record.
pub const MAX_RECORD_BYTES: usize = 1 << 20;

/// The weapon types a weapon pool's entry may name: those ACE makes a weapon as.
pub const WEAPON_TYPES: &[TreasureWeaponType] = &[
    TreasureWeaponType::Axe,
    TreasureWeaponType::Dagger,
    TreasureWeaponType::DaggerMS,
    TreasureWeaponType::Mace,
    TreasureWeaponType::MaceJitte,
    TreasureWeaponType::Spear,
    TreasureWeaponType::Staff,
    TreasureWeaponType::Sword,
    TreasureWeaponType::SwordMS,
    TreasureWeaponType::Unarmed,
    TreasureWeaponType::Bow,
    TreasureWeaponType::Crossbow,
    TreasureWeaponType::Atlatl,
    TreasureWeaponType::Caster,
    TreasureWeaponType::TwoHandedAxe,
    TreasureWeaponType::TwoHandedMace,
    TreasureWeaponType::TwoHandedSpear,
    TreasureWeaponType::TwoHandedSword,
];

/// The heritages an entry may be for: those ACE's heritage chances roll.
pub const HERITAGES: &[TreasureHeritageGroup] = &[
    TreasureHeritageGroup::Aluvian,
    TreasureHeritageGroup::Gharundim,
    TreasureHeritageGroup::Sho,
    TreasureHeritageGroup::Viamontian,
];

/// The scripts a weapon's entry may name, and the weapon types each is for: those of the weapons
/// before the skills of 2012, each by the name its script files have.
pub const ERA_SCRIPTS: &[(&str, &[TreasureWeaponType])] = &[
    ("axe", &[TreasureWeaponType::Axe]),
    ("dagger", &[TreasureWeaponType::Dagger]),
    ("dagger_ms", &[TreasureWeaponType::DaggerMS]),
    (
        "mace",
        &[TreasureWeaponType::Mace, TreasureWeaponType::MaceJitte],
    ),
    ("spear", &[TreasureWeaponType::Spear]),
    ("staff", &[TreasureWeaponType::Staff]),
    ("sword", &[TreasureWeaponType::Sword]),
    ("sword_ms", &[TreasureWeaponType::SwordMS]),
    ("unarmed", &[TreasureWeaponType::Unarmed]),
    ("bow", &[TreasureWeaponType::Bow]),
    ("bow_short", &[TreasureWeaponType::Bow]),
    ("crossbow", &[TreasureWeaponType::Crossbow]),
    ("crossbow_light", &[TreasureWeaponType::Crossbow]),
    ("atlatl", &[TreasureWeaponType::Atlatl]),
    ("atlatl_regular", &[TreasureWeaponType::Atlatl]),
    ("caster", &[TreasureWeaponType::Caster]),
];

/// The script of [`ERA_SCRIPTS`] `name` names, case aside, with the weapon types it is for.
#[must_use]
pub fn era_script_of(name: &str) -> Option<(&'static str, &'static [TreasureWeaponType])> {
    ERA_SCRIPTS
        .iter()
        .find(|(n, _)| n.eq_ignore_ascii_case(name.trim()))
        .copied()
}

fn one() -> u32 {
    1
}

#[allow(clippy::trivially_copy_pass_by_ref)] // serde's skip_serializing_if takes a reference
fn is_one(w: &u32) -> bool {
    *w == 1
}

/// The value of `names` whose name is `name`, case aside.
fn named<T: Copy>(all: &[T], names: &[&str], name: &str) -> Option<T> {
    let name = name.trim();
    all.iter()
        .zip(names)
        .find(|(_, n)| n.eq_ignore_ascii_case(name))
        .map(|(v, _)| *v)
}

/// The item kind `name` names, case aside.
#[must_use]
pub fn kind_of(name: &str) -> Option<TreasureItemType> {
    named(TreasureItemType::ALL, TreasureItemType::NAMES, name)
        .filter(|k| *k != TreasureItemType::Undef)
}

/// Whether a world may hold a pool of `kind`: every kind but a scroll, which is made from its
/// spell.
#[must_use]
pub fn is_poolable(kind: TreasureItemType) -> bool {
    kind != TreasureItemType::Undef && kind != TreasureItemType::Scroll
}

/// The group of a treasure type `name` names (`Item`, `MagicItem`, `MundaneItem`), case aside.
#[must_use]
pub fn group_of(name: &str) -> Option<TreasureItemCategory> {
    named(TreasureItemCategory::ALL, TreasureItemCategory::NAMES, name)
        .filter(|g| *g != TreasureItemCategory::Undef)
}

/// The weapon type `name` names, case aside, of those a pool's entry may name.
#[must_use]
pub fn weapon_type_of(name: &str) -> Option<TreasureWeaponType> {
    named(TreasureWeaponType::ALL, TreasureWeaponType::NAMES, name)
        .filter(|t| WEAPON_TYPES.contains(t))
}

/// The armor type `name` names, case aside.
#[must_use]
pub fn armor_type_of(name: &str) -> Option<TreasureArmorType> {
    named(TreasureArmorType::ALL, TreasureArmorType::NAMES, name)
        .filter(|t| *t != TreasureArmorType::Undef)
}

/// The heritage `name` names, case aside, of those an entry may be for.
#[must_use]
pub fn heritage_of(name: &str) -> Option<TreasureHeritageGroup> {
    named(
        TreasureHeritageGroup::ALL,
        TreasureHeritageGroup::NAMES,
        name,
    )
    .filter(|h| HERITAGES.contains(h))
}

/// A world's own pool: the classes an item of one kind is drawn from at one tier.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LootPool {
    /// The kind of item, by ACE's name (`Weapon`, `Armor`, `Gem`, `ManaStone`, ...).
    pub kind: String,
    /// The treasure tier, 1 to 8.
    pub tier: u32,
    #[serde(rename = "entry")]
    pub entries: Vec<PoolEntry>,
}

/// One class of a pool.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PoolEntry {
    /// The weenie class.
    pub class: u32,
    /// How likely it is beside the pool's other entries.
    #[serde(default = "one", skip_serializing_if = "is_one")]
    pub weight: u32,
    /// The heritage it is drawn for; any, when none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub heritage: Option<String>,
    /// A weapon's type, which names the mutations it is made with: every entry of a weapon pool
    /// has one, and no other entry does.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub weapon_type: Option<String>,
    /// An armor's type, which names the mutations it is made with: every entry of an armor pool
    /// has one, and no other entry does.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub armor_type: Option<String>,
    /// The spell selection code its items take, in place of the one ACE works out from the item.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spell_code: Option<u32>,
    /// The mutation script a weapon is made with, one of [`ERA_SCRIPTS`], in place of the
    /// end-of-retail script of its skill and type. Only a weapon's or a caster's entry has one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub script: Option<String>,
}

/// The most spell selection code a world's spells are for: ACE's go to 20.
pub const MAX_SPELL_CODE: u32 = 1000;
/// The most families a spell selection or a kind's cantrips hold.
pub const MAX_FAMILIES: usize = 1024;

/// A world's own spell selection: the spell families an item whose spell selection code it is
/// draws its enchantments from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LootSpells {
    /// The spell selection code, as an item takes it.
    pub code: u32,
    #[serde(rename = "entry")]
    pub entries: Vec<SpellFamily>,
}

/// One family of a spell selection or of a kind's cantrips: its spell at each of its levels.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SpellFamily {
    /// The spell at each level, the lowest first: eight for a spell selection, four (minor, major,
    /// epic, legendary) for cantrips.
    pub levels: Vec<u32>,
    /// How likely it is beside the other families.
    #[serde(default = "one", skip_serializing_if = "is_one")]
    pub weight: u32,
}

/// A world's own mutation script: one of the scripts loot is made with (a weapon's damage, an
/// armor's level, a caster's mana, ...), by ACE's name for it (`Casters.caster.txt`), and its text
/// in ACE's script language. Loot reads a world's script of a name before ACE's.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LootMutation {
    /// The script's name, as loot asks for it.
    pub script: String,
    /// The script.
    pub text: String,
}

impl LootMutation {
    /// The item it sets, as a world's rows name it (`loot-mutation casters.caster.txt`).
    #[must_use]
    pub fn item(&self) -> String {
        format!("loot-mutation {}", self.name())
    }

    /// Its name as it is looked up: trimmed, in lower case.
    #[must_use]
    pub fn name(&self) -> String {
        self.script.trim().to_lowercase()
    }

    /// Its key in a pack: its name's 64-bit FNV-1a hash.
    #[must_use]
    pub fn key(&self) -> u64 {
        self.name().bytes().fold(0xcbf2_9ce4_8422_2325, |h, b| {
            (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
        })
    }

    /// Whether the script is one a world may hold: a name of a `.txt` script with no folder, and
    /// some text, within a record's size.
    ///
    /// # Errors
    /// The first thing wrong with it, as a sentence.
    pub fn validate(&self) -> Result<(), String> {
        let me = self.item();
        let name = self.name();
        if !name.ends_with(".txt") || name.len() <= 4 || name.contains(['/', '\\']) {
            return Err(format!(
                "{me}: a script is named as loot asks for it, like Casters.caster.txt"
            ));
        }
        if self.text.trim().is_empty() || self.text.len() > MAX_RECORD_BYTES / 2 {
            return Err(format!(
                "{me}: a script holds some text, at most {} bytes",
                MAX_RECORD_BYTES / 2
            ));
        }
        Ok(())
    }
}

/// The kinds of item a world's cantrips are for, as ACE rolls a cantrip for each.
pub const CANTRIP_KINDS: &[&str] = &["Armor", "Melee", "Missile", "Caster", "Jewelry"];

/// A world's own cantrips for one kind of item.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LootCantrips {
    /// The kind of item, one of [`CANTRIP_KINDS`]: `Armor` is armor, clothing and jewelry with an
    /// armor level.
    pub kind: String,
    #[serde(rename = "entry")]
    pub entries: Vec<SpellFamily>,
}

/// The families' checks: 1 to [`MAX_FAMILIES`], each with `levels` spells, none of them 0, a
/// weight, and no family's lowest spell twice.
fn families(me: &str, entries: &[SpellFamily], levels: usize) -> Result<(), String> {
    if entries.is_empty() || entries.len() > MAX_FAMILIES {
        return Err(format!(
            "{me}: 1 to {MAX_FAMILIES} families, not {}",
            entries.len()
        ));
    }
    let mut seen = BTreeSet::new();
    for (i, e) in entries.iter().enumerate() {
        let at = format!("{me} entry[{i}]");
        if e.levels.len() != levels {
            return Err(format!(
                "{at}: names {} levels, and a family here has {levels}",
                e.levels.len()
            ));
        }
        if e.levels.contains(&0) {
            return Err(format!("{at}: a level names no spell"));
        }
        weight(&at, e.weight)?;
        if !seen.insert(e.levels[0]) {
            return Err(format!("{at}: spell {} begins two families", e.levels[0]));
        }
    }
    Ok(())
}

impl LootSpells {
    /// The item it sets, as a world's rows name it (`loot-spells 6`).
    #[must_use]
    pub fn item(&self) -> String {
        format!("loot-spells {}", self.code)
    }

    /// Its key in a pack: its code.
    #[must_use]
    pub fn key(&self) -> u64 {
        u64::from(self.code)
    }

    /// Whether the selection is one a world may hold: a code from 1 to [`MAX_SPELL_CODE`], and
    /// families of eight spells.
    ///
    /// # Errors
    /// The first thing wrong with it, as a sentence.
    pub fn validate(&self) -> Result<(), String> {
        let me = self.item();
        if !(1..=MAX_SPELL_CODE).contains(&self.code) {
            return Err(format!(
                "{me}: a spell selection code is 1 to {MAX_SPELL_CODE}"
            ));
        }
        families(&me, &self.entries, 8)
    }
}

impl LootCantrips {
    /// The kind's index in [`CANTRIP_KINDS`]; `None` when its name names none.
    #[must_use]
    pub fn kind_index(&self) -> Option<usize> {
        CANTRIP_KINDS
            .iter()
            .position(|k| k.eq_ignore_ascii_case(self.kind.trim()))
    }

    /// The item it sets, as a world's rows name it (`loot-cantrips melee`).
    #[must_use]
    pub fn item(&self) -> String {
        format!("loot-cantrips {}", self.kind.trim().to_lowercase())
    }

    /// Its key in a pack: its kind's place in [`CANTRIP_KINDS`], from 1.
    #[must_use]
    pub fn key(&self) -> u64 {
        self.kind_index().map_or(0, |i| i as u64 + 1)
    }

    /// Whether the cantrips are ones a world may hold: a kind of [`CANTRIP_KINDS`], and families
    /// of four cantrips.
    ///
    /// # Errors
    /// The first thing wrong with them, as a sentence.
    pub fn validate(&self) -> Result<(), String> {
        let me = self.item();
        if self.kind_index().is_none() {
            return Err(format!(
                "{me}: {:?} is no kind cantrips are for; one is {}",
                self.kind,
                CANTRIP_KINDS.join(", ")
            ));
        }
        families(&me, &self.entries, 4)
    }
}

/// The kinds of magic item a world can say are for one heritage ([`LootHeritage`]). A weapon that
/// casts is a `Caster`, whichever pool it is drawn from; crowns are `Jewelry`, as ACE draws them.
pub const HERITAGE_KINDS: &[TreasureItemType] = &[
    TreasureItemType::Weapon,
    TreasureItemType::Caster,
    TreasureItemType::Armor,
    TreasureItemType::Clothing,
    TreasureItemType::Jewelry,
    TreasureItemType::ArtObject,
];

/// How often a kind of a world's magic loot is for one heritage, and whose. The world's rules say
/// what that does to an item (`loot_heritage`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LootHeritage {
    /// The kind of item, one of [`HERITAGE_KINDS`].
    pub kind: String,
    /// How many of a hundred magic items of the kind are, 1 to 100.
    pub chance: u32,
    /// The heritages an item that is no one heritage's draws from.
    #[serde(rename = "draw")]
    pub draws: Vec<HeritageDraw>,
}

/// One heritage a kind of loot draws from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HeritageDraw {
    /// The heritage, one of [`HERITAGES`].
    pub heritage: String,
    /// How likely it is beside the others.
    #[serde(default = "one", skip_serializing_if = "is_one")]
    pub weight: u32,
}

impl LootHeritage {
    /// The kind; `None` when its name names none of [`HERITAGE_KINDS`].
    #[must_use]
    pub fn kind(&self) -> Option<TreasureItemType> {
        kind_of(&self.kind).filter(|k| HERITAGE_KINDS.contains(k))
    }

    /// The item it sets, as a world's rows name it (`loot-heritage weapon`).
    #[must_use]
    pub fn item(&self) -> String {
        format!("loot-heritage {}", self.kind.trim().to_lowercase())
    }

    /// Its key in a pack: its kind.
    #[must_use]
    pub fn key(&self) -> u64 {
        self.kind().map_or(0, |k| u64::from(k.0.cast_unsigned()))
    }

    /// Whether the row is one a world may hold: a kind of [`HERITAGE_KINDS`], a chance from 1 to
    /// 100, and at least one heritage to draw, each once.
    ///
    /// # Errors
    /// The first thing wrong with it, as a sentence.
    pub fn validate(&self) -> Result<(), String> {
        let me = self.item();
        if self.kind().is_none() {
            let kinds: Vec<String> = HERITAGE_KINDS.iter().map(ToString::to_string).collect();
            return Err(format!(
                "{me}: {:?} is no kind of item that is for a heritage; one is {}",
                self.kind,
                kinds.join(", ")
            ));
        }
        if !(1..=100).contains(&self.chance) {
            return Err(format!("{me}: a chance is 1 to 100, not {}", self.chance));
        }
        let known = |at: &str, name: &str| {
            heritage_of(name).ok_or_else(|| {
                format!(
                    "{at}: {name:?} is no heritage; one is Aluvian, Gharundim, Sho or Viamontian"
                )
            })
        };
        if self.draws.is_empty() {
            return Err(format!("{me}: draws from no heritage"));
        }
        let mut seen = BTreeSet::new();
        for (i, d) in self.draws.iter().enumerate() {
            let at = format!("{me} draw[{i}]");
            weight(&at, d.weight)?;
            if !seen.insert(known(&at, &d.heritage)?) {
                return Err(format!("{at}: {} is there twice", d.heritage));
            }
        }
        Ok(())
    }
}

/// A world's own mix: the kinds a group of a treasure type draws from, when the type names it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LootMix {
    /// The group, by ACE's name: `Item`, `MagicItem` or `MundaneItem`.
    pub group: String,
    /// The number a treasure type names it by, in its group's column
    /// (`item_treasure_type_selection_chances`, `magic_item_treasure_type_selection_chances`,
    /// `mundane_item_type_selection_chances`).
    pub selection: u32,
    #[serde(rename = "entry")]
    pub entries: Vec<MixEntry>,
}

/// One kind of a mix.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MixEntry {
    /// The kind of item, by ACE's name.
    pub kind: String,
    /// How likely it is beside the mix's other kinds.
    #[serde(default = "one", skip_serializing_if = "is_one")]
    pub weight: u32,
    /// The tier its items are drawn at, and a weapon's mutation scripts are for, in place of the
    /// treasure type's: two treasure types of one tier can then drop different weapons.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tier: Option<u32>,
}

fn weight(at: &str, w: u32) -> Result<(), String> {
    if (1..=MAX_WEIGHT).contains(&w) {
        Ok(())
    } else {
        Err(format!(
            "{at}: weighs {w}, and a weight is 1 to {MAX_WEIGHT}"
        ))
    }
}

impl LootPool {
    /// The pool's kind; `None` when its name names none.
    #[must_use]
    pub fn kind(&self) -> Option<TreasureItemType> {
        kind_of(&self.kind)
    }

    /// The item it sets, as a world's rows name it: its tier, then its kind in lower case
    /// (`loot-pool 3 weapon`).
    #[must_use]
    pub fn item(&self) -> String {
        format!(
            "loot-pool {} {}",
            self.tier,
            self.kind.trim().to_lowercase()
        )
    }

    /// Its key in a pack: its kind, then its tier.
    #[must_use]
    pub fn key(&self) -> u64 {
        let kind = self.kind().map_or(0, |k| u64::from(k.0.cast_unsigned()));
        (kind << 8) | u64::from(self.tier)
    }

    /// Whether the pool is one a world may hold: a kind but a scroll, a tier from 1 to 8, and
    /// entries each with a class, a weight, the type its kind needs and a heritage ACE rolls, no
    /// class twice for one heritage.
    ///
    /// # Errors
    /// The first thing wrong with it, as a sentence.
    pub fn validate(&self) -> Result<(), String> {
        let me = self.item();
        let kind = self
            .kind()
            .filter(|k| is_poolable(*k))
            .ok_or_else(|| format!("{me}: {:?} is no kind of item a pool is for", self.kind))?;
        if !(1..=MAX_TIER).contains(&self.tier) {
            return Err(format!("{me}: a pool's tier is 1 to {MAX_TIER}"));
        }
        if self.entries.is_empty() || self.entries.len() > MAX_POOL_ENTRIES {
            return Err(format!(
                "{me}: a pool holds 1 to {MAX_POOL_ENTRIES} entries, not {}",
                self.entries.len()
            ));
        }
        let mut seen = BTreeSet::new();
        for (i, e) in self.entries.iter().enumerate() {
            let at = format!("{me} entry[{i}]");
            if e.class == 0 {
                return Err(format!("{at}: names no class"));
            }
            weight(&at, e.weight)?;
            if let Some(h) = &e.heritage {
                if heritage_of(h).is_none() {
                    return Err(format!(
                        "{at}: {h:?} is no heritage; one is Aluvian, Gharundim, Sho or Viamontian"
                    ));
                }
            }
            match (&e.weapon_type, kind == TreasureItemType::Weapon) {
                (Some(t), true) if weapon_type_of(t).is_none() => {
                    return Err(format!("{at}: {t:?} is no weapon type a weapon is made as"))
                }
                (None, true) => return Err(format!("{at}: a weapon names its weapon_type")),
                (Some(_), false) => return Err(format!("{at}: only a weapon names a weapon_type")),
                _ => {}
            }
            match (&e.armor_type, kind == TreasureItemType::Armor) {
                (Some(t), true) if armor_type_of(t).is_none() => {
                    return Err(format!("{at}: {t:?} is no armor type"))
                }
                (None, true) => return Err(format!("{at}: armor names its armor_type")),
                (Some(_), false) => return Err(format!("{at}: only armor names an armor_type")),
                _ => {}
            }
            if e.spell_code
                .is_some_and(|c| !(1..=MAX_SPELL_CODE).contains(&c))
            {
                return Err(format!(
                    "{at}: a spell selection code is 1 to {MAX_SPELL_CODE}"
                ));
            }
            if let Some(name) = &e.script {
                let made_as = match kind {
                    TreasureItemType::Caster => Some(TreasureWeaponType::Caster),
                    TreasureItemType::Weapon => e.weapon_type.as_deref().and_then(weapon_type_of),
                    _ => None,
                };
                let Some(made_as) = made_as else {
                    return Err(format!("{at}: only a weapon or a caster names a script"));
                };
                let Some((_, types)) = era_script_of(name) else {
                    let names: Vec<&str> = ERA_SCRIPTS.iter().map(|(n, _)| *n).collect();
                    return Err(format!(
                        "{at}: {name:?} is no weapon script; one is {}",
                        names.join(", ")
                    ));
                };
                if !types.contains(&made_as) {
                    return Err(format!(
                        "{at}: the script {name:?} is not one a weapon of its type is made with"
                    ));
                }
            }
            let heritage = e.heritage.as_deref().and_then(heritage_of);
            if !seen.insert((e.class, heritage)) {
                return Err(format!("{at}: class {} is in the pool twice", e.class));
            }
        }
        Ok(())
    }
}

impl LootMix {
    /// The mix's group; `None` when its name names none.
    #[must_use]
    pub fn group(&self) -> Option<TreasureItemCategory> {
        group_of(&self.group)
    }

    /// The item it sets, as a world's rows name it: its number, then its group in lower case
    /// (`loot-mix 2601 magicitem`).
    #[must_use]
    pub fn item(&self) -> String {
        format!(
            "loot-mix {} {}",
            self.selection,
            self.group.trim().to_lowercase()
        )
    }

    /// Its key in a pack: its group, then its number.
    #[must_use]
    pub fn key(&self) -> u64 {
        let group = self.group().map_or(0, |g| u64::from(g.0.cast_unsigned()));
        (group << 32) | u64::from(self.selection)
    }

    /// Whether the mix is one a world may hold: a group, a number a treasure type can name, and
    /// kinds each once, each with a weight.
    ///
    /// # Errors
    /// The first thing wrong with it, as a sentence.
    pub fn validate(&self) -> Result<(), String> {
        let me = self.item();
        if self.group().is_none() {
            return Err(format!(
                "{me}: {:?} is no group; one is Item, MagicItem or MundaneItem",
                self.group
            ));
        }
        if self.selection == 0 || i32::try_from(self.selection).is_err() {
            return Err(format!(
                "{me}: a mix's number is 1 to {}, as a treasure type names it",
                i32::MAX
            ));
        }
        if self.entries.is_empty() || self.entries.len() > TreasureItemType::ALL.len() {
            return Err(format!("{me}: a mix names 1 or more kinds, each once"));
        }
        let mut seen = BTreeSet::new();
        for (i, e) in self.entries.iter().enumerate() {
            let at = format!("{me} entry[{i}]");
            let kind =
                kind_of(&e.kind).ok_or_else(|| format!("{at}: {:?} is no kind of item", e.kind))?;
            weight(&at, e.weight)?;
            if e.tier.is_some_and(|t| !(1..=MAX_TIER).contains(&t)) {
                return Err(format!("{at}: a tier is 1 to {MAX_TIER}"));
            }
            if !seen.insert(kind) {
                return Err(format!("{at}: {} is in the mix twice", e.kind));
            }
        }
        Ok(())
    }
}

/// A pool or a mix as a pack record and a row of Empyrean's own SQL table: its JSON, checked.
macro_rules! json_record {
    ($ty:ty, $table:literal) => {
        impl Codec for $ty {
            fn put(&self, w: &mut Vec<u8>) {
                serde_json::to_string(self)
                    .expect("a pool or mix serializes")
                    .put(w);
            }
            fn get(c: &mut Cursor<'_>) -> Result<Self, PackError> {
                let n = c.u32()? as usize;
                if n > MAX_RECORD_BYTES {
                    return Err(PackError::InvalidLootPools("record size limit".into()));
                }
                let v: Self = serde_json::from_slice(c.bytes(n)?)
                    .map_err(|e| PackError::InvalidLootPools(e.to_string()))?;
                v.validate().map_err(PackError::InvalidLootPools)?;
                Ok(v)
            }
        }
        impl FromRow for $ty {
            const TABLE: &'static str = $table;
            const COLUMNS: &'static [&'static str] = &["id", "profile"];
            fn from_row(row: &Row<'_>) -> Result<Self, ImportError> {
                let text: String = row.get("profile")?;
                if text.len() > MAX_RECORD_BYTES {
                    return Err(ImportError::Refused(vec![
                        "loot pool record size limit".into()
                    ]));
                }
                let v: Self = serde_json::from_str(&text)
                    .map_err(|e| ImportError::Refused(vec![e.to_string()]))?;
                v.validate().map_err(|e| ImportError::Refused(vec![e]))?;
                if v.key() != row.get::<u64>("id")? {
                    return Err(ImportError::Refused(vec![format!(
                        "{}: its id is {}, its key",
                        v.item(),
                        v.key()
                    )]));
                }
                Ok(v)
            }
        }
    };
}
json_record!(LootPool, "empyrean_loot_pool");
json_record!(LootMix, "empyrean_loot_mix");
json_record!(LootSpells, "empyrean_loot_spells");
json_record!(LootCantrips, "empyrean_loot_cantrips");
json_record!(LootMutation, "empyrean_loot_mutation");
json_record!(LootHeritage, "empyrean_loot_heritage");

#[cfg(test)]
mod tests {
    //! Divergence: V588
    use super::*;

    fn sword(class: u32) -> PoolEntry {
        PoolEntry {
            spell_code: None,
            script: None,
            class,
            weight: 1,
            heritage: None,
            weapon_type: Some("Sword".into()),
            armor_type: None,
        }
    }

    fn weapons(entries: Vec<PoolEntry>) -> LootPool {
        LootPool {
            kind: "Weapon".into(),
            tier: 3,
            entries,
        }
    }

    /// A weapon pool's entries each name a weapon type ACE makes a weapon as; only a weapon's do.
    #[test]
    fn a_weapon_pools_entries_name_their_weapon_type_and_no_other_pools_do() {
        assert_eq!(weapons(vec![sword(7)]).validate(), Ok(()));
        let mut none = sword(7);
        none.weapon_type = None;
        assert!(weapons(vec![none.clone()]).validate().is_err());
        let mut odd = sword(7);
        odd.weapon_type = Some("MeleeWeapon".into());
        assert!(weapons(vec![odd]).validate().is_err());
        let gems = LootPool {
            kind: "gem".into(),
            tier: 1,
            entries: vec![none.clone()],
        };
        assert_eq!(gems.validate(), Ok(()));
        let gems = LootPool {
            entries: vec![sword(7)],
            ..gems
        };
        assert!(gems.validate().is_err());
        let armor = LootPool {
            kind: "Armor".into(),
            tier: 1,
            entries: vec![PoolEntry {
                spell_code: None,
                script: None,
                armor_type: Some("Chainmail".into()),
                ..none
            }],
        };
        assert_eq!(armor.validate(), Ok(()));
    }

    /// A weapon's entry may name a script of the weapons before the skills of 2012, one for its
    /// weapon type; a caster's may name the casters'; no other kind's names one.
    #[test]
    fn an_entrys_script_is_one_for_its_weapon_type_and_only_weapons_and_casters_have_one() {
        let with = |script: &str| {
            let mut e = sword(7);
            e.script = Some(script.into());
            e
        };
        assert_eq!(weapons(vec![with("sword")]).validate(), Ok(()));
        for wrong in ["mace", "sword_ms", "heavy_sword"] {
            assert!(weapons(vec![with(wrong)]).validate().is_err(), "{wrong}");
        }
        let of = |kind: &str, script: &str| LootPool {
            kind: kind.into(),
            tier: 1,
            entries: vec![PoolEntry {
                weapon_type: None,
                ..with(script)
            }],
        };
        assert_eq!(of("Caster", "caster").validate(), Ok(()));
        assert!(of("Caster", "bow").validate().is_err());
        assert!(of("Gem", "caster").validate().is_err());
        for (name, types) in ERA_SCRIPTS {
            assert!(!types.is_empty(), "{name}");
        }
    }

    /// A pool is for a kind but a scroll, at a tier from 1 to 8, of entries each weighing 1 or
    /// more, for a heritage ACE rolls, no class twice for one heritage.
    #[test]
    fn a_pool_is_refused_for_a_scroll_a_tier_past_eight_a_weightless_entry_or_a_class_twice() {
        let scrolls = LootPool {
            kind: "Scroll".into(),
            ..weapons(vec![sword(7)])
        };
        assert!(scrolls.validate().is_err());
        assert!(LootPool {
            tier: 9,
            ..weapons(vec![sword(7)])
        }
        .validate()
        .is_err());
        assert!(weapons(vec![PoolEntry {
            spell_code: None,
            script: None,
            weight: 0,
            ..sword(7)
        }])
        .validate()
        .is_err());
        assert!(weapons(vec![PoolEntry {
            spell_code: None,
            script: None,
            heritage: Some("Lugian".into()),
            ..sword(7)
        }])
        .validate()
        .is_err());
        assert!(weapons(vec![sword(7), sword(7)]).validate().is_err());
        let sho = PoolEntry {
            spell_code: None,
            script: None,
            heritage: Some("Sho".into()),
            ..sword(7)
        };
        assert_eq!(weapons(vec![sword(7), sho]).validate(), Ok(()));
        assert!(weapons(vec![]).validate().is_err());
    }

    /// A mix is of a group, under a number a treasure type can name, each kind once.
    #[test]
    fn a_mix_names_its_group_and_each_kind_once() {
        let kind = |k: &str| MixEntry {
            kind: k.into(),
            weight: 2,
            tier: None,
        };
        let mix = LootMix {
            group: "MagicItem".into(),
            selection: 2601,
            entries: vec![kind("Weapon"), kind("scroll")],
        };
        assert_eq!(mix.validate(), Ok(()));
        assert_eq!(mix.item(), "loot-mix 2601 magicitem");
        assert_eq!(mix.key(), (2 << 32) | 2601);
        let at = |tier: u32| LootMix {
            entries: vec![MixEntry {
                tier: Some(tier),
                ..kind("Weapon")
            }],
            ..mix.clone()
        };
        assert_eq!(at(MAX_TIER).validate(), Ok(()));
        assert!(at(0).validate().is_err());
        assert!(at(MAX_TIER + 1).validate().is_err());
        assert!(LootMix {
            group: "Valuables".into(),
            ..mix.clone()
        }
        .validate()
        .is_err());
        assert!(LootMix {
            selection: 0,
            ..mix.clone()
        }
        .validate()
        .is_err());
        assert!(LootMix {
            entries: vec![kind("Weapon"), kind("weapon")],
            ..mix
        }
        .validate()
        .is_err());
    }

    /// A pool's key is its kind and tier; read from JSON with its weights left out, each weighs 1.
    #[test]
    fn a_pools_key_is_its_kind_and_tier_and_a_weight_left_out_is_one() {
        let p: LootPool = serde_json::from_str(
            r#"{"kind":"Weapon","tier":3,"entry":[{"class":7,"weapon_type":"Sword"}]}"#,
        )
        .expect("reads");
        assert_eq!(p, weapons(vec![sword(7)]));
        assert_eq!(p.key(), (5 << 8) | 3);
        assert_eq!(p.item(), "loot-pool 3 weapon");
        assert_eq!(
            serde_json::to_string(&p).expect("writes"),
            r#"{"kind":"Weapon","tier":3,"entry":[{"class":7,"weapon_type":"Sword"}]}"#
        );
    }

    fn fam(first: u32, n: u32) -> SpellFamily {
        SpellFamily {
            levels: (first..first + n).collect(),
            weight: 1,
        }
    }

    /// A spell selection's families each name eight spells and a cantrip kind's four, none of them
    /// 0 and no family begun twice; a code and a kind are ones an item can have.
    #[test]
    fn spell_and_cantrip_families_have_their_levels_and_a_known_code_or_kind() {
        let spells = |code, entries| LootSpells { code, entries };
        assert_eq!(spells(6, vec![fam(100, 8)]).validate(), Ok(()));
        assert!(spells(6, vec![fam(100, 7)]).validate().is_err());
        assert!(spells(0, vec![fam(100, 8)]).validate().is_err());
        assert!(spells(6, vec![fam(100, 8), fam(100, 8)])
            .validate()
            .is_err());
        let mut zero = fam(100, 8);
        zero.levels[3] = 0;
        assert!(spells(6, vec![zero]).validate().is_err());
        let cantrips = |kind: &str, entries| LootCantrips {
            kind: kind.into(),
            entries,
        };
        assert_eq!(cantrips("melee", vec![fam(200, 4)]).validate(), Ok(()));
        assert_eq!(cantrips("melee", vec![fam(200, 4)]).key(), 2);
        assert!(cantrips("Melee", vec![fam(200, 8)]).validate().is_err());
        assert!(cantrips("Shield", vec![fam(200, 4)]).validate().is_err());
        let mut entry = sword(7);
        entry.spell_code = Some(0);
        assert!(weapons(vec![entry]).validate().is_err());
    }

    /// How often a kind of loot is for one heritage is a chance in percent, of a kind that can be,
    /// with at least one heritage to draw, each once.
    #[test]
    fn a_kind_of_loot_is_for_a_heritage_at_a_chance_and_draws_from_some() {
        let draw = |h: &str| HeritageDraw {
            heritage: h.into(),
            weight: 1,
        };
        let of = |kind: &str, chance, draws: Vec<_>| LootHeritage {
            kind: kind.into(),
            chance,
            draws,
        };
        let good = of("Weapon", 33, vec![draw("Aluvian"), draw("Sho")]);
        assert_eq!(good.validate(), Ok(()));
        assert_eq!(good.item(), "loot-heritage weapon");
        for wrong in [
            of("Gem", 33, vec![draw("Sho")]),
            of("Weapon", 0, vec![draw("Sho")]),
            of("Weapon", 101, vec![draw("Sho")]),
            of("Weapon", 33, vec![]),
            of("Weapon", 33, vec![draw("Sho"), draw("sho")]),
            of("Weapon", 33, vec![draw("Lugian")]),
        ] {
            assert!(wrong.validate().is_err(), "{wrong:?}");
        }
    }

    /// A mutation script is named as loot asks for one, a `.txt` with no folder, by any case, and
    /// holds some text; its key is its name's, whatever its case.
    #[test]
    fn a_mutation_script_has_a_scripts_name_and_some_text() {
        let m = |script: &str, text: &str| LootMutation {
            script: script.into(),
            text: text.into(),
        };
        assert_eq!(m("Casters.caster.txt", "Mutation #1").validate(), Ok(()));
        assert!(m("Casters/caster.txt", "Mutation #1").validate().is_err());
        assert!(m("Casters.caster", "Mutation #1").validate().is_err());
        assert!(m("Casters.caster.txt", "  ").validate().is_err());
        assert_eq!(
            m("Casters.caster.txt", "a").key(),
            m(" casters.CASTER.txt", "b").key()
        );
    }
}
