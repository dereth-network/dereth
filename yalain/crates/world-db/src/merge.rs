//! Packs merged in load order, by the shared pack format's conflict rule. Every row sets one item,
//! named by its item key; two packs that set one item alike agree, and where they set it
//! differently a later pack's row takes it only where the world file says that pack wins
//! (`[[override]]`, naming the item, its landblock, or everything); otherwise the build stops with
//! every place that sets it. One pack setting an item twice is the pack's to put right. `[[remove]]`
//! rows take items away last.
//!
//! An AI class's rows (`[[ai_class]]`) merge field by field: packs that set different fields of
//! one class each give theirs, and each field keeps the provenance of the row it came from; two
//! packs setting one field differently are a conflict as any item's, which the world settles the
//! same way.
//!
//! A database is one layer of the shared format's fold (`dereth_pack::fold`), and a world over a
//! base database two ([`crate::layer`]): each merged row is what its layer sets of its item, taken
//! whole as one field, a later layer's replacing an earlier's where it stands, and the removals
//! last. [`change`] makes a layer of merged rows, [`rows_of`] takes the folded world's rows back.

use std::collections::BTreeMap;
use std::path::Path;

use auberean_pack::Item;
use dereth_pack::conflict::{self, settle, Claim, Settled};
use dereth_pack::fold::{
    fold, Change, Edit, Finding, Folded, Input, Origin, Removal, Resolved, Setting,
};
use dereth_pack::Loc;

use crate::rows::{AiClass, Database, Located, NpcTable, Prov, Row};
use crate::Problem;

