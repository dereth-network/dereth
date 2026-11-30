//! The public check of a database, needing no install: the schema (read by [`crate::rows`]), keys,
//! references between rows, the merge, the shape of every row's provenance, and that a line's
//! token name is the one its string id is keyed by. What it cannot see without the install (that
//! a template exists, that an identifier is the install's) the compile checks; with the install's
//! quest definitions at hand, [`unrun_steps`] finds the steps whose quest has no definition.

use std::collections::{BTreeMap, BTreeSet};

use crate::merge::{merge, Merged};
use crate::rows::{read, Database, Located, Prov, Row, Source, Trigger, Update};
use crate::{Files, Problem};
use yalain_content::quests::EffectsCast;

/// Where a row may come from.
pub const FROM: [&str; 4] = ["capture", "dat", "derived", "authored"];

/// How sure a measured row is.
pub const CONFIDENCE: [&str; 3] = ["high", "medium", "low"];

/// The counts a measured row's sample may give.
pub const SAMPLES: [&str; 8] = [
    "sessions",
    "creatures",
    "corpses",
    "views",
    "trips",
    "lines",
    "visits",
    "turns",
];

/// The rules a derived row or field may name; each is stated in the database's format
/// description.
pub const RULES: [&str; 30] = [
    "pet-from-its-effect",
    "camp-regen-generator",
    "camp-regen-median",
    "camp-regen-outdoor",
    "camp-regen-hall",
    "camp-profile-species",
    "camp-nearest-kin",
    "camp-zone-list",
    "camp-zone-list-group",
    "keeper-store",
    "store-sales",
    "store-sales-unseen",
    "quest-definition",
    "quest-setup-static",
    "quest-death-effect",
    "quest-kill-fellows",
    "quest-retry-measured",
    "talk-token-role",
    "talk-quest-number",
    "talk-quest-name",
    "hoard-key-table",
    "hoard-key-text",
    "hoard-teleport-place",
    "map-marked-place",
    "item-spot-regen",
    "treasure-pool-fit",
    "refining-product-name",
    "dye-plant-color",
    "dye-plant-name",
    "worn-class-name",
];

/// An evidence handle: capital letters, digits and hyphens, in parts joined by hyphens (the
/// project's own evidence index says what each names).
#[must_use]
pub fn is_handle(s: &str) -> bool {
    (3..=64).contains(&s.len())
        && s.contains('-')
        && !s.starts_with('-')
        && !s.ends_with('-')
        && s.bytes()
            .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'-')
}

/// Check a database's files. Returns every problem, sorted; none means it reads, merges and
/// every reference and provenance is well formed. A database whose rows do not all read is
/// held only to its reading: a row left out would make others' references look broken.
#[must_use]
pub fn check(files: &Files) -> Vec<Problem> {
    match read(files) {
        Ok(db) => check_read(&db).0,
        Err(p) => p,
    }
}

/// [`check`] of a database already read: every problem, sorted, and the rows merged when they
/// merge.
#[must_use]
pub fn check_read(db: &Database) -> (Vec<Problem>, Option<Merged>) {
    let mut problems = check_database(db);
    let merged = match merge(db) {
        Ok(m) => {
            problems.extend(check_treasure_sorts(&m));
            problems.extend(check_treasure_bands(&m));
            problems.extend(check_treasure_families(&m));
            Some(m)
        }
        Err(p) => {
            problems.extend(p);
            None
        }
    };
    problems.sort();
    (problems, merged)
}

/// Every step of a merged database whose quest has no definition in the world, so it never runs:
/// the quest has no `[[quest]]` row and is no subquest of a quest with one. A step for a quest not
/// under way needs the quest's definition to give it, and a step for a phase waits on a quest no
/// player is ever given. A subquest the install holds no definition of is given with its phase,
/// but its steps never move it. The subquests are read from the install's definitions of the
/// quests the rows name, as a compile reads them.
#[must_use]
pub fn unrun_steps(m: &Merged, install: &dyn crate::compile::Install) -> Vec<Problem> {
    let rows: BTreeSet<u32> = m
        .rows
        .iter()
        .filter_map(|l| match &l.row {
            Row::Quest(q) => Some(q.id),
            _ => None,
        })
        .collect();
    // Each subquest of a quest with a row, and whether the install defines it.
    let mut subquests: BTreeMap<u32, bool> = BTreeMap::new();
    for l in &m.rows {
        let Row::Quest(q) = &l.row else { continue };
        let Some(def) = install.quest_definition(q.state, q.id) else {
            continue;
        };
        for sub in def.subquests.iter().flat_map(|p| &p.quests) {
            subquests
                .entry(*sub)
                .or_insert_with(|| install.quest_definition(None, *sub).is_some());
        }
    }
    let mut out = Vec::new();
    for l in &m.rows {
        let Row::Step(s) = &l.row else { continue };
        if rows.contains(&s.quest) {
            continue;
        }
        let why = match subquests.get(&s.quest) {
            Some(true) => continue,
            Some(false) => {
                "is a subquest the install holds no definition of, so the step never moves it"
            }
            None => "has no [[quest]] row and is no subquest of one, so the step never runs",
        };
        out.push(Problem::new(
            &l.file,
            l.line,
            format!(
                "[[step]] {} of pack {}: quest {:08X} {why}",
                s.key, l.pack, s.quest
            ),
        ));
    }
    out
}

