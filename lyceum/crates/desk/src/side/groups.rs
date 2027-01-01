//! In which group a form shows a field.

use std::collections::BTreeMap;
use std::sync::OnceLock;

use lyceum_annals::meaning::spaced;
use lyceum_annals::Schema;
use serde::Deserialize;

use crate::draw::capital;

/// The groups, as their file has them.
#[derive(Debug, Deserialize)]
struct Groups {
    first: Vec<First>,
    group: Vec<Group>,
}

/// Fields of their own that come right after what a thing is.
#[derive(Debug, Deserialize)]
struct First {
    title: String,
    /// Whole names, and of a table all of whose entries are meant its name and a dot.
    fields: Vec<String>,
}

#[derive(Debug, Deserialize)]
struct Group {
    title: String,
    words: Vec<String>,
}

/// What a field without a group is under.
const ELSE: &str = "Other";
/// How many fields of a row begin alike before they are a group of their own.
const ALIKE: usize = 4;

fn groups() -> &'static Groups {
    static ALL: OnceLock<Groups> = OnceLock::new();
    ALL.get_or_init(|| {
        let all = toml::from_str(include_str!("groups.toml"));
        all.expect("the file is the program's own, and a test reads it")
    })
}

/// Whether `words` are in `text`, both ending and beginning where words do.
pub(super) fn has(text: &str, words: &str) -> bool {
    text.match_indices(words).any(|(i, w)| {
        let before = text[..i].chars().next_back();
        let after = text[i + w.len()..].chars().next();
        before.is_none_or(|c| c == ' ') && after.is_none_or(|c| c == ' ')
    })
}

/// The group a property called `name` is in, by its place among them; those without one after all.
fn of_property(name: &str) -> usize {
    let said = spaced(name).to_lowercase();
    let groups = groups();
    let mut best = (0, groups.group.len());
    for (i, g) in groups.group.iter().enumerate() {
        let most = g.words.iter().filter(|w| has(&said, w)).map(String::len);
        if let Some(most) = most.max().filter(|m| *m > best.0) {
            best = (most, i);
        }
    }
    best.1
}

/// The group among the first a field is in, and where in it.
fn of_first(name: &str) -> Option<(usize, usize)> {
    let is = |f: &String| f == name || (f.ends_with('.') && name.starts_with(f.as_str()));
    let mut all = groups().first.iter().enumerate();
    all.find_map(|(g, first)| Some((g, first.fields.iter().position(is)?)))
}

/// Fields under one title of a form.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Grouped<'a> {
    pub title: String,
    /// Whether it says what the thing is, before anything it has or does.
    pub first: bool,
    pub fields: Vec<&'a str>,
}

/// The fields of a kind of thing in the groups a form shows them in, each in the order given.
pub(crate) fn grouped<'a>(
    schema: &Schema,
    kind: u8,
    fields: impl Iterator<Item = &'a str>,
) -> Vec<Grouped<'a>> {
    // A property is grouped by what it is about; an entry of another table with that table; and a
    // row's own fields with those that begin alike.
    let props = |table: &str| schema.meaning.properties(table).is_some();
    let of = &schema.kinds[usize::from(kind)].described;
    let has_props = of
        .get("maps")
        .and_then(|m| m.as_object())
        .is_some_and(|m| m.keys().any(|k| props(k)));
    let fields: Vec<&str> = fields.collect();
    let mut begins: BTreeMap<&str, usize> = BTreeMap::new();
    for f in fields.iter().filter(|f| !f.contains('.')) {
        *begins.entry(first_word(f)).or_default() += 1;
    }
    // The first group of all, those that come right after it, the others.
    let firsts = groups().first.len();
    let all = groups().group.len();
    let mut out: BTreeMap<(usize, String), Vec<(usize, &str)>> = BTreeMap::new();
    for f in fields {
        if let Some((g, at)) = of_first(f) {
            let title = groups().first[g].title.clone();
            out.entry((1 + g, title)).or_default().push((at, f));
            continue;
        }
        let (place, title) = match f.split_once('.') {
            Some((table, name)) if props(table) => {
                let g = of_property(name);
                let title = groups().group.get(g).map_or(ELSE, |g| g.title.as_str());
                (g, title.to_owned())
            }
            Some((table, _)) => (all + 2, capital(&table.replace('_', " "))),
            None if has_props => {
                let g = of_property(f);
                let title = groups().group.get(g).map_or(ELSE, |g| g.title.as_str());
                (g, title.to_owned())
            }
            None if begins[first_word(f)] >= ALIKE => (all + 1, capital(first_word(f))),
            None => (0, groups().group[0].title.clone()),
        };
        let place = if place == 0 { 0 } else { firsts + place };
        out.entry((place, title)).or_default().push((0, f));
    }
    let grouped = out.into_iter().map(|((place, title), mut fields)| {
        fields.sort_by_key(|(at, _)| *at);
        Grouped {
            title,
            first: place <= firsts,
            fields: fields.into_iter().map(|(_, f)| f).collect(),
        }
    });
    grouped.collect()
}

