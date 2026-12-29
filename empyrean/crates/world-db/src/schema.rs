//! The rows' vocabulary, for an editor that reads and writes a world's rows without knowing the
//! game: each kind of row, the file it lives in, the item it sets, and every field, map and list
//! it holds, with what each is written as. `empyrean-import schema` writes it as its `rows` member.
//!
//! A kind is described as
//!
//! ```json
//! { "file": "weenie/{class:05}.toml", "item": "weenie {class}", "key": ["class"],
//!   "fields": { "class": "int", "type": { "name": "WeenieType" }, ... },
//!   "maps": { "int": { "key": { "property": "int" }, "value": "int" }, ... },
//!   "lists": { "create_list": { "fields": { ... } }, ... } }
//! ```
//!
//! and a type is one of:
//!
//! - `"int"`, `"float"`, `"bool"`, `"text"`; `"hex"`, an integer written in hexadecimal, eight
//!   digits (`0x020002EE`), and `"block"`, a landblock written in four (`0x086E`); `"time"`, a
//!   moment written as text (`2005-02-09 10:00:00`);
//! - `{ "name": <enum> }`, a value written by its name in the schema's `enums`;
//! - `{ "list": <type>, "len": n }`, a list (of `n` exactly, when `len` is given);
//! - `{ "fields": { ... } }`, a table of fields written inline;
//! - `{ "either": [<type>, ...] }`, any of them.
//!
//! A kind's `item` is the item a row of it sets, as `dereth_pack::records::item_from` makes it
//! from the row: `{field}` a number in decimal, `{field:04X}` and `{field:#010X}` in hexadecimal,
//! `{field[0]}` a list's element, `{field:lower}` text trimmed and lower-cased. A kind's `file` is
//! made the same way, for a new row: `{field:05}` a number padded, `{cell >> 16:04X}` one shifted,
//! `{name:file}` a name as a file name. A row already written stays in its file, which may differ
//! (names that differ only in case share the first one's file).
//!
//! A kind's `tables` are tables of fields under one name (a weenie's `book`). A map's key is
//! `{ "property": <type> }` (a property's name in the schema's `properties`),
//! `{ "name": <enum> }`, `"int"` (a number) or `"text"`. A field left out is at its default. A
//! kind marked `"open": true` is a serde model whose fields this doesn't list (the ac1999 world's
//! source loot inputs); a map of such a kind says its `key` alone.
//!
//! A kind's `maps` and `tables` fold key by key across layers, each key a field of its own
//! (`int.ItemType`); every list, and every other field, is one field, replaced whole
//! ([`crate::layers`]).
//!
//! A kind an editor shows as ACE's SQL (the weenie, a quest, a death or wielded treasure, a house
//! portal) also has `sql`, the tables and columns of the same rows, shaped as the description is:
//!
//! ```json
//! "sql": { "table": "weenie", "columns": { "class": "class_Id", ... },
//!   "maps": { "int": { "table": "weenie_properties_int", "parent": "object_Id",
//!                      "key": "type", "value": "value" },
//!             "attribute": { "table": ..., "parent": ..., "key": "type", "columns": { ... } } },
//!   "tables": { "book": { "table": ..., "parent": ..., "columns": { ... } } },
//!   "lists": { "emote": { "table": ..., "parent": ..., "columns": { ... },
//!                         "lists": { "action": { ... } } } } }
//! ```
//!
//! Each entry is written in `table`, linked to the row that holds it by its `parent` column. A map
//! key is the `key` column (a property's number, an enum's value, a spell); its value is the
//! `value` column, or its fields the `columns`. A field written in several columns names them in
//! order (a position's `at` is `origin_X`, `origin_Y`, `origin_Z`). A kind written as rows of a
//! list (`"group": "entry"`, a wielded treasure) is those rows alone, each carrying the kind's own
//! columns (its `treasure_Type`). A field a row leaves out is
//! `NULL` when it is among the entry's `nullable` fields, and its default (0, false, empty)
//! otherwise; a field in `no_column` is Empyrean's own, and ACE's tables have no place for it; a
//! kind's `time` left out is the world's stamp (`world-db.toml`).

use serde_json::{json, Map, Value};