/// A world that gives any sort's treasure numbers gives every sort's: a sort it left out would
/// draw none of its own.
fn check_treasure_sorts(m: &Merged) -> Vec<Problem> {
    use yalain_content::treasure_tables::Sort;
    let rows: Vec<(&Located, Sort)> = m
        .rows
        .iter()
        .filter_map(|l| match &l.row {
            Row::TreasureSort(r) => Some((l, r.sort)),
            _ => None,
        })
        .collect();
    let Some((first, _)) = rows.first() else {
        return Vec::new();
    };
    let missing: Vec<&str> = Sort::ALL
        .into_iter()
        .filter(|s| !rows.iter().any(|(_, x)| x == s))
        .map(Sort::name)
        .collect();
    if missing.is_empty() {
        return Vec::new();
    }
    vec![Problem::new(
        &first.file,
        first.line,
        format!(
            "[[treasure_sort]]: no row of {}; a world that gives any sort gives all four",
            missing.join(", ")
        ),
    )]
}

/// The treasure rows that must agree with each other: a word's weights, one per count band of its
/// sort, the world's counts or the server's own; a potion's states, one per tier the world's rules
/// or the server's own give; and each sort's words and the potions in an order given once.
fn check_treasure_bands(m: &Merged) -> Vec<Problem> {
    use yalain_content::treasure_tables::{Sort, TreasureTables};
    let defaults = TreasureTables::retail_2017();
    let mut out = Vec::new();
    let mut counts: BTreeMap<Sort, (usize, Option<&Located>)> = Sort::ALL
        .into_iter()
        .map(|s| (s, (defaults.sort(s).counts.len(), None)))
        .collect();
    let mut tiers = (defaults.rules.potion_tiers.len(), None);
    let mut words: Vec<(&Located, Sort, u32, usize)> = Vec::new();
    let mut potions: Vec<(&Located, u32, usize)> = Vec::new();
    for l in &m.rows {
        match &l.row {
            Row::TreasureSort(r) => {
                counts.insert(r.sort, (r.tables.counts.len(), Some(l)));
            }
            Row::TreasureRules(r) => tiers = (r.rules.potion_tiers.len(), Some(l)),
            Row::TreasureWord(r) => words.push((l, r.sort, r.order, r.word.weights.len())),
            Row::TreasurePotion(r) => potions.push((l, r.order, r.states.len())),
            _ => {}
        }
    }
    let at = |l: &Located, m: String| Problem::new(&l.file, l.line, m);
    if words.is_empty() {
        // The server's own words: their sorts' counts must keep the bands they are weighted by.
        for sort in Sort::ALL {
            let own = defaults.sort(sort).words.first().map(|w| w.weights.len());
            if let (Some(n), (bands, Some(l))) = (own, counts[&sort]) {
                if n != bands {
                    out.push(at(
                        l,
                        format!(
                            "counts: {bands} bands, but the server's own words for a {} are weighted by {n}: give its [[treasure_word]] rows",
                            sort.name()
                        ),
                    ));
                }
            }
        }
    }
    let mut orders = BTreeSet::new();
    for (l, sort, order, n) in &words {
        let bands = counts[sort].0;
        if *n != bands {
            out.push(at(
                l,
                format!(
                    "weights: {n}, but a {}'s counts have {bands} bands: one weight a band",
                    sort.name()
                ),
            ));
        }
        if !orders.insert((*sort, *order)) {
            out.push(at(
                l,
                format!("order {order}: another {} word has it", sort.name()),
            ));
        }
    }
    if potions.is_empty() {
        if let (n, Some(l)) = tiers {
            let own = defaults.potions.first().map_or(0, Vec::len);
            if n != own {
                out.push(at(
                    l,
                    format!(
                        "potion_tiers: {n} tiers, but the server's own potions have {own} states each: give the world's [[treasure_potion]] rows"
                    ),
                ));
            }
        }
    }
    let mut orders = BTreeSet::new();
    for (l, order, n) in &potions {
        if *n != tiers.0 {
            out.push(at(
                l,
                format!(
                    "states: {n}, but the potions have {} tiers: one state a tier",
                    tiers.0
                ),
            ));
        }
        if !orders.insert(*order) {
            out.push(at(l, format!("order {order}: another potion has it")));
        }
    }
    out
}

