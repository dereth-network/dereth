//! Not ACE: ACE's end-of-retail loot pools and kind mixes written out as a world's own rows
//! ([`empyrean_content::loot_pools`]), so a world can start from pools and mixes it holds and edit
//! them, rather than from the server's tables.
//!
//! Each spell selection is ACE's for its code, and each kind of item's cantrips ACE's for it: every
//! family the roll can reach, weighted by its chance, with its spell at each level as ACE's level
//! progression has it.
//!
//! Each pool is what ACE's roll of its kind gives at its tier: every class the roll can reach,
//! weighted by its chance, with the weapon or armor type the roll gives it, and, where ACE rolls a
//! heritage first (bows, the heritage armors, clothing), one entry per heritage.
//! Each mix is a treasure profile's kinds, weighted by their chances. Weights are whole numbers, the
//! likeliest entry of a pool or mix [`MAX_WEIGHT`], so a chance is kept to five places of the
//! likeliest's.
//!
//! What the rows can't say:
//! - the treasure type's loot quality modifier, which ACE uses to shift a few kinds' rolls (mana
//!   stones, consumables, healing kits, lockpicks, spell components, pet devices) toward their
//!   later entries: the rows are those rolls at no modifier;
//! - for bows, heritage profile 19, which ACE rolls without Viamontian there and a pool rolls with
//!   it (as ACE's armor and clothing do);
//! - the pieces of society armor, which ACE makes only for a treasure profile that names a society,
//!   not a heritage: they have no pools and stay ACE's;
//! - scrolls (made from their spell, so never pooled).
//!
//! The Infiltration era's tables ([`empyrean_tables::logic::era::infiltration`]) are written out the
//! same way ([`era_rows`], [`era_spell_rows`]), so a world can go on from February 2005's loot: its
//! weapons by kind, heritage and tier, each with the mutation script the era makes it with, its
//! armor, clothing, jewelry, food, spells and cantrips. The kinds it has no table of its own for,
//! and the mixes, are ACE's. Beside the above, its rows can't say what the era's rules do rather
//! than its tables: a shield's own cantrips, and an aptitude cantrip of the weapon's own skill.

use std::collections::BTreeMap;

use empyrean_content::loot_pools::{
    LootCantrips, LootMix, LootPool, LootSpells, MixEntry, PoolEntry, SpellFamily, MAX_TIER,
    MAX_WEIGHT,
};
use empyrean_entity::enums::SpellId;
use empyrean_tables::entity::ChanceTable;
use empyrean_tables::enums::{
    TreasureArmorType, TreasureHeritageGroup, TreasureItemCategory, TreasureItemType,
    TreasureWeaponType, WeenieClassName,
};
use empyrean_tables::era::infiltration as t;
use empyrean_tables::logic::era::infiltration as era;
use empyrean_tables::logic::tables::{heritage_chance as heritage_logic, spell_level_progression};
use empyrean_tables::logic::wcids::pet_device_wcids::PET_DEVICES;
use empyrean_tables::tables::cantrips::{
    armor_cantrips, jewelry_cantrips, melee_cantrips, missile_cantrips, wand_cantrips,
};
use empyrean_tables::tables::spell_selection_table::SPELL_SELECTION_GROUP;
use empyrean_tables::tables::wcids::armor_wcids as armor;
use empyrean_tables::tables::wcids::weapons;
use empyrean_tables::tables::{
    armor_type_chance, gem_class_chance, gem_material_chance, heritage_chance, pet_device_chance,
    treasure_profile_item, treasure_profile_magic_item, treasure_profile_mundane, wcids,
    weapon_type_chance,
};

/// The heritages ACE rolls a heritage-dependent roll for.
const HERITAGES: [TreasureHeritageGroup; 4] = [
    TreasureHeritageGroup::Aluvian,
    TreasureHeritageGroup::Gharundim,
    TreasureHeritageGroup::Sho,
    TreasureHeritageGroup::Viamontian,
];

/// The weapon types ACE's weapon roll makes a melee weapon of, whichever it rolled: it picks
/// heavy, light or finesse evenly instead.
const MELEE: [TreasureWeaponType; 7] = [
    TreasureWeaponType::Axe,
    TreasureWeaponType::Dagger,
    TreasureWeaponType::Mace,
    TreasureWeaponType::Spear,
    TreasureWeaponType::Staff,
    TreasureWeaponType::Sword,
    TreasureWeaponType::Unarmed,
];

/// What one roll gives: a class, and what the pool entry says of it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Drop {
    class: u32,
    heritage: Option<i32>,
    weapon_type: Option<i32>,
    armor_type: Option<i32>,
    script: Option<&'static str>,
}

/// Each drop's chance, summed where two of a roll's paths reach the same one.
#[derive(Default)]
struct Chances(BTreeMap<Drop, f64>);