use empyrean_content::models::world::{
    Encounter, Event, HousePortal, PointsOfInterest, Quest, Recipe, RecipeMod, RecipeModsBool,
    RecipeModsDID, RecipeModsFloat, RecipeModsIID, RecipeModsInt, RecipeModsString,
    RecipeRequirementsBool, RecipeRequirementsDID, RecipeRequirementsFloat, RecipeRequirementsIID,
    RecipeRequirementsInt, RecipeRequirementsString, RecipeVitalRequirement, Spell, TreasureDeath,
    TreasureGemCount, TreasureMaterialBase, TreasureMaterialColor, TreasureMaterialGroups,
    TreasureWielded, Version, WeeniePropertiesAnimPart, WeeniePropertiesAttribute,
    WeeniePropertiesAttribute2nd, WeeniePropertiesBodyPart, WeeniePropertiesBook,
    WeeniePropertiesBookPageData, WeeniePropertiesCreateList, WeeniePropertiesEmoteAction,
    WeeniePropertiesEventFilter, WeeniePropertiesGenerator, WeeniePropertiesPalette,
    WeeniePropertiesSkill, WeeniePropertiesTextureMap,
};

use empyrean_content::models::world::{
    Weenie, WeeniePropertiesBool, WeeniePropertiesDID, WeeniePropertiesEmote,
    WeeniePropertiesFloat, WeeniePropertiesIID, WeeniePropertiesInt, WeeniePropertiesInt64,
    WeeniePropertiesPosition, WeeniePropertiesSpellBook, WeeniePropertiesString,
};
use empyrean_content::records::FromRow;

use crate::kinds::Fields;
use crate::value::Ty;

fn ty(t: Ty, hex: bool) -> Value {
    Value::from(match (t, hex) {
        (Ty::Int, true) => "hex",
        (Ty::Int, false) => "int",
        (Ty::Float, _) => "float",
        (Ty::Bool, _) => "bool",
        (Ty::Text, _) => "text",
        (Ty::Time, _) => "time",
    })
}

/// The fields of `T`'s rows, without those named in `without` (keys the row writes itself).
fn fields<T: Fields>(without: &[&str]) -> Map<String, Value> {
    T::spec()
        .into_iter()
        .filter(|(n, _, _)| !without.contains(n))
        .map(|(n, t, hex)| (n.to_owned(), ty(t, hex)))
        .collect()
}

/// `T`'s rows as an inline table.
fn inline<T: Fields>() -> Value {
    json!({ "fields": fields::<T>(&[]) })
}

/// `T`'s rows as a list's entries.
fn entries<T: Fields>() -> Value {
    json!({ "fields": fields::<T>(&[]) })
}

/// `extra` fields first, then `T`'s own.
fn with<T: Fields>(extra: &[(&str, Value)], without: &[&str]) -> Map<String, Value> {
    let mut m: Map<String, Value> = extra
        .iter()
        .map(|(k, v)| ((*k).to_owned(), v.clone()))
        .collect();
    m.extend(fields::<T>(without));
    m
}

fn name(e: &str) -> Value {
    json!({ "name": e })
}

fn list(t: &str, len: usize) -> Value {
    json!({ "list": t, "len": len })
}

/// A position: a cell, a spot and a turn.
fn position() -> Value {
    json!({ "fields": { "cell": "hex", "at": list("float", 3), "rotation": list("float", 4) } })
}

fn property(t: &str, value: Value) -> Value {
    json!({ "key": { "property": t }, "value": value })
}

fn named(e: &str, value: Value) -> Value {
    json!({ "key": { "name": e }, "value": value })
}

/// `T`'s column for its field `field`.
///
/// # Panics
/// For a field `T` doesn't read: the description and the dump disagree.
fn col<T: FromRow>(field: &str) -> &'static str {
    T::FIELDS
        .iter()
        .position(|f| f.trim_start_matches("r#") == field)
        .map(|i| T::COLUMNS[i])
        .unwrap_or_else(|| panic!("{} has no field {field}", T::TABLE))
}

/// `T`'s columns by its fields, but its own id, its link and those in `without`.
fn columns<T: FromRow>(link: &str, without: &[&str]) -> Map<String, Value> {
    T::FIELDS
        .iter()
        .zip(T::COLUMNS)
        .map(|(f, c)| (f.trim_start_matches("r#"), *c))
        .filter(|(f, _)| *f != "id" && *f != link && !without.contains(f))
        .map(|(f, c)| (f.to_owned(), Value::from(c)))
        .collect()
}