/// The world's families of enchantments agree with each other: each sort's in an order given once,
/// each state a tier of one family alone, and each pair naming a tier's state of some family.
fn check_treasure_families(m: &Merged) -> Vec<Problem> {
    let rows: Vec<(&Located, &crate::rows::TreasureFamily)> = m
        .rows
        .iter()
        .filter_map(|l| match &l.row {
            Row::TreasureFamily(r) => Some((l, r)),
            _ => None,
        })
        .collect();
    let mut out = Vec::new();
    let mut orders = BTreeSet::new();
    let mut states: BTreeMap<u32, &Located> = BTreeMap::new();
    for (l, r) in &rows {
        if !orders.insert((r.sort, r.order)) {
            out.push(Problem::new(
                &l.file,
                l.line,
                format!("order {}: another {} family has it", r.order, r.sort.name()),
            ));
        }
        for t in &r.family.tiers {
            if let Some(other) = states.insert(t.state, l) {
                out.push(Problem::new(
                    &l.file,
                    l.line,
                    format!(
                        "tiers: state {:#010x} is a tier of another family too ({}:{})",
                        t.state, other.file, other.line
                    ),
                ));
            }
        }
    }
    for (l, r) in &rows {
        for (from, pair) in &r.pairs {
            if !states.contains_key(pair) {
                out.push(Problem::new(
                    &l.file,
                    l.line,
                    format!(
                        "tiers: {from:#010x}'s pair {pair:#010x} is no tier of the world's families"
                    ),
                ));
            }
        }
    }
    out
}

/// A reference's pack and key (`pack:key` or `key`, this pack).
fn split_ref(s: &str, this: &str) -> (String, String) {
    match s.split_once(':') {
        Some((p, k)) => (p.to_string(), k.to_string()),
        None => (this.to_string(), s.to_string()),
    }
}

/// A placed key with its landblock: `key@XXYY`, or `key` in `here`.
fn placed(key: &str, here: u16) -> (String, u16) {
    match key.split_once('@') {
        Some((k, b)) => (k.to_string(), u16::from_str_radix(b, 16).unwrap_or(0)),
        None => (key.to_string(), here),
    }
}

/// A placed object a row names (`key@XXYY`, or `pack:key@XXYY`; a bare `key` in a landblock's own
/// file) must be one of the world's.
fn check_placed(
    field: &str,
    name: &str,
    l: &Located,
    objects: &BTreeSet<(String, String, u16)>,
    out: &mut dyn FnMut(String),
) {
    let (pack, key) = split_ref(name, &l.pack);
    if !key.contains('@') && l.landblock.is_none() {
        out(format!("{field}: a placed object is named key@XXYY"));
        return;
    }
    let (key, lb) = placed(&key, l.landblock.unwrap_or(0));
    if !objects.contains(&(pack, key.clone(), lb)) {
        out(format!("{field}: no object {key}@{lb:04X}"));
    }
}

/// A step or a give that keeps its effects' lines quiet with no effects to keep quiet.
const QUIET_WITHOUT_EFFECTS: &str =
    "effects_quiet: only a row with effects keeps their lines quiet";

/// A step or a give that says how its effects are put on with no effects to put on.
const CAST_WITHOUT_EFFECTS: &str =
    "effects_spellcraft, effects_lasts: only a row with effects puts them on so";