impl Chances {
    fn add(&mut self, wcid: WeenieClassName, p: f64, heritage: Option<TreasureHeritageGroup>) {
        self.add_typed(wcid, p, heritage, None, None);
    }

    fn add_typed(
        &mut self,
        wcid: WeenieClassName,
        p: f64,
        heritage: Option<TreasureHeritageGroup>,
        weapon_type: Option<TreasureWeaponType>,
        armor_type: Option<TreasureArmorType>,
    ) {
        let Ok(class) = u32::try_from(wcid.0) else {
            return;
        };
        if class == 0 || p <= 0.0 {
            return;
        }
        let d = Drop {
            class,
            heritage: heritage.map(|h| h.0),
            weapon_type: weapon_type.map(|t| t.0),
            armor_type: armor_type.map(|t| t.0),
            script: None,
        };
        *self.0.entry(d).or_insert(0.0) += p;
    }

    /// Every class of `table`, at `p` times its chance.
    fn table(
        &mut self,
        table: &ChanceTable<WeenieClassName>,
        p: f64,
        heritage: Option<TreasureHeritageGroup>,
        weapon_type: Option<TreasureWeaponType>,
        armor_type: Option<TreasureArmorType>,
    ) {
        for (wcid, q) in chances(table) {
            self.add_typed(wcid, p * q, heritage, weapon_type, armor_type);
        }
    }

    /// Every weapon of `table`, an earlier era's of `weapon_type`, at `p` times its chance, each with
    /// the weapon type and script the era makes it with.
    fn era_weapons(
        &mut self,
        table: &ChanceTable<WeenieClassName>,
        p: f64,
        heritage: Option<TreasureHeritageGroup>,
        weapon_type: TreasureWeaponType,
    ) {
        for (wcid, q) in chances(table) {
            let (made_as, script) = era::weapon_kind(weapon_type, wcid);
            let Ok(class) = u32::try_from(wcid.0) else {
                continue;
            };
            if class == 0 || p * q <= 0.0 {
                continue;
            }
            let d = Drop {
                class,
                heritage: heritage.map(|h| h.0),
                weapon_type: Some(made_as.0),
                armor_type: None,
                script: Some(script),
            };
            *self.0.entry(d).or_insert(0.0) += p * q;
        }
    }

    /// Every class of `list`, picked evenly, at `p` between them.
    fn even(&mut self, list: &[WeenieClassName], p: f64, heritage: Option<TreasureHeritageGroup>) {
        #[allow(clippy::cast_precision_loss)] // a list of a few dozen
        let each = p / list.len().max(1) as f64;
        for &wcid in list {
            self.add(wcid, each, heritage);
        }
    }

    fn pool(self, kind: TreasureItemType, tier: u32) -> Option<LootPool> {
        let most = self.0.values().copied().fold(0.0, f64::max);
        if most <= 0.0 {
            return None;
        }
        let entries = self
            .0
            .into_iter()
            .map(|(d, p)| PoolEntry {
                spell_code: None,
                script: d.script.map(str::to_owned),
                class: d.class,
                weight: scaled(p, most),
                heritage: d.heritage.map(|h| {
                    name(
                        TreasureHeritageGroup::ALL,
                        TreasureHeritageGroup::NAMES,
                        TreasureHeritageGroup(h),
                    )
                }),
                weapon_type: d.weapon_type.map(|t| {
                    name(
                        TreasureWeaponType::ALL,
                        TreasureWeaponType::NAMES,
                        TreasureWeaponType(t),
                    )
                }),
                armor_type: d.armor_type.map(|t| {
                    name(
                        TreasureArmorType::ALL,
                        TreasureArmorType::NAMES,
                        TreasureArmorType(t),
                    )
                }),
            })
            .collect();
        Some(LootPool {
            kind: name(TreasureItemType::ALL, TreasureItemType::NAMES, kind),
            tier,
            entries,
        })
    }
}

/// `p` as a whole weight beside the likeliest, `most`, which weighs [`MAX_WEIGHT`]; at least 1.
fn scaled(p: f64, most: f64) -> u32 {
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // within 1..=MAX_WEIGHT
    let w = (p / most * f64::from(MAX_WEIGHT)).round() as u32;
    w.clamp(1, MAX_WEIGHT)
}

/// The name `names` gives `v`, as rows write it.
fn name<T: PartialEq + Copy>(all: &[T], names: &[&str], v: T) -> String {
    all.iter()
        .zip(names)
        .find(|(a, _)| **a == v)
        .map_or_else(String::new, |(_, n)| (*n).to_owned())
}