/// `T`'s table of a weenie's entries, linked by its `object_id`; keyed by `key`'s column, when
/// it is a map's.
fn child<T: FromRow + Fields>(key: Option<&str>) -> Value {
    let mut v = json!({
        "table": T::TABLE,
        "parent": col::<T>("object_id"),
        "columns": columns::<T>("object_id", key.as_slice()),
        "nullable": T::optional(),
    });
    if let Some(k) = key {
        v["key"] = col::<T>(k).into();
    }
    v
}

/// `T`'s table of a weenie's values, by key: a property's number, a spell.
fn values<T: FromRow>(key: &str, value: &str) -> Value {
    json!({
        "table": T::TABLE,
        "parent": col::<T>("object_id"),
        "key": col::<T>(key),
        "value": col::<T>(value),
    })
}

/// `T`'s rows as one table of their own: its fields' columns (`key` the column of its `key_field`,
/// a field the row names `key`), and those that may be unset.
fn own<T: FromRow + Fields>(key: Option<(&str, &str)>) -> Value {
    let mut cols = Map::new();
    if let Some((name, field)) = key {
        cols.insert(name.to_owned(), col::<T>(field).into());
    }
    cols.extend(columns::<T>(key.map_or("", |(_, f)| f), &[]));
    json!({ "table": T::TABLE, "columns": cols, "nullable": T::optional() })
}

/// A wielded treasure's rows as ACE's SQL table: its entries, each with its type.
fn wielded_sql() -> Value {
    json!({
        "table": TreasureWielded::TABLE,
        "columns": { "type": col::<TreasureWielded>("treasure_type") },
        "group": "entry",
        "lists": { "entry": {
            "table": TreasureWielded::TABLE,
            "parent": col::<TreasureWielded>("treasure_type"),
            "columns": columns::<TreasureWielded>("treasure_type", &[]),
            "nullable": TreasureWielded::optional(),
        } },
    })
}

/// The weenie's rows as ACE's SQL tables.
fn weenie_sql() -> Value {
    let p = col::<WeeniePropertiesPosition>;
    // The emote's own row is written by hand (its category by name), the rest optional.
    let emote = json!({
        "table": WeeniePropertiesEmote::TABLE,
        "parent": col::<WeeniePropertiesEmote>("object_id"),
        "columns": columns::<WeeniePropertiesEmote>("object_id", &[]),
        "nullable": ["weenie_class_id", "style", "substyle", "quest", "vendor_type", "min_health",
                     "max_health"],
        "lists": { "action": {
            "table": WeeniePropertiesEmoteAction::TABLE,
            "parent": col::<WeeniePropertiesEmoteAction>("emote_id"),
            "columns": columns::<WeeniePropertiesEmoteAction>("emote_id", &[]),
            "nullable": WeeniePropertiesEmoteAction::optional(),
        } },
    });
    json!({
        "table": Weenie::TABLE,
        "columns": {
            "class": col::<Weenie>("class_id"),
            "class_name": col::<Weenie>("class_name"),
            "type": col::<Weenie>("type"),
            "last_modified": col::<Weenie>("last_modified"),
        },
        "maps": {
            "int": values::<WeeniePropertiesInt>("type", "value"),
            "int64": values::<WeeniePropertiesInt64>("type", "value"),
            "bool": values::<WeeniePropertiesBool>("type", "value"),
            "float": values::<WeeniePropertiesFloat>("type", "value"),
            "string": values::<WeeniePropertiesString>("type", "value"),
            "did": values::<WeeniePropertiesDID>("type", "value"),
            "iid": values::<WeeniePropertiesIID>("type", "value"),
            "position": {
                "table": WeeniePropertiesPosition::TABLE,
                "parent": p("object_id"),
                "key": p("position_type"),
                "columns": {
                    "cell": p("obj_cell_id"),
                    "at": [p("origin_x"), p("origin_y"), p("origin_z")],
                    "rotation": [p("angles_w"), p("angles_x"), p("angles_y"), p("angles_z")],
                },
            },
            "attribute": child::<WeeniePropertiesAttribute>(Some("type")),
            "vital": child::<WeeniePropertiesAttribute2nd>(Some("type")),
            "skill": child::<WeeniePropertiesSkill>(Some("type")),
            "body_part": child::<WeeniePropertiesBodyPart>(Some("key")),
            "spell_book": values::<WeeniePropertiesSpellBook>("spell", "probability"),
        },
        "tables": {
            "book": child::<WeeniePropertiesBook>(None),
        },
        "lists": {
            "anim_part": child::<WeeniePropertiesAnimPart>(None),
            "book_page": child::<WeeniePropertiesBookPageData>(None),
            "create_list": child::<WeeniePropertiesCreateList>(None),
            "emote": emote,
            "event_filter": child::<WeeniePropertiesEventFilter>(None),
            "generator": child::<WeeniePropertiesGenerator>(None),
            "palette": child::<WeeniePropertiesPalette>(None),
            "texture_map": child::<WeeniePropertiesTextureMap>(None),
        },
    })
}