/// The checks after reading: keys unique in their scope, references that resolve, provenance.
#[must_use]
#[allow(clippy::too_many_lines)]
pub fn check_database(db: &Database) -> Vec<Problem> {
    let mut problems = Vec::new();
    // Every key of a kind, by pack, for references.
    let mut places: BTreeSet<(String, String)> = BTreeSet::new();
    let mut camps: BTreeSet<(String, String, u16)> = BTreeSet::new();
    let mut objects: BTreeSet<(String, String, u16)> = BTreeSet::new();
    let mut routes: BTreeMap<(String, String), usize> = BTreeMap::new();
    // Shops are named by key alone, in any pack.
    let mut shops: BTreeSet<String> = BTreeSet::new();
    // Each placed object's id: its templates, and whether a row of it leads somewhere.
    let mut ids: BTreeMap<u64, (BTreeSet<u32>, bool)> = BTreeMap::new();
    // Each camp, by its key and landblock in whichever pack: the templates it makes.
    let mut camp_makes: BTreeMap<(String, u16), BTreeSet<u32>> = BTreeMap::new();
    // The templates a quest step is triggered by using, whose objects answer a use as a person's.
    let mut step_used: BTreeSet<u32> = BTreeSet::new();
    for l in db.rows() {
        let lb = l.landblock.unwrap_or(0);
        match &l.row {
            Row::Place(r) => {
                places.insert((l.pack.clone(), r.key.clone()));
            }
            Row::Camp(r) => {
                camps.insert((l.pack.clone(), r.key.clone(), lb));
                camp_makes
                    .entry((r.key.clone(), lb))
                    .or_default()
                    .extend(r.spawns.iter().map(|(t, _)| *t));
            }
            Row::Object(r) => {
                objects.insert((l.pack.clone(), r.key.clone(), lb));
                if let Some(id) = r.id {
                    let e = ids.entry(id).or_default();
                    e.0.insert(r.template);
                    e.1 |= r.to.is_some();
                }
            }
            Row::Route(r) => {
                routes.insert((l.pack.clone(), r.key.clone()), r.waypoints.len());
            }
            Row::Store(r) => {
                shops.insert(r.key.clone());
            }
            Row::Step(r) => {
                if let Trigger::Use(template) = r.trigger {
                    step_used.insert(template);
                }
            }
            _ => {}
        }
    }
    let packs: BTreeSet<&str> = db.packs.iter().map(|p| p.name.as_str()).collect();
    let place_ref = |to: &str, pack: &str| -> Option<String> {
        let (p, key) = split_ref(to, pack);
        if !packs.contains(p.as_str()) {
            Some(format!("no pack {p}"))
        } else if !places.contains(&(p.clone(), key.clone())) {
            Some(format!("no place {key} in pack {p}"))
        } else {
            None
        }
    };
    let mut keys: BTreeMap<(String, String), (String, usize)> = BTreeMap::new();
    for l in db.rows() {
        let at = |m: String| Problem::new(&l.file, l.line, m);
        if let Some(k) = scope_key(l) {
            if let Some((f, n)) = keys.insert((l.pack.clone(), k.clone()), (l.file.clone(), l.line))
            {
                problems.push(at(format!("{k} is also {f}:{n}")));
            }
        }
        match &l.row {
            Row::Object(r) => {
                if let Some(why) = r.to.as_deref().and_then(|to| place_ref(to, &l.pack)) {
                    problems.push(at(format!("to: {why}")));
                }
                if r.kind == crate::rows::ObjectKind::Npc && r.id.is_some() {
                    problems.push(at(
                        "id: a person is numbered by the server; only a static object keeps an id"
                            .into(),
                    ));
                }
                if r.requires.is_some() && r.kind == crate::rows::ObjectKind::Npc {
                    problems.push(at(
                        "requires: a person is talked to; only a static object keeps a quest gate"
                            .into(),
                    ));
                }
                if (r.hero || r.kingdom.is_some()) && r.kind == crate::rows::ObjectKind::Npc {
                    problems.push(at(
                        "hero, kingdom: a person is talked to; only a static object keeps a player out"
                            .into(),
                    ));
                }
                if r.kind == crate::rows::ObjectKind::Static && step_used.contains(&r.template) {
                    let held: Vec<&str> = [
                        ("hero", r.hero),
                        ("kingdom", r.kingdom.is_some()),
                        ("requires", r.requires.is_some()),
                        ("min_level", r.min_level.is_some()),
                    ]
                    .into_iter()
                    .filter_map(|(field, set)| set.then_some(field))
                    .collect();
                    if !held.is_empty() {
                        problems.push(at(format!(
                            "{}: a person is talked to, and a step's use of template {:#010X} makes this object one; only an object no step uses keeps a player out",
                            held.join(", "),
                            r.template
                        )));
                    }
                }
                if r.kingdom.is_some_and(|k| ![1, 2, 4].contains(&k)) {
                    problems.push(at(
                        "kingdom: 1 the Shadow, 2 the Order, 4 the Dominion".into()
                    ));
                }
                match &r.route {
                    Some(_) if r.kind != crate::rows::ObjectKind::Npc => {
                        problems.push(at("route: only a person walks a route".into()))
                    }
                    Some(route) => {
                        let (pack, key) = split_ref(route, &l.pack);
                        match routes.get(&(pack.clone(), key.clone())) {
                            None => {
                                problems.push(at(format!("route: no route {key} in pack {pack}")))
                            }
                            Some(n) if r.route_start as usize >= *n => problems.push(at(format!(
                                "route_start: route {key} has {n} waypoints, counted from 0"
                            ))),
                            Some(_) => {}
                        }
                    }
                    None if r.route_start != 0 || r.route_backward => problems.push(at(
                        "route_start, route_direction: an object without a route has no start"
                            .into(),
                    )),
                    None => {}
                }
            }
            Row::Camp(r) => {
                if let Some(parent) = &r.parent {
                    let (pack, key) = split_ref(parent, &l.pack);
                    let (key, lb) = placed(&key, l.landblock.unwrap_or(0));
                    if !camps.contains(&(pack, key.clone(), lb)) {
                        problems.push(at(format!("parent: no camp {key}@{lb:04X}")));
                    }
                }
                if r.spawns.is_empty() && r.profile.is_none() {
                    problems.push(at(
                        "spawns: a camp spawns something, or names a profile".into()
                    ));
                }
                if r.population == 0 {
                    problems.push(at("population: a camp keeps at least one alive".into()));
                }
                match &r.route {
                    Some(route) => {
                        let (pack, key) = split_ref(route, &l.pack);
                        match routes.get(&(pack.clone(), key.clone())) {
                            None => {
                                problems.push(at(format!("route: no route {key} in pack {pack}")))
                            }
                            Some(n) if r.route_start as usize >= *n => problems.push(at(format!(
                                "route_start: route {key} has {n} waypoints, counted from 0"
                            ))),
                            Some(_) => {}
                        }
                    }
                    None if r.route_start != 0 || r.route_backward => problems.push(at(
                        "route_start, route_direction: a camp without a route has no start".into(),
                    )),
                    None => {}
                }
            }
            Row::Keeper(r) => {
                if let Some(shop) = r.shop.as_ref().filter(|s| !shops.contains(*s)) {
                    problems.push(at(format!("shop: no [[store]] {shop}")));
                }
            }
            Row::Place(r) => {
                if r.row.is_some() != r.holds.is_some() {
                    problems.push(at(
                        "row, holds: a room of a row names both its row and its creature's cell"
                            .into(),
                    ));
                }
            }
            Row::Step(r) => {
                if matches!(r.update, Update::Advance) && r.phase.is_none() {
                    problems.push(at("phase: an advance names the phase it moves to".into()));
                }
                if matches!(r.update, Update::Fail) && r.needs == 0 {
                    problems.push(at("needs: only a quest under way fails".into()));
                }
                if let Some(wants) = r.wants {
                    if !matches!(r.trigger, Trigger::Give(..) | Trigger::GiveClass(..)) {
                        problems.push(at("wants: only a give's step wants a count".into()));
                    }
                    if wants == 0 {
                        problems.push(at("wants: a count of at least 1".into()));
                    }
                }
                if r.effects_quiet && r.effects.is_empty() {
                    problems.push(at(QUIET_WITHOUT_EFFECTS.into()));
                }
                if r.effects_cast != EffectsCast::default() && r.effects.is_empty() {
                    problems.push(at(CAST_WITHOUT_EFFECTS.into()));
                }
                if !r.given_effects.is_empty() {
                    let handed_back = match r.trigger {
                        Trigger::Give(item, _) => !r.takes.contains(&item),
                        Trigger::GiveClass(..) => true,
                        _ => false,
                    };
                    if !handed_back {
                        problems.push(at(
                            "given_effects: only a give's step that hands its item back puts effects on it"
                                .into(),
                        ));
                    }
                }
                if r.transforms.is_some()
                    && !matches!(r.trigger, Trigger::Give(..) | Trigger::GiveClass(..))
                {
                    problems.push(at(
                        "transforms: only a give's step transforms its player".into()
                    ));
                }
                if let Some(why) = r.to.as_deref().and_then(|to| place_ref(to, &l.pack)) {
                    problems.push(at(format!("to: {why}")));
                }
                if r.to_fellows && r.to.is_none() {
                    problems.push(at(
                        "to_fellows: only a step that takes its player somewhere takes the fellows"
                            .into(),
                    ));
                }
                if r.to.is_some()
                    && matches!(r.trigger, Trigger::Arrive(_) | Trigger::ArriveFrom(..))
                {
                    problems.push(at(
                        "to: a step made on arrival takes the player nowhere further".into(),
                    ));
                }
                for camp in &r.fought {
                    if let Some(why) = fought_camp(camp, &camp_makes) {
                        problems.push(at(why));
                    }
                }
                if let Trigger::KillIn(template, camp) = &r.trigger {
                    let (key, lb) = match camp.split_once('@') {
                        Some((k, b)) => (k, u16::from_str_radix(b, 16).ok()),
                        None => (camp.as_str(), None),
                    };
                    let found: Vec<&BTreeSet<u32>> = camp_makes
                        .iter()
                        .filter(|((k, b), _)| k == key && lb.is_none_or(|lb| lb == *b))
                        .map(|(_, makes)| makes)
                        .collect();
                    match found[..] {
                        [] => problems.push(at(format!("trigger: no camp {camp}"))),
                        [makes] if !makes.contains(template) => problems.push(at(format!(
                            "trigger: camp {camp} makes no creature of template {template:#010X}"
                        ))),
                        [_] => {}
                        _ => problems.push(at(format!(
                            "trigger: several camps are {camp}: name one as {camp}@XXYY"
                        ))),
                    }
                }
                if let Trigger::ArriveFrom(template, from) = r.trigger {
                    match ids.get(&from) {
                        None => problems.push(at(format!("trigger: no placed object {from:#018X}"))),
                        Some((t, _)) if !t.contains(&template) => problems.push(at(format!(
                            "trigger: object {from:#018X} is not of template {template:#010X}"
                        ))),
                        Some((_, false)) => problems.push(at(format!(
                            "trigger: object {from:#018X} leads nowhere, so nobody arrives through it"
                        ))),
                        Some(_) => {}
                    }
                }
            }
            Row::Give(r) => {
                for camp in &r.fought {
                    if let Some(why) = fought_camp(camp, &camp_makes) {
                        problems.push(at(why));
                    }
                }
                if r.wants == Some(0) {
                    problems.push(at("wants: a count of at least 1".into()));
                }
                if r.item.is_none() && r.wants.is_some() {
                    problems.push(at("wants: a count of no item in particular".into()));
                }
                if r.counts.len() > r.gives.len() {
                    problems.push(at("counts: a count for each item given".into()));
                }
                if r.effects_quiet && r.effects.is_empty() {
                    problems.push(at(QUIET_WITHOUT_EFFECTS.into()));
                }
                if r.effects_cast != EffectsCast::default() && r.effects.is_empty() {
                    problems.push(at(CAST_WITHOUT_EFFECTS.into()));
                }
            }
            Row::Talk(r) => check_talk(r, l, &objects, &mut |m| problems.push(at(m))),
            Row::Lever(r) => {
                for (field, names) in [("levers", &r.levers), ("opens", &r.opens)] {
                    for name in names {
                        check_placed(field, name, l, &objects, &mut |m| problems.push(at(m)));
                    }
                }
            }
            Row::Sequence(r) => {
                for name in r.objects.iter().flatten() {
                    check_placed("uses", name, l, &objects, &mut |m| problems.push(at(m)));
                }
            }
            Row::Offering(r) => {
                let shows = r.takes.iter().filter_map(|(_, s)| s.as_ref());
                let named = std::iter::once(("object", &r.object))
                    .chain(shows.map(|s| ("takes", s)))
                    .chain(r.opens.iter().map(|o| ("opens", o)));
                for (field, name) in named {
                    check_placed(field, name, l, &objects, &mut |m| problems.push(at(m)));
                }
            }
            Row::Shifting(r) => {
                for name in &r.objects {
                    check_placed("objects", name, l, &objects, &mut |m| problems.push(at(m)));
                }
            }
            Row::Hazard(r) => {
                for name in &r.objects {
                    check_placed("objects", name, l, &objects, &mut |m| problems.push(at(m)));
                }
            }
            Row::Wanting(r) => {
                for name in &r.objects {
                    check_placed("objects", name, l, &objects, &mut |m| problems.push(at(m)));
                }
            }
            Row::AllegianceHall(r) => {
                check_placed("stone", &r.stone, l, &objects, &mut |m| {
                    problems.push(at(m))
                });
                if let Some(why) = place_ref(&r.place, &l.pack) {
                    problems.push(at(format!("place: {why}")));
                }
            }
            Row::SafePassage(r) => {
                if let Some(why) = r.camp.as_deref().and_then(|c| named_camp(c, &camp_makes)) {
                    problems.push(at(format!("camp: {why}")));
                }
            }
            Row::Guarded(r) => {
                for name in &r.objects {
                    check_placed("objects", name, l, &objects, &mut |m| problems.push(at(m)));
                }
                let (pack, key) = split_ref(&r.camp, &l.pack);
                if key.contains('@') || l.landblock.is_some() {
                    let (key, lb) = placed(&key, l.landblock.unwrap_or(0));
                    if !camps.contains(&(pack, key.clone(), lb)) {
                        problems.push(at(format!("camp: no camp {key}@{lb:04X}")));
                    }
                } else {
                    problems.push(at("camp: a camp is named key@XXYY".into()));
                }
            }
            Row::DeathTreasure(r) => {
                if let Some(camp) = &r.camp {
                    let (pack, key) = split_ref(camp, &l.pack);
                    if key.contains('@') || l.landblock.is_some() {
                        let (key, lb) = placed(&key, l.landblock.unwrap_or(0));
                        if !camps.contains(&(pack, key.clone(), lb)) {
                            problems.push(at(format!("camp: no camp {key}@{lb:04X}")));
                        }
                    } else {
                        problems.push(at("camp: a camp is named key@XXYY".into()));
                    }
                }
            }
            Row::Loot(r) if r.counts.iter().any(|c| !(0.0..=1.0).contains(c)) => {
                problems.push(at("counts: shares between 0 and 1".into()));
            }
            Row::Loot(r)
                if r.level.is_some()
                    != matches!(r.value.as_slice(), [low, high] if low <= high && *low > 0)
                    || (r.level.is_none() && !r.value.is_empty()) =>
            {
                problems.push(at(
                    "level, value: a chest's draw names its level and [low, high]".into(),
                ));
            }
            _ => {}
        }
        if let Some(p) = l.row.prov() {
            check_prov(p, &mut |m| problems.push(at(m)));
        }
    }
    problems.extend(crate::pools_check::check(db));
    problems.extend(check_events(db));
    problems.extend(tallies(&db.rows().collect::<Vec<_>>()));
    problems
}

