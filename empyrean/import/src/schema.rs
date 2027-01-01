//! `empyrean-import schema`: the names of the world's content, for an editor's forms.
//!
//! ```text
//! empyrean-import schema [--out <schema.json>]
//! ```
//!
//! It writes `--out` (default `schema.json`): an object with these members.
//! - `properties`: for each property type (`int`, `int64`, `bool`, `float`, `string`, `did`,
//!   `iid`, `position`), each property id the server knows and its name.
//! - `enums`: for each enum a row writes by name or a number of a row's is of, each value and its
//!   name; `flags`: which of them are sets of flags.
//! - `rows`: each kind of row a world repository holds, the file it lives in, the item it sets,
//!   and its fields, maps and lists with what each is written as; `rules`: the eras' own rules, the
//!   systems and what a rule chooses among ([`empyrean_world_db::schema`]).
//! - `spell_pages`: the chance of a spell whose page has nothing over 2
//!   ([`empyrean_world_db::meaning::spell_pages`]).
//! - `meanings`, `titles`, `words`, `called`, `noted`, `about`, `exists`, `given`, `made`, `echoes`,
//!   `talks`, `odds`, `rolls`, `scores`, `stands`, `places`: what the values in the rows say, which name what, and what a person calls them
//!   ([`empyrean_world_db::meaning`]).
//!
//! The names are the server's own, so a form names what the server reads. An enum's aliases are
//! written once, by the first name the server gives the value.

use std::collections::BTreeMap;
use std::path::PathBuf;

use empyrean_tables::enums::{
    TreasureArmorType, TreasureHeritageGroup, TreasureItemCategory, TreasureItemType,
    TreasureWeaponType,
};

use empyrean_entity::enums::ext::EnumNames;
use empyrean_entity::enums::{
    CombatBodyPart, EmoteCategory, EmoteType, PositionType, PropertyAttribute,
    PropertyAttribute2nd, PropertyBool, PropertyDataId, PropertyFloat, PropertyInstanceId,
    PropertyInt, PropertyInt64, PropertyString, WeenieType,
};
use empyrean_world_db::meaning;

/// `schema`'s options.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Options {
    pub out: PathBuf,
}

/// Reads `schema`'s options (the arguments after `schema`).
pub fn parse_args(args: &[String]) -> Result<Options, String> {
    let mut out = PathBuf::from("schema.json");
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--out" => {
                out = it.next().map(PathBuf::from).ok_or("--out takes a file")?;
            }
            other => return Err(format!("schema: {other} is not an option")),
        }
    }
    Ok(Options { out })
}

/// Each value of `of` and its name, the first name of a value with aliases. A value no unsigned
/// 32-bit number holds (an enum's `-1` for nothing) is left out: no row or form names it, and an
/// editor reads the values as such numbers.
fn names(of: &EnumNames) -> BTreeMap<String, &'static str> {
    let mut out = BTreeMap::new();
    for (value, name) in of.members() {
        if u32::try_from(value).is_ok() {
            out.entry(value.to_string()).or_insert(name);
        }
    }
    out
}

/// The enums, by what the schema calls them: those a number of a row's is of, and those a row
/// writes by name alone.
fn enums() -> BTreeMap<&'static str, EnumNames> {
    let mut all = meaning::enums();
    for e in [
        EnumNames::of::<CombatBodyPart>(),
        EnumNames::of::<EmoteCategory>(),
        EnumNames::of::<EmoteType>(),
        EnumNames::of::<PropertyAttribute>(),
        EnumNames::of::<PropertyAttribute2nd>(),
        EnumNames::of::<TreasureArmorType>(),
        EnumNames::of::<TreasureHeritageGroup>(),
        EnumNames::of::<TreasureItemCategory>(),
        EnumNames::of::<TreasureItemType>(),
        EnumNames::of::<TreasureWeaponType>(),
        EnumNames::of::<WeenieType>(),
    ] {
        all.insert(meaning::key(&e), e);
    }
    all
}