/// Each value `table` rolls with no quality modifier, and its chance: a weight table's weights
/// over their sum; else each entry's chance as the running total reaches it, what the chances
/// leave going to the last entry with any, as the roll falls through to it.
pub fn chances<T: Clone>(table: &ChanceTable<T>) -> Vec<(T, f64)> {
    let entries = table.entries();
    if table.is_weighted() {
        let sum: f64 = entries.iter().map(|e| f64::from(e.1)).sum();
        if sum <= 0.0 {
            return Vec::new();
        }
        return entries
            .iter()
            .map(|e| (e.0.clone(), f64::from(e.1) / sum))
            .collect();
    }
    let mut out: Vec<(T, f64)> = Vec::with_capacity(entries.len());
    let mut total = 0.0f32;
    let mut reached = 0.0f64;
    for (v, c) in entries {
        total += c;
        let now = f64::from(total).min(1.0);
        out.push((v.clone(), (now - reached).max(0.0)));
        reached = reached.max(now);
    }
    if reached < 1.0 {
        if let Some(last) = entries.iter().rposition(|e| e.1 > 0.0) {
            out[last].1 += 1.0 - reached;
        }
    }
    out
}

/// The table for `tier` (1 to 8) of a list of per-tier tables, `None` past its end.
fn at_tier<T: Clone + 'static>(
    tiers: &[&'static ChanceTable<T>],
    tier: u32,
) -> Option<&'static ChanceTable<T>> {
    tiers
        .get(usize::try_from(tier).ok()?.checked_sub(1)?)
        .copied()
}

/// ACE's pool of `kind` at `tier`, `None` where its roll reaches no class.
#[must_use]
#[allow(clippy::too_many_lines)] // one arm a kind, as ACE's roll has
pub fn ace_pool(kind: TreasureItemType, tier: u32) -> Option<LootPool> {
    let mut c = Chances::default();
    let clamped = tier.clamp(1, 6);
    match kind {
        TreasureItemType::Pyreal => c.add(WeenieClassName::coinstack, 1.0, None),
        TreasureItemType::Gem => {
            for (class, p) in chances(at_tier(&gem_class_chance::GEM_CLASS_CHANCES, clamped)?) {
                let class = u32::try_from(class.clamp(1, 6)).unwrap_or(1);
                for (gem, q) in chances(at_tier(&gem_material_chance::GEM_MATERIAL_CHANCES, class)?)
                {
                    c.add(gem.class_name, p * q, None);
                }
            }
        }
        TreasureItemType::Jewelry => {
            c.table(
                at_tier(&wcids::jewelry_wcids::TIER_CHANCES, clamped)?,
                1.0,
                None,
                None,
                None,
            );
        }
        TreasureItemType::ArtObject => {
            c.table(
                at_tier(&wcids::generic_wcids::TIER_CHANCES, clamped)?,
                1.0,
                None,
                None,
                None,
            );
        }
        TreasureItemType::Weapon => weapon(&mut c, tier)?,
        TreasureItemType::Armor => armor_kind(&mut c, tier)?,
        TreasureItemType::Clothing => {
            for (h, table) in [
                &wcids::clothing_wcids::CLOTHING_WCIDS_ALUVIAN,
                &wcids::clothing_wcids::CLOTHING_WCIDS_GHARUNDIM,
                &wcids::clothing_wcids::CLOTHING_WCIDS_SHO,
                &wcids::clothing_wcids::CLOTHING_WCIDS_VIAMONTIAN,
            ]
            .into_iter()
            .enumerate()
            {
                c.table(table, 1.0, Some(HERITAGES[h]), None, None);
            }
        }
        TreasureItemType::Caster => {
            c.table(
                at_tier(&weapons::caster_wcids::CASTER_TIERS, tier)?,
                1.0,
                None,
                None,
                None,
            );
        }
        TreasureItemType::ManaStone => {
            c.table(
                at_tier(&wcids::mana_stone_wcids::MANA_STONE_TIERS, tier)?,
                1.0,
                None,
                None,
                None,
            );
        }
        TreasureItemType::Consumable => {
            c.table(
                at_tier(&wcids::consume_wcids::CONSUME_TIERS, tier)?,
                1.0,
                None,
                None,
                None,
            );
        }
        TreasureItemType::HealKit => {
            c.table(
                at_tier(&wcids::heal_kit_wcids::HEAL_KIT_TIERS, tier)?,
                1.0,
                None,
                None,
                None,
            );
        }
        TreasureItemType::Lockpick => {
            c.table(
                at_tier(&wcids::lockpick_wcids::LOCKPICK_TIERS, tier)?,
                1.0,
                None,
                None,
                None,
            );
        }
        TreasureItemType::SpellComponent => {
            use wcids::spell_component_wcids::{
                GLYPHS, INKS, LEVEL8_SPELL_COMPONENT_CHANCE, PEA_TIERS, QUILLS,
            };
            let level8 = if tier >= 7 {
                chances(&LEVEL8_SPELL_COMPONENT_CHANCE)
                    .into_iter()
                    .filter(|(v, _)| *v)
                    .map(|(_, p)| p)
                    .sum()
            } else {
                0.0
            };
            c.table(&QUILLS, level8 / 3.0, None, None, None);
            c.table(&INKS, level8 / 3.0, None, None, None);
            c.even(&GLYPHS, level8 / 3.0, None);
            c.table(at_tier(&PEA_TIERS, tier)?, 1.0 - level8, None, None, None);
        }
        TreasureItemType::Cloak => c.even(&wcids::cloak_wcids::CLOAK_WCIDS, 1.0, None),
        TreasureItemType::PetDevice => {
            let families = PET_DEVICES.len().max(1);
            #[allow(clippy::cast_precision_loss)] // a few dozen families
            let each = 1.0 / families as f64;
            for (level, p) in chances(at_tier(&pet_device_chance::PET_LEVEL_CHANCES, tier)?) {
                let Some(&index) = wcids::pet_device_wcids::PET_LEVEL_INDEXES.get(&level) else {
                    continue;
                };
                for family in PET_DEVICES.iter() {
                    if let Some(&wcid) = family.get(usize::try_from(index).ok()?) {
                        c.add(wcid, p * each, None);
                    }
                }
            }
        }
        TreasureItemType::EncapsulatedSpirit => {
            c.add(WeenieClassName::ace49485_encapsulatedspirit, 1.0, None);
        }
        _ => return None,
    }
    c.pool(kind, tier)
}

