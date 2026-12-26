//! What a world names that it doesn't have: a placement's class, a create list's, a generator's,
//! an emote's, a recipe's result, a cook book's recipe, a spell a weenie knows or an emote casts,
//! a placement's links in either direction, a weenie's death or wielded treasure type, a treasure generator's
//! treasure type, a class in one of the world's own loot pools, a named place's class; and the
//! scripts its loot is made with.
//!
//! Each is one line, `<what names it>: <what it names> is in no <table>`, in the world's order. A
//! named place is where its class leads, so one whose class has no `Destination` is said too.
//!
//! A generator row with the Treasure flag (`where_create` 64) names no class: its id is a treasure
//! type, which the server looks up as death treasure and then as wielded treasure. Under the
//! Infiltration era's amounts of loot a chest, a container or a ground generator rolls a few death
//! treasure profiles as another ([`LootRules::moved_profile`]): the profile it rolls is the one
//! the world must have, since the one it names is never looked up as death treasure.

use std::collections::{BTreeMap, BTreeSet};

use empyrean_common::era::{EraExt, LootRules};
use empyrean_content::models::world::Weenie;
use empyrean_content::WorldContent;
use empyrean_entity::enums::{PositionType, PropertyDataId, RegenLocationType, WeenieType};

/// The rules `c`'s treasure drops its amounts by: its era's, or its own rules' over them.
fn drop_amounts(c: &WorldContent) -> LootRules {
    let era = c.era.rules();
    c.rules
        .as_ref()
        .and_then(|r| r.apply(era).ok())
        .unwrap_or(era)
        .drop_amounts()
}

/// The types of weenie whose death treasure is always the profile they name, whatever the loot
/// rules move ([`LootRules::moved_profile`]): what drops as they die is their own.
pub(crate) const ROLL_THEIR_OWN: [WeenieType; 5] = [
    WeenieType::Creature,
    WeenieType::Vendor,
    WeenieType::Cow,
    WeenieType::Pet,
    WeenieType::CombatPet,
];

/// The death treasure profile `w` rolls for `id` under `rules`: what a creature, a vendor, a cow
/// or a pet drops is its own, and anything else's may be moved.
fn rolled(rules: LootRules, w: &Weenie, id: u32) -> u32 {
    if u32::try_from(w.r#type).is_ok_and(|t| ROLL_THEIR_OWN.contains(&WeenieType(t))) {
        id
    } else {
        rules.moved_profile(id)
    }
}

/// Whether a generator row with `where_create` makes treasure: its id is a treasure type.
fn treasure_generator(where_create: u32) -> bool {
    where_create & RegenLocationType::Treasure.0 != 0
}

/// Every reference in `c` to something `c` doesn't have.
#[must_use]
pub fn dangling(c: &WorldContent) -> Vec<String> {
    let (mut problems, children) = for_layer(c);
    problems.extend(children);
    problems
}