/// The schema as a JSON value.
#[must_use]
pub fn schema() -> serde_json::Value {
    let properties: BTreeMap<&str, _> = [
        ("int", names(&EnumNames::of::<PropertyInt>())),
        ("int64", names(&EnumNames::of::<PropertyInt64>())),
        ("bool", names(&EnumNames::of::<PropertyBool>())),
        ("float", names(&EnumNames::of::<PropertyFloat>())),
        ("string", names(&EnumNames::of::<PropertyString>())),
        ("did", names(&EnumNames::of::<PropertyDataId>())),
        ("iid", names(&EnumNames::of::<PropertyInstanceId>())),
        ("position", names(&EnumNames::of::<PositionType>())),
    ]
    .into();
    let enums = enums();
    let flags: Vec<&str> = enums
        .iter()
        .filter(|(_, e)| e.is_flags())
        .map(|(name, _)| *name)
        .collect();
    let mut enums: BTreeMap<&str, serde_json::Value> = enums
        .iter()
        .map(|(name, e)| (*name, serde_json::json!(names(e))))
        .collect();
    let choices = meaning::choices().into_iter();
    let choices = choices.map(|(of, all)| (of, serde_json::json!(all)));
    let numbers = meaning::numbers().into_iter();
    for (of, all) in choices.chain(numbers.map(|(of, all)| (of, serde_json::json!(all)))) {
        let there = enums.insert(of, all);
        debug_assert!(there.is_none(), "two enums are called {of}");
    }
    serde_json::json!({
        "properties": properties,
        "enums": enums,
        "flags": flags,
        "rows": empyrean_world_db::schema::rows(),
        "rules": empyrean_world_db::schema::rules(),
        "meanings": meaning::meanings(),
        "titles": meaning::titles(),
        "words": meaning::words(),
        "called": meaning::called(),
        "kinds": meaning::kinds(),
        "noted": meaning::noted(),
        "about": meaning::about(),
        "exists": meaning::exists(),
        "kept": meaning::kept(),
        "given": meaning::given(),
        "bodies": meaning::bodies(),
        "needs": meaning::needs(),
        "own_names": meaning::own_names(),
        "characters": meaning::characters(),
        "made": meaning::made(),
        "echoes": meaning::echoes(),
        "talks": meaning::talks(),
        "odds": meaning::odds(),
        "rolls": meaning::rolled(),
        "scores": meaning::scores(),
        "stands": meaning::stands(),
        "places": meaning::places(),
        "crafts": meaning::crafts(),
        "spell_pages": meaning::spell_pages(),
    })
}

/// Writes the schema to `opts.out`.
pub fn run(opts: &Options) -> Result<(), String> {
    let text = serde_json::to_string_pretty(&schema()).map_err(|e| e.to_string())?;
    std::fs::write(&opts.out, text + "\n").map_err(|e| format!("{}: {e}", opts.out.display()))
}

#[cfg(test)]
mod tests {
    //! Behaviour: none (tooling: the names an editor's forms show)
    use super::*;