fn weenie() -> Value {
    json!({
        "sql": weenie_sql(),
        "file": "weenie/{class:05}.toml",
        "item": "weenie {class}",
        "key": ["class"],
        "fields": {
            "class": "int",
            "class_name": "text",
            "type": name("WeenieType"),
            "last_modified": "time",
        },
        "maps": {
            "int": property("int", "int".into()),
            "int64": property("int64", "int".into()),
            "bool": property("bool", "bool".into()),
            "float": property("float", "float".into()),
            "string": property("string", "text".into()),
            "did": property("did", "hex".into()),
            "iid": property("iid", "hex".into()),
            "position": property("position", position()),
            "attribute": named("Attribute", inline::<WeeniePropertiesAttribute>()),
            "vital": named("Vital", inline::<WeeniePropertiesAttribute2nd>()),
            "skill": named("Skill", inline::<WeeniePropertiesSkill>()),
            "body_part": named("BodyPart", inline::<WeeniePropertiesBodyPart>()),
            "spell_book": { "key": "int", "value": "float" },
        },
        "tables": {
            "book": fields::<WeeniePropertiesBook>(&[]),
        },
        "lists": {
            "anim_part": entries::<WeeniePropertiesAnimPart>(),
            "book_page": entries::<WeeniePropertiesBookPageData>(),
            "create_list": entries::<WeeniePropertiesCreateList>(),
            "emote": {
                "fields": {
                    "category": name("EmoteCategory"),
                    "probability": "float",
                    "weenie_class_id": "int",
                    "style": "hex",
                    "substyle": "hex",
                    "quest": "text",
                    "vendor_type": "int",
                    "min_health": "float",
                    "max_health": "float",
                },
                "lists": {
                    "action": {
                        "fields": with::<WeeniePropertiesEmoteAction>(
                            &[("type", name("EmoteType"))],
                            &[],
                        ),
                    },
                },
            },
            "event_filter": entries::<WeeniePropertiesEventFilter>(),
            "generator": entries::<WeeniePropertiesGenerator>(),
            "palette": entries::<WeeniePropertiesPalette>(),
            "texture_map": entries::<WeeniePropertiesTextureMap>(),
        },
    })
}

fn recipe() -> Value {
    let mods = |m: &mut Map<String, Value>| {
        for (k, v) in [
            ("bool", entries::<RecipeModsBool>()),
            ("did", entries::<RecipeModsDID>()),
            ("float", entries::<RecipeModsFloat>()),
            ("iid", entries::<RecipeModsIID>()),
            ("int", entries::<RecipeModsInt>()),
            ("string", entries::<RecipeModsString>()),
        ] {
            m.insert(k.into(), v);
        }
    };
    let mut mod_lists = Map::new();
    mods(&mut mod_lists);
    json!({
        "file": "recipe/{id}.toml",
        "item": "recipe {id}",
        "key": ["id"],
        "fields": with::<Recipe>(&[("id", "int".into())], &[]),
        "lists": {
            "mod": { "fields": fields::<RecipeMod>(&[]), "lists": mod_lists },
            "require_bool": entries::<RecipeRequirementsBool>(),
            "require_did": entries::<RecipeRequirementsDID>(),
            "require_float": entries::<RecipeRequirementsFloat>(),
            "require_iid": entries::<RecipeRequirementsIID>(),
            "require_int": entries::<RecipeRequirementsInt>(),
            "require_string": entries::<RecipeRequirementsString>(),
        },
    })
}

/// A field of the rules row that chooses among names: which field, what the schema calls the enum
/// of them, and each with the words for it.
pub(crate) struct Choice {
    pub field: &'static str,
    pub of: &'static str,
    pub names: &'static [(&'static str, &'static str)],
}

