//! A world's own table rows: the rows of a records file (`records/*.toml`) that change the game's
//! tables, of the kinds a server lays over its land itself ([`SERVED`]), as a world builder
//! compiles them: the skill table ([`crate::skill_rows`]), the experience table
//! ([`crate::xp_rows`]), the spell table ([`crate::spell_rows`]), the creature types' names
//! ([`crate::creature_type_rows`]), the contracts ([`crate::contract_rows`]) and character
//! creation ([`crate::creation_rows`]). A world of layers carries these rows in its pack, and a server
//! applies them over the tables its files hold, in the order a world builder compiles the tables.

use crate::contract_rows::ContractRow;
use crate::creation_rows::CreationRow;
use crate::creature_type_rows::CreatureTypeRow;
use crate::skill_rows::{key_of, SkillRow};
use crate::spell_rows::SpellRow;
use crate::xp_rows::XpRow;

/// The kinds of row a server lays itself, in the order the tables are compiled.
pub const SERVED: [&str; 10] = [
    "skill",
    "experience",
    "level",
    "spell",
    "creature-type",
    "contract",
    "starter-area",
    "heritage",
    "heritage-skill",
    "heritage-template",
];

/// The rows of `text`, a records file, of the kinds a server lays ([`SERVED`]), as a table of each
/// kind's list of rows; `None` when it holds none. Every row of those kinds is read by its table's
/// own reader first.
///
/// # Errors
/// A file that is not TOML, or a row of a served kind that doesn't read.
pub fn served_rows(text: &str) -> Result<Option<toml::Table>, String> {
    let file: toml::Table = text.parse().map_err(|e: toml::de::Error| e.to_string())?;
    SkillRow::read_file(text)?;
    XpRow::read_file(text)?;
    SpellRow::read_file(text)?;
    CreatureTypeRow::read_file(text)?;
    ContractRow::read_file(text)?;
    CreationRow::read_file(text)?;
    let out: toml::Table = SERVED
        .iter()
        .filter_map(|k| file.get(*k).map(|v| ((*k).to_owned(), v.clone())))
        .collect();
    Ok((!out.is_empty()).then_some(out))
}

/// What a row of `kind` sets: the item it is of, by each name or number it names it by (`skill
/// <id or name>`, `contract <id>`, `heritage-skill <heritage> <skill>`), and each field it sets
/// with its value, but where it came from (`prov`).
#[must_use]
pub fn row_fields(kind: &str, row: &toml::Table) -> (String, Vec<(String, String)>) {
    let ids: &[&str] = match kind {
        "skill" => &["id", "skill"],
        "experience" => &[],
        "level" => &["level"],
        "creature-type" => &["id", "creature-type"],
        "starter-area" => &["name"],
        "heritage" => &["heritage"],
        "heritage-skill" => &["heritage", "skill", "second"],
        "heritage-template" => &["heritage", "name"],
        _ => &["id"],
    };
    let item = ids
        .iter()
        .filter_map(|k| row.get(*k))
        .map(|v| match v {
            toml::Value::String(s) => key_of(s),
            v => v.to_string(),
        })
        .collect::<Vec<_>>()
        .join(" ");
    let fields = row
        .iter()
        .filter(|(k, _)| !ids.contains(&k.as_str()) && k.as_str() != "prov")
        .map(|(k, v)| (k.clone(), v.to_string()))
        .collect();
    let item = if item.is_empty() {
        kind.to_owned()
    } else {
        format!("{kind} {item}")
    };
    (item, fields)
}

#[cfg(test)]
mod tests {
    //! Behaviour: none (tooling: the table rows a world's pack carries)
    use super::*;

    #[test]
    fn a_files_served_rows_are_kept_and_each_rows_fields_named() {
        let text = "[[skill]]\nskill = \"Melee Defense\"\ntrained_cost = 4\nprov = { from = \"authored\" }\n\n\
                    [[contract]]\nid = 2701\nname = \"Obelisks\"\n\n[[render-surface]]\nname = \"x\"\n";
        let rows = served_rows(text).expect("read").expect("some");
        // The table keeps its keys sorted or in the file's order, as the build's toml features say.
        let mut kinds = rows.keys().collect::<Vec<_>>();
        kinds.sort();
        assert_eq!(kinds, ["contract", "skill"]);
        let skill = rows["skill"].as_array().unwrap()[0].as_table().unwrap();
        assert_eq!(
            row_fields("skill", skill),
            (
                "skill meleedefense".to_owned(),
                vec![("trained_cost".to_owned(), "4".to_owned())]
            )
        );
        let contract = rows["contract"].as_array().unwrap()[0].as_table().unwrap();
        assert_eq!(row_fields("contract", contract).0, "contract 2701");
        assert_eq!(
            served_rows("[[render-surface]]\nname = \"x\"\n").unwrap(),
            None
        );
        assert!(served_rows("[[skill]]\nid = 1\ncost = 2\n").is_err());
    }
}