/// The item a row sets, as the build's report, an override and a removal name it.
#[must_use]
pub fn item(l: &Located) -> Option<Item> {
    let landblock = l.landblock.unwrap_or(0);
    Some(match &l.row {
        Row::Object(r) => Item::Object {
            key: r.key.clone(),
            landblock,
        },
        Row::Camp(r) => Item::Camp {
            key: r.key.clone(),
            landblock,
        },
        Row::Place(r) => Item::Place { key: r.key.clone() },
        Row::Loot(r) => Item::Loot { profile: r.profile },
        Row::Keeper(r) => Item::Keeper {
            template: r.template,
        },
        Row::Store(r) => Item::Store { key: r.key.clone() },
        Row::Sale(r) => Item::Sale {
            store: r.store,
            ordinal: r.ordinal,
        },
        Row::Quest(r) => Item::Quest { id: r.id },
        Row::Step(r) => Item::Step {
            quest: r.quest,
            key: r.key.clone(),
        },
        Row::Give(r) => Item::Give { key: r.key.clone() },
        Row::Talk(r) => Item::Talk { key: r.key.clone() },
        Row::Craft(r) => Item::Craft { id: r.id() },
        Row::Butchery(r) => Item::Butchery { profile: r.profile },
        Row::Tool(r) => Item::Tool {
            template: r.template,
        },
        Row::TreasurePool(r) => Item::TreasurePool {
            name: r.name.clone(),
        },
        Row::EffectName(r) => Item::EffectName {
            name: r.name.clone(),
        },
        Row::Event(r) => Item::Event { key: r.key.clone() },
        Row::Tally(r) => Item::Tally {
            key: r.tally.key.clone(),
        },
        Row::PointsBonus(r) => Item::PointsBonus { effect: r.effect },
        Row::KingdomJoin(r) => Item::KingdomJoin {
            kingdom: yalain_content::kingdoms::kingdom::word(r.kingdom)
                .unwrap_or_default()
                .to_string(),
        },
        Row::AllegianceOath(_) => Item::AllegianceOath,
        Row::Consignments(_) => Item::Consignments,
        Row::AwayRegen(r) => Item::AwayRegen {
            vital: r.vital.word().to_string(),
        },
        Row::EffectRule(r) => match &r.effect {
            crate::rows::EffectOf::State(effect) => Item::EffectRule { effect: *effect },
            crate::rows::EffectOf::Name(name) => Item::EffectRuleNamed { name: name.clone() },
        },
        Row::Popup(r) => Item::Popup {
            on: r.on.word().to_string(),
        },
        Row::TreasureValue(r) => Item::TreasureValue { level: r.level },
        Row::CorpseFind(r) => Item::CorpseFind {
            key: r.find.key.clone(),
        },
        Row::TreasureUnit(r) => Item::TreasureUnit { least: r.least },
        Row::TreasureRules(_) => Item::TreasureRules,
        Row::TreasureWord(r) => Item::TreasureWord {
            sort: r.sort.name().to_string(),
            word: r.word.word,
        },
        Row::TreasureLook(r) => Item::TreasureLook {
            template: r.look.template,
        },
        Row::TreasurePotion(r) => Item::TreasurePotion {
            kind: r.kind.clone(),
        },
        Row::TreasureFamily(r) => Item::TreasureFamily {
            sort: r.sort.name().to_string(),
            order: r.order,
        },
        Row::Mine(r) => Item::Mine {
            skill: r.mine.skill,
        },
        Row::MapRegion(r) => Item::MapRegion {
            region: r.region.region.clone(),
        },
        Row::MapRecipes(r) => Item::MapRecipes {
            region: r.recipes.region.clone(),
        },
        Row::Spellbinding(r) => Item::Spellbinding {
            sort: r.totem.sort.name().to_string(),
        },
        Row::Refining(r) => Item::Refining {
            recipe: r.refining.recipe.clone(),
        },
        Row::Recipe(r) => Item::Recipe {
            id: r.recipe.recipe,
        },
        Row::Combination(r) => Item::Combination {
            key: r.combination.key.clone(),
        },
        Row::Plant(r) => Item::Plant {
            template: r.species.plant,
        },
        Row::PlantCross(r) => Item::PlantCross {
            plant: r.cross.plant,
            pollen: r.cross.pollen,
        },
        Row::Worn(r) => Item::Worn {
            template: r.worn.template,
            races: r.worn.races,
            sexes: r.worn.sexes,
        },
        Row::TreasureSort(r) => Item::TreasureSort {
            sort: r.sort.name().to_string(),
        },
        Row::Scene(r) => Item::Scene { id: r.id },
        Row::Shard(r) => Item::Shard { object: r.object },
        Row::Weapon(r) => Item::Weapon {
            name: r.name.clone(),
        },
        Row::DeathSpawn(r) => Item::DeathSpawn {
            effect: r.effect.clone(),
        },
        Row::DeathTreasure(r) => Item::DeathTreasure { key: r.key.clone() },
        Row::Pet(r) => Item::Pet { effect: r.effect },
        Row::PetLimit(r) => Item::PetLimit { skill: r.skill },
        Row::Special(r) => Item::Special { skill: r.skill },
        Row::Route(r) => Item::Route { key: r.key.clone() },
        Row::Area(r) => Item::Area {
            landblock: r.landblock,
        },
        Row::Clearing(r) => Item::Clearing {
            key: r.key.clone(),
            landblock,
        },
        Row::ItemUse(r) => Item::ItemUse {
            template: r.template,
        },
        Row::Book(r) => Item::Book {
            template: r.template,
        },
        Row::Examination(r) => match &r.object {
            Some(object) => Item::ObjectExamination {
                object: object.clone(),
            },
            None => Item::Examination {
                template: r.template.unwrap_or(0),
            },
        },
        Row::StartItem(r) => Item::StartItem {
            template: r.template,
        },
        Row::ItemLife(r) => Item::ItemLife {
            template: r.template,
        },
        Row::Interaction(r) => Item::Interaction { key: r.key.clone() },
        Row::ObjectStates(r) => Item::ObjectStates {
            key: r.states.key.clone(),
        },
        Row::Sequence(r) => Item::Sequence {
            key: r.sequence.key.clone(),
        },
        Row::Lever(r) => Item::Lever { key: r.key.clone() },
        Row::Offering(r) => Item::Offering { key: r.key.clone() },
        Row::Guarded(r) => Item::Guarded { key: r.key.clone() },
        Row::Shifting(r) => Item::Shifting { key: r.key.clone() },
        Row::Wanting(r) => Item::Wanting { key: r.key.clone() },
        Row::AllegianceHall(r) => Item::AllegianceHall { key: r.key.clone() },
        Row::Round(r) => Item::Round { key: r.key.clone() },
        Row::Hazard(r) => Item::Hazard { key: r.key.clone() },
        Row::Concealing(r) => Item::Concealing {
            effect: r.effect,
            class: r.class,
        },
        Row::NpcTable(r) => Item::NpcTable {
            name: r.name.clone(),
        },
        Row::FriendTable(r) => Item::FriendTable { table: r.table },
        Row::Creature(r) => Item::Creature {
            template: r.template,
        },
        Row::AiClass(r) => Item::AiClass { class: r.class },
        Row::SafePassage(r) => Item::SafePassage { key: r.key.clone() },
        Row::CreatureEffect(r) => Item::CreatureEffect { key: r.key.clone() },
        Row::Defense(r) => Item::Defense {
            device: r.defense.device,
        },
        Row::Remove(_) => return None,
    })
}

