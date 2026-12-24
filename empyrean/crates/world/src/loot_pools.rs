//! Not ACE: a world's own loot pools and kind mixes at play ([`empyrean_content::loot_pools`]).
//!
//! Where a world holds the mix a treasure type names for a group, the kind of each item of that
//! group is drawn from the world's mix; where it holds the pool of a kind at the type's tier, the
//! item is drawn from the world's pool. Everything else is ACE's: the counts and chances, the
//! mixes and pools the world doesn't hold, and how the drawn item is made
//! (`loot_generation_factory::roll_wcid_with`).
//!
//! A mix's kind may name a tier: its items are then drawn at that tier, and its weapons made by
//! that tier's column of their mutation scripts, whatever the treasure type's own.
//!
//! A world's own spell selections and cantrips ([`WorldSpells`]) stand in for ACE's the same way:
//! an item whose spell selection code the world holds a selection for draws its enchantments from
//! it, an item of a kind the world holds cantrips for draws its cantrips from them, and a family's
//! spell at a level is the world's family's. A pool's entry may give its items their spell
//! selection code.
//!
//! Where a world's rules ask for it, a magic item may be for one heritage ([`WorldHeritages`]): the
//! world's rows say how often for its kind; whose it is comes from the draw, where its table or its
//! pool's entry is one heritage's, and from the rows elsewhere. Such an item asks for a quarter of its
//! spellcraft less Arcane Lore, and only a character of the heritage can use its magic; or, under
//! the rule from April 2010, it asks for as much less and anyone can. A world without the rule rolls
//! nothing for it.
//!
//! A world's pools are read once, on its first drop. An entry the world can't make is left out,
//! and said so in the log: a class the world has no weenie for, or a melee weapon whose weapon
//! skill and type name none of the mutations ACE makes melee weapons with. An entry that names a
//! `script` is made with that script of the weapons before the skills of 2012, whatever its
//! weenie's skill.

use std::collections::HashMap;
use std::sync::Arc;

use empyrean_common::era::LootHeritage as HeritageRule;
use empyrean_common::thread_safe_random::ThreadSafeRandom;
use empyrean_content::loot_pools::{
    self, LootCantrips, LootHeritage, LootMix, LootPool, LootSpells, PoolEntry, SpellFamily,
};
use empyrean_content::models::world::TreasureDeath;
use empyrean_entity::enums::{HeritageGroup, PropertyInt, PropertyString, SpellId};
use empyrean_tables::enums::{
    TreasureArmorType, TreasureHeritageGroup, TreasureItemCategory, TreasureItemType,
    TreasureWeaponType, WeenieClassName,
};
use empyrean_tables::logic::tables::heritage_chance;

use crate::entity::mutations::mutation_cache;
use crate::factories::entity::treasure_roll::TreasureRoll;
use crate::factories::loot_generation_factory_caster::era_caster_script;
use crate::factories::loot_generation_factory_melee::{era_melee_scripts, has_melee_mutations};
use crate::factories::loot_generation_factory_missile::era_missile_script;
use crate::world_objects::world_object::WorldObject;
use crate::World;

/// One class of a world's pool, as it is drawn.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Entry {
    wcid: WeenieClassName,
    weight: i32,
    heritage: Option<TreasureHeritageGroup>,
    weapon_type: TreasureWeaponType,
    armor_type: TreasureArmorType,
    spell_code: Option<i32>,
    script: Option<&'static str>,
}

/// One kind of a world's mix, as it is drawn.
#[derive(Debug, Clone, Copy, PartialEq)]
struct MixKind {
    kind: TreasureItemType,
    weight: i32,
    tier: Option<i32>,
}

/// A world's own pools, by kind and tier, and mixes, by group and number.
#[derive(Debug, Default)]
pub struct WorldPools {
    pools: HashMap<(TreasureItemType, i32), Vec<Entry>>,
    mixes: HashMap<(TreasureItemCategory, i32), Vec<MixKind>>,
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
                .filter_map(|e| {
                    Some(MixKind {
                        kind: loot_pools::kind_of(&e.kind)?,
                        weight: weight(e.weight),
                        tier: e.tier.and_then(|t| i32::try_from(t).ok()),
                    })
                })
                .collect();
            out.mixes.insert((group, selection), kinds);
        }
        out
    }

    /// The kind the world's own mix gives an item of `category`, the mix the treasure type names
    /// for it being `selection`, and the tier the mix gives that kind; `None` when the world has
    /// no such mix.
    #[must_use]
    pub fn roll_kind(
        &self,
        category: TreasureItemCategory,
        selection: i32,
    ) -> Option<(TreasureItemType, Option<i32>)> {
        let mix = self.mixes.get(&(category, selection))?;
        Some(draw(mix, |k| k.weight).map_or((TreasureItemType::Undef, None), |k| (k.kind, k.tier)))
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
        roll.spell_code = e.spell_code;
        roll.era_script = e.script;
        roll.heritage = e.heritage;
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
    } else if made
        .script
        .is_some_and(|script| !has_era_mutations(w, e.class, script))
    {
        Some("it has no mutation of the script its entry names")
    } else if made.script.is_none()
        && made.weapon_type.is_melee_weapon()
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

