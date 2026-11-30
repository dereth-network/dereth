//! Not ACE: a world's own loot pools and kind mixes at play ([`empyrean_content::loot_pools`]).
//!
//! Where a world holds the mix a treasure type names for a group, the kind of each item of that
//! group is drawn from the world's mix; where it holds the pool of a kind at the type's tier, the
//! item is drawn from the world's pool. Everything else is ACE's: the counts and chances, the
//! mixes and pools the world doesn't hold, and how the drawn item is made
//! (`loot_generation_factory::roll_wcid_with`).
//!
//! A world's pools are read once, on its first drop. An entry the world can't make is left out,
//! and said so in the log: a class the world has no weenie for, or a melee weapon whose weapon
//! skill and type name none of the mutations ACE makes melee weapons with.

use std::collections::HashMap;
use std::sync::Arc;

use empyrean_common::thread_safe_random::ThreadSafeRandom;
use empyrean_content::loot_pools::{self, LootMix, LootPool, PoolEntry};
use empyrean_content::models::world::TreasureDeath;
use empyrean_tables::enums::{
    TreasureArmorType, TreasureHeritageGroup, TreasureItemCategory, TreasureItemType,
    TreasureWeaponType, WeenieClassName,
};
use empyrean_tables::logic::tables::heritage_chance;

use crate::factories::entity::treasure_roll::TreasureRoll;
use crate::factories::loot_generation_factory_melee::has_melee_mutations;
use crate::World;

/// One class of a world's pool, as it is drawn.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Entry {
    wcid: WeenieClassName,
    weight: i32,
    heritage: Option<TreasureHeritageGroup>,
    weapon_type: TreasureWeaponType,
    armor_type: TreasureArmorType,
}

/// A world's own pools, by kind and tier, and mixes, by group and number.
#[derive(Debug, Default)]
pub struct WorldPools {
    pools: HashMap<(TreasureItemType, i32), Vec<Entry>>,
    mixes: HashMap<(TreasureItemCategory, i32), Vec<(TreasureItemType, i32)>>,
}

/// A weight as a draw adds it up: every weight is at most [`loot_pools::MAX_WEIGHT`].
fn weight(w: u32) -> i32 {
    i32::try_from(w).unwrap_or(i32::MAX)
}

/// One of `items`, each as likely as its weight beside the others: one draw from 1 to their whole
/// weight. `None`, and no draw, when there is nothing to draw.
fn draw<T>(items: &[T], weight: impl Fn(&T) -> i32) -> Option<&T> {
    let total: i32 = items.iter().map(&weight).sum();
    if total <= 0 {
        return None;
    }
    let mut left = ThreadSafeRandom::next(1, total);
    for item in items {
        left -= weight(item);
        if left <= 0 {
            return Some(item);
        }
    }
    items.last()
}

impl WorldPools {
    /// The world's own pools and mixes, read on first use; `None` for a world with neither, whose
    /// loot is ACE's throughout.
    #[must_use]
    pub fn of(w: &World) -> Option<Arc<Self>> {
        w.loot_tables
            .world_pools
            .get_or_init(|| Self::read(w))
            .clone()
    }

    fn read(w: &World) -> Option<Arc<Self>> {
        let pools = w.content.get_loot_pools();
        let mixes = w.content.get_loot_mixes();
        if pools.is_empty() && mixes.is_empty() {
            return None;
        }
        let out = Self::build(&pools, &mixes, |p, e| entry(w, p, e));
        log::info!(
            "Loot: the world's own {} loot pools and {} kind mixes stand in for ACE's of their kinds",
            pools.len(),
            mixes.len()
        );
        Some(Arc::new(out))
    }

    /// `pools` and `mixes` as a world holding them draws from them, every entry as written: none
    /// is checked against a world's weenies. For setting rows beside ACE's own tables.
    #[must_use]
    pub fn of_rows(pools: &[LootPool], mixes: &[LootMix]) -> Self {
        Self::build(pools, mixes, |_, e| Some(entry_of(e)))
    }

    fn build(
        pools: &[LootPool],
        mixes: &[LootMix],
        entry: impl Fn(&LootPool, &PoolEntry) -> Option<Entry>,
    ) -> Self {
        let mut out = Self::default();
        for p in pools {
            let Some(kind) = p.kind() else {
                continue;
            };
            let tier = i32::try_from(p.tier).unwrap_or(0);
            let entries = p.entries.iter().filter_map(|e| entry(p, e)).collect();
            out.pools.insert((kind, tier), entries);
        }
        for m in mixes {
            let Some(group) = m.group() else {
                continue;
            };
            let selection = i32::try_from(m.selection).unwrap_or(0);
            let kinds = m
                .entries
                .iter()
                .filter_map(|e| Some((loot_pools::kind_of(&e.kind)?, weight(e.weight))))
                .collect();
            out.mixes.insert((group, selection), kinds);
        }
        out
    }