/// Every `[[tally]]` a step, a give or a line names is one of these rows', and a count it waits
/// on is one the tally reaches; every `[[event]]` a tally starts or resets on is too; and an event
/// with no windows of its own is one a tally, a quest's failure or a death starts.
pub(crate) fn tallies(rows: &[&Located]) -> Vec<Problem> {
    use yalain_content::tallies::Reset;
    let tallies: BTreeMap<&str, &yalain_content::tallies::Tally> = rows
        .iter()
        .filter_map(|l| match &l.row {
            Row::Tally(t) => Some((t.tally.key.as_str(), &t.tally)),
            _ => None,
        })
        .collect();
    let events: BTreeSet<&str> = rows
        .iter()
        .filter_map(|l| match &l.row {
            Row::Event(e) => Some(e.key.as_str()),
            _ => None,
        })
        .collect();
    let by_deaths: BTreeSet<&str> = rows
        .iter()
        .filter_map(|l| match &l.row {
            Row::DeathSpawn(d) => d.event.as_deref(),
            _ => None,
        })
        .collect();
    let mut out = Vec::new();
    for l in rows {
        let mut at = |m: String| out.push(Problem::new(&l.file, l.line, m));
        let named: Vec<(&str, &str)> = match &l.row {
            Row::Step(s) => s
                .tallies
                .iter()
                .map(|g| ("requires", g.tally.as_str()))
                .chain(s.adds.iter().map(|a| ("adds", a.tally.as_str())))
                .collect(),
            Row::Give(g) => g
                .tallies
                .iter()
                .map(|g| ("requires", g.tally.as_str()))
                .chain(g.adds.iter().map(|a| ("adds", a.tally.as_str())))
                .collect(),
            Row::Talk(r) => r
                .requires
                .iter()
                .map(|g| ("requires", g.tally.as_str()))
                .chain(r.fills.iter().map(|k| ("fills", k.as_str())))
                .collect(),
            Row::Tally(r) => {
                let x = &r.tally;
                let resets = match &x.resets {
                    Reset::Ends(e) => Some(("resets", e.as_str())),
                    _ => None,
                };
                for (field, e) in x
                    .starts
                    .iter()
                    .map(|st| ("starts", st.event.as_str()))
                    .chain(resets)
                {
                    if !events.contains(e) {
                        at(format!("{field}: no [[event]] {e}"));
                    }
                }
                Vec::new()
            }
            Row::Event(e) if e.when.is_empty() && e.failure.is_none() => {
                let started = by_deaths.contains(e.key.as_str())
                    || tallies
                        .values()
                        .any(|x| x.starts.as_ref().is_some_and(|st| st.event == e.key));
                if !started {
                    at("when: an event with no windows is on only while a tally, a quest's failure or a death starts it, and none does".into());
                }
                Vec::new()
            }
            _ => Vec::new(),
        };
        for (field, key) in named {
            if !tallies.contains_key(key) {
                at(format!("{field}: no [[tally]] {key}"));
            }
        }
        let gates: &[yalain_content::tallies::Gate] = match &l.row {
            Row::Step(s) => &s.tallies,
            Row::Give(g) => &g.tallies,
            Row::Talk(r) => &r.requires,
            _ => &[],
        };
        for g in gates {
            let full = tallies.get(g.tally.as_str()).map(|x| x.full);
            if let (yalain_content::tallies::Holds::AtLeast(n), Some(full)) = (g.holds, full) {
                if n > full {
                    at(format!(
                        "requires: {} never reaches {n}: it is full at {full}",
                        g.tally
                    ));
                }
            }
        }
    }
    out
}