/// The title `said` of a field under the title `group`, which needn't say again what that says: of
/// a table whose name the group has, or that has a group of its own, only the entry.
pub(crate) fn within<'a>(field: &str, group: &str, said: &'a str) -> &'a str {
    let Some((table, _)) = field.split_once('.') else {
        return said;
    };
    let whole = || (groups().first.iter()).any(|g| g.title == group && of_first(field).is_some());
    match said.split_once(": ") {
        Some((of, entry))
            if whole() || (of == group && of == capital(&table.replace('_', " "))) =>
        {
            entry
        }
        _ => said,
    }
}

fn first_word(field: &str) -> &str {
    field.split('_').next().unwrap_or(field)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn title(name: &str) -> &'static str {
        groups()
            .group
            .get(of_property(name))
            .map_or(ELSE, |g| g.title.as_str())
    }

    #[test]
    fn a_field_is_in_the_group_with_the_most_words_of_its_name() {
        for (name, group) in [
            ("Name", "General"),
            ("CreatureType", "General"),
            ("DamageType", "Weapon"),
            ("WeaponSkill", "Weapon"),
            ("WieldSkillType", "Requirements and use"),
            ("ArmorModVsFire", "Armor and resistances"),
            ("SoundTable", "Appearance and sound"),
            ("DeathTreasureType", "Loot and spawns"),
            ("LockCode", "Locks, doors and portals"),
            ("Value", "Value and burden"),
            ("ItemMaxMana", "Magic"),
            ("AiOptions", "Behavior"),
            ("Undef", ELSE),
        ] {
            assert_eq!(title(name), group, "{name}");
        }
    }

    #[test]
    fn what_makes_a_creature_strong_is_together_and_said_once() {
        assert_eq!(of_first("vital.MaxHealth"), Some((0, 0)));
        assert_eq!(of_first("attribute.Self"), Some((0, 8)));
        assert_eq!(of_first("skill.Run"), Some((1, 0)));
        assert_eq!(of_first("skills.Run"), None);
        assert_eq!(of_first("int.Level"), None);
        let good = &groups().first[1].title;
        assert_eq!(within("skill.Run", good, "Skill: Run"), "Run");
        assert_eq!(within("trait.Might", "Trait", "Trait: Might"), "Might");
        assert_eq!(within("trait.Might", ELSE, "Trait: Might"), "Trait: Might");
        assert_eq!(within("said", "General", "Said: so"), "Said: so");
    }

    #[test]
    fn words_are_found_as_whole_words() {
        assert!(has("item type", "type"));
        assert!(has("type", "type"));
        assert!(!has("prototype", "type"));
        assert!(!has("typed", "type"));
        assert!(has("a typed type", "type"));
    }
}