    /// The kind the world's own mix gives an item of `category`, the mix the treasure type names
    /// for it being `selection`; `None` when the world has no such mix.
    #[must_use]
    pub fn roll_kind(
        &self,
        category: TreasureItemCategory,
        selection: i32,
    ) -> Option<TreasureItemType> {
        let mix = self.mixes.get(&(category, selection))?;
        Some(draw(mix, |&(_, w)| w).map_or(TreasureItemType::Undef, |&(kind, _)| kind))
    }

    /// An item of `kind` from the world's own pool of it at `treasure_death`'s tier, as ACE's roll
    /// gives one: a weapon with its weapon type, a caster as a caster, armor with its armor type,
    /// a piece of society armor as society armor. `None` when the world has no such pool; a roll
    /// of no class when the world can make none of the pool's entries.
    #[must_use]
    pub fn roll(
        &self,
        treasure_death: &TreasureDeath,
        kind: TreasureItemType,
    ) -> Option<TreasureRoll> {
        let entries = self.pools.get(&(kind, treasure_death.tier))?;
        let mut roll = TreasureRoll::with_item_type(kind);
        // The heritage, rolled as ACE rolls one for its own heritage tables, only when an entry
        // is for one.
        let heritage = entries
            .iter()
            .any(|e| e.heritage.is_some())
            .then(|| heritage_chance::roll(treasure_death.unknown_chances, true));
        let fits: Vec<&Entry> = entries
            .iter()
            .filter(|e| e.heritage.is_none() || e.heritage == heritage)
            .collect();
        let from = if fits.is_empty() {
            entries.iter().collect()
        } else {
            fits
        };
        let Some(e) = draw(&from, |e| e.weight) else {
            roll.wcid = WeenieClassName::undef;
            return Some(roll);
        };
        roll.wcid = e.wcid;
        roll.weapon_type = e.weapon_type;
        roll.armor_type = e.armor_type;
        if kind == TreasureItemType::Caster {
            roll.weapon_type = TreasureWeaponType::Caster;
        }
        if matches!(
            kind,
            TreasureItemType::SocietyArmor
                | TreasureItemType::SocietyBreastplate
                | TreasureItemType::SocietyGauntlets
                | TreasureItemType::SocietyGirth
                | TreasureItemType::SocietyGreaves
                | TreasureItemType::SocietyHelm
                | TreasureItemType::SocietyPauldrons
                | TreasureItemType::SocietyTassets
                | TreasureItemType::SocietyVambraces
                | TreasureItemType::SocietySollerets
        ) {
            roll.item_type = TreasureItemType::SocietyArmor;
            roll.armor_type = TreasureArmorType::Society;
        }
        Some(roll)
    }
}

/// `e` of the pool `p` as it is drawn; `None`, said in the log, when the world can't make it.
fn entry(w: &World, p: &LootPool, e: &PoolEntry) -> Option<Entry> {
    let made = entry_of(e);
    let why = if w.content.get_cached_weenie(e.class).is_none() {
        Some("the world has no weenie of it")
    } else if made.weapon_type.is_melee_weapon()
        && !has_melee_mutations(w, e.class, made.weapon_type)
    {
        Some("its weapon skill and weapon type name no melee weapon mutation")
    } else {
        None
    };
    if let Some(why) = why {
        log::warn!("Loot: {} leaves out class {}: {why}", p.item(), e.class);
        return None;
    }
    Some(made)
}

/// `e` as it is drawn.
fn entry_of(e: &PoolEntry) -> Entry {
    let weapon_type = e
        .weapon_type
        .as_deref()
        .and_then(loot_pools::weapon_type_of)
        .unwrap_or(TreasureWeaponType::Undef);
    let armor_type = e
        .armor_type
        .as_deref()
        .and_then(loot_pools::armor_type_of)
        .unwrap_or(TreasureArmorType::Undef);
    Entry {
        wcid: WeenieClassName(e.class.cast_signed()),
        weight: weight(e.weight),
        heritage: e.heritage.as_deref().and_then(loot_pools::heritage_of),
        weapon_type,
        armor_type,
    }
}