/// Whether a weapon of class `wcid` has the mutations of the earlier era's script `script`.
fn has_era_mutations(w: &World, wcid: u32, script: &str) -> bool {
    let elemental = w
        .content
        .get_cached_weenie(wcid)
        .and_then(|weenie| {
            weenie
                .properties_int
                .as_ref()
                .and_then(|p| p.get(&PropertyInt::DamageType).copied())
        })
        .is_some_and(|d| d != 0);
    era_scripts(script, elemental)
        .iter()
        .all(|name| mutation_cache::get_mutation(w, name).is_some())
}

/// The mutation scripts a weapon whose pool entry names `script` is made with: a melee weapon's
/// two, or a missile weapon's or a caster's one, by whether it does `elemental` damage.
#[must_use]
pub fn era_scripts(script: &str, elemental: bool) -> Vec<String> {
    let made_as = loot_pools::era_script_of(script).and_then(|(_, types)| types.first().copied());
    match made_as {
        Some(t) if t.is_melee_weapon() => era_melee_scripts(script).to_vec(),
        Some(t) if t.is_caster() => vec![era_caster_script(elemental)],
        _ => vec![era_missile_script(script, elemental)],
    }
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
        spell_code: e.spell_code.and_then(|c| i32::try_from(c).ok()),
        script: e
            .script
            .as_deref()
            .and_then(loot_pools::era_script_of)
            .map(|(name, _)| name),
    }
}

/// One family of a world's own spells or cantrips as it is drawn: its spell at each level, and
/// its weight.
type Family = (Vec<SpellId>, i32);

/// A world's own spell selections, by code, and cantrips, by kind of item
/// ([`loot_pools::CANTRIP_KINDS`]); and every family's spells by each of them, for its levels.
#[derive(Debug, Default)]
pub struct WorldSpells {
    selections: HashMap<i32, Vec<Family>>,
    cantrips: HashMap<usize, Vec<Family>>,
    levels: HashMap<SpellId, Vec<SpellId>>,
}

/// The kinds of item a world's cantrips are for, by their place in [`loot_pools::CANTRIP_KINDS`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CantripKind {
    /// Armor, clothing, and jewelry with an armor level.
    Armor,
    Melee,
    Missile,
    Caster,
    Jewelry,
}

impl WorldSpells {
    /// The world's own spell selections and cantrips, read on first use; `None` for a world with
    /// neither, whose enchantments are ACE's throughout.
    #[must_use]
    pub fn of(w: &World) -> Option<Arc<Self>> {
        w.loot_tables
            .world_spells
            .get_or_init(|| {
                let spells = w.content.get_loot_spells();
                let cantrips = w.content.get_loot_cantrips();
                if spells.is_empty() && cantrips.is_empty() {
                    return None;
                }
                log::info!(
                    "Loot: the world's own {} spell selections and cantrips for {} kinds of item \
                     stand in for ACE's",
                    spells.len(),
                    cantrips.len()
                );
                Some(Arc::new(Self::of_rows(&spells, &cantrips)))
            })
            .clone()
    }

    /// `spells` and `cantrips` as a world holding them draws from them.
    #[must_use]
    pub fn of_rows(spells: &[LootSpells], cantrips: &[LootCantrips]) -> Self {
        let mut out = Self::default();
        let mut family = |f: &SpellFamily| -> Family {
            let levels: Vec<SpellId> = f.levels.iter().map(|&id| SpellId(id)).collect();
            for &spell in &levels {
                out.levels.insert(spell, levels.clone());
            }
            (levels, weight(f.weight))
        };
        let mut selections = HashMap::new();
        for s in spells {
            if let Ok(code) = i32::try_from(s.code) {
                selections.insert(code, s.entries.iter().map(&mut family).collect());
            }
        }
        let mut by_kind = HashMap::new();
        for c in cantrips {
            if let Some(kind) = c.kind_index() {
                by_kind.insert(kind, c.entries.iter().map(&mut family).collect());
            }
        }
        out.selections = selections;
        out.cantrips = by_kind;
        out
    }

    /// A family's first spell from the world's selection `code`; `None` when the world has no
    /// such selection.
    #[must_use]
    pub fn roll_spell(&self, code: i32) -> Option<SpellId> {
        let families = self.selections.get(&code)?;
        Some(draw(families, |f| f.1).map_or(SpellId::Undef, |f| f.0[0]))
    }