/// Every camp, object, step and line that names an `[[event]]` names one the database has.
fn check_events(db: &Database) -> Vec<Problem> {
    let keys: BTreeSet<&str> = db
        .rows()
        .filter_map(|l| match &l.row {
            Row::Event(e) => Some(e.key.as_str()),
            _ => None,
        })
        .collect();
    let mut out = Vec::new();
    for l in db.rows() {
        let named: Vec<(&str, &String)> = match &l.row {
            Row::Object(o) => o.event.iter().map(|e| ("event", e)).collect(),
            Row::Camp(c) => c.event.iter().map(|e| ("event", e)).collect(),
            Row::Step(s) => s.events.iter().map(|e| ("event", e)).collect(),
            Row::Talk(t) => t.events.iter().map(|g| ("requires", &g.event)).collect(),
            _ => Vec::new(),
        };
        for (field, e) in named {
            if !keys.contains(e.as_str()) {
                out.push(Problem::new(
                    &l.file,
                    l.line,
                    format!("{field}: no [[event]] {e}"),
                ));
            }
        }
    }
    out
}

/// A line has its words, its token name is its string's, its person is placed, and only an
/// advance names a phase.
fn check_talk(
    r: &crate::rows::Talk,
    l: &Located,
    objects: &BTreeSet<(String, String, u16)>,
    out: &mut dyn FnMut(String),
) {
    if r.line.is_none() && r.line_text.is_none() {
        out("line: a line is a string reference or line_text".into());
    }
    if let Some(name) = &r.line_name {
        match r.line {
            None => out("line_name: names the token of a line, which this row lacks".into()),
            Some(line) => {
                let token = auberean_assets::strings::token(name);
                if token != line.string {
                    out(format!(
                        "line_name: {name} is the token {token:#010X}, not the line's {:#010X}",
                        line.string
                    ));
                }
            }
        }
    }
    if let Some(object) = &r.object {
        let (pack, key) = split_ref(object, &l.pack);
        if key.contains('@') {
            let (key, lb) = placed(&key, 0);
            if !objects.contains(&(pack, key.clone(), lb)) {
                out(format!("object: no object {key}@{lb:04X}"));
            }
        } else {
            out("object: a placed person is named key@XXYY".into());
        }
    }
    if r.phase.is_some()
        && r.update != Some(yalain_content::talk::TalkUpdate::Advance)
        && r.role != Some(yalain_content::talk::Role::Remind)
    {
        out("phase: only an advance or a reminder names a phase".into());
    }
}