/// The fields of the rules row that choose among names.
pub(crate) const CHOICES: &[Choice] = &[
    Choice {
        field: "start",
        of: "CharacterStart",
        names: &[
            ("chargen", "In the town the player chose"),
            ("world", "At the world's own starting places"),
        ],
    },
    Choice {
        field: "loot",
        of: "RandomLoot",
        names: &[
            ("tables", "All that the tables name"),
            ("pack-only", "Only what the world has"),
        ],
    },
    Choice {
        field: "loot_rules",
        of: "LootTables",
        names: &[
            ("eor", "End of retail"),
            ("infiltration", "Infiltration"),
            ("ac1999", "Launch"),
        ],
    },
    Choice {
        field: "loot_amounts",
        of: "LootAmounts",
        names: &[("eor", "End of retail"), ("infiltration", "Infiltration")],
    },
    Choice {
        field: "loot_heritage",
        of: "LootHeritage",
        names: &[
            ("none", "None"),
            ("requirement", "Only their heritage can use them"),
            ("exceptional", "Less Arcane Lore, for anyone"),
        ],
    },
    Choice {
        field: "starter_gear",
        of: "StarterGear",
        names: &[
            ("eor", "End of retail"),
            ("infiltration", "Infiltration"),
            ("launch", "Launch"),
        ],
    },
    Choice {
        field: "formulas.vitae",
        of: "VitaeRecovery",
        names: &[
            ("eor", "End of retail"),
            ("before-tod", "Before Throne of Destiny"),
        ],
    },
    Choice {
        field: "formulas.monster_corpses",
        of: "MonsterCorpses",
        names: &[
            ("eor", "The loot goes with the corpse"),
            ("ninety-seconds", "90 seconds and the loot stays"),
            (
                "ninety-seconds-lock-30",
                "90 seconds and 30 for the killer alone",
            ),
            (
                "five-minutes-lock-30",
                "5 minutes and 30 seconds for the killer alone",
            ),
            (
                "five-minutes-lock-90",
                "5 minutes and 90 seconds for the killer alone",
            ),
        ],
    },
    Choice {
        field: "formulas.long_range_missile_penalty",
        of: "LongRangePenalty",
        names: &[
            ("none", "No penalty"),
            ("launch", "Half at the weapon's reach"),
            ("reduced", "Reduced"),
        ],
    },
    Choice {
        field: "formulas.magic_criticals",
        of: "MagicCriticals",
        names: &[
            ("two-percent", "2 percent"),
            ("five-percent", "5 percent"),
            ("eor", "End of retail"),
        ],
    },
    Choice {
        field: "formulas.pk_logoff",
        of: "PkLogoff",
        names: &[
            ("after-battle", "20 seconds longer after a battle"),
            ("always", "20 seconds longer"),
            ("none", "As anyone does"),
        ],
    },
    Choice {
        field: "formulas.pk_battle_recalls",
        of: "PkBattleRecalls",
        names: &[
            ("blocked", "No portals and no recalls"),
            ("commands-open", "Recall commands only"),
            ("open", "All of them"),
        ],
    },
];

/// A property of the server's, whose default a world may set: its type, its value where neither the
/// world nor the era says another, and what it is.
pub(crate) struct ServerProperty {
    pub name: &'static str,
    pub of: &'static str,
    pub plain: Value,
    pub about: String,
}

/// The server's properties.
pub(crate) fn server_properties() -> impl Iterator<Item = ServerProperty> {
    use empyrean_world::managers::property_manager::{default_property_manager as all, Property};
    fn one<T: Clone + Into<Value>>(
        of: &'static str,
        name: &'static str,
        p: &Property<T>,
    ) -> ServerProperty {
        ServerProperty {
            name,
            of,
            plain: p.item.clone().into(),
            about: p.description.clone().unwrap_or_default(),
        }
    }
    let switches = all::DEFAULT_BOOLEAN_PROPERTIES.iter();
    let whole = all::DEFAULT_LONG_PROPERTIES.iter();
    let real = all::DEFAULT_DOUBLE_PROPERTIES.iter();
    let text = all::DEFAULT_STRING_PROPERTIES.iter();
    switches
        .map(|(n, p)| one("bool", n, p))
        .chain(whole.map(|(n, p)| one("int", n, p)))
        .chain(real.map(|(n, p)| one("float", n, p)))
        .chain(text.map(|(n, p)| one("text", n, p)))
}