/// ACE's weapon roll at `tier`: a weapon type by its retail chances, then a melee weapon (heavy,
/// light or finesse evenly, then one of that skill's tables evenly), a bow by heritage, a crossbow,
/// atlatl or caster by tier, or a two-handed weapon (one of its tables evenly).
fn weapon(c: &mut Chances, tier: u32) -> Option<()> {
    let mut melee = 0.0;
    for (t, p) in chances(&weapon_type_chance::RETAIL_CHANCES) {
        if MELEE.contains(&t) {
            melee += p;
            continue;
        }
        match t {
            TreasureWeaponType::Bow => {
                for (h, tiers) in [
                    (
                        TreasureHeritageGroup::Aluvian,
                        &weapons::bow_wcids_aluvian::BOW_TIERS,
                    ),
                    (
                        TreasureHeritageGroup::Gharundim,
                        &weapons::bow_wcids_gharundim::BOW_TIERS,
                    ),
                    (
                        TreasureHeritageGroup::Sho,
                        &weapons::bow_wcids_sho::BOW_TIERS,
                    ),
                ] {
                    c.table(at_tier(tiers, tier)?, p, Some(h), Some(t), None);
                }
            }
            TreasureWeaponType::Crossbow => {
                c.table(
                    at_tier(&weapons::crossbow_wcids::CROSSBOW_TIERS, tier)?,
                    p,
                    None,
                    Some(t),
                    None,
                );
            }
            TreasureWeaponType::Atlatl => {
                c.table(
                    at_tier(&weapons::atlatl_wcids::ATLATL_TIERS, tier)?,
                    p,
                    None,
                    Some(t),
                    None,
                );
            }
            TreasureWeaponType::Caster => {
                c.table(
                    at_tier(&weapons::caster_wcids::CASTER_TIERS, tier)?,
                    p,
                    None,
                    Some(t),
                    None,
                );
            }
            TreasureWeaponType::TwoHandedWeapon => {
                typed(
                    c,
                    &weapons::two_handed_weapon_wcids::TWO_HANDED_WEAPON_TABLES,
                    p,
                );
            }
            _ => {}
        }
    }
    for tables in [
        &weapons::heavy_weapon_wcids::HEAVY_WEAPONS_TABLES[..],
        &weapons::light_weapon_wcids::LIGHT_WEAPONS_TABLES[..],
        &weapons::finesse_weapon_wcids::FINESSE_WEAPONS_TABLES[..],
    ] {
        typed(c, tables, melee / 3.0);
    }
    Some(())
}