    #[test]
    fn the_schema_names_each_enum_a_weenies_form_chooses_from() {
        let s = schema();
        for e in [
            "CreatureType",
            "Skill",
            "PaletteTemplate",
            "EmoteType",
            "MotionCommand",
            "VendorType",
        ] {
            assert!(
                s["enums"][e].as_object().is_some_and(|m| !m.is_empty()),
                "{e}"
            );
        }
        assert_eq!(s["enums"]["PaletteTemplate"]["39"], "Black");
        assert_eq!(s["enums"]["HookType"]["2"], "Wall");
        assert_eq!(s["enums"]["CombatStyle"]["2"], "OneHanded");
        assert_eq!(s["enums"]["Gender"]["2"], "Female");
        assert_eq!(s["enums"]["MotionCommand"]["318767229"], "BowDeep");
        assert_eq!(s["properties"]["int"]["25"], "Level");
        assert_eq!(s["enums"]["BodyPart"]["0"], "Head");
        // Every value is one an editor reads as an unsigned 32-bit number.
        for part in ["properties", "enums"] {
            for (name, values) in s[part].as_object().unwrap() {
                for key in values.as_object().unwrap().keys() {
                    assert!(key.parse::<u32>().is_ok(), "{part}.{name}: {key}");
                }
            }
        }
        assert_eq!(s["rows"]["weenie"]["file"], "weenie/{class:05}.toml");
        // The rules row: each era's own, the systems with what each is, the formula settings.
        assert_eq!(
            s["rules"]["profiles"]["eor"]["features"]["consolidated_weapon_skills"],
            true
        );
        assert_eq!(s["rules"]["profiles"]["eor"]["creation_skills"], "all");
        assert!(s["rules"]["profiles"]["infiltration"]["creation_skills"]
            .as_array()
            .is_some_and(|a| a.iter().any(|n| n == "Axe")));
        assert!(s["rules"]["features"][1]["about"]
            .as_str()
            .is_some_and(|a| a.contains("weapon skills")));
        assert_eq!(s["rules"]["choices"]["start"][1], "world");
        assert!(s["rules"]["formulas"]
            .as_array()
            .is_some_and(|f| f.iter().any(|n| n == "vitae")));
        assert_eq!(s["rows"]["weenie"]["maps"]["int"]["key"]["property"], "int");
    }

    #[test]
    fn the_weenies_characters_are_made_from_and_the_fields_that_give_powers_are_named() {
        let s = schema();
        let of = &s["characters"]["weenie"];
        assert!(s["own_names"]["weenie"].is_string());
        let names = |part: &str| -> Vec<&str> {
            let all = of[part].as_array().unwrap().iter();
            all.map(|n| n.as_str().unwrap()).collect()
        };
        assert!(names("players").contains(&"human") && names("staff").contains(&"admin"));
        let known = s["properties"]["bool"].as_object().unwrap();
        let powers = names("powers");
        assert!(powers.contains(&"bool.IsAdmin"));
        for power in powers {
            let name = power.strip_prefix("bool.").unwrap();
            assert!(known.values().any(|k| k == name), "{power}");
        }
    }

    /// Each member called `name` anywhere in `v`.
    fn each<'a>(v: &'a serde_json::Value, name: &str, out: &mut Vec<&'a str>) {
        match v {
            serde_json::Value::Object(m) => {
                out.extend(m.get(name).and_then(serde_json::Value::as_str));
                m.values().for_each(|v| each(v, name, out));
            }
            serde_json::Value::Array(a) => a.iter().for_each(|v| each(v, name, out)),
            _ => {}
        }
    }

    #[test]
    fn every_enum_a_row_or_a_meaning_names_is_in_the_schema() {
        let s = schema();
        let mut named = Vec::new();
        for kind in s["rows"].as_object().unwrap().values() {
            for part in ["fields", "maps", "tables", "lists"] {
                each(&kind[part], "name", &mut named);
            }
        }
        // A field of a row's own called `name` holds text.
        named.retain(|n| *n != "text");
        each(&s["meanings"], "enum", &mut named);
        assert!(named.len() > 150, "{}", named.len());
        for e in named {
            assert!(s["enums"].get(e).is_some(), "{e}");
        }
        let of = |kind: &str, path: &str| {
            let all = s["meanings"][kind].as_array().unwrap();
            all.iter().find(|m| m["path"] == path).unwrap()["enum"].clone()
        };
        assert_eq!(of("weenie", "int.WeaponSkill"), "Skill");
        assert_eq!(s["enums"]["Skill"]["47"], "MissileWeapons");
        assert_eq!(of("weenie", "int.DamageType"), "DamageType");
        let flags = s["flags"].as_array().unwrap();
        assert!(flags.iter().any(|f| f == "DamageType") && !flags.iter().any(|f| f == "Skill"));
        for f in flags {
            assert!(s["enums"].get(f.as_str().unwrap()).is_some(), "{f}");
        }
    }
}