/// The item key a row sets: `object KEY@XXYY`, `camp KEY@XXYY`, `place KEY`, `loot 0xVALUE`,
/// `keeper 0xTEMPLATE`, `sale 0xSTORE ORDINAL`, `quest 0xID`, `step 0xQUEST KEY`, `give KEY`,
/// `talk KEY`.
#[must_use]
pub fn item_key(l: &Located) -> Option<String> {
    item(l).map(|i| i.to_string())
}

/// What a row sets, to tell two rows that agree from two that differ: everything but where it
/// came from.
fn value(row: &Row) -> String {
    let mut r = row.clone();
    match &mut r {
        Row::Object(x) => x.prov = crate::rows::Prov::default(),
        Row::Camp(x) => x.prov = crate::rows::Prov::default(),
        Row::Loot(x) => x.prov = crate::rows::Prov::default(),
        Row::Keeper(x) => x.prov = crate::rows::Prov::default(),
        Row::Sale(x) => x.prov = crate::rows::Prov::default(),
        Row::Quest(x) => x.prov = crate::rows::Prov::default(),
        Row::Step(x) => x.prov = crate::rows::Prov::default(),
        Row::Give(x) => x.prov = crate::rows::Prov::default(),
        Row::Place(x) => x.prov = crate::rows::Prov::default(),
        Row::Talk(x) => x.prov = crate::rows::Prov::default(),
        Row::Craft(x) => x.prov = crate::rows::Prov::default(),
        Row::Butchery(x) => x.prov = crate::rows::Prov::default(),
        Row::Tool(x) => x.prov = crate::rows::Prov::default(),
        Row::TreasurePool(x) => x.prov = crate::rows::Prov::default(),
        Row::EffectName(x) => x.prov = crate::rows::Prov::default(),
        Row::Event(x) => x.prov = crate::rows::Prov::default(),
        Row::Tally(x) => x.prov = crate::rows::Prov::default(),
        Row::PointsBonus(x) => x.prov = crate::rows::Prov::default(),
        Row::KingdomJoin(x) => x.prov = crate::rows::Prov::default(),
        Row::AwayRegen(x) => x.prov = crate::rows::Prov::default(),
        Row::AllegianceOath(x) => x.prov = crate::rows::Prov::default(),
        Row::Consignments(x) => x.prov = crate::rows::Prov::default(),
        Row::Popup(x) => x.prov = crate::rows::Prov::default(),
        Row::EffectRule(x) => x.prov = crate::rows::Prov::default(),
        Row::TreasureValue(x) => x.prov = crate::rows::Prov::default(),
        Row::CorpseFind(x) => x.prov = crate::rows::Prov::default(),
        Row::TreasureUnit(x) => x.prov = crate::rows::Prov::default(),
        Row::TreasureRules(x) => x.prov = crate::rows::Prov::default(),
        Row::TreasureWord(x) => x.prov = crate::rows::Prov::default(),
        Row::TreasureLook(x) => x.prov = crate::rows::Prov::default(),
        Row::TreasurePotion(x) => x.prov = crate::rows::Prov::default(),
        Row::TreasureFamily(x) => x.prov = crate::rows::Prov::default(),
        Row::TreasureSort(x) => x.prov = crate::rows::Prov::default(),
        Row::Mine(x) => x.prov = crate::rows::Prov::default(),
        Row::MapRegion(x) => x.prov = crate::rows::Prov::default(),
        Row::MapRecipes(x) => x.prov = crate::rows::Prov::default(),
        Row::Spellbinding(x) => x.prov = crate::rows::Prov::default(),
        Row::Refining(x) => x.prov = crate::rows::Prov::default(),
        Row::Recipe(x) => x.prov = crate::rows::Prov::default(),
        Row::Combination(x) => x.prov = crate::rows::Prov::default(),
        Row::Plant(x) => x.prov = crate::rows::Prov::default(),
        Row::PlantCross(x) => x.prov = crate::rows::Prov::default(),
        Row::Worn(x) => x.prov = crate::rows::Prov::default(),
        Row::Scene(x) => x.prov = crate::rows::Prov::default(),
        Row::Shard(x) => x.prov = crate::rows::Prov::default(),
        Row::Weapon(x) => x.prov = crate::rows::Prov::default(),
        Row::DeathSpawn(x) => x.prov = crate::rows::Prov::default(),
        Row::DeathTreasure(x) => x.prov = crate::rows::Prov::default(),
        Row::Pet(x) => x.prov = crate::rows::Prov::default(),
        Row::PetLimit(x) => x.prov = crate::rows::Prov::default(),
        Row::Special(x) => x.prov = crate::rows::Prov::default(),
        Row::Route(x) => x.prov = crate::rows::Prov::default(),
        Row::Store(x) => x.prov = crate::rows::Prov::default(),
        Row::Area(x) => x.prov = crate::rows::Prov::default(),
        Row::Clearing(x) => x.prov = crate::rows::Prov::default(),
        Row::ItemUse(x) => x.prov = crate::rows::Prov::default(),
        Row::Book(x) => x.prov = crate::rows::Prov::default(),
        Row::Examination(x) => x.prov = crate::rows::Prov::default(),
        Row::StartItem(x) => x.prov = crate::rows::Prov::default(),
        Row::ItemLife(x) => x.prov = crate::rows::Prov::default(),
        Row::Interaction(x) => x.prov = crate::rows::Prov::default(),
        Row::ObjectStates(x) => x.prov = crate::rows::Prov::default(),
        Row::Sequence(x) => x.prov = crate::rows::Prov::default(),
        Row::Lever(x) => x.prov = crate::rows::Prov::default(),
        Row::Offering(x) => x.prov = crate::rows::Prov::default(),
        Row::Guarded(x) => x.prov = crate::rows::Prov::default(),
        Row::Shifting(x) => x.prov = crate::rows::Prov::default(),
        Row::Wanting(x) => x.prov = crate::rows::Prov::default(),
        Row::AllegianceHall(x) => x.prov = crate::rows::Prov::default(),
        Row::Round(x) => x.prov = crate::rows::Prov::default(),
        Row::Hazard(x) => x.prov = crate::rows::Prov::default(),
        Row::Concealing(x) => x.prov = crate::rows::Prov::default(),
        Row::NpcTable(x) => x.prov = crate::rows::Prov::default(),
        Row::FriendTable(x) => x.prov = crate::rows::Prov::default(),
        Row::Creature(x) => x.prov = crate::rows::Prov::default(),
        Row::AiClass(x) => x.prov = crate::rows::Prov::default(),
        Row::SafePassage(x) => x.prov = crate::rows::Prov::default(),
        Row::CreatureEffect(x) => x.prov = crate::rows::Prov::default(),
        Row::Defense(x) => x.prov = crate::rows::Prov::default(),
        Row::Remove(_) => {}
    }
    format!("{r:?}")
}