/// An unwritten layer may still need to add the parent of a linked child.
/// Keep those separate from explicit references to missing rows.
#[allow(clippy::too_many_lines)] // one check per kind of reference, in the content's own order
pub(crate) fn for_layer(c: &WorldContent) -> (Vec<String>, Vec<String>) {
    let classes: BTreeSet<u32> = c.weenies.iter().map(|w| w.class_id).collect();
    let spells: BTreeSet<u32> = c.spells.iter().map(|s| s.id).collect();
    let recipes: BTreeSet<u32> = c.recipes.iter().map(|r| r.id).collect();
    let mut out = Vec::new();
    let mut class = |by: String, id: u32| {
        if id != 0 && !classes.contains(&id) {
            out.push(format!("{by}: class {id} is in no weenie"));
        }
    };
    if let Some(rules) = &c.rules {
        for &id in &rules.one_time_drops {
            class("rules one_time_drops".to_owned(), id);
        }
        for (tier, classes) in &rules.rares {
            for &id in classes {
                class(format!("rules rares.{tier}"), id);
            }
        }
        for item in &rules.starter_items {
            class("rules starter_items".to_owned(), item.class);
        }
    }
    for w in &c.weenies {
        let me = format!("weenie {}", w.class_id);
        for (i, r) in w.weenie_properties_create_list.iter().enumerate() {
            class(format!("{me} create_list[{i}]"), r.weenie_class_id);
        }
        for (i, r) in w.weenie_properties_generator.iter().enumerate() {
            // A treasure generator's id is a treasure type, checked with the treasure below.
            if !treasure_generator(r.where_create) {
                class(format!("{me} generator[{i}]"), r.weenie_class_id);
            }
        }
        for (i, e) in w.weenie_properties_emote.iter().enumerate() {
            if let Some(id) = e.weenie_class_id {
                class(format!("{me} emote[{i}]"), id);
            }
            for (j, a) in e.weenie_properties_emote_action.iter().enumerate() {
                if let Some(id) = a.weenie_class_id {
                    class(format!("{me} emote[{i}].action[{j}]"), id);
                }
            }
        }
    }
    for i in &c.landblock_instances {
        class(format!("spawn {:#010X}", i.guid), i.weenie_class_id);
    }
    for e in &c.encounters {
        class(
            format!(
                "encounter {:04X} {},{}",
                e.landblock & 0xFFFF,
                e.cell_x,
                e.cell_y
            ),
            e.weenie_class_id,
        );
    }
    for k in &c.cook_books {
        let me = format!(
            "cook-book {} {} {}",
            k.recipe_id, k.source_wcid, k.target_wcid
        );
        class(me.clone(), k.source_wcid);
        class(me, k.target_wcid);
    }
    for r in &c.recipes {
        let me = format!("recipe {}", r.id);
        class(me.clone(), r.success_wcid);
        class(me, r.fail_wcid);
    }
    for t in &c.treasure_wielded {
        class(
            format!("wielded-treasure {}", t.treasure_type),
            t.weenie_class_id,
        );
    }
    for p in &c.loot_pools {
        for (i, e) in p.entries.iter().enumerate() {
            class(format!("{} entry[{i}]", p.item()), e.class);
        }
    }
    let families = c
        .loot_spells
        .iter()
        .map(|s| (s.item(), &s.entries))
        .chain(c.loot_cantrips.iter().map(|k| (k.item(), &k.entries)));
    for (me, entries) in families {
        for (i, e) in entries.iter().enumerate() {
            for id in &e.levels {
                if !spells.contains(id) {
                    out.push(format!("{me} entry[{i}]: spell {id} is in no spell"));
                }
            }
        }
    }
    out.extend(loot_scripts(c));
    for w in &c.weenies {
        let me = format!("weenie {}", w.class_id);
        for s in &w.weenie_properties_spell_book {
            if let Ok(id) = u32::try_from(s.spell) {
                if !spells.contains(&id) {
                    out.push(format!("{me} spell_book: spell {id} is in no spell"));
                }
            }
        }
        for (i, e) in w.weenie_properties_emote.iter().enumerate() {
            for (j, a) in e.weenie_properties_emote_action.iter().enumerate() {
                if let Some(id) = a
                    .spell_id
                    .and_then(|id| u32::try_from(id).ok())
                    .filter(|&id| id != 0)
                {
                    if !spells.contains(&id) {
                        out.push(format!(
                            "{me} emote[{i}].action[{j}]: spell {id} is in no spell"
                        ));
                    }
                }
            }
        }
    }
    // A death treasure type is either table's: ACE's death treasure or the source's grouped. A
    // treasure generator's is too, or else a wielded treasure type, which the server tries next.
    let treasure: BTreeSet<u32> = c
        .treasure_death
        .iter()
        .map(|t| t.treasure_type)
        .chain(c.grouped_treasure.iter().map(|t| t.treasure_type))
        .collect();
    let wielded: BTreeSet<u32> = c.treasure_wielded.iter().map(|t| t.treasure_type).collect();
    let rules = drop_amounts(c);
    // `id` as `w` names it, and as the era's loot rules roll it when they move it.
    let named = |w: &Weenie, id: u32| match rolled(rules, w, id) {
        r if r == id => format!("treasure type {id}"),
        r => format!("treasure type {id} (rolled as {r} under the era's loot rules)"),
    };
    for w in &c.weenies {
        for d in &w.weenie_properties_did {
            if d.value == 0 {
                continue;
            }
            if d.r#type == PropertyDataId::DeathTreasureType.0
                && !treasure.contains(&rolled(rules, w, d.value))
            {
                out.push(format!(
                    "weenie {} did.DeathTreasureType: {} is in no death-treasure or grouped-treasure",
                    w.class_id,
                    named(w, d.value)
                ));
            } else if d.r#type == PropertyDataId::WieldedTreasureType.0
                && !wielded.contains(&d.value)
            {
                out.push(format!(
                    "weenie {} did.WieldedTreasureType: treasure type {} is in no wielded-treasure",
                    w.class_id, d.value
                ));
            }
        }
        for (i, g) in w.weenie_properties_generator.iter().enumerate() {
            let id = g.weenie_class_id;
            if treasure_generator(g.where_create)
                && id != 0
                && !treasure.contains(&rolled(rules, w, id))
                && !wielded.contains(&id)
            {
                out.push(format!(
                    "weenie {} generator[{i}]: {} is in no death-treasure, grouped-treasure or wielded-treasure",
                    w.class_id,
                    named(w, id)
                ));
            }
        }
    }
    for k in &c.cook_books {
        if !recipes.contains(&k.recipe_id) {
            out.push(format!(
                "cook-book {} {} {}: recipe {} is in no recipe",
                k.recipe_id, k.source_wcid, k.target_wcid, k.recipe_id
            ));
        }
    }
    for v in &c.recipe_vital_requirements {
        if !recipes.contains(&v.id) {
            out.push(format!(
                "recipe-vital {}: recipe {} is in no recipe",
                v.id, v.id
            ));
        }
    }
    named_places(c, &mut out);
    let children = placement_links(c, &mut out);
    (out, children)
}