/// The key a row must not share within its pack: an object's or camp's within its landblock, a
/// place's, a talk row's.
fn scope_key(l: &Located) -> Option<String> {
    let lb = l.landblock.unwrap_or(0);
    Some(match &l.row {
        Row::Object(r) => format!("{}@{lb:04X}", r.key),
        Row::Camp(r) => format!("{}@{lb:04X}", r.key),
        Row::Clearing(r) => format!("clearing {}@{lb:04X}", r.key),
        Row::Place(r) => format!("place {}", r.key),
        Row::Talk(r) => format!("talk {}", r.key),
        Row::Route(r) => format!("route {}", r.key),
        Row::Store(r) => format!("store {}", r.key),
        _ => return None,
    })
}

/// What the shared grammar does not hold a provenance to: a measurement's handle, a rule from
/// the list, the names of a sample's counts.
fn check_prov(p: &Prov, out: &mut dyn FnMut(String)) {
    match p.source {
        Source::Capture => {
            if !p.evidence.as_deref().is_some_and(is_handle) {
                out(format!(
                    "prov: a measured row names its evidence handle, not {:?}",
                    p.evidence
                ));
            }
            if p.reference.as_deref().is_none_or(str::is_empty) {
                out("prov: a measured row gives its ref".into());
            }
        }
        Source::Derived => {
            if !p.rule.as_deref().is_some_and(|r| RULES.contains(&r)) {
                out(format!("prov: derived by {:?}, not a listed rule", p.rule));
            }
        }
        Source::Dat | Source::Snapshot | Source::Authored => {}
    }
    for k in p.sample.keys() {
        if !SAMPLES.contains(&k.as_str()) {
            out(format!("prov: sample {k} is not one of {SAMPLES:?}"));
        }
    }
    for (k, f) in &p.fields {
        check_prov(f, &mut |m| out(format!("{k}: {m}")));
    }
}

/// What is wrong with a camp a step's or a give's `requires` waits on its player having fought
/// (`key`, `key@XXYY` or `pack:key@XXYY`), if anything: no camp of the world, or several.
fn fought_camp(camp: &str, camps: &BTreeMap<(String, u16), BTreeSet<u32>>) -> Option<String> {
    named_camp(camp, camps).map(|why| format!("requires: {why}"))
}

/// What is wrong with a camp a row names (`key`, `key@XXYY` or `pack:key@XXYY`), if anything: no
/// camp of the world, or several.
fn named_camp(camp: &str, camps: &BTreeMap<(String, u16), BTreeSet<u32>>) -> Option<String> {
    let named = camp.split_once(':').map_or(camp, |(_, k)| k);
    let (key, lb) = match named.split_once('@') {
        Some((k, b)) => (k, u16::from_str_radix(b, 16).ok()),
        None => (named, None),
    };
    match camps
        .keys()
        .filter(|(k, b)| k == key && lb.is_none_or(|lb| lb == *b))
        .count()
    {
        0 => Some(format!("no camp {camp}")),
        1 => None,
        _ => Some(format!("several camps are {camp}: name one as {camp}@XXYY")),
    }
}