/// One of `tables` evenly, at `p` between them, each giving its weapons its weapon type.
fn typed(
    c: &mut Chances,
    tables: &[(&'static ChanceTable<WeenieClassName>, TreasureWeaponType)],
    p: f64,
) {
    #[allow(clippy::cast_precision_loss)] // a few dozen tables
    let each = p / tables.len().max(1) as f64;
    for (table, t) in tables {
        c.table(table, each, None, Some(*t), None);
    }
}

/// ACE's armor roll at `tier`: an armor type by the tier's chances, then its table, by heritage for
/// the heritage armors, one of the three societies evenly for society armor, and by tier for
/// over-robes.
fn armor_kind(c: &mut Chances, tier: u32) -> Option<()> {
    use TreasureArmorType as A;
    for (t, p) in chances(at_tier(&armor_type_chance::ARMOR_TIERS, tier)?) {
        let plain = match t {
            A::Leather => Some(&armor::LEATHER_WCIDS),
            A::StuddedLeather => Some(&armor::STUDDED_LEATHER_WCIDS),
            A::Chainmail => Some(&armor::CHAINMAIL_WCIDS),
            A::Covenant => Some(&armor::COVENANT_WCIDS),
            A::Olthoi => Some(&armor::OLTHOI_WCIDS),
            A::Haebrean => Some(&armor::HAEBREAN_WCIDS),
            A::KnorrAcademy => Some(&armor::KNORR_ACADEMY_WCIDS),
            A::Sedgemail => Some(&armor::SEDGEMAIL_LEATHER_WCIDS),
            A::Overrobe if tier < 6 => Some(&armor::OVER_ROBE_T3_T5_WCIDS),
            A::Overrobe => Some(&armor::OVER_ROBE_T6_T8_WCIDS),
            _ => None,
        };
        if let Some(table) = plain {
            c.table(table, p, None, None, Some(t));
            continue;
        }
        let by_heritage: Option<[(A, &ChanceTable<WeenieClassName>); 4]> = match t {
            A::Platemail => Some([
                (A::Platemail, &armor::PLATEMAIL_WCIDS),
                (A::Scalemail, &armor::SCALEMAIL_WCIDS),
                (A::Yoroi, &armor::YOROI_WCIDS),
                (A::Diforsa, &armor::DIFORSA_WCIDS),
            ]),
            A::HeritageLow => Some([
                (A::Celdon, &armor::CELDON_WCIDS),
                (A::Amuli, &armor::AMULI_WCIDS),
                (A::Koujia, &armor::KOUJIA_WCIDS),
                (A::Tenassa, &armor::TENASSA_WCIDS),
            ]),
            A::HeritageHigh => Some([
                (A::Lorica, &armor::LORICA_WCIDS),
                (A::Nariyid, &armor::NARIYID_WCIDS),
                (A::Chiran, &armor::CHIRAN_WCIDS),
                (A::Alduressa, &armor::ALDURESSA_WCIDS),
            ]),
            A::OlthoiHeritage => Some([
                (A::OlthoiCeldon, &armor::OLTHOI_CELDON_WCIDS),
                (A::OlthoiAmuli, &armor::OLTHOI_AMULI_WCIDS),
                (A::OlthoiKoujia, &armor::OLTHOI_KOUJIA_WCIDS),
                (A::OlthoiAlduressa, &armor::OLTHOI_ALDURESSA_WCIDS),
            ]),
            _ => None,
        };
        if let Some(by) = by_heritage {
            for (h, (own, table)) in HERITAGES.into_iter().zip(by) {
                c.table(table, p, Some(h), None, Some(own));
            }
            continue;
        }
        if t == A::Society {
            for (own, table) in [
                (A::CelestialHand, &armor::CELESTIAL_HAND_WCIDS),
                (A::EldrytchWeb, &armor::ELDRYTCH_WEB_WCIDS),
                (A::RadiantBlood, &armor::RADIANT_BLOOD_WCIDS),
            ] {
                c.table(table, p / 3.0, None, None, Some(own));
            }
        }
    }
    Some(())
}

/// The Infiltration era's pool of `kind` at `tier`: from its own tables where it has them, else
/// ACE's; `None` where the roll reaches no class.
#[must_use]
pub fn era_pool(kind: TreasureItemType, tier: u32) -> Option<LootPool> {
    let mut c = Chances::default();
    let clamped = tier.clamp(1, 6);
    match kind {
        TreasureItemType::Jewelry => c.table(
            at_tier(&t::jewelry_wcids::TIER_CHANCES, clamped)?,
            1.0,
            None,
            None,
            None,
        ),
        TreasureItemType::Weapon => {
            for (weapon_type, p) in chances(&t::weapon_type_chance::RETAIL_CHANCES) {
                era_weapon(&mut c, weapon_type, tier, p)?;
            }
        }
        TreasureItemType::Caster => {
            for (wcid, p) in chances(at_tier(&t::caster_wcids::CASTER_TIERS, tier)?) {
                c.add(wcid, p, None);
            }
            // A caster's pool has no weapon type to name its script by.
            let mut pool = c.pool(kind, tier)?;
            for e in &mut pool.entries {
                e.script = Some("caster".to_owned());
            }
            return Some(pool);
        }
        TreasureItemType::Armor => era_armor(&mut c, tier)?,
        TreasureItemType::Clothing => {
            for (h, table) in HERITAGES.into_iter().zip([
                &t::clothing_wcids::CLOTHING_WCIDS_ALUVIAN,
                &t::clothing_wcids::CLOTHING_WCIDS_GHARUNDIM,
                &t::clothing_wcids::CLOTHING_WCIDS_SHO,
            ]) {
                c.table(table, 1.0, Some(h), None, None);
            }
        }
        TreasureItemType::Consumable => c.table(
            at_tier(&t::consume_wcids::CONSUME_TIERS, tier)?,
            1.0,
            None,
            None,
            None,
        ),
        _ => return ace_pool(kind, tier),
    }
    c.pool(kind, tier)
}

/// The Infiltration era's weapons of `weapon_type` at `tier`, at `p`: by heritage but for
/// crossbows, atlatls and casters.
fn era_weapon(c: &mut Chances, weapon_type: TreasureWeaponType, tier: u32, p: f64) -> Option<()> {
    use TreasureWeaponType as W;
    let clamped = tier.clamp(1, 6);
    let first = |one, rest| if tier > 1 { rest } else { one };
    let by_heritage: [&'static ChanceTable<WeenieClassName>; 3] = match weapon_type {
        W::Sword => [
            at_tier(&t::sword_wcids_aluvian::WEAPON_TIERS, clamped)?,
            at_tier(&t::sword_wcids_gharundim::WEAPON_TIERS, clamped)?,
            at_tier(&t::sword_wcids_sho::WEAPON_TIERS, clamped)?,
        ],
        W::Dagger => [
            at_tier(&t::dagger_wcids_aluvian_sho::WEAPON_TIERS, clamped)?,
            at_tier(&t::dagger_wcids_gharundim::WEAPON_TIERS, clamped)?,
            at_tier(&t::dagger_wcids_aluvian_sho::WEAPON_TIERS, clamped)?,
        ],
        W::Mace => [
            first(
                &t::mace_wcids::MACE_WCIDS_ALUVIAN_T1,
                &t::mace_wcids::MACE_WCIDS_ALUVIAN,
            ),
            first(
                &t::mace_wcids::MACE_WCIDS_GHARUNDIM_T1,
                &t::mace_wcids::MACE_WCIDS_GHARUNDIM,
            ),
            first(
                &t::mace_wcids::MACE_WCIDS_SHO_T1,
                &t::mace_wcids::MACE_WCIDS_SHO,
            ),
        ],
        W::Axe => [
            first(
                &t::axe_wcids::AXE_WCIDS_ALUVIAN_T1,
                &t::axe_wcids::AXE_WCIDS_ALUVIAN,
            ),
            first(
                &t::axe_wcids::AXE_WCIDS_GHARUNDIM_T1,
                &t::axe_wcids::AXE_WCIDS_GHARUNDIM,
            ),
            first(
                &t::axe_wcids::AXE_WCIDS_SHO_T1,
                &t::axe_wcids::AXE_WCIDS_SHO,
            ),
        ],
        W::Spear => [
            first(
                &t::spear_wcids::SPEAR_WCIDS_ALUVIAN_T1,
                &t::spear_wcids::SPEAR_WCIDS_ALUVIAN,
            ),
            first(
                &t::spear_wcids::SPEAR_WCIDS_GHARUNDIM_T1,
                &t::spear_wcids::SPEAR_WCIDS_GHARUNDIM,
            ),
            first(
                &t::spear_wcids::SPEAR_WCIDS_SHO_T1,
                &t::spear_wcids::SPEAR_WCIDS_SHO,
            ),
        ],
        W::Unarmed => [
            first(
                &t::unarmed_wcids::UNARMED_WCIDS_ALUVIAN_T1,
                &t::unarmed_wcids::UNARMED_WCIDS_ALUVIAN,
            ),
            first(
                &t::unarmed_wcids::UNARMED_WCIDS_GHARUNDIM_T1,
                &t::unarmed_wcids::UNARMED_WCIDS_GHARUNDIM,
            ),
            first(
                &t::unarmed_wcids::UNARMED_WCIDS_SHO_T1,
                &t::unarmed_wcids::UNARMED_WCIDS_SHO,
            ),
        ],
        W::Staff => [
            first(
                &t::staff_wcids::STAFF_WCIDS_ALUVIAN_T1,
                &t::staff_wcids::STAFF_WCIDS_ALUVIAN,
            ),
            first(
                &t::staff_wcids::STAFF_WCIDS_GHARUNDIM_T1,
                &t::staff_wcids::STAFF_WCIDS_GHARUNDIM,
            ),
            first(
                &t::staff_wcids::STAFF_WCIDS_SHO_T1,
                &t::staff_wcids::STAFF_WCIDS_SHO,
            ),
        ],
        W::Bow => [
            at_tier(&t::bow_wcids_aluvian::BOW_TIERS, tier)?,
            at_tier(&t::bow_wcids_gharundim::BOW_TIERS, tier)?,
            at_tier(&t::bow_wcids_sho::BOW_TIERS, tier)?,
        ],
        _ => {
            let table = match weapon_type {
                W::Crossbow => at_tier(&t::crossbow_wcids::CROSSBOW_TIERS, tier)?,
                W::Atlatl => at_tier(&t::atlatl_wcids::ATLATL_TIERS, tier)?,
                W::Caster => at_tier(&t::caster_wcids::CASTER_TIERS, tier)?,
                _ => return Some(()),
            };
            c.era_weapons(table, p, None, weapon_type);
            return Some(());
        }
    };
    for (h, table) in HERITAGES.into_iter().zip(by_heritage) {
        c.era_weapons(table, p, Some(h), weapon_type);
    }
    Some(())
}

/// The Infiltration era's armor at `tier`: a type by the tier's chances, then its table, by
/// heritage for platemail and the heritage armors.
fn era_armor(c: &mut Chances, tier: u32) -> Option<()> {
    use t::armor_wcids as a;
    use TreasureArmorType as A;
    for (armor_type, p) in chances(at_tier(&t::armor_type_chance::ARMOR_TIERS, tier)?) {
        let by_heritage: [(A, &ChanceTable<WeenieClassName>); 3] = match armor_type {
            A::Leather => {
                c.table(&a::LEATHER_WCIDS, p, None, None, Some(armor_type));
                continue;
            }
            A::StuddedLeather => {
                c.table(&a::STUDDED_LEATHER_WCIDS, p, None, None, Some(armor_type));
                continue;
            }
            A::Chainmail => {
                c.table(&a::CHAINMAIL_WCIDS, p, None, None, Some(armor_type));
                continue;
            }
            A::Covenant => {
                c.table(&a::COVENANT_WCIDS, p, None, None, Some(armor_type));
                continue;
            }
            A::Platemail => [
                (A::Platemail, &a::PLATEMAIL_WCIDS),
                (A::Scalemail, &a::SCALEMAIL_WCIDS),
                (A::Yoroi, &a::YOROI_WCIDS),
            ],
            A::HeritageLow => [
                (A::Celdon, &a::CELDON_WCIDS),
                (A::Amuli, &a::AMULI_WCIDS),
                (A::Koujia, &a::KOUJIA_WCIDS),
            ],
            A::HeritageHigh => [
                (A::Lorica, &a::LORICA_WCIDS),
                (A::Nariyid, &a::NARIYID_WCIDS),
                (A::Chiran, &a::CHIRAN_WCIDS),
            ],
            _ => continue,
        };
        for (h, (own, table)) in HERITAGES.into_iter().zip(by_heritage) {
            c.table(table, p, Some(h), None, Some(own));
        }
    }
    Some(())
}

/// ACE's mix `selection` of `group`: the kinds its treasure profile rolls, by their chances.
#[must_use]
pub fn ace_mix(group: TreasureItemCategory, selection: u32) -> Option<LootMix> {
    let profiles: &[&ChanceTable<TreasureItemType>] = match group {
        TreasureItemCategory::Item => &treasure_profile_item::ITEM_PROFILES,
        TreasureItemCategory::MagicItem => &treasure_profile_magic_item::MAGIC_ITEM_PROFILES,
        TreasureItemCategory::MundaneItem => &treasure_profile_mundane::MUNDANE_PROFILES,
        _ => return None,
    };
    let table = at_tier(profiles, selection)?;
    let mut kinds: BTreeMap<i32, f64> = BTreeMap::new();
    for (k, p) in chances(table) {
        if k != TreasureItemType::Undef && p > 0.0 {
            *kinds.entry(k.0).or_insert(0.0) += p;
        }
    }
    let most = kinds.values().copied().fold(0.0, f64::max);
    if most <= 0.0 {
        return None;
    }
    Some(LootMix {
        group: name(
            TreasureItemCategory::ALL,
            TreasureItemCategory::NAMES,
            group,
        ),
        selection,
        entries: kinds
            .into_iter()
            .map(|(k, p)| MixEntry {
                kind: name(
                    TreasureItemType::ALL,
                    TreasureItemType::NAMES,
                    TreasureItemType(k),
                ),
                weight: scaled(p, most),
                tier: None,
            })
            .collect(),
    })
}

/// Every pool and mix of ACE's end-of-retail loot, as a world's own rows: each poolable kind at
/// each tier, and each group's every treasure profile.
#[must_use]
pub fn ace_rows() -> (Vec<LootPool>, Vec<LootMix>) {
    (pools(ace_pool), ace_mixes())
}

/// Every pool and mix of the Infiltration era's loot, as a world's own rows.
#[must_use]
pub fn era_rows() -> (Vec<LootPool>, Vec<LootMix>) {
    (pools(era_pool), ace_mixes())
}

/// Each poolable kind at each tier, as `pool` has it.
fn pools(pool: fn(TreasureItemType, u32) -> Option<LootPool>) -> Vec<LootPool> {
    TreasureItemType::ALL
        .iter()
        .filter(|k| empyrean_content::loot_pools::is_poolable(**k))
        .flat_map(|&k| (1..=MAX_TIER).filter_map(move |t| pool(k, t)))
        .collect()
}

/// Every mix of ACE's end-of-retail loot, as a world's own rows: each group's every treasure
/// profile.
#[must_use]
pub fn ace_mixes() -> Vec<LootMix> {
    [
        (
            TreasureItemCategory::Item,
            treasure_profile_item::ITEM_PROFILES.len(),
        ),
        (
            TreasureItemCategory::MagicItem,
            treasure_profile_magic_item::MAGIC_ITEM_PROFILES.len(),
        ),
        (
            TreasureItemCategory::MundaneItem,
            treasure_profile_mundane::MUNDANE_PROFILES.len(),
        ),
    ]
    .into_iter()
    .flat_map(|(g, n)| (1..=u32::try_from(n).unwrap_or(0)).filter_map(move |s| ace_mix(g, s)))
    .collect()
}

/// Whom the things of a treasure type are made for, by the number it names (`unknown_chances`),
/// from 1: each heritage or society by ACE's name for it, and its chance.
#[must_use]
pub fn ace_heritages() -> Vec<Vec<(String, f64)>> {
    let named = |(h, p)| {
        let all = TreasureHeritageGroup::ALL;
        (name(all, TreasureHeritageGroup::NAMES, h), p)
    };
    heritage_chance::HERITAGE_PROFILES
        .iter()
        .map(|t| chances(t).into_iter().map(named).collect())
        .collect()
}

/// The number whose heritages armor and clothing are made for, and the things of a world's own
/// pools, where a treasure type names `number`.
#[must_use]
pub fn ace_heritages_worn(number: u32) -> u32 {
    let of = i32::try_from(number).map_or(0, |n| heritage_logic::profile(n, true));
    u32::try_from(of).unwrap_or(0)
}

/// The families `table` rolls, each weighted by its chance (the likeliest [`MAX_WEIGHT`]), with its
/// `levels` spells as ACE's level progression has them; a spell with no progression of that many
/// is left out.
fn families(table: &ChanceTable<SpellId>, levels: usize) -> Vec<SpellFamily> {
    let mut by_first: BTreeMap<u32, f64> = BTreeMap::new();
    for (spell, p) in chances(table) {
        if spell != SpellId::Undef && p > 0.0 {
            *by_first.entry(spell.0).or_insert(0.0) += p;
        }
    }
    let most = by_first.values().copied().fold(0.0, f64::max);
    by_first
        .into_iter()
        .filter_map(|(first, p)| {
            let all = spell_level_progression::get_spell_levels(SpellId(first))?;
            (all.len() == levels).then(|| SpellFamily {
                levels: all.iter().map(|s| s.0).collect(),
                weight: scaled(p, most),
            })
        })
        .collect()
}

/// Every spell selection and every kind of item's cantrips of ACE's end-of-retail loot, as a
/// world's own rows.
#[must_use]
pub fn ace_spell_rows() -> (Vec<LootSpells>, Vec<LootCantrips>) {
    spell_rows(
        &SPELL_SELECTION_GROUP,
        [
            ("Armor", &armor_cantrips::ARMOR_CANTRIPS),
            ("Melee", &melee_cantrips::MELEE_CANTRIPS),
            ("Missile", &missile_cantrips::MISSILE_CANTRIPS),
            ("Caster", &wand_cantrips::CASTER_CANTRIPS),
            ("Jewelry", &jewelry_cantrips::JEWELRY_CANTRIPS),
        ],
    )
}

/// The Infiltration era's spell selections and cantrips, as [`ace_spell_rows`] has ACE's.
#[must_use]
pub fn era_spell_rows() -> (Vec<LootSpells>, Vec<LootCantrips>) {
    spell_rows(
        &t::spell_selection_table::SPELL_SELECTION_GROUP,
        [
            ("Armor", &t::armor_cantrips::ARMOR_CANTRIPS),
            ("Melee", &t::melee_cantrips::MELEE_CANTRIPS),
            ("Missile", &t::missile_cantrips::MISSILE_CANTRIPS),
            ("Caster", &t::wand_cantrips::CASTER_CANTRIPS),
            ("Jewelry", &t::jewelry_cantrips::JEWELRY_CANTRIPS),
        ],
    )
}

fn spell_rows(
    selections: &[&ChanceTable<SpellId>],
    kinds: [(&str, &ChanceTable<SpellId>); 5],
) -> (Vec<LootSpells>, Vec<LootCantrips>) {
    let spells = selections
        .iter()
        .zip(1u32..)
        .filter_map(|(table, code)| {
            let entries = families(table, 8);
            (!entries.is_empty()).then_some(LootSpells { code, entries })
        })
        .collect();
    let cantrips = kinds
        .into_iter()
        .filter_map(|(kind, table)| {
            let entries = families(table, 4);
            (!entries.is_empty()).then(|| LootCantrips {
                kind: kind.to_owned(),
                entries,
            })
        })
        .collect();
    (spells, cantrips)
}