/// The type of the rules row's `field`: a choice's enum, or what the eras' own rules hold there.
fn rule_type(field: &str) -> Value {
    if let Some(c) = CHOICES.iter().find(|c| c.field == field) {
        return name(c.of);
    }
    match field {
        // A number, or `false` for none.
        "formulas.player_corpse_limit" | "formulas.unassigned_xp_cap" | "formulas.total_xp_cap" => {
            json!({ "either": ["int", "bool"] })
        }
        "formulas.death_items_level_divisor"
        | "formulas.specialization_credit_limit"
        | "formulas.missile_speed_penalty_percent"
        | "formulas.moonstone_mana"
        | "formulas.health_regeneration_percent"
        | "formulas.stamina_regeneration_percent" => "int".into(),
        _ => {
            match server_properties().find(|p| field.strip_prefix("properties.") == Some(p.name)) {
                Some(p) => p.of.into(),
                None => "bool".into(),
            }
        }
    }
}

/// What a world's rules row can say beyond its fields' kinds: every era's own rules as the row
/// writes them (`profiles`, by era name), the systems by name with what each is (`features`), the
/// formula settings' names (`formulas`), the names a field chooses among (`choices`, by the field:
/// `start`, `formulas.vitae`), and what the server's properties are where neither a world nor its
/// era says (`properties`).
#[must_use]
pub fn rules() -> Value {
    use empyrean_common::era::{EraExt, EraFeatures, EraId};
    use empyrean_common::world_rules::{WorldRules, FORMULAS};
    let profiles: Map<String, Value> = EraId::ALL
        .iter()
        .filter_map(|e| {
            let row = crate::kinds::rules_json(&WorldRules::of_era(e.rules())).ok()?;
            Some((e.name().to_owned(), Value::Object(row)))
        })
        .collect();
    let features: Vec<Value> = EraFeatures::NAMES
        .iter()
        .map(|name| json!({ "name": name, "about": crate::meaning::about_system(name) }))
        .collect();
    let choices: Map<String, Value> = CHOICES
        .iter()
        .map(|c| {
            let names = c.names.iter().map(|(n, _)| Value::from(*n)).collect();
            (c.field.to_owned(), names)
        })
        .collect();
    let properties: Map<String, Value> = server_properties()
        .map(|p| (p.name.to_owned(), p.plain))
        .collect();
    json!({
        "profiles": profiles,
        "features": features,
        "formulas": FORMULAS,
        "choices": choices,
        "properties": properties,
    })
}