/// A field of a row merged field by field: its name, its value as the packs compare it, and how it
/// is taken.
type Field<T> = (&'static str, fn(&T) -> Option<String>, fn(&mut T, &T));

/// What a kind of row merged field by field is: the row's own part, the row made of it, its
/// provenance read and written.
struct ByField<T> {
    of: fn(&Row) -> Option<&T>,
    row: fn(T) -> Row,
    prov: fn(&T) -> &Prov,
    prov_mut: fn(&mut T) -> &mut Prov,
}

/// An item's rows, in load order, merged field by field: each field the packs settle among those
/// that set it, with the provenance of the row it came from (the first row's own, another's as one
/// of the row's fields). `None` where two packs set one field differently and the world doesn't
/// say which wins (the conflict recorded, naming the field).
fn by_field<T: Clone>(
    overrides: &[conflict::Override],
    it: &conflict::Item,
    rows: &[&Located],
    settled: &mut Settled,
    kind: &ByField<T>,
    fields: &[Field<T>],
) -> Option<Located> {
    let parts: Vec<&T> = rows.iter().filter_map(|l| (kind.of)(&l.row)).collect();
    let mut out = parts[0].clone();
    let before = settled.conflicts.len();
    // The row whose field stands, among those setting it.
    let mut winner = |name: &str, value: &fn(&T) -> Option<String>| -> Option<usize> {
        let setters: Vec<usize> = (0..parts.len())
            .filter(|i| value(parts[*i]).is_some())
            .collect();
        let claims: Vec<Claim> = setters
            .iter()
            .map(|&i| {
                Claim::new(
                    &rows[i].pack,
                    &Loc::new(Path::new(&rows[i].file), rows[i].line),
                    format!("sets its {name}"),
                    value(parts[i]).unwrap_or_default(),
                )
            })
            .collect();
        if claims.is_empty() {
            return None;
        }
        let n = settled.conflicts.len();
        let w = settle(overrides, it, &claims, settled);
        if let Some(c) = settled.conflicts.get_mut(n) {
            c.what = format!("{} {name}", c.what);
        }
        Some(setters[w])
    };
    let won: Vec<Option<usize>> = fields
        .iter()
        .map(|(name, value, _)| winner(name, value))
        .collect();
    if settled.conflicts.len() > before {
        return None;
    }
    for ((name, _, take), w) in fields.iter().zip(won) {
        let Some(i) = w else { continue };
        take(&mut out, parts[i]);
        if i > 0 {
            let theirs = (kind.prov)(parts[i]);
            let p = theirs.fields.get(*name).cloned().unwrap_or_else(|| Prov {
                fields: BTreeMap::new(),
                ..theirs.clone()
            });
            (kind.prov_mut)(&mut out)
                .fields
                .insert((*name).to_string(), p);
        }
    }
    Some(Located {
        row: (kind.row)(out),
        ..rows[0].clone()
    })
}

/// An AI class's rows, merged field by field ([`by_field`]).
fn ai_class_by_field(
    overrides: &[conflict::Override],
    it: &conflict::Item,
    rows: &[&Located],
    settled: &mut Settled,
) -> Option<Located> {
    let kind = ByField {
        of: |r| match r {
            Row::AiClass(c) => Some(c),
            _ => None,
        },
        row: Row::AiClass,
        prov: |c: &AiClass| &c.prov,
        prov_mut: |c: &mut AiClass| &mut c.prov,
    };
    let fields: [Field<AiClass>; 3] = [
        (
            "idle_every",
            |r| r.idle_every.map(|v| format!("{v:?}")),
            |o, r| o.idle_every = r.idle_every,
        ),
        (
            "notice_idle",
            |r| r.notice_idle.map(|v| format!("{v:?}")),
            |o, r| o.notice_idle = r.notice_idle,
        ),
        (
            "special_term",
            |r| r.special_term.map(|v| format!("{v:?}")),
            |o, r| o.special_term = r.special_term,
        ),
    ];
    by_field(overrides, it, rows, settled, &kind, &fields)
}

/// A behavior table's rows, merged field by field ([`by_field`]).
fn npc_table_by_field(
    overrides: &[conflict::Override],
    it: &conflict::Item,
    rows: &[&Located],
    settled: &mut Settled,
) -> Option<Located> {
    let kind = ByField {
        of: |r| match r {
            Row::NpcTable(t) => Some(t),
            _ => None,
        },
        row: Row::NpcTable,
        prov: |t: &NpcTable| &t.prov,
        prov_mut: |t: &mut NpcTable| &mut t.prov,
    };
    let fields: [Field<NpcTable>; 2] = [
        (
            "heals_kin",
            |r| r.heals_kin.map(|v| format!("{v:?}")),
            |o, r| o.heals_kin = r.heals_kin,
        ),
        (
            "skips",
            |r| r.skips.as_ref().map(|v| format!("{v:?}")),
            |o, r| o.skips.clone_from(&r.skips),
        ),
    ];
    by_field(overrides, it, rows, settled, &kind, &fields)
}

/// The id a database's own layer goes by in a fold.
pub const LAYER: &str = "world";

/// The one field a fold carries each row in: rows are taken whole.
const ROW: &str = "row";

impl dereth_pack::fold::Value for Located {}

/// Merged `rows` (each item once) and `removes` (each item a `[[remove]]` names, with its row) as
/// what one layer changes.
pub fn change<'a>(
    rows: impl IntoIterator<Item = Located>,
    removes: impl IntoIterator<Item = (String, &'a Located)>,
) -> Change<Located> {
    let edits = rows
        .into_iter()
        .filter_map(|l| {
            let mut edit = Edit::new(conflict::Item::new(item_key(&l)?));
            let at = Loc::new(Path::new(&l.file), l.line);
            let setting = Setting {
                prov: std::sync::Arc::new(l.row.prov().cloned().unwrap_or_default()),
                origin: Origin::pack(&l.pack, &at),
                value: l,
            };
            edit.set.insert(ROW.to_owned(), setting);
            Some(edit)
        })
        .collect();
    let removals = removes
        .into_iter()
        .map(|(item, l)| Removal {
            item,
            pack: l.pack.clone(),
            at: Loc::new(Path::new(&l.file), l.line),
        })
        .collect();
    Change { edits, removals }
}

/// A folded world's rows, in order.
#[must_use]
pub fn rows_of(world: Resolved<Located>) -> Vec<Located> {
    world
        .into_entries()
        .filter_map(|mut e| e.fields.remove(ROW).map(|f| f.value))
        .collect()
}

/// Every removal of a fold that took away nothing, as a warning: `remove: <nothing> <item>`.
#[must_use]
pub fn stale_removals(folded: &Folded<Located>, nothing: &str) -> Vec<Problem> {
    folded
        .layers
        .iter()
        .flat_map(|l| &l.findings)
        .filter_map(|f| match f {
            Finding::StaleRemoval { item, at } | Finding::GoneAlready { item, at, .. } => {
                Some(Problem::new(
                    &at.file.to_string_lossy(),
                    at.line,
                    format!("remove: {nothing} {item}"),
                ))
            }
            _ => None,
        })
        .collect()
}

/// The merged rows, in load order (an overriding row takes the place of the row it replaces).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Merged {
    pub rows: Vec<Located>,
    /// What a build should say but need not stop for: a removal of an item no pack sets.
    pub warnings: Vec<Problem>,
    /// The items packs set differently that the world settled, each as the report says it.
    pub overridden: Vec<String>,
    /// The ids the lockfiles give the shops' copies of their store templates, by the shops' keys.
    pub stores: BTreeMap<String, u32>,
}

