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

#[cfg(test)]
mod tests {
    //! Divergence: V588
    use super::*;

    fn sword(class: u32) -> PoolEntry {
        PoolEntry {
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
                armor_type: Some("Chainmail".into()),
                ..none
            }],
        };
        assert_eq!(armor.validate(), Ok(()));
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
            weight: 0,
            ..sword(7)
        }])
        .validate()
        .is_err());
        assert!(weapons(vec![PoolEntry {
            heritage: Some("Lugian".into()),
            ..sword(7)
        }])
        .validate()
        .is_err());
        assert!(weapons(vec![sword(7), sword(7)]).validate().is_err());
        let sho = PoolEntry {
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
        };
        let mix = LootMix {
            group: "MagicItem".into(),
            selection: 2601,
            entries: vec![kind("Weapon"), kind("scroll")],
        };
        assert_eq!(mix.validate(), Ok(()));
        assert_eq!(mix.item(), "loot-mix 2601 magicitem");
        assert_eq!(mix.key(), (2 << 32) | 2601);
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
}