/// The kinds of row a world holds, by their table's name (`[[weenie]]`).
#[must_use]
pub fn rows() -> Value {
    let plain = |file: &str, item: &str, key: &[&str], f: Map<String, Value>| json!({ "file": file, "item": item, "key": key, "fields": f });
    let mut kinds = Map::new();
    kinds.insert("weenie".into(), weenie());
    kinds.insert(
        "placement".into(),
        json!({
            "file": "landblock/{cell >> 16:04X}.toml",
            "item": "spawn {guid:#010X}",
            "key": ["guid"],
            "fields": {
                "guid": "hex",
                "class": "int",
                "cell": "hex",
                "at": list("float", 3),
                "rotation": list("float", 4),
                "link_child": "bool",
                "last_modified": "time",
                "links": { "list": { "either": [
                    "hex",
                    { "fields": { "child": "hex", "last_modified": "time" } },
                ] } },
            },
        }),
    );
    kinds.insert(
        "encounter".into(),
        json!({
            "file": "encounter/{landblock >> 8:02X}xx.toml",
            "item": "encounter {landblock:04X} {cell[0]},{cell[1]}",
            "key": ["landblock", "cell"],
            "fields": with::<Encounter>(
                &[("landblock", "block".into()), ("cell", list("int", 2)), ("class", "int".into())],
                &[],
            ),
        }),
    );
    kinds.insert(
        "cook_book".into(),
        plain(
            "cook_book/{source:05}-{target:05}.toml",
            "cook-book {recipe} {source} {target}",
            &["recipe", "source", "target"],
            json!({ "recipe": "int", "source": "int", "target": "int", "last_modified": "time" })
                .as_object()
                .cloned()
                .unwrap_or_default(),
        ),
    );
    kinds.insert("recipe".into(), recipe());
    kinds.insert(
        "recipe_vital".into(),
        plain(
            "recipe_vital/{recipe}.toml",
            "recipe-vital {recipe}",
            &["recipe"],
            with::<RecipeVitalRequirement>(&[("recipe", "int".into())], &[]),
        ),
    );
    kinds.insert(
        "spell".into(),
        plain(
            "spell/{id}.toml",
            "spell {id}",
            &["id"],
            with::<Spell>(&[("id", "int".into())], &[]),
        ),
    );
    for (kind, item) in [("quest", "quest"), ("event", "event"), ("poi", "poi")] {
        let f = match kind {
            // Not ACE: how the server itself counts a quest, and how long it remembers an event.
            "quest" => with::<Quest>(&[("server", "text".into())], &[]),
            "event" => with::<Event>(&[("remembered", "text".into())], &[]),
            _ => fields::<PointsOfInterest>(&[]),
        };
        let mut k = plain(
            &format!("{kind}/{{name:file}}.toml"),
            &format!("{item} {{name:lower}}"),
            &["name"],
            f,
        );
        if kind == "quest" {
            k["sql"] = own::<Quest>(None);
            k["sql"]["no_column"] = json!(["server"]);
        }
        kinds.insert(kind.into(), k);
    }
    let mut portal = plain(
        "house_portal/{house_id}.toml",
        "house-portal {house_id} {obj_cell_id:#010X}",
        &["house_id", "obj_cell_id"],
        fields::<HousePortal>(&[]),
    );
    portal["sql"] = own::<HousePortal>(None);
    kinds.insert("house_portal".into(), portal);
    let mut death = plain(
        "treasure_death/{type}.toml",
        "death-treasure {type}",
        &["type"],
        with::<TreasureDeath>(&[("type", "int".into())], &[]),
    );
    death["sql"] = own::<TreasureDeath>(Some(("type", "treasure_type")));
    kinds.insert("treasure_death".into(), death);
    kinds.insert(
        "treasure_wielded".into(),
        json!({
            "file": "treasure_wielded/{type:05}.toml",
            "item": "wielded-treasure {type}",
            "key": ["type"],
            "fields": { "type": "int" },
            "lists": { "entry": entries::<TreasureWielded>() },
            "sql": wielded_sql(),
        }),
    );
    for (kind, file, item, key, f) in [
        (
            "treasure_gem_count",
            "treasure_gem_count.toml",
            "gem-count {gem_code} {tier} {count}",
            vec!["gem_code", "tier", "count"],
            fields::<TreasureGemCount>(&[]),
        ),
        (
            "treasure_material_base",
            "treasure_material_base.toml",
            "material-base {material_code} {tier} {material_id}",
            vec!["material_code", "tier", "material_id"],
            fields::<TreasureMaterialBase>(&[]),
        ),
        (
            "treasure_material_color",
            "treasure_material_color.toml",
            "material-color {material_id} {color_code} {palette_template}",
            vec!["material_id", "color_code", "palette_template"],
            fields::<TreasureMaterialColor>(&[]),
        ),
    ] {
        kinds.insert(kind.into(), plain(file, item, &key, f));
    }
    kinds.insert(
        "treasure_material_groups".into(),
        json!({
            "file": "treasure_material_groups.toml",
            "item": "material-group {material_group} {tier}",
            "key": ["material_group", "tier"],
            "fields": { "material_group": "int", "tier": "int" },
            "lists": { "entry": entries::<TreasureMaterialGroups>() },
        }),
    );
    kinds.insert(
        "version".into(),
        plain("version.toml", "version", &[], fields::<Version>(&[])),
    );
    kinds.insert(
        "loot_pool".into(),
        json!({
            "file": "loot_pool/{tier}-{kind:lower}.toml",
            "item": "loot-pool {tier} {kind:lower}",
            "key": ["kind", "tier"],
            "fields": { "kind": { "name": "TreasureItemType" }, "tier": "int" },
            "lists": { "entry": { "fields": {
                "class": "int",
                "weight": "int",
                "heritage": { "name": "TreasureHeritageGroup" },
                "weapon_type": { "name": "TreasureWeaponType" },
                "armor_type": { "name": "TreasureArmorType" },
                "spell_code": "int",
                "script": "text",
            } } },
        }),
    );
    kinds.insert(
        "loot_spells".into(),
        json!({
            "file": "loot_spells/{code}.toml",
            "item": "loot-spells {code}",
            "key": ["code"],
            "fields": { "code": "int" },
            "lists": { "entry": { "fields": {
                "levels": { "list": "int", "len": 8 },
                "weight": "int",
            } } },
        }),
    );
    kinds.insert(
        "loot_mutation".into(),
        json!({
            "file": "loot_mutation/{script:lower}.toml",
            "item": "loot-mutation {script:lower}",
            "key": ["script"],
            "fields": { "script": "text", "text": "text" },
        }),
    );
    kinds.insert(
        "loot_cantrips".into(),
        json!({
            "file": "loot_cantrips/{kind:lower}.toml",
            "item": "loot-cantrips {kind:lower}",
            "key": ["kind"],
            "fields": { "kind": "text" },
            "lists": { "entry": { "fields": {
                "levels": { "list": "int", "len": 4 },
                "weight": "int",
            } } },
        }),
    );
    kinds.insert(
        "loot_heritage".into(),
        json!({
            "file": "loot_heritage/{kind:lower}.toml",
            "item": "loot-heritage {kind:lower}",
            "key": ["kind"],
            "fields": { "kind": { "name": "TreasureItemType" }, "chance": "int" },
            "lists": {
                "draw": { "fields": {
                    "heritage": { "name": "TreasureHeritageGroup" },
                    "weight": "int",
                } },
            },
        }),
    );
    kinds.insert(
        "loot_mix".into(),
        json!({
            "file": "loot_mix/{selection}-{group:lower}.toml",
            "item": "loot-mix {selection} {group:lower}",
            "key": ["group", "selection"],
            "fields": { "group": { "name": "TreasureItemCategory" }, "selection": "int" },
            "lists": { "entry": { "fields": {
                "kind": { "name": "TreasureItemType" },
                "weight": "int",
                "tier": "int",
            } } },
        }),
    );
    for (kind, file, item, key) in [
        (
            "grouped_treasure",
            "grouped_treasure/{treasure_type}.toml",
            "grouped-treasure {treasure_type}",
            vec!["treasure_type"],
        ),
        (
            "name_table",
            "name_table/{heritage:file}.toml",
            "name-table {heritage:lower}",
            vec!["heritage"],
        ),
    ] {
        kinds.insert(
            kind.into(),
            json!({ "file": file, "item": item, "key": key, "open": true }),
        );
    }
    kinds.insert(
        "loot_policy".into(),
        json!({
            "file": "loot_policy.toml",
            "item": "loot-policy",
            "key": [],
            "open": true,
            "maps": { "pools": { "key": "text" }, "tiers": { "key": "int" } },
        }),
    );
    let allowed = json!({ "either": ["text", { "list": { "name": "Skill" } }] });
    let ruled = |table: &str, names: &[&str]| -> Map<String, Value> {
        let of = |n: &&str| ((*n).to_owned(), rule_type(&format!("{table}.{n}")));
        names.iter().map(of).collect()
    };
    kinds.insert(
        "rules".into(),
        json!({
            "file": "rules.toml",
            "item": "rules",
            "key": [],
            "fields": {
                "max_level": "int",
                "start": rule_type("start"),
                "account_has_tod": "bool",
                "loot": rule_type("loot"),
                "loot_rules": rule_type("loot_rules"),
                "loot_amounts": rule_type("loot_amounts"),
                "loot_heritage": rule_type("loot_heritage"),
                "weapon_defense_bonuses": "bool",
                "starter_gear": rule_type("starter_gear"),
                "starter_components": "int",
                "placements_on_own_land": "bool",
                "welcome_letter": "int",
                "one_time_drops": { "list": "int" },
                "starter_items": { "list": { "fields": {
                    "skill": { "name": "Skill" },
                    "heritage": { "name": "HeritageGroup" },
                    "class": "int",
                    "count": "int"
                } } },
                "creation_skills": allowed,
                "training_skills": allowed,
                "heritages": { "either": ["text", { "list": { "name": "HeritageGroup" } }] },
            },
            "tables": {
                "features": ruled("features", &empyrean_common::era::EraFeatures::NAMES),
                "formulas": ruled("formulas", empyrean_common::world_rules::FORMULAS),
                "properties": server_properties()
                    .map(|p| (p.name.to_owned(), p.of.into()))
                    .collect::<Map<String, Value>>(),
            },
            "maps": {
                "rares": { "key": "int", "value": { "list": "int" } },
            },
        }),
    );
    Value::Object(kinds)
}