    /// A family's first cantrip from the world's cantrips for `kind`; `None` when the world has
    /// none for it.
    #[must_use]
    pub fn roll_cantrip(&self, kind: CantripKind) -> Option<SpellId> {
        let families = self.cantrips.get(&(kind as usize))?;
        Some(draw(families, |f| f.1).map_or(SpellId::Undef, |f| f.0[0]))
    }

    /// The spells of the world's family `spell` is a level of, each level's, the lowest first;
    /// `None` when it is in no family of the world's.
    #[must_use]
    pub fn levels(&self, spell: SpellId) -> Option<&[SpellId]> {
        self.levels.get(&spell).map(Vec::as_slice)
    }
}

/// Whom a magic item is for, when it is one the world's rows and rules say something of. Either
/// way it asks for a quarter of its spellcraft less Arcane Lore ([`ForHeritage::arcane_lore_saved`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ForHeritage {
    /// A character of one heritage alone can use its magic.
    One(TreasureHeritageGroup),
    /// Anyone can.
    Anyone,
}

impl ForHeritage {
    /// How much less Arcane Lore an item of `spellcraft` asks for.
    #[must_use]
    pub fn arcane_lore_saved(spellcraft: i32) -> f64 {
        f64::from(spellcraft) / 4.0
    }

    /// Writes on `item` whom it is for: the heritage as the number later clients read, and as the
    /// text the first ones do.
    pub fn mark(self, item: &mut WorldObject) {
        let Self::One(heritage) = self else {
            return;
        };
        item.set_property(PropertyInt::HeritageGroup, heritage.0);
        item.set_property(
            PropertyString::ItemHeritageGroupRestriction,
            HeritageGroup(heritage.0).to_sentence(),
        );
    }
}

/// How often a kind of a world's magic loot is for one heritage, as it is rolled.
#[derive(Debug, Clone, PartialEq)]
struct Heritages {
    chance: i32,
    draws: Vec<(TreasureHeritageGroup, i32)>,
}

/// How often a world's magic loot is for one heritage, by kind of item.
#[derive(Debug, Default)]
pub struct WorldHeritages {
    kinds: HashMap<TreasureItemType, Heritages>,
}

impl WorldHeritages {
    /// The world's own rows, read on first use; `None` for a world whose rules ask for nothing of
    /// them. A world whose rules do and that has no rows has no loot for one heritage.
    #[must_use]
    pub fn of(w: &World) -> Option<Arc<Self>> {
        if w.era.loot_heritage == HeritageRule::None {
            return None;
        }
        let read = || Arc::new(Self::of_rows(&w.content.get_loot_heritages()));
        Some(w.loot_tables.world_heritages.get_or_init(read).clone())
    }

    /// `rows` as a world holding them rolls by them.
    #[must_use]
    pub fn of_rows(rows: &[LootHeritage]) -> Self {
        let kinds = rows
            .iter()
            .filter_map(|r| {
                let draws = r
                    .draws
                    .iter()
                    .filter_map(|d| Some((loot_pools::heritage_of(&d.heritage)?, weight(d.weight))))
                    .collect();
                let of = Heritages {
                    chance: weight(r.chance),
                    draws,
                };
                Some((r.kind()?, of))
            })
            .collect();
        Self { kinds }
    }

    /// Whom a magic item of `kind` is for under `rule`; `None` for one like any other. Its heritage
    /// is `own`, else one drawn. `random` gives a whole number from the first to the second.
    #[must_use]
    pub fn roll(
        &self,
        rule: HeritageRule,
        kind: TreasureItemType,
        own: Option<TreasureHeritageGroup>,
        mut random: impl FnMut(i32, i32) -> i32,
    ) -> Option<ForHeritage> {
        let of = self.kinds.get(&kind)?;
        if rule == HeritageRule::None || random(1, 100) > of.chance {
            return None;
        }
        if rule == HeritageRule::Exceptional {
            return Some(ForHeritage::Anyone);
        }
        if let Some(heritage) = own {
            return Some(ForHeritage::One(heritage));
        }
        let mut left = random(1, of.draws.iter().map(|d| d.1).sum());
        of.draws
            .iter()
            .find(|d| {
                left -= d.1;
                left <= 0
            })
            .map(|d| ForHeritage::One(d.0))
    }
}

/// The kind a rolled item is, of those a world's rows can say are for a heritage: a weapon that
/// casts is a caster, whichever pool it came from.
#[must_use]
pub fn heritage_kind(roll: &TreasureRoll) -> TreasureItemType {
    if roll.item_type == TreasureItemType::Weapon && roll.weapon_type == TreasureWeaponType::Caster
    {
        TreasureItemType::Caster
    } else {
        roll.item_type
    }
}