/// `@telepoi` sends an admin to the `Destination` of a named place's class.
fn named_places(c: &WorldContent, out: &mut Vec<String>) {
    let leads: BTreeMap<u32, bool> = c
        .weenies
        .iter()
        .map(|w| {
            let mut positions = w.weenie_properties_position.iter();
            let to = positions.any(|p| p.position_type == PositionType::Destination.0);
            (w.class_id, to)
        })
        .collect();
    for p in &c.points_of_interest {
        let problem = match leads.get(&p.weenie_class_id) {
            None => "is in no weenie",
            Some(false) => "has no Destination",
            Some(true) => continue,
        };
        out.push(format!(
            "poi {}: class {} {problem}",
            p.name.trim().to_lowercase(),
            p.weenie_class_id
        ));
    }
}

/// The server creates the direct placements of one landblock, then follows their links.
/// A child with no path from one of those placements can never appear.
fn placement_links(c: &WorldContent, out: &mut Vec<String>) -> Vec<String> {
    let rows = &c.landblock_instances;
    let by_guid: BTreeMap<_, _> = rows.iter().map(|i| (i.guid, i)).collect();
    let mut reached = BTreeSet::new();
    let mut pending: Vec<_> = rows
        .iter()
        .filter(|i| !i.is_link_child && !i.landblock_instance_link.is_empty())
        .collect();
    while let Some(parent) = pending.pop() {
        for link in &parent.landblock_instance_link {
            let Some(&child) = by_guid.get(&link.child_guid) else {
                continue;
            };
            if child.is_link_child
                && child.obj_cell_id >> 16 == parent.obj_cell_id >> 16
                && reached.insert(child.guid)
            {
                pending.push(child);
            }
        }
    }
    let mut children = Vec::new();
    for i in rows {
        if i.is_link_child && !reached.contains(&i.guid) {
            children.push(format!(
                "spawn {:#010X}: no link from a direct placement reaches this child in its landblock",
                i.guid
            ));
        }
        for link in &i.landblock_instance_link {
            let problem = match by_guid.get(&link.child_guid) {
                None => "in no placement",
                Some(child) if child.obj_cell_id >> 16 != i.obj_cell_id >> 16 => {
                    "in another landblock"
                }
                Some(_) => continue,
            };
            out.push(format!(
                "spawn {:#010X}: its link {:#010X} is {problem}",
                i.guid, link.child_guid
            ));
        }
    }
    children
}

/// Not ACE: what's wrong with the scripts a world's own loot is made with: a script of its own that
/// doesn't compile (each line it couldn't read), and a weapon of its own pools made with a script
/// neither the world nor ACE has: the one its entry names, or a melee weapon's by its weapon skill
/// and type.
#[must_use]
pub fn loot_scripts(c: &WorldContent) -> Vec<String> {
    use empyrean_common::era::LootTables;
    use empyrean_common::world_rules::Loot;
    use empyrean_entity::enums::PropertyInt;
    use empyrean_world::entity::mutations::mutation_cache::{has_script, parse_script};
    use empyrean_world::factories::loot_generation_factory_melee::melee_scripts;
    use empyrean_world::loot_pools::era_scripts;
    let mut out = Vec::new();
    for m in &c.loot_mutations {
        if let Err(problems) = parse_script(&m.script, &m.text) {
            out.extend(problems.into_iter().map(|p| format!("{}: {p}", m.item())));
        }
    }
    let own: BTreeSet<String> = c
        .loot_mutations
        .iter()
        .map(empyrean_content::loot_pools::LootMutation::name)
        .collect();
    let ints = |of: PropertyInt| -> std::collections::BTreeMap<u32, i32> {
        c.weenies
            .iter()
            .filter_map(|w| {
                w.weenie_properties_int
                    .iter()
                    .find(|p| p.r#type == of.0)
                    .map(|p| (w.class_id, p.value))
            })
            .collect()
    };
    let skills = ints(PropertyInt::WeaponSkill);
    let damage = ints(PropertyInt::DamageType);
    let pack_only = c.rules.as_ref().and_then(|r| r.loot).map_or_else(
        || c.era.rules().loot == LootTables::PackOnly,
        |loot| loot == Loot::PackOnly,
    );
    for p in &c.loot_pools {
        for (i, e) in p.entries.iter().enumerate() {
            let scripts = if let Some(named) = &e.script {
                let elemental = damage.get(&e.class).is_some_and(|&d| d != 0);
                era_scripts(&named.trim().to_lowercase(), elemental)
            } else if let Some(t) = e
                .weapon_type
                .as_deref()
                .and_then(empyrean_content::loot_pools::weapon_type_of)
                .filter(|t| t.is_melee_weapon())
            {
                let skill = skills.get(&e.class).copied().unwrap_or(0);
                melee_scripts(e.class, skill, pack_only, t).to_vec()
            } else {
                continue;
            };
            for script in scripts {
                if !own.contains(&script.to_lowercase()) && !has_script(&script) {
                    out.push(format!(
                        "{} entry[{i}]: class {} is made with {script}, which no script is",
                        p.item(),
                        e.class
                    ));
                }
            }
        }
    }
    out
}