/// Merge a database's packs.
///
/// # Errors
/// Every conflict (two packs setting one item differently without an override saying which wins)
/// and every item set twice within one pack.
pub fn merge(db: &Database) -> Result<Merged, Vec<Problem>> {
    let mut order: Vec<String> = Vec::new();
    let mut by_item: BTreeMap<String, (conflict::Item, Vec<&Located>)> = BTreeMap::new();
    let mut problems = Vec::new();
    let mut removes = Vec::new();
    for pack in &db.packs {
        for l in &pack.rows {
            if let Row::Remove(items) = &l.row {
                removes.extend(items.iter().map(|i| (i.clone(), l)));
                continue;
            }
            let Some(it) = item(l) else { continue };
            let key = it.to_string();
            let entry = by_item.entry(key.clone()).or_insert_with(|| {
                order.push(key.clone());
                let mut c = conflict::Item::new(key.clone());
                if let Some(lb) = it.landblock() {
                    c = c.in_landblock(lb);
                }
                (c, Vec::new())
            });
            if let Some(prev) = entry.1.iter().find(|p| p.pack == l.pack) {
                problems.push(Problem::new(
                    &l.file,
                    l.line,
                    format!(
                        "{key} is set twice in pack {} (also {}:{})",
                        l.pack, prev.file, prev.line
                    ),
                ));
                continue;
            }
            entry.1.push(l);
        }
    }
    let mut settled = Settled::default();
    let mut chosen: BTreeMap<String, Located> = BTreeMap::new();
    for key in &order {
        let (it, rows) = &by_item[key];
        if matches!(rows[0].row, Row::AiClass(_)) {
            if let Some(l) = ai_class_by_field(&db.world.overrides, it, rows, &mut settled) {
                chosen.insert(key.clone(), l);
            }
            continue;
        }
        if matches!(rows[0].row, Row::NpcTable(_)) {
            if let Some(l) = npc_table_by_field(&db.world.overrides, it, rows, &mut settled) {
                chosen.insert(key.clone(), l);
            }
            continue;
        }
        let claims: Vec<Claim> = rows
            .iter()
            .map(|l| {
                Claim::new(
                    &l.pack,
                    &Loc::new(Path::new(&l.file), l.line),
                    format!("sets it ({})", l.row.kind()),
                    value(&l.row),
                )
            })
            .collect();
        let before = settled.conflicts.len();
        let w = settle(&db.world.overrides, it, &claims, &mut settled);
        if settled.conflicts.len() > before {
            continue;
        }
        chosen.insert(key.clone(), rows[w].clone());
    }
    for c in &settled.conflicts {
        let last = c.claims.last().map_or((String::new(), 0), |l| {
            (l.at.file.to_string_lossy().replace('\\', "/"), l.at.line)
        });
        let places: Vec<String> = c
            .claims
            .iter()
            .map(|cl| format!("pack {} ({})", cl.pack, cl.at))
            .collect();
        let (first, last_pack) = (
            c.claims.first().map_or("", |x| x.pack.as_str()),
            c.claims.last().map_or("", |x| x.pack.as_str()),
        );
        problems.push(Problem::new(
            &last.0,
            last.1,
            format!(
                "{} is set by {}: say which wins with [[override]] pack = \"{last_pack}\" over = \"{first}\" in world.toml",
                c.what,
                places.join(" and ")
            ),
        ));
    }
    if !problems.is_empty() {
        problems.sort();
        return Err(problems);
    }
    // In load order: each item where its first row stood, holding the row that stands; then the
    // removals, as the database's one layer.
    let rows = order.iter().filter_map(|k| chosen.remove(k));
    let folded = fold([Input::of_change(LAYER, change(rows, removes))]);
    let warnings = stale_removals(&folded, "no pack sets");
    Ok(Merged {
        rows: rows_of(folded.world),
        warnings,
        overridden: settled.overridden.iter().map(ToString::to_string).collect(),
        stores: db.world.stores.clone(),
    })
}
