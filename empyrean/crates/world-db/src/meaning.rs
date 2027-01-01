//! What the values in a world's rows say, for an editor that knows no game: which enum a number is
//! of, which fields name another item of the world and how, what a person calls an item, and in
//! which months a skill is in the game. [`crate::schema`] says how a row is written; this says what
//! is written in it. `empyrean-import schema` writes each function here as a member of its own name.
//!
//! **`meanings`** has, by kind of row, a list of
//!
//! ```json
//! { "path": "int.WeaponSkill", "enum": "Skill" }
//! { "path": "generator[].weenie_class_id", "names": ["weenie {value}"], "gives": true,
//!   "when": [{ "field": "where_create", "lacks": 64 }] }
//! { "path": "emote[].action[].stat", "property": "int",
//!   "when": [{ "field": "type", "is": ["InqIntStat", "SetIntStat"] }] }
//! { "path": "emote[].action[].min", "value_of": "int", "in": "stat", "when": [ ... ] }
//! { "path": "spell_book.*", "key": true, "names": ["spell {value}"] }
//! ```
//!
//! A path is the names that lead to the value from its row, `[]` after a list's for each of its
//! entries, `*` for each name of a map (`"key": true`: the name it stands for is itself the value).
//! What a value says is one of:
//!
//! - `enum`: a value of that enum of the schema's `enums`, by its number, or by its name where the
//!   row holds text;
//! - `property`: the number of a property of that type, in the schema's `properties`;
//! - `value_of`: a value of the property of that type whose number is in the field `in`;
//! - `names`: an item of the world, by its name: the first of these the world has, with the value in
//!   the place of `value`, written as a kind's own `item` writes it. 0 and empty text name nothing.
//!   A name of no kind of row's (`house 12`, `lock ...`, `signal ...`, `landblock A9B4`) is one that
//!   rows share and none sets.
//!
//! and of one that names an item:
//!
//! - `gives`: the item named is had from here: it is sold, dropped, made, worn, placed or cast;
//! - `loose`: the server does without an item that isn't there;
//! - `refused`: a world where the item isn't there is refused, and no server is made of it;
//! - `known`: names the server knows with no row;
//! - `own`: the enum whose words say what stands there where the world has no such item: the server's;
//! - `until`: the name ends before the first of this character;
//! - `as`: only these values, each standing for the number beside it;
//! - `alike`: what the row and the item named must write the same.
//!
//! `when` lists what must hold of the row for the meaning to be the value's: each names a `field` in
//! the table the value is in, a field of the `row` itself, or a `rule` of the world (its `rules` row's,
//! or its era's own), which `is` or is `not` one of a list, or `has` or `lacks` bits. A field left out
//! is 0. Of several meanings of one value, the first whose tests hold is the value's.
//!
//! **`titles`** has, by kind, what a person calls an item: the first of these patterns whose fields the
//! row sets. A pattern is written as `item` and `file` are; `{class:title}` is the title of the item a
//! field names, `{kind:word}` a field's value in words.
//!
//! **`words`** has, by enum, how the server spells a value to a player. A value it has no spelling
//! of its own for is called by its name.
//!
//! **`called`** has the fields whose names are short for what a person would say, each with that;
//! and by kind, the same of the fields that its rows call otherwise than others do.
//!
//! **`about`** has, by kind, what fields of it are for, each in a sentence or two.
//!
//! **`exists`** has, by enum, the values that aren't always in the game: each `with` the system
//! (the `rules` member's `features`) it comes with, or `without` the one that retires it.
//!
//! **`given`** has the kinds of item a world has for nothing unless something in it gives them, each
//! with the tests that must hold of one for it to be so.
//!
//! **`made`** has the items the server's own tables make, that no row need name (what its random loot
//! draws, the bags salvage goes in, a new character's gear), by the pattern of their names.
//!
//! **`echoes`** has, by kind, a `field` whose text says the title of the item the field `of` names, but
//! for the words in `apart`: a scroll's name says its spell's.
//!
//! **`talks`** has, by kind, the list `in` which one says and does something to a player, and the kind
//! of row a player's `quests` are.
//!
//! **`odds`** has, by kind and list, the part `in` which an entry says how likely it is, and `as` what:
//! running `totals`, whose shares are of all of the list, a negative one of an entry made always;
//! `sets`, each full at 1, one entry of which is made, or `nested` ones, where a row says that it
//! `starts` one, `holds` others or `goes_on`; `weights`. `when` it is so, the part that says what an
//! entry `makes`, and the parts read `with` it.
//!
//! **`rolls`** has the kinds of treasure that can be rolled, the kind each comes `after` where both have
//! the number, and what one `gives`: the fields with its `chance` in percent, its `least` and its
//! `most`, and `what` that is, one and several.
//!
//! **`scores`** has, by kind, the tables a person says as one number: each a `path`, the part `in`
//! which the number is, the part `also` that says again what it comes to, what gives a share of it
//! (`from`: a `field` that is such a table itself, its number through `over`, halves up), and what a
//! `new` one has besides.
//!
//! **`stands`** has, by kind of row that stands somewhere, the fields that say where (`cell`, `at`) and
//! `what` stands there. Two of one item at one spot of one cell are one too many, `unless` a test holds
//! of the item.
//!
//! **`places`** has the kinds of item that lead to a place and say what it is called: one `to` the place
//! in a field (its `cell` and `at` there), or `as` the item does whose number a field has. One with
//! `sorts` takes whoever it is used on to its own `cell` and `point`, when it is of one of them: of
//! which it is, only the client's own table of such items says. Of an item's name the words `before`
//! and `after` are no part of the place's, nor is what follows `until`; and one that still has any of
//! `ways` in it names a way and not where it leads. An item for which `trades` holds trades with people
//! where it stands: by them a town is told from a camp.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::OnceLock;

use dereth_primitives::era::{LATER_HERITAGES, SYSTEM_SKILLS};
use empyrean_common::era::{LootRules, StarterGearSet};
use empyrean_entity::enums::ext::EnumNames;
use empyrean_entity::enums::{
    AceEnum, AiOption, CharacterTitle, CompareType, ContractId, CoverageMask, CreatureType,
    DamageType, DestinationType, EmoteCategory, EmoteType, EnchantmentTypeFlags, FactionBits,
    GameEventState, HeritageGroup, HookGroupType, ImbuedEffectType, ItemType, MaterialType,
    ModificationOperation, ModificationType, PaletteTemplate, PortalSummonType, PropertyAttribute,
    PropertyAttribute2nd, PropertyBool, PropertyDataId, PropertyFloat, PropertyInt, PropertyInt64,
    PropertyString, RecipeSourceType, RegenLocationType, RequirementType, Skill,
    SkillAdvancementClass, SpellType, WeenieType, WieldRequirement,
};
use empyrean_entity::models::{
    PropertiesBodyPart, PropertiesCreateList, PropertiesEmote, PropertiesEmoteAction,
    PropertiesGenerator, PropertiesSkill,
};
use empyrean_world::ace_loot_rows::ace_rows;
use empyrean_world::entity::spell::Spell;
use empyrean_world::factories::starter_gear_factory::get_starter_gear_configuration_for;
use empyrean_world::world_objects::player_crafting::MATERIAL_SALVAGE;
use empyrean_world::world_objects::player_migrations::{consolidation_retires, replacement};
use empyrean_world::world_objects::world_object::WorldObject;
use serde_json::{json, Map, Value};

use crate::emote_words;
use crate::loot_words;
use crate::names::{self, Kind};
use crate::refs::ROLL_THEIR_OWN;

/// The names a world is refused for when it has no such item, by the kind of row and the path: each
/// that `refs::dangling` asks after.
const REFUSED: [(&str, &[&str]); 12] = [
    ("cook_book", &["recipe", "source", "target"]),
    ("encounter", &["class"]),
    ("loot_cantrips", &["entry[].levels[]"]),
    ("loot_pool", &["entry[].class"]),
    ("loot_spells", &["entry[].levels[]"]),
    ("placement", &["class", "links[]", "links[].child"]),
    ("poi", &["weenie_class_id"]),
    ("recipe", &["fail_wcid", "success_wcid"]),
    ("recipe_vital", &["recipe"]),
    (
        "rules",
        &["one_time_drops[]", "rares.*[]", "starter_items[].class"],
    ),
    ("treasure_wielded", &["entry[].weenie_class_id"]),
    (
        "weenie",
        &[
            "create_list[].weenie_class_id",
            "did.DeathTreasureType",
            "did.WieldedTreasureType",
            "emote[].action[].spell_id",
            "emote[].action[].weenie_class_id",
            "emote[].weenie_class_id",
            "generator[].weenie_class_id",
            "spell_book.*",
        ],
    ),
];

/// What the values at one path say.
#[derive(Clone, Debug)]
struct Meaning {
    says: Map<String, Value>,
    /// The enum they are of, when it is one the server's own types gave.
    of: Option<EnumNames>,
}

impl Meaning {
    fn new(path: impl Into<String>, key: &str, v: impl Into<Value>) -> Self {
        let mut says = Map::new();
        says.insert("path".into(), Value::String(path.into()));
        says.insert(key.into(), v.into());
        Self { says, of: None }
    }

    fn and(mut self, key: &str, v: impl Into<Value>) -> Self {
        self.says.insert(key.into(), v.into());
        self
    }

    fn gives(self) -> Self {
        self.and("gives", true)
    }

    fn loose(self) -> Self {
        self.and("loose", true)
    }

    /// Only where `test` holds, and what was asked before it.
    fn when(mut self, test: Value) -> Self {
        let tests = self.says.entry("when").or_insert_with(|| json!([]));
        if let Value::Array(a) = tests {
            a.push(test);
        }
        self
    }
}

/// The value is one of the enum `of`.
fn is(path: impl Into<String>, of: EnumNames) -> Meaning {
    Meaning {
        of: Some(of),
        ..Meaning::new(path, "enum", key(&of))
    }
}

/// The value is a property's number, of the properties of type `kind`.
fn property(path: impl Into<String>, kind: &str) -> Meaning {
    Meaning::new(path, "property", kind)
}

/// The value is one of the property of type `kind` whose number the field `stat` holds.
fn value_of(path: impl Into<String>, kind: &str, stat: &str) -> Meaning {
    Meaning::new(path, "value_of", kind).and("in", stat)
}

/// The value names an item of one of `kinds`.
fn names_a(path: impl Into<String>, kinds: &[&str]) -> Meaning {
    let forms: Vec<String> = kinds.iter().map(|k| form(k)).collect();
    Meaning::new(path, "names", forms)
}

/// The value says a name rows share, written as `form` says.
fn shares(path: impl Into<String>, form: &str) -> Meaning {
    Meaning::new(path, "names", vec![form])
}

/// The value is a cell, and the point in it is said by `point` beside it: a list of three numbers,
/// or a field for each of them.
fn cell(path: impl Into<String>, point: Value) -> Meaning {
    shares(path, "landblock {value >> 16:04X}").and("point", point)
}

/// The fields a point is said by that has one for each of its numbers.
fn origin(of: &str) -> Value {
    json!(["x", "y", "z"].map(|n| format!("{of}origin_{n}")))
}

fn one_of<T: Into<Value>>(field: &str, these: impl IntoIterator<Item = T>) -> Value {
    json!({ "field": field, "is": these.into_iter().map(Into::into).collect::<Vec<Value>>() })
}

/// The names of `these`, as a row writes them.
fn named<E: AceEnum>(these: &[E]) -> Vec<&'static str> {
    these.iter().filter_map(|e| e.name()).collect()
}

/// The enum a function of the server's reads a value as.
fn read<S, E: AceEnum>(_: fn(&S) -> E) -> EnumNames {
    EnumNames::of::<E>()
}

/// The enum a function of the server's reads a value as, when it is set.
fn maybe<S, E: AceEnum>(_: fn(&S) -> Option<E>) -> EnumNames {
    EnumNames::of::<E>()
}

/// What the schema calls an enum: three have the shorter name a row's tables use.
#[must_use]
pub fn key(of: &EnumNames) -> &'static str {
    match of.type_name() {
        "PropertyAttribute" => "Attribute",
        "PropertyAttribute2nd" => "Vital",
        "CombatBodyPart" => "BodyPart",
        other => other,
    }
}

/// The rows' own description ([`crate::schema::rows`]).
fn rows() -> &'static Value {
    static ROWS: OnceLock<Value> = OnceLock::new();
    ROWS.get_or_init(crate::schema::rows)
}

/// The name of an item of `kind`, whose one key is the value: `weenie {value}`.
///
/// # Panics
/// A kind there isn't.
fn form(kind: &str) -> String {
    let k = &rows()[kind];
    let (item, key) = (k["item"].as_str(), k["key"][0].as_str());
    item.zip(key)
        .map(|(item, key)| item.replacen(&format!("{{{key}"), "{value", 1))
        .unwrap_or_else(|| panic!("no kind of row is called {kind}"))
}

/// Every meaning, by kind of row: those the rows' description gives with its types, then those the
/// server's code knows.
fn all() -> Vec<(String, Vec<Meaning>)> {
    let kinds = rows().as_object().into_iter().flatten();
    kinds
        .map(|(kind, k)| {
            let mut out = Vec::new();
            typed(k, "", &mut out);
            out.extend(match kind.as_str() {
                "weenie" => weenie(),
                "spell" => spell(),
                "recipe" => recipe(),
                _ => plain(kind),
            });
            (kind.clone(), out)
        })
        .collect()
}

/// What `t`'s own types say of the values under `at`: a value written by its name, and a map's
/// keys.
fn typed(t: &Value, at: &str, out: &mut Vec<Meaning>) {
    let each = |part: &str| t[part].as_object().into_iter().flatten();
    for (name, f) in each("fields").chain(each("tables")) {
        let path = format!("{at}{name}");
        match f.as_object() {
            Some(table) if t["tables"].get(name).is_some() => {
                typed(&json!({ "fields": table }), &format!("{path}."), out);
            }
            _ => typed_value(f, path, out),
        }
    }
    for (name, m) in each("maps") {
        let path = format!("{at}{name}.*");
        if let Some(e) = m["key"]["name"].as_str() {
            out.push(Meaning::new(path.as_str(), "enum", e).and("key", true));
        } else if let Some(p) = m["key"]["property"].as_str() {
            out.push(property(path.as_str(), p).and("key", true));
        }
        typed_value(&m["value"], path, out);
    }
    for (name, l) in each("lists") {
        typed(l, &format!("{at}{name}[]."), out);
    }
}

/// What the type `t` says of the value at `path`.
fn typed_value(t: &Value, path: String, out: &mut Vec<Meaning>) {
    if let Some(e) = t["name"].as_str() {
        out.push(Meaning::new(path, "enum", e));
    } else if t.get("list").is_some() {
        typed_value(&t["list"], format!("{path}[]"), out);
    } else if t.get("fields").is_some() {
        typed(t, &format!("{path}."), out);
    } else if let Some(any) = t["either"].as_array() {
        for t in any {
            typed_value(t, path.clone(), out);
        }
    }
}

/// The enum the server reads an int property as where ACE shows its number alone
/// ([`PropertyInt::value_enum`]).
fn read_as(p: PropertyInt) -> Option<EnumNames> {
    use WorldObject as O;
    Some(match p {
        PropertyInt::AiOptions => EnumNames::of::<AiOption>(),
        PropertyInt::AppraisalLongDescDecoration => maybe(O::appraisal_long_desc_decoration),
        PropertyInt::CharacterTitleId => EnumNames::of::<CharacterTitle>(),
        PropertyInt::CloakStatus => read(O::cloak_status),
        PropertyInt::CombatTactic
        | PropertyInt::HomesickTargetingTactic
        | PropertyInt::TargetingTactic => read(O::targeting_tactic),
        PropertyInt::GemType => maybe(O::gem_type),
        PropertyInt::ItemAttributeLimit => maybe(O::item_attribute_limit),
        PropertyInt::ItemAttribute2ndLimit => maybe(O::item_attribute2nd_limit),
        PropertyInt::SquelchGlobal => read(O::squelch_global),
        PropertyInt::Tolerance => read(O::tolerance),
        PropertyInt::TransferFromAttribute => read(O::transfer_from_attribute),
        PropertyInt::TransferToAttribute => read(O::transfer_to_attribute),
        PropertyInt::VisualClothingPriority => EnumNames::of::<CoverageMask>(),
        _ => return None,
    })
}

/// The path of a weenie's property.
fn int(p: PropertyInt) -> String {
    format!("int.{}", names::of(Kind::Int).name(p.0.into()))
}

fn did(p: PropertyDataId) -> String {
    format!("did.{}", names::of(Kind::Did).name(p.0.into()))
}

fn boolean(p: PropertyBool) -> String {
    format!("bool.{}", names::of(Kind::Bool).name(p.0.into()))
}

fn string(p: PropertyString) -> String {
    format!("string.{}", names::of(Kind::Str).name(p.0.into()))
}

/// What a wield requirement's two numbers say, by the kind of requirement it is.
fn wielding(kind: PropertyInt, stat: PropertyInt, least: PropertyInt) -> Vec<Meaning> {
    use WieldRequirement as W;
    let when = |these: &[W]| one_of(&int(kind), these.iter().map(|w| w.0));
    vec![
        is(int(stat), EnumNames::of::<Skill>()).when(when(&[W::Skill, W::RawSkill, W::Training])),
        is(int(stat), EnumNames::of::<PropertyAttribute>()).when(when(&[W::Attrib, W::RawAttrib])),
        is(int(stat), EnumNames::of::<PropertyAttribute2nd>())
            .when(when(&[W::SecondaryAttrib, W::RawSecondaryAttrib])),
        property(int(stat), "int").when(when(&[W::IntStat])),
        property(int(stat), "bool").when(when(&[W::BoolStat])),
        is(int(least), EnumNames::of::<SkillAdvancementClass>()).when(when(&[W::Training])),
        is(int(least), EnumNames::of::<CreatureType>()).when(when(&[W::CreatureType])),
        is(int(least), EnumNames::of::<HeritageGroup>()).when(when(&[W::HeritageType])),
        value_of(int(least), "int", &int(stat)).when(when(&[W::IntStat])),
    ]
}

/// The death treasure `path` names: another's than it says for what the loot rules move
/// ([`LootRules::moved_profile`]), `then` the rest of what it may name.
fn rolls(path: &str, then: &[&str]) -> Vec<Meaning> {
    let death = ["treasure_death", "grouped_treasure"];
    let moved: Map<String, Value> = (1..=u32::from(u16::MAX))
        .map(|id| (id, LootRules::Infiltration.moved_profile(id)))
        .filter(|(id, to)| id != to)
        .map(|(id, to)| (id.to_string(), to.into()))
        .collect();
    let another = || {
        names_a(path, &death)
            .gives()
            .and("as", moved.clone())
            .when(json!({ "row": "type", "not": named(&ROLL_THEIR_OWN) }))
    };
    vec![
        another()
            .when(json!({ "rule": "loot_amounts", "is": ["infiltration"] }))
            .when(json!({ "rule": "loot_rules", "not": ["ac1999"] })),
        // A world that says nothing of the amounts has those of its loot rules.
        another()
            .when(json!({ "rule": "loot_amounts", "not": ["eor", "infiltration"] }))
            .when(json!({ "rule": "loot_rules", "is": ["infiltration"] })),
        names_a(path, &[&death[..], then].concat()).gives(),
    ]
}

fn weenie() -> Vec<Meaning> {
    use EmoteCategory as C;
    use EmoteType as E;
    use PropertyDataId as D;
    use PropertyInt as I;
    let mut out = Vec::new();

    // The properties, each once whatever other names it has.
    let wields = [
        (I::WieldRequirements, I::WieldSkillType, I::WieldDifficulty),
        (
            I::WieldRequirements2,
            I::WieldSkillType2,
            I::WieldDifficulty2,
        ),
        (
            I::WieldRequirements3,
            I::WieldSkillType3,
            I::WieldDifficulty3,
        ),
        (
            I::WieldRequirements4,
            I::WieldSkillType4,
            I::WieldDifficulty4,
        ),
    ];
    let ints: BTreeSet<u16> = I::ALL.iter().map(|p| p.0).collect();
    for p in ints.into_iter().map(I) {
        if wields.iter().any(|(_, stat, _)| *stat == p) {
            continue;
        }
        out.extend(p.value_enum().or_else(|| read_as(p)).map(|e| is(int(p), e)));
    }
    for (kind, stat, least) in wields {
        out.extend(wielding(kind, stat, least));
    }
    out.push(names_a(int(I::PetClass), &["weenie"]).gives());
    for p in [I::ActivationCreateClass, I::AttackersClass] {
        out.push(names_a(int(p), &["weenie"]));
    }

    for p in [
        D::Spell,
        D::DeathSpell,
        D::ProcSpell,
        D::RedSurgeSpell,
        D::BlueSurgeSpell,
        D::YellowSurgeSpell,
    ] {
        out.push(names_a(did(p), &["spell"]).gives());
    }
    let dids: BTreeSet<u16> = D::ALL.iter().map(|p| p.0).collect();
    for p in dids.into_iter().map(D) {
        // A spell's number names an item of the world, not one of an enum's values.
        let e = p.value_enum().filter(|e| e.type_name() != "SpellId");
        out.extend(e.map(|e| is(did(p), e)));
    }
    for p in [D::UseCreateItem, D::LinkedPortalOne, D::LinkedPortalTwo] {
        out.push(names_a(did(p), &["weenie"]).gives());
    }
    for p in [
        D::AlternateCurrency,
        D::AugmentationCreateItem,
        D::LastPortal,
        D::OriginalPortal,
        D::VendorsClassId,
    ] {
        out.push(names_a(did(p), &["weenie"]));
    }
    out.extend(rolls(&did(D::DeathTreasureType), &[]));
    out.extend(rolls(&did(D::InventoryTreasureType), &["treasure_wielded"]));
    out.push(names_a(did(D::WieldedTreasureType), &["treasure_wielded"]).gives());
    // What these two name is worn or dropped nowhere: the server has a stand-in, or reads neither.
    out.push(
        names_a(
            did(D::OlthoiDeathTreasureType),
            &["treasure_death", "grouped_treasure"],
        )
        .loose(),
    );
    out.push(
        names_a(
            did(D::ShopTreasureType),
            &["treasure_wielded", "treasure_death", "grouped_treasure"],
        )
        .loose(),
    );
    out.push(shares(did(D::HouseId), "house {value}"));

    for p in [
        PropertyString::Quest,
        PropertyString::QuestRestriction,
        PropertyString::KillQuest,
        PropertyString::KillQuest2,
        PropertyString::KillQuest3,
    ] {
        out.push(quest(string(p)));
    }
    out.push(event(string(PropertyString::GeneratorEvent)));
    for p in [PropertyString::KeyCode, PropertyString::LockCode] {
        out.push(shares(string(p), "lock {value:lower}"));
    }
    out.push(shares(
        string(PropertyString::UseSendsSignal),
        "signal {value:lower}",
    ));

    out.push(is("skill.*.sac", read(|s: &PropertiesSkill| s.sac)));
    out.push(is(
        "body_part.*.d_type",
        read(|p: &PropertiesBodyPart| p.d_type),
    ));
    out.push(names_a("spell_book.*", &["spell"]).gives().and("key", true));
    out.push(cell("position.*.cell", json!("at")));

    out.push(names_a("create_list[].weenie_class_id", &["weenie"]).gives());
    out.push(is(
        "create_list[].destination_type",
        read(|c: &PropertiesCreateList| c.destination_type),
    ));
    out.push(is(
        "create_list[].palette",
        EnumNames::of::<PaletteTemplate>(),
    ));

    let made = "generator[].weenie_class_id";
    let treasure = RegenLocationType::Treasure.0;
    out.push(
        names_a(made, &["weenie"])
            .gives()
            .when(json!({ "field": "where_create", "lacks": treasure })),
    );
    out.extend(rolls(made, &["treasure_wielded"]));
    out.push(is(
        "generator[].when_create",
        read(|g: &PropertiesGenerator| g.when_create),
    ));
    out.push(is(
        "generator[].where_create",
        read(|g: &PropertiesGenerator| g.where_create),
    ));
    out.push(is(
        "generator[].palette_id",
        EnumNames::of::<PaletteTemplate>(),
    ));
    out.push(cell("generator[].obj_cell_id", origin("")));

    out.push(is("emote[].style", maybe(|e: &PropertiesEmote| e.style)));
    out.push(is(
        "emote[].substyle",
        maybe(|e: &PropertiesEmote| e.substyle),
    ));
    out.push(is(
        "emote[].vendor_type",
        maybe(|e: &PropertiesEmote| e.vendor_type),
    ));
    out.push(names_a("emote[].weenie_class_id", &["weenie"]));
    let set = |these: &[C]| one_of("category", named(these));
    let answers = "emote[].quest";
    out.push(quest(answers).loose().when(set(&[
        C::QuestSuccess,
        C::QuestFailure,
        C::QuestNoFellow,
    ])));
    out.push(event(answers).when(set(&[C::EventSuccess, C::EventFailure])));
    out.push(shares(answers, "signal {value:lower}").when(set(&[C::ReceiveLocalSignal])));

    let action = |f: &str| format!("emote[].action[].{f}");
    let does = |these: &[E]| one_of("type", named(these));
    out.push(is(
        action("motion"),
        maybe(|a: &PropertiesEmoteAction| a.motion),
    ));
    out.push(is(
        action("p_script"),
        maybe(|a: &PropertiesEmoteAction| a.p_script),
    ));
    out.push(is(
        action("sound"),
        maybe(|a: &PropertiesEmoteAction| a.sound),
    ));
    out.push(is(
        action("destination_type"),
        read(|c: &PropertiesCreateList| c.destination_type),
    ));
    out.push(is(action("palette"), EnumNames::of::<PaletteTemplate>()));
    out.push(cell(action("obj_cell_id"), origin("")));
    out.push(
        names_a(action("weenie_class_id"), &["weenie"])
            .when(does(&[E::TakeItems, E::InqOwnsItems])),
    );
    out.push(names_a(action("weenie_class_id"), &["weenie"]).gives());
    out.push(names_a(action("spell_id"), &["spell"]).gives());
    // What `stat` is a number of, by each type of action that reads one.
    let mut stats: BTreeMap<&str, (EnumNames, Vec<E>)> = BTreeMap::new();
    for (t, e) in E::ALL.iter().filter_map(|t| t.stat_enum().map(|e| (*t, e))) {
        stats
            .entry(e.type_name())
            .or_insert((e, Vec::new()))
            .1
            .push(t);
    }
    for (e, types) in stats.into_values() {
        out.push(stat(action("stat"), &e).when(does(&types)));
    }
    for f in ["min", "max"] {
        out.push(value_of(action(f), "int", "stat").when(does(&[E::InqIntStat])));
    }
    out.push(value_of(action("amount"), "int", "stat").when(does(&[
        E::SetIntStat,
        E::IncrementIntStat,
        E::DecrementIntStat,
    ])));
    out.push(value_of(action("test_string"), "string", "stat").when(does(&[E::InqStringStat])));
    out.push(
        is(action("amount"), EnumNames::of::<CharacterTitle>()).when(does(&[E::AddCharacterTitle])),
    );
    out.push(
        is(action("stat"), EnumNames::of::<ContractId>())
            .when(does(&[E::AddContract, E::RemoveContract])),
    );
    for (f, e) in [
        ("treasure_type", "TreasureItemCategory"),
        ("treasure_class", "TreasureItemType"),
    ] {
        out.push(Meaning::new(action(f), "enum", e).when(does(&[E::CreateTreasure])));
    }
    out.push(quest(action("message")).loose().when(does(&[
        E::UpdateQuest,
        E::InqQuest,
        E::StampQuest,
        E::InqQuestSolves,
        E::EraseQuest,
        E::DecrementQuest,
        E::IncrementQuest,
        E::InqFellowQuest,
        E::UpdateFellowQuest,
        E::StampFellowQuest,
        E::SetQuestCompletions,
        E::UpdateMyQuest,
        E::InqMyQuest,
        E::StampMyQuest,
        E::InqMyQuestSolves,
        E::EraseMyQuest,
        E::DecrementMyQuest,
        E::IncrementMyQuest,
        E::SetMyQuestCompletions,
        E::InqQuestBitsOn,
        E::InqQuestBitsOff,
        E::InqMyQuestBitsOn,
        E::InqMyQuestBitsOff,
        E::SetQuestBitsOn,
        E::SetQuestBitsOff,
        E::SetMyQuestBitsOn,
        E::SetMyQuestBitsOff,
    ])));
    out.push(event(action("message")).when(does(&[E::InqEvent, E::StartEvent, E::StopEvent])));
    out.push(shares(action("message"), "signal {value:lower}").when(does(&[E::LocalSignal])));
    out
}

/// A quest's name. What follows an `@` says which of a quest's answers is meant.
fn quest(path: impl Into<String>) -> Meaning {
    names_a(path, &["quest"]).and("until", "@")
}

/// An event's name. One event is the server's own.
fn event(path: impl Into<String>) -> Meaning {
    names_a(path, &["event"])
        .and("until", "@")
        .and("known", vec!["event eventispkworld"])
}

/// A stat's number, of the enum `e`: a property's of its type, or a value of the enum itself.
fn stat(path: impl Into<String>, e: &EnumNames) -> Meaning {
    let kind = [
        (EnumNames::of::<PropertyInt>(), "int"),
        (EnumNames::of::<PropertyInt64>(), "int64"),
        (EnumNames::of::<PropertyBool>(), "bool"),
        (EnumNames::of::<PropertyFloat>(), "float"),
        (EnumNames::of::<PropertyString>(), "string"),
    ]
    .into_iter()
    .find(|(p, _)| p.type_name() == e.type_name());
    match kind {
        Some((_, kind)) => property(path, kind),
        None => is(path, *e),
    }
}

fn spell() -> Vec<Meaning> {
    let mut out: Vec<Meaning> = [
        ("stat_mod_type", read(Spell::stat_mod_type)),
        ("e_type", read(Spell::damage_type)),
        ("damage_type", read(Spell::vital_damage_type)),
        ("imbued_effect", EnumNames::of::<ImbuedEffectType>()),
        ("slayer_creature_type", read(Spell::slayer_creature_type)),
        ("source", read(Spell::source)),
        ("destination", read(Spell::destination)),
        ("transfer_bitfield", read(Spell::transfer_flags)),
        ("dispel_school", read(Spell::dispel_school)),
        ("align", read(Spell::align)),
        ("link", EnumNames::of::<PortalSummonType>()),
    ]
    .into_iter()
    .map(|(f, e)| is(f, e))
    .collect();
    for (bit, e) in &EnchantmentTypeFlags::STAT_KEYS {
        let test = json!({ "field": "stat_mod_type", "has": bit.0 });
        out.push(stat("stat_mod_key", e).when(test));
    }
    out.push(names_a("wcid", &["weenie"]).gives());
    out.push(cell("position_obj_cell_id", origin("position_")));
    out
}

fn recipe() -> Vec<Meaning> {
    let mut out = vec![
        is("skill", EnumNames::of::<Skill>()),
        names_a("success_wcid", &["weenie"]).gives(),
        names_a("fail_wcid", &["weenie"]).gives(),
    ];
    for kind in ["bool", "did", "float", "iid", "int", "string"] {
        let at = |f: &str| format!("require_{kind}[].{f}");
        out.push(is(at("index"), EnumNames::of::<RequirementType>()));
        out.push(is(at("enum"), EnumNames::of::<CompareType>()));
        out.push(property(at("stat"), kind));
        out.push(value_of(at("value"), kind, "stat"));
        let at = |f: &str| format!("mod[].{kind}[].{f}");
        out.push(is(at("index"), EnumNames::of::<ModificationType>()));
        out.push(is(at("enum"), EnumNames::of::<ModificationOperation>()));
        out.push(is(at("source"), EnumNames::of::<RecipeSourceType>()));
        if kind == "int" {
            let adds = one_of("enum", [ModificationOperation::AddSpell.0]);
            out.push(names_a(at("stat"), &["spell"]).gives().when(adds));
        }
        out.push(property(at("stat"), kind));
        out.push(value_of(at("value"), kind, "stat"));
    }
    out
}

/// What the smaller kinds' values say.
fn plain(kind: &str) -> Vec<Meaning> {
    let material = || EnumNames::of::<MaterialType>();
    match kind {
        "placement" => {
            // A link brings only what stands in its own landblock.
            let link = |path| {
                names_a(path, &["placement"])
                    .gives()
                    .and("alike", "{cell >> 16:04X}")
            };
            vec![
                names_a("class", &["weenie"]).gives(),
                cell("cell", json!("at")),
                link("links[]"),
                link("links[].child"),
            ]
        }
        "encounter" => vec![
            names_a("class", &["weenie"]).gives(),
            shares("landblock", "landblock {value:04X}"),
        ],
        "cook_book" => vec![
            names_a("source", &["weenie"]),
            names_a("target", &["weenie"]),
            names_a("recipe", &["recipe"]).gives(),
        ],
        "recipe_vital" => vec![names_a("recipe", &["recipe"])],
        "event" => vec![is("state", EnumNames::of::<GameEventState>())],
        "poi" => vec![names_a("weenie_class_id", &["weenie"])],
        "house_portal" => vec![
            shares("house_id", "house {value}"),
            cell("obj_cell_id", origin("")),
        ],
        // The server's own mix stands where the world has none.
        "treasure_death" => [
            ("item_treasure_type_selection_chances", "item", "LootItems"),
            (
                "magic_item_treasure_type_selection_chances",
                "magicitem",
                "LootMagicItems",
            ),
            (
                "mundane_item_type_selection_chances",
                "mundaneitem",
                "LootMundaneItems",
            ),
        ]
        .into_iter()
        .map(|(f, group, own)| {
            let mix = rows()["loot_mix"]["item"].as_str().unwrap_or_default();
            let mix = mix
                .replace("{selection}", "{value}")
                .replace("{group:lower}", group);
            shares(f, &mix).gives().loose().and("own", own)
        })
        .chain([Meaning::new(
            "unknown_chances",
            "enum",
            loot_words::HERITAGES,
        )])
        .collect(),
        "treasure_wielded" => vec![
            names_a("entry[].weenie_class_id", &["weenie"]).gives(),
            is("entry[].palette_id", EnumNames::of::<PaletteTemplate>()),
        ],
        "treasure_material_base" => vec![is("material_id", material())],
        "treasure_material_color" => vec![
            is("material_id", material()),
            is("palette_template", EnumNames::of::<PaletteTemplate>()),
        ],
        "treasure_material_groups" => vec![is("entry[].material_id", material())],
        "loot_pool" => vec![
            names_a("entry[].class", &["weenie"]).gives(),
            // The server's own spells stand where the world has none of the code.
            names_a("entry[].spell_code", &["loot_spells"])
                .gives()
                .loose(),
        ],
        "loot_spells" | "loot_cantrips" => {
            vec![names_a("entry[].levels[]", &["spell"]).gives()]
        }
        "loot_policy" => vec![
            names_a("pools.*[].entries[].wcid", &["weenie"]).gives(),
            is("pools.*[].entries[].material", material()),
            names_a("spells.*[].spells[]", &["spell"]).gives(),
        ],
        "rules" => vec![
            names_a("one_time_drops[]", &["weenie"]),
            names_a("rares.*[]", &["weenie"]).gives(),
            names_a("starter_items[].class", &["weenie"]).gives(),
            names_a("welcome_letter", &["weenie"]),
        ],
        _ => Vec::new(),
    }
}

/// What each kind of row's values say.
#[must_use]
pub fn meanings() -> Value {
    let all = all().into_iter().filter(|(_, m)| !m.is_empty());
    all.map(|(kind, m)| {
        let refused = REFUSED.iter().find(|(k, _)| *k == kind);
        let refused = refused.map_or(&[][..], |(_, paths)| paths);
        let says = m.into_iter().map(|m| {
            let names = m.says.contains_key("names");
            let path = m.says["path"].as_str().unwrap_or_default();
            let refused = names && refused.contains(&path);
            Value::Object(if refused { m.and("refused", true) } else { m }.says)
        });
        (kind, Value::Array(says.collect()))
    })
    .collect::<Map<_, _>>()
    .into()
}

/// The enums the meanings name that the server's own types gave, by what the schema calls them.
#[must_use]
pub fn enums() -> BTreeMap<&'static str, EnumNames> {
    all()
        .iter()
        .flat_map(|(_, m)| m)
        .filter_map(|m| m.of)
        .map(|e| (key(&e), e))
        .collect()
}

/// What a person calls an item of each kind.
#[must_use]
pub fn titles() -> Value {
    json!({
        "weenie": ["{string.Name}", "{class_name}"],
        "placement": ["{class:title} in {cell >> 16:04X}"],
        "encounter": ["{class:title} in {landblock:04X}"],
        "cook_book": ["{source:title} on {target:title}"],
        "recipe": ["{success_wcid:title}", "{success_message}", "{fail_wcid:title}"],
        "recipe_vital": ["{recipe:title}"],
        "spell": ["{name}"],
        "quest": ["{name}"],
        "event": ["{name}"],
        "poi": ["{name}"],
        "house_portal": ["House {house_id}"],
        "treasure_death": ["Death treasure {type}, tier {tier}"],
        "grouped_treasure": ["Death treasure {treasure_type}, tier {tier}"],
        "treasure_wielded": ["Wielded treasure {type}"],
        "treasure_gem_count": ["Gems {gem_code}, tier {tier}: {count}"],
        "treasure_material_base": ["{material_id:word}, tier {tier}"],
        "treasure_material_color": ["{material_id:word}: {palette_template:word}"],
        "treasure_material_groups": ["Materials {material_group}, tier {tier}"],
        "loot_pool": ["{kind:word}, tier {tier}"],
        "loot_mix": ["{group:word} mix {selection}"],
        "loot_spells": ["Loot spells {code}"],
        "loot_cantrips": ["{kind} cantrips"],
        "loot_mutation": ["{script}"],
        "loot_heritage": ["Heritage requirements of {kind:word}"],
        "loot_policy": ["Random loot"],
        "name_table": ["{heritage} names"],
        "rules": ["The world's rules"],
        "version": ["The world's version"],
    })
}

/// How the server spells an enum's values to a player, by its own function for each enum it has one
/// for.
#[must_use]
pub fn words() -> Value {
    /// Every value of `E` the server spells, by its number.
    fn spelt<E: AceEnum>(spell: fn(E) -> Option<String>) -> (String, Value) {
        let all: Map<String, Value> = E::MEMBERS
            .iter()
            .filter(|e| u32::try_from(e.key()).is_ok())
            .filter_map(|e| Some((e.key().to_string(), spell(*e)?.into())))
            .collect();
        (key(&EnumNames::of::<E>()).to_owned(), all.into())
    }
    let all: Map<String, Value> = [
        spelt(|s: Skill| Some(s.to_sentence())),
        spelt(|h: HeritageGroup| Some(h.to_sentence())),
        spelt(|f: FactionBits| Some(f.to_sentence())),
        spelt(|g: HookGroupType| Some(g.to_sentence())),
        spelt(|v: PropertyAttribute2nd| Some(v.to_sentence())),
        spelt(|d: DamageType| d.get_name().map(str::to_owned)),
        spelt(emote_words::when),
        spelt(emote_words::does),
    ]
    .into_iter()
    .chain(crate::schema::CHOICES.iter().map(|c| {
        let all = c.names.iter().zip(0_u32..);
        let all = all.map(|((_, word), n)| (n.to_string(), json!(word)));
        (c.of.to_owned(), all.collect::<Map<_, _>>().into())
    }))
    .chain(loot_words::words().into_iter().map(|(of, all)| {
        let all = all.into_iter().map(|(n, w)| (n.to_string(), json!(w)));
        (of.to_owned(), all.collect::<Map<_, _>>().into())
    }))
    .collect();
    all.into()
}

/// The enums whose values are only numbers to the rows, each value's the number itself.
#[must_use]
pub fn numbers() -> BTreeMap<&'static str, BTreeMap<String, String>> {
    let all = loot_words::words().into_iter().map(|(of, all)| {
        let all = all.keys().map(|n| (n.to_string(), n.to_string()));
        (of, all.collect())
    });
    all.collect()
}

/// The enums whose values the rows write by names of their own, each value's by its place.
#[must_use]
pub fn choices() -> BTreeMap<&'static str, BTreeMap<String, &'static str>> {
    let all = crate::schema::CHOICES.iter().map(|c| {
        let names = c.names.iter().zip(0_u32..);
        (
            c.of,
            names.map(|((n, _), at)| (at.to_string(), *n)).collect(),
        )
    });
    all.collect()
}

/// What a person calls the fields whose own names are short.
const CALLED: &[(&str, &str)] = &[
    // A skill, an attribute, a vital.
    ("init_level", "level"),
    ("sac", "training"),
    ("pp", "experience spent"),
    ("class", "weenie"),
    ("cp_spent", "experience spent"),
    ("level_from_pp", "ranks raised"),
    ("level_from_cp", "ranks raised"),
    ("last_used_time", "last used"),
    ("resistance_at_last_check", "last difficulty"),
    ("vital.MaxHealth", "health"),
    ("vital.MaxStamina", "stamina"),
    ("vital.MaxMana", "mana"),
    ("attribute.Strength", "strength"),
    ("attribute.Endurance", "endurance"),
    ("attribute.Quickness", "quickness"),
    ("attribute.Coordination", "coordination"),
    ("attribute.Focus", "focus"),
    ("attribute.Self", "self"),
    // A part of a body: what it deals, and how often a blow of each height finds it from where.
    ("d_type", "damage type"),
    ("d_val", "damage"),
    ("d_var", "damage variance"),
    ("bh", "height"),
    ("hlf", "high left front"),
    ("mlf", "middle left front"),
    ("llf", "low left front"),
    ("hrf", "high right front"),
    ("mrf", "middle right front"),
    ("lrf", "low right front"),
    ("hlb", "high left back"),
    ("mlb", "middle left back"),
    ("llb", "low left back"),
    ("hrb", "high right back"),
    ("mrb", "middle right back"),
    ("lrb", "low right back"),
    // What a thing brings, carries and says.
    ("create_list", "inventory"),
    ("anim_part", "model part"),
    ("texture_map", "texture"),
    ("weenie_class_id", "weenie"),
    ("wcid", "weenie"),
    ("success_wcid", "success makes"),
    ("fail_wcid", "failure makes"),
    ("init_create", "at first"),
    ("max_create", "at most"),
    ("when_create", "when"),
    ("where_create", "where"),
    ("try_to_bond", "bonded"),
    ("p_script", "effect"),
    ("obj_cell_id", "cell"),
    ("origin_x", "x"),
    ("origin_y", "y"),
    ("origin_z", "z"),
    ("angles_w", "turn w"),
    ("angles_x", "turn x"),
    ("angles_y", "turn y"),
    ("angles_z", "turn z"),
    // A spell.
    ("e_type", "damage type"),
    ("damage_type", "vital"),
    ("stat_mod_type", "how it changes"),
    ("stat_mod_key", "what it changes"),
    ("stat_mod_val", "changed by"),
    ("crit_freq", "critical chance"),
    ("crit_multiplier", "critical multiplier"),
    ("num_projectiles", "projectiles"),
    ("num_projectiles_variance", "projectiles variance"),
    ("dot_duration", "damage over time lasts"),
    ("dims_origin_x", "size x"),
    ("dims_origin_y", "size y"),
    ("dims_origin_z", "size z"),
    ("create_offset_origin_x", "starts at x"),
    ("create_offset_origin_y", "starts at y"),
    ("create_offset_origin_z", "starts at z"),
    ("padding_origin_x", "padding x"),
    ("padding_origin_y", "padding y"),
    ("padding_origin_z", "padding z"),
    ("peturbation_origin_x", "scatter x"),
    ("peturbation_origin_y", "scatter y"),
    ("peturbation_origin_z", "scatter z"),
    ("position_obj_cell_id", "takes to cell"),
    ("position_origin_x", "takes to x"),
    ("position_origin_y", "takes to y"),
    ("position_origin_z", "takes to z"),
    ("position_angles_w", "takes to turn w"),
    ("position_angles_x", "takes to turn x"),
    ("position_angles_y", "takes to turn y"),
    ("position_angles_z", "takes to turn z"),
    // A death treasure.
    ("unknown_chances", "made for"),
    ("item_treasure_type_selection_chances", "items drawn from"),
    (
        "magic_item_treasure_type_selection_chances",
        "magic items drawn from",
    ),
    (
        "mundane_item_type_selection_chances",
        "mundane items drawn from",
    ),
    // A rule of the world.
    ("start", "where characters start"),
    ("loot", "random loot"),
    ("loot_rules", "loot tables"),
    ("loot_amounts", "amounts of loot"),
    ("loot_heritage", "loot for one heritage"),
    ("weapon_defense_bonuses", "defense bonuses on weapons"),
    ("starter_components", "starting spell components"),
    ("account_has_tod", "accounts have Throne of Destiny"),
    ("placements_on_own_land", "made for a land of its own"),
    ("creation_skills", "skills at creation"),
    ("training_skills", "skills to train"),
    ("vitae", "vitae recovery"),
    (
        "older_melee_damage",
        "melee damage by the old weapon skills",
    ),
    ("kill_xp_from_level", "kill experience by level"),
    ("death_items_level_divisor", "levels per item lost at death"),
    ("death_loss_exemptions", "lighter death loss at low levels"),
    (
        "slippery_items_count_toward_loss",
        "always dropped items count as losses",
    ),
    ("unassigned_xp_cap", "most unassigned experience"),
    ("total_xp_cap", "most total experience"),
    (
        "specialization_credit_limit",
        "most credits in specialized skills",
    ),
    (
        "drain_resistance_is_for_health",
        "drain resistance for health alone",
    ),
    ("moonstone_mana", "mana a bag of moonstone adds"),
    ("health_regeneration_percent", "health regeneration, %"),
    ("stamina_regeneration_percent", "stamina regeneration, %"),
    (
        "people_keep_unwanted_items",
        "people keep what they do not want",
    ),
    (
        "thrown_weapons_exclude_shields",
        "no shield with a thrown weapon",
    ),
    ("nine_fellows_share_thirty", "nine fellows get 30% each"),
    ("spells_miss_slayer_bonus", "no slayer bonus for spells"),
    ("fellowship_shares_far", "fellowship experience reaches far"),
    (
        "fellowship_rewards_by_distance",
        "rewards shared by distance",
    ),
    ("chain_passup", "experience passes up a chain"),
    ("mansion_owners_may_swear", "mansion owners can swear"),
    (
        "untrained_evades_save_stamina",
        "evades save stamina untrained",
    ),
    ("banes_without_ceiling", "no limit on banes"),
    ("resisted_spells_train", "resisted spells train the caster"),
    ("mansion_recall_skips_villas", "no recall to a villa"),
    (
        "missile_speed_penalty_percent",
        "missile penalty at full speed, %",
    ),
    ("pk_logoff", "player killers logging out"),
    ("pk_battle_recalls", "recalls in a player killer battle"),
    ("swear_xp_cost", "experience cost of swearing"),
    ("pk_lite", "player killer lite"),
    ("pk_arena_recalls", "player killer arena recalls"),
    ("heritage_viamontian", "Viamontian heritage"),
    ("heritage_umbraen", "Umbraen heritage"),
    ("heritage_penumbraen", "Penumbraen heritage"),
    ("heritage_gear_knight", "Gear Knight heritage"),
    ("heritage_tumerok", "Aun Tumerok heritage"),
    ("heritage_lugian", "Lugian heritage"),
    ("heritage_empyrean", "Empyrean heritage"),
    ("heritage_undead", "Undead heritage"),
    ("heritage_olthoi", "Olthoi Soldier heritage"),
    ("heritage_olthoi_spitter", "Olthoi Spitter heritage"),
];

/// What the fields of the rules row are for; the systems say so themselves
/// ([`about_system`]), and so do the server's properties.
pub(crate) const RULES: &[(&str, &str)] = &[
    ("max_level", "The highest level a character can reach. Left out, there is no limit but the experience table's."),
    ("start", "Where new characters enter the world."),
    ("account_has_tod", "Whether accounts own Throne of Destiny, as the character list tells the client."),
    ("loot", "What random loot does about an item its tables name and the world lacks."),
    ("loot_rules", "Which tables random loot is made with."),
    ("loot_amounts", "Whose amounts of random loot drop: items, pyreals and the value of armor. Those of the loot tables' era where it isn't said."),
    ("loot_heritage", "What becomes of the magic loot the world's rows say is for one heritage: only its heritage can use it, for less Arcane Lore, or anyone can. Nothing where it's none."),
    ("weapon_defense_bonuses", "Whether random weapons can have missile and magic defense bonuses, and casters melee defense."),
    ("starter_gear", "The items and spells new characters are given."),
    ("starter_components", "How many of each component its first spells need a new character is given, where the starter gear is Launch's."),
    ("placements_on_own_land", "The world is made for a land that places its own things."),
    ("welcome_letter", "The letter a character's first visit opens, in place of the welcome message."),
    ("one_time_drops", "Items that a creature drops once in the life of a server and never again."),
    ("rares", "The items a rare of each tier, 1 to 6, is picked from. A tier left out keeps the server's own list."),
    ("starter_items", "Items given to new characters for a skill they train, in place of the starter gear's own. Its spells stay."),
    ("creation_skills", "The skills a new character may train or specialize."),
    ("training_skills", "The skills a character may train after creation."),
    ("heritages", "The heritages a new character may be."),
    ("formulas.vitae", "The experience it takes to win back a point of vitae."),
    ("formulas.multiplicative_weapon_speed", "Enchantments that multiply a weapon's speed, such as Rockslide, count. Without it only those that add to it do."),
    ("formulas.older_melee_damage", "Melee damage as it was before the weapon skills were joined: the attribute follows the old weapon skill, and unarmed people hit by their Strength and Unarmed Combat."),
    ("formulas.daggers_use_coordination", "With melee damage by the old weapon skills, a dagger's damage takes Coordination (from March 2000). Without it, Strength, as other melee weapons do."),
    ("formulas.physical_hits_skip_innate_resistance", "A weapon's hit on a creature leaves its innate resistances out: they are for magic. Protections and vulnerabilities still count."),
    ("formulas.kill_xp_from_level", "A creature with a level and no experience of its own pays what its level is worth."),
    ("formulas.shields_without_skill", "Shields as before the Shield skill: the armor level counts in full whatever the skill, in any stance."),
    ("formulas.death_items_level_divisor", "A character drops one item at death for each this many levels, and up to two more."),
    ("formulas.death_loss_exemptions", "The lighter losses of May 2002: nothing to level 5, coins alone to level 10, one item at most to level 20, and nothing that is worn below level 35."),
    ("formulas.slippery_items_count_toward_loss", "An item that always drops takes the place of one of the ordinary losses, as before January 2000."),
    ("formulas.player_corpse_limit", "The most corpses a character can have in the world. One more, and the oldest decays at once and leaves its items on the ground."),
    ("formulas.monster_corpses", "How long a monster's corpse lies, and what becomes of the loot left on it."),
    ("formulas.empty_corpses_rot_early", "A corpse with nothing left in it is gone in seconds (December 1999). Without it, it lies its full time."),
    ("formulas.unassigned_xp_cap", "The most experience a character can hold unspent."),
    ("formulas.total_xp_cap", "The most experience a character can have in all. With a number, experience still arrives at the highest level; without one, none does."),
    ("formulas.specialization_credit_limit", "The most skill credits a character can have in specialized skills, with what it cost to train them."),
    ("formulas.long_range_missile_penalty", "What a missile loses of its attack skill to a target far away, measured as it leaves the weapon."),
    ("formulas.thrown_reach_by_strength", "How fast and how far a thrown weapon goes comes from the thrower's Strength and the weapon's weight."),
    ("formulas.missile_flight_by_distance", "A missile flies in the arc that its distance needs, so anything within reach can be hit."),
    ("formulas.missile_stamina_by_weapon", "A missile costs stamina by its weapon: a bow 2, a crossbow or atlatl 3, a throw the weight of what is thrown and of the shield held with it."),
    ("formulas.missile_scatter", "A missile with little skill behind it can go wild, and the shooter is told that it misfired."),
    ("formulas.early_2000_spell_fixes", "The spell changes that shipped by February 2000: longer enchantments, shorter drains and harms, costlier portal spells, and an Imperil that can be resisted."),
    ("formulas.magic_criticals", "How often a projectile spell strikes critically and what that adds, where war and life projectile criticals are on."),
    ("formulas.skill_bonus_of_damage_rolled", "The skill bonus of a projectile spell is a share of the damage rolled. Without it, of the spell's least damage."),
    ("formulas.streaks_skip_windup", "Streaks are cast with no wind-up whatever the spell table says, as from January 2003. The table of January 2004 says so itself."),
    ("formulas.natural_resistances_resist_hollow", "Natural resistances also lower the damage of Hollow weapons, as in April and May 2002."),
    ("formulas.drain_resistance_is_for_health", "Endurance's resistance to drains covers health alone, as before June 2003."),
    ("formulas.first_tinkering_effects", "Tinkering has the smaller effects it began with in July 2002; October 2002 raised them."),
    ("formulas.moonstone_mana", "What a bag of moonstone adds to an item's most mana: 100 at first, 250 from August 2003 and 500 from May 2011."),
    ("formulas.drain_resistance_after_cap", "A target's resistance to a drain counts after the spell's cap, on what is taken and on what is given back. Without it, it lowers the share first."),
    ("formulas.health_regeneration_percent", "How fast a player's health comes back, as a percentage of the usual rate. November 2001 roughly tripled it."),
    ("formulas.stamina_regeneration_percent", "How fast a player's stamina comes back, as a percentage of the usual rate. November 2001 raised it slightly."),
    ("formulas.people_keep_unwanted_items", "Someone given an item they have no use for keeps it, as before November 2001. Without it the player keeps it."),
    ("formulas.thrown_weapons_exclude_shields", "A thrown weapon and a shield can't be held together, as before December 2001."),
    ("formulas.nine_fellows_share_thirty", "Nine fellows who share evenly get 30% each, as before February 2002. Without it, 31%."),
    ("formulas.spells_miss_slayer_bonus", "A weapon made to slay a kind of creature adds nothing to a projectile spell, as before August 2002."),
    ("formulas.fellowship_shares_far", "Fellows share experience over a long way and from dungeon to dungeon, as before January 2004: all of it to 8 map units, and half at 48."),
    ("formulas.fellowship_rewards_by_distance", "Experience given for a trophy or a quest is shared among fellows by distance, as before February 2004."),
    ("formulas.chain_passup", "A vassal passes up 9% to 44% of what it earns, and its patron passes on 30% to 94% of that, as before February 2004."),
    ("formulas.mansion_owners_may_swear", "The owner of a mansion can swear allegiance to someone else and keep it, as before December 2002."),
    ("formulas.untrained_evades_save_stamina", "Endurance can save the stamina of an evade without Melee or Missile Defense trained, as before December 2003."),
    ("formulas.banes_without_ceiling", "Banes can raise a piece of armor's protection past 2.0, as before August 2002."),
    ("formulas.resisted_spells_train", "A spell that its target resists still trains the caster's skill, as before March 2000."),
    ("formulas.mansion_recall_skips_villas", "The mansion recall doesn't reach a monarch's villa, as before June 2003."),
    ("formulas.missile_speed_penalty_percent", "What a missile loses of its attack skill at the fast end of the bar, in percent: 40 since May 2004, 50 before."),
    ("formulas.pk_logoff", "How long a player killer takes to log out."),
    ("formulas.pk_battle_recalls", "Which portals and recalls a player killer can use for 20 seconds after a battle."),
];

/// What the system `name` is, its own words with the names of others in plain ones.
#[must_use]
pub(crate) fn about_system(name: &str) -> String {
    use empyrean_common::era::EraFeatures;
    let at = EraFeatures::NAMES.iter().position(|n| *n == name);
    let doc = at.map_or("", |at| EraFeatures::DOCS[at]);
    let mut out = doc.lines().map(str::trim).collect::<Vec<_>>().join(" ");
    // A link to what implies another tells a reader nothing.
    out = out.replace(" ([`EraFeatures::implied`])", "");
    while let Some((before, rest)) = out.split_once("[`EraFeatures::") {
        let Some((other, after)) = rest.split_once("`]") else {
            break;
        };
        let word = CALLED.iter().find(|(f, _)| *f == other).map(|c| c.1);
        let word = word.map_or_else(|| other.replace('_', " "), str::to_owned);
        out = format!("{before}{word}{after}");
    }
    out.replace('`', "").trim().to_owned()
}

/// What fields are for, by kind.
#[must_use]
pub fn about() -> Value {
    use empyrean_common::era::EraFeatures;
    let own = RULES.iter().map(|(f, w)| ((*f).to_owned(), json!(w)));
    let systems = EraFeatures::NAMES
        .iter()
        .map(|n| (format!("features.{n}"), about_system(n).into()));
    let properties = crate::schema::server_properties()
        .map(|p| (format!("properties.{}", p.name), p.about.into()));
    let rules: Map<String, Value> = own.chain(systems).chain(properties).collect();
    json!({ "rules": rules })
}

/// What a person calls the fields whose own names are short for it; and by kind, those of a kind
/// that are called otherwise than its others'.
#[must_use]
pub fn called() -> Value {
    let all = CALLED.iter().map(|(f, w)| ((*f).to_owned(), json!(w)));
    let mut all: Map<_, _> = all.collect();
    // A weenie's own number, and not one it names another by.
    all.insert("weenie".to_owned(), json!({ "class": "WCID" }));
    all.into()
}

/// What a person calls one of a kind of row, for the kinds whose own names don't read so.
const KINDS: &[(&str, &str)] = &[
    ("cook_book", "cook book entry"),
    ("grouped_treasure", "treasure group"),
    ("loot_cantrips", "cantrip table"),
    ("loot_policy", "loot rule"),
    ("loot_spells", "loot spell table"),
    ("name_table", "name list"),
    ("poi", "named place"),
    ("treasure_death", "death treasure"),
    ("treasure_gem_count", "gem count"),
    ("treasure_material_base", "material chance"),
    ("treasure_material_color", "material color"),
    ("treasure_material_groups", "material group"),
    ("treasure_wielded", "wielded treasure"),
];

/// What a person calls one of a kind of row. A kind that isn't here goes by its own name.
#[must_use]
pub fn kinds() -> Value {
    let all = KINDS.iter().map(|(k, w)| ((*k).to_owned(), json!(w)));
    all.collect::<Map<_, _>>().into()
}

/// What the game itself notes in a row's tables while it is played. A world has it as it was when
/// its rows were taken, and means nothing by it.
const NOTED: &[&str] = &["last_used_time", "resistance_at_last_check"];

/// The parts of a table that nobody who reads it looks for.
#[must_use]
pub fn noted() -> Value {
    NOTED.into()
}

/// The enums' values that aren't always in the game, each with the system it comes or goes with.
#[must_use]
pub fn exists() -> Value {
    fn number(s: Skill) -> String {
        s.0.to_string()
    }
    let with = |system: &str| json!({ "with": system });
    let mut skills: Map<String, Value> = SYSTEM_SKILLS
        .iter()
        .map(|(skill, system)| (skill.to_string(), with(system)))
        .collect();
    // Two more systems are what a skill of the same name is for.
    skills.insert(number(Skill::DualWield), with("dual_wield"));
    skills.insert(number(Skill::Salvaging), with("salvaging"));
    let consolidated = "consolidated_weapon_skills";
    for s in Skill::ALL.iter().filter(|s| consolidation_retires(**s)) {
        skills.insert(number(*s), json!({ "without": consolidated }));
        if *s != Skill::Gearcraft {
            skills.insert(number(replacement(*s)), with(consolidated));
        }
    }
    let heritages: Map<String, Value> = LATER_HERITAGES
        .iter()
        .map(|(heritage, system)| (heritage.to_string(), with(system)))
        .collect();
    json!({ "Skill": skills, "HeritageGroup": heritages })
}

/// The fields whose value stays in use when the system that takes it from the game is on. A creature
/// that holds no weapon fights with its own Unarmed Combat, also where the weapon skills are joined.
#[must_use]
pub fn kept() -> Value {
    json!({ "weenie": ["skill.UnarmedCombat"] })
}

/// The tables a person says as one number. A creature's vitals come to what they have of themselves
/// and what its attributes give, which the server works out whenever it makes one.
#[must_use]
pub fn scores() -> Value {
    let vital = |path: &str, from: &str, over: u32| {
        json!({
            "path": path,
            "in": "init_level",
            "also": "current_level",
            "from": { "field": from, "over": over },
        })
    };
    let learnt = SkillAdvancementClass::Specialized.0;
    json!({ "weenie": [
        { "path": "attribute.*", "in": "init_level" },
        { "path": "skill.*", "in": "init_level", "new": { "sac": learnt } },
        vital("vital.MaxHealth", "attribute.Endurance", 2),
        vital("vital.MaxStamina", "attribute.Endurance", 1),
        vital("vital.MaxMana", "attribute.Self", 1),
    ]})
}

/// The kinds of item that are there for nothing unless something gives one.
#[must_use]
pub fn given() -> Value {
    json!({
        "weenie": [],
        "spell": [],
        "recipe": [],
        "treasure_death": [],
        "grouped_treasure": [],
        "treasure_wielded": [],
        "loot_spells": [],
        // One that is linked to never stands but where a link brings it.
        "placement": [{ "field": "link_child", "is": [true] }],
    })
}

/// The field without which an item of a kind has no body, and so the server can't put one into the
/// world.
#[must_use]
pub fn bodies() -> Value {
    json!({ "weenie": did(PropertyDataId::Setup) })
}

/// What an item of a kind lacks when it is only half made: what the server fights a creature by.
/// Each says when it is needed, `unless` a field is written to be one of these; the field it is in,
/// or the table one entry of which will do; and what is wrong with an item, and with several,
/// without it.
#[must_use]
pub fn needs() -> Value {
    use WeenieType as T;
    let fought = [one_of(
        "type",
        named(&[T::Creature, T::Cow, T::Vendor, T::Pet, T::CombatPet]),
    )];
    // One that says nothing of it can be attacked.
    let spared = json!({ boolean(PropertyBool::Attackable): [false] });
    let health = PropertyAttribute2nd::MaxHealth.name().unwrap_or_default();
    json!({ "weenie": [
        {
            "field": int(PropertyInt::ItemType),
            "has": ItemType::Creature.0,
            "when": fought,
            "unless": spared,
            "says": ["can't be attacked until its {field} is set to Creature",
                     "can't be attacked until their {field} is set to Creature"],
        },
        {
            "table": "body_part",
            "when": fought,
            "unless": spared,
            "says": ["every attack misses it until it has body parts",
                     "every attack misses them until they have body parts"],
        },
        {
            "field": format!("vital.{health}"),
            "when": fought,
            "unless": spared,
            "says": ["dies at the first hit until its {field} is set",
                     "die at the first hit until their {field} is set"],
        },
    ] })
}

/// The field with the name the server finds an item of a kind by, which no two of them may share.
#[must_use]
pub fn own_names() -> Value {
    json!({ "weenie": "class_name" })
}

/// The items of a kind that the server makes characters from, by [`own_names`]: those of players, and
/// those of the accounts that run the server; and the fields that give a character powers over
/// others.
#[must_use]
pub fn characters() -> Value {
    use PropertyBool as P;
    let powers = [
        P::IsAdmin,
        P::IsArch,
        P::IsEnvoy,
        P::IsSentinel,
        P::IsPsr,
        P::IsAdvocate,
    ];
    json!({ "weenie": {
        "players": ["human", "olthoiplayer", "olthoiacidplayer"],
        "staff": ["admin", "sentinel", "olthoiadmin", "olthoiacidadmin"],
        "powers": powers.map(boolean),
    } })
}

/// The items the server's own tables make.
#[must_use]
pub fn made() -> Value {
    let (pools, _) = ace_rows();
    let mut classes: BTreeSet<u32> = pools
        .iter()
        .flat_map(|p| &p.entries)
        .map(|e| e.class)
        .collect();
    classes.extend(
        MATERIAL_SALVAGE
            .iter()
            .filter_map(|(_, class)| u32::try_from(*class).ok()),
    );
    for set in [StarterGearSet::EndOfRetail, StarterGearSet::Infiltration] {
        for s in get_starter_gear_configuration_for(set).skills {
            let gear = s.heritage.iter().flat_map(|h| h.gear).chain(s.gear);
            classes.extend(gear.map(|i| i.weenie_id));
        }
    }
    classes.remove(&0);
    let mut out = Map::new();
    out.insert(form("weenie"), classes.into_iter().collect());
    out.into()
}

/// The fields that say another item's title.
#[must_use]
pub fn echoes() -> Value {
    json!({ "weenie": [{
        "field": string(PropertyString::Name),
        "of": did(PropertyDataId::Spell),
        // What a scroll is, a spell's level and whom it is cast on, which a scroll may leave
        // unsaid, and what a spell of the eighth level and its scroll are each called.
        "apart": ["Scroll", "of", "I", "II", "III", "IV", "V", "VI", "VII", "VIII", "Self", "Other",
                  "Incantation", "Inscription"],
        "when": [one_of("type", named(&[WeenieType::Scroll]))],
    }] })
}

/// Where a class's script is, which can be tried, and what a player's quests are.
#[must_use]
pub fn talks() -> Value {
    json!({ "weenie": { "in": "emote", "quests": "quest" } })
}

/// How likely the entries of a list are, by kind and field: the part `in` which it is, `as` what,
/// `when`, and the part that says what an entry `makes`.
#[must_use]
pub fn odds() -> Value {
    use WeenieType as T;
    let weights = json!({ "entry": { "in": "weight", "as": "weights" } });
    json!({
        "weenie": {
            "generator": {
                "in": "probability",
                "as": "totals",
                "with": ["init_create", "max_create", "delay", "when_create"],
            },
            // What only a creature draws: anything else makes all it has.
            "create_list": {
                "in": "shade",
                "as": "sets",
                "when": [
                    { "row": "type", "is": named(&[T::Creature, T::Cow, T::Vendor, T::Pet, T::CombatPet]) },
                    { "field": "destination_type", "has": DestinationType::Treasure.0 },
                ],
                "makes": "weenie_class_id",
            },
        },
        "treasure_wielded": {
            "entry": {
                "in": "probability",
                "as": "nested",
                "starts": "set_start",
                "holds": "has_sub_set",
                "goes_on": "continues_previous_set",
                "makes": "weenie_class_id",
            },
        },
        "loot_pool": weights,
        "loot_mix": weights,
        "loot_spells": weights,
        "loot_cantrips": weights,
    })
}

/// The kinds whose items the console's `roll-treasure` rolls: the one that is rolled instead where
/// both have the number, and what one gives, each of it with a chance in percent and an amount.
#[must_use]
pub fn rolled() -> Value {
    let gives = |of: &str, what: [&str; 2]| {
        json!({
            "chance": format!("{of}_chance"),
            "least": format!("{of}_min_amount"),
            "most": format!("{of}_max_amount"),
            "what": what,
        })
    };
    json!({
        "treasure_death": { "gives": [
            gives("item", ["item", "items"]),
            gives("magic_item", ["magic item", "magic items"]),
            gives("mundane_item", ["mundane item", "mundane items"]),
        ] },
        "treasure_wielded": { "after": "treasure_death" },
    })
}

/// Where the rows of a kind stand, and what stands there.
#[must_use]
pub fn stands() -> Value {
    use WeenieType as W;
    // What is part of a house or can't be seen may share its spot, and so may a sign or a
    // generator, which are of no type of their own.
    let shares = [
        W::Generic,
        W::Hook,
        W::Hooker,
        W::HotSpot,
        W::House,
        W::HousePortal,
        W::SlumLord,
        W::Storage,
    ];
    json!({ "placement": {
        "cell": "cell",
        "at": "at",
        "what": "class",
        "unless": [one_of("type", named(&shares))],
    } })
}

/// The spells that take whoever they are cast on to [`Spell::position`]: casting one of another sort
/// never looks at it.
const SENDS: [SpellType; 2] = [SpellType::PortalSending, SpellType::FellowPortalSending];

/// What leads to a place and says what it is called: portals, the points of interest that name one
/// by its number, the portals of a house, which lead to its other part, and the spells that send
/// someone somewhere.
#[must_use]
pub fn places() -> Value {
    json!({
        "weenie": {
            "to": "position.Destination",
            "cell": "cell",
            "at": "at",
            "before": ["Portal to the", "Portal to", "To the", "To"],
            "after": ["Portal"],
            "ways": ["Surface", "Ground", "Entrance", "Exit", "Outside", "Return", "Back", "Leave", "Destroyed"],
            "trades": [one_of("type", named(&[WeenieType::Vendor]))],
        },
        "poi": { "as": "weenie_class_id" },
        "house_portal": {
            "of": "house_id",
            "by": "did.HouseId",
            "cell": "obj_cell_id",
            "point": origin(""),
        },
        "spell": {
            "cell": "position_obj_cell_id",
            "point": origin("position_"),
            "sorts": SENDS.map(|s| s.0),
            "before": [
                "Portal spell to a", "Portal to the", "Travel to the", "Transport to the",
                "Free Ride to the", "Sending to the", "Access to the", "Access the", "Entry to the",
                "Entrance to the", "Entering the", "Entering", "Into the", "A descent into the",
                "Delving into", "Crossing the", "Recall the", "Call of the",
            ],
            "until": ["Sending from"],
            "after": ["Portal Sending", "Sending", "Recall", "Conveyance"],
            // Words of a way, and of what happens to whoever is sent.
            "ways": [
                "Access", "Ascent", "Egress", "Exit", "Recall", "Return", "Send", "Sending", "Surface",
                "Beaten", "Eaten", "Expulsion", "Exploring", "Force", "Imprisoned", "Knocked",
                "Regurgitated", "Safety", "Story", "Welcomed", "Witnessing",
            ],
        },
    })
}

/// The chance a creature's roll for a spell has where its book's page has nothing over 2: that of a
/// page of just `two`, and for each 1 of a page `below` that.
#[must_use]
pub fn spell_pages() -> Value {
    json!({ "two": 0.02, "below": 0.01 })
}

/// How one thing is used on another to make a third: the kind of row that is a recipe, the kind that
/// says what it is used with and on, what it is tried with, what becomes of the two when it works
/// and when it doesn't, what it is refused for and what else it does.
///
/// The chance is `1 - 1 / (1 + e^(steep * (skill - difficulty)))`. It always works `sure_without`
/// one of those fields, and the difficulty of one that `reckons` hangs on the two things.
#[must_use]
pub fn crafts() -> Value {
    let ends = |end: &str| {
        let used = |what: &str| {
            json!({
                "chance": format!("{end}_destroy_{what}_chance"),
                "many": format!("{end}_destroy_{what}_amount"),
                "says": format!("{end}_destroy_{what}_message"),
            })
        };
        json!({
            "makes": format!("{end}_wcid"),
            "many": format!("{end}_amount"),
            "says": format!("{end}_message"),
            "with": used("source"),
            "on": used("target"),
        })
    };
    json!({
        "recipe": "recipe",
        "pair": { "kind": "cook_book", "recipe": "recipe", "with": "source", "on": "target" },
        "skill": "skill",
        "difficulty": "difficulty",
        "steep": 0.03,
        "sure_without": ["skill", "difficulty"],
        "reckons": "salvage_type",
        "works": ends("success"),
        "fails": ends("fail"),
        "refused": [
            "require_int", "require_bool", "require_float", "require_string", "require_did",
            "require_iid",
        ],
        "does": "mod",
    })
}

#[cfg(test)]
mod tests {
    //! Behaviour: none (tooling: what the values of a world's rows say, for an editor)
    use empyrean_common::era::EraFeatures;

    use super::*;

    /// What the rows' description says is at `path` of a row's table `t`: `None` when nothing is.
    fn at(t: &Value, path: &str) -> Option<Value> {
        let (step, rest) = path.split_once('.').unwrap_or((path, ""));
        let name = step.trim_end_matches("[]");
        let lists = (step.len() - name.len()) / 2;
        let (mut found, rest) = if let Some(f) = t["fields"].get(name) {
            (f.clone(), rest)
        } else if let Some(l) = t["lists"].get(name) {
            (json!({ "list": l }), rest)
        } else if let Some(f) = t["tables"].get(name) {
            (json!({ "fields": f }), rest)
        } else {
            // A key of a map, one by name or any.
            let (_, rest) = rest.split_once('.').unwrap_or((rest, ""));
            (t["maps"].get(name)?["value"].clone(), rest)
        };
        for _ in 0..lists {
            found = match found.get("either").and_then(Value::as_array) {
                Some(any) => any.iter().find_map(|t| t.get("list"))?.clone(),
                None => found.get("list")?.clone(),
            };
        }
        if rest.is_empty() {
            return Some(found);
        }
        match found.get("either").and_then(Value::as_array) {
            Some(any) => any.iter().find_map(|t| at(t, rest)),
            None => at(&found, rest),
        }
    }

    /// The names of the fields of every table in `t`, a table's together.
    fn tables(t: &Value, out: &mut Vec<BTreeSet<String>>) {
        let one: BTreeSet<String> = ["fields", "lists"]
            .iter()
            .filter_map(|of| t[*of].as_object())
            .flat_map(|all| all.keys().cloned())
            .collect();
        let apart = t["tables"].as_object().into_iter().flatten();
        let apart = apart.filter_map(|(_, t)| Some(t.as_object()?.keys().cloned().collect()));
        out.extend(apart.chain([one]).filter(|t: &BTreeSet<_>| !t.is_empty()));
        let inside: Vec<&Value> = match t {
            Value::Object(all) => all.values().collect(),
            Value::Array(all) => all.iter().collect(),
            _ => Vec::new(),
        };
        for t in inside {
            tables(t, out);
        }
    }

    #[test]
    fn a_kind_of_row_has_one_plain_name_and_no_other_kind_has_it() {
        let all = rows().as_object().unwrap();
        let plain: BTreeMap<&str, &str> = KINDS.iter().copied().collect();
        assert_eq!(plain.len(), KINDS.len(), "a kind is there twice");
        for kind in plain.keys() {
            assert!(all.contains_key(*kind), "{kind}");
        }
        let word = |k: &String| match plain.get(k.as_str()) {
            Some(word) => (*word).to_owned(),
            None => k.replace('_', " "),
        };
        let words: std::collections::BTreeSet<String> = all.keys().map(word).collect();
        assert_eq!(words.len(), all.len());
    }

    #[test]
    fn a_plain_name_is_of_a_field_there_is_and_no_other_beside_it_has_it() {
        let mut all = Vec::new();
        tables(rows(), &mut all);
        let plain: BTreeMap<&str, &str> = CALLED.iter().copied().collect();
        assert_eq!(plain.len(), CALLED.len(), "a field is there twice");
        // One of a map is called by its whole name.
        let (whole, own): (Vec<&str>, Vec<&str>) = plain.keys().partition(|f| f.contains('.'));
        for f in whole {
            let kinds = rows().as_object().unwrap().values();
            assert!(kinds.into_iter().any(|k| at(k, f).is_some()), "{f}");
        }
        for f in own.iter().chain(NOTED) {
            assert!(all.iter().any(|t| t.contains(*f)), "no row has {f}");
        }
        for t in &all {
            let mut words: BTreeMap<String, &str> = BTreeMap::new();
            for f in t {
                let word = plain
                    .get(&**f)
                    .map_or_else(|| f.replace('_', " "), |w| (*w).to_owned());
                let other = words.insert(word.clone(), f);
                assert_eq!(other, None, "{word} is {f} too");
            }
        }
    }

    #[test]
    fn a_weenies_own_number_is_its_wcid_and_what_names_one_by_it_a_weenie() {
        let (called, rows) = (called(), rows());
        assert_eq!(called["weenie"]["class"], "WCID");
        assert_eq!(called["class"], "weenie");
        // What is said by kind is of a kind there is and a field it has, and its word is no other
        // field's there.
        for (kind, own) in called.as_object().unwrap() {
            for (field, word) in own.as_object().into_iter().flatten() {
                let fields = rows[kind]["fields"].as_object().unwrap();
                assert!(fields.contains_key(field), "{kind} has no {field}");
                let word = word.as_str().unwrap().to_lowercase();
                assert!(!fields.contains_key(&word), "{kind} has a {word}");
            }
        }
    }

    fn said<'a>(m: &'a Value, what: &str) -> impl Iterator<Item = &'a Value> {
        m[what].as_array().into_iter().flatten()
    }

    #[test]
    fn every_meaning_is_of_a_field_its_kind_of_row_has() {
        let (rows, rules) = (rows(), crate::schema::rules());
        let mut seen = 0;
        for (kind, all) in meanings().as_object().unwrap() {
            let k = &rows[kind];
            // One whose rows are a model of their own: its fields aren't described.
            if k["open"] == true {
                continue;
            }
            for m in all.as_array().unwrap() {
                seen += 1;
                let path = m["path"].as_str().unwrap();
                assert!(at(k, path).is_some(), "{kind} {path}");
                // The fields its tests ask of are beside it, or its row's own.
                let beside = |f: &str| match path.rsplit_once('.') {
                    Some((table, _)) if table.contains("[]") || table.contains('*') => {
                        format!("{table}.{f}")
                    }
                    _ => f.to_owned(),
                };
                let mut asks: Vec<String> = said(m, "when")
                    .filter_map(|t| t["field"].as_str().map(beside))
                    .chain(said(m, "when").filter_map(|t| t["row"].as_str().map(str::to_owned)))
                    .collect();
                asks.extend(m["in"].as_str().map(beside));
                asks.extend(
                    said(m, "point")
                        .chain([&m["point"]])
                        .filter_map(|p| p.as_str().map(beside)),
                );
                for f in asks {
                    assert!(at(k, &f).is_some(), "{kind} {path} asks of {f}");
                }
                for t in said(m, "when").filter(|t| t.get("rule").is_some()) {
                    // Every era says it, or a world may choose it where no era does.
                    let rule = t["rule"].as_str().unwrap();
                    let known = |of: &Value| of.get(rule).is_some();
                    assert!(
                        known(&rules["profiles"]["eor"]) || known(&rules["choices"]),
                        "{rule}"
                    );
                }
            }
        }
        assert!(seen > 300, "{seen}");
    }

    #[test]
    fn a_name_is_written_as_a_kind_of_row_writes_its_items() {
        let forms: BTreeSet<String> = rows()
            .as_object()
            .unwrap()
            .values()
            .map(|k| k["item"].as_str().unwrap().to_owned())
            .collect();
        let mut words = BTreeSet::new();
        for m in meanings().as_object().unwrap().values() {
            for n in said(m, "").chain(m.as_array().unwrap().iter().flat_map(|m| said(m, "names")))
            {
                let n = n.as_str().unwrap();
                let (word, value) = n.split_once(' ').unwrap();
                let own = forms.iter().any(|f| {
                    f.split_once(' ').is_some_and(|(w, rest)| {
                        w == word
                            && rest.matches('{').count() == 1
                            && rest.split_once([':', '}']).map(|r| r.1)
                                == value.split_once([':', '}']).map(|r| r.1)
                    })
                });
                if !own {
                    words.insert(word.to_owned());
                }
            }
        }
        // Names rows share, and a mix, whose name says its group too.
        assert_eq!(
            words.into_iter().collect::<Vec<_>>(),
            ["house", "landblock", "lock", "loot-mix", "signal"]
        );
        let mix = rows()["loot_mix"]["item"].as_str().unwrap();
        assert_eq!(mix, "loot-mix {selection} {group:lower}");
    }

    #[test]
    fn what_the_server_checks_a_world_for_is_said() {
        let all = meanings();
        // Each reference `refs::dangling` asks after.
        for (kind, path, names) in [
            ("cook_book", "recipe", "recipe"),
            ("cook_book", "source", "weenie"),
            ("cook_book", "target", "weenie"),
            ("encounter", "class", "weenie"),
            ("loot_cantrips", "entry[].levels[]", "spell"),
            ("loot_pool", "entry[].class", "weenie"),
            ("loot_spells", "entry[].levels[]", "spell"),
            ("placement", "class", "weenie"),
            ("placement", "links[]", "spawn"),
            ("placement", "links[].child", "spawn"),
            ("poi", "weenie_class_id", "weenie"),
            ("recipe", "fail_wcid", "weenie"),
            ("recipe", "success_wcid", "weenie"),
            ("recipe_vital", "recipe", "recipe"),
            ("rules", "one_time_drops[]", "weenie"),
            ("rules", "rares.*[]", "weenie"),
            ("rules", "starter_items[].class", "weenie"),
            ("treasure_wielded", "entry[].weenie_class_id", "weenie"),
            ("weenie", "create_list[].weenie_class_id", "weenie"),
            ("weenie", "did.DeathTreasureType", "death-treasure"),
            ("weenie", "did.DeathTreasureType", "grouped-treasure"),
            ("weenie", "did.WieldedTreasureType", "wielded-treasure"),
            ("weenie", "emote[].action[].spell_id", "spell"),
            ("weenie", "emote[].action[].weenie_class_id", "weenie"),
            ("weenie", "emote[].weenie_class_id", "weenie"),
            ("weenie", "generator[].weenie_class_id", "death-treasure"),
            ("weenie", "generator[].weenie_class_id", "grouped-treasure"),
            ("weenie", "generator[].weenie_class_id", "weenie"),
            ("weenie", "generator[].weenie_class_id", "wielded-treasure"),
            ("weenie", "spell_book.*", "spell"),
        ] {
            assert!(
                said(&all, kind).any(|m| m["path"] == path
                    && m.get("loose").is_none()
                    && m["refused"] == true
                    && said(m, "names").any(|n| n
                        .as_str()
                        .is_some_and(|n| n.starts_with(&format!("{names} "))))),
                "{kind} {path}"
            );
        }
        // And no other is said to be, nor one that the server does without.
        let mut told = BTreeSet::new();
        for (kind, of) in all.as_object().unwrap() {
            for m in of
                .as_array()
                .unwrap()
                .iter()
                .filter(|m| m["refused"] == true)
            {
                assert!(m.get("loose").is_none(), "{kind} {m}");
                told.insert((kind.as_str(), m["path"].as_str().unwrap()));
            }
        }
        let refused = REFUSED.iter();
        let refused = refused.flat_map(|(kind, paths)| paths.iter().map(move |p| (*kind, *p)));
        assert_eq!(told, refused.collect());
        // A treasure generator's number is no class's, and a chest's may be another's.
        let made: Vec<&Value> = said(&all, "weenie")
            .filter(|m| m["path"] == "generator[].weenie_class_id")
            .collect();
        assert_eq!(made[0]["when"][0]["lacks"], RegenLocationType::Treasure.0);
        // Another's under February 2005's amounts, said or those of the loot rules.
        for (of, rule) in [(1, "loot_amounts"), (2, "loot_rules")] {
            assert_eq!(made[of]["as"]["463"], 465);
            assert!(said(made[of], "when")
                .any(|w| w["rule"] == rule && w["is"] == json!(["infiltration"])));
        }
    }

    #[test]
    fn what_leads_to_a_place_and_who_trades_are_said_by_fields_a_row_has() {
        let (all, rows) = (places(), rows());
        let portal = &all["weenie"];
        let to = at(&rows["weenie"], portal["to"].as_str().unwrap()).unwrap();
        for part in ["cell", "at"] {
            assert!(at(&to, portal[part].as_str().unwrap()).is_some(), "{part}");
        }
        let trades = &portal["trades"][0];
        assert!(at(&rows["weenie"], trades["field"].as_str().unwrap()).is_some());
        assert_eq!(trades["is"], json!(["Vendor"]));
        let point = all["poi"]["as"].as_str().unwrap();
        assert!(at(&rows["poi"], point).is_some());
        // A house's portals are told apart by the number its own class has.
        let house = &all["house_portal"];
        assert!(at(&rows["weenie"], house["by"].as_str().unwrap()).is_some());
        let own = said(house, "point").chain([&house["of"], &house["cell"]]);
        let own: Vec<_> = own
            .map(|f| at(&rows["house_portal"], f.as_str().unwrap()))
            .collect();
        assert!(own.len() == 5 && own.iter().all(Option::is_some));
        // And a spell sends to the place its own row says, when it is one of those that do.
        let spell = &all["spell"];
        let own = said(spell, "point").chain([&spell["cell"]]);
        let own: Vec<_> = own
            .map(|f| at(&rows["spell"], f.as_str().unwrap()))
            .collect();
        assert!(own.len() == 4 && own.iter().all(Option::is_some));
        assert_eq!(spell["sorts"], json!([8, 13]));
    }

    #[test]
    fn what_a_recipe_is_made_of_is_said_by_fields_a_row_has() {
        let (says, rows) = (crafts(), rows());
        let recipe = &rows[says["recipe"].as_str().unwrap()];
        let pair = &rows[says["pair"]["kind"].as_str().unwrap()];
        for field in ["recipe", "with", "on"] {
            let field = says["pair"][field].as_str().unwrap();
            assert!(at(pair, field).is_some(), "{field}");
        }
        let mut fields: Vec<&Value> = ["skill", "difficulty", "reckons", "does"]
            .map(|f| &says[f])
            .to_vec();
        fields.extend(says["refused"].as_array().unwrap());
        fields.extend(says["sure_without"].as_array().unwrap());
        for end in ["works", "fails"] {
            let end = says[end].as_object().unwrap();
            for (_, of) in end {
                match of.as_object() {
                    Some(used) => fields.extend(used.values()),
                    None => fields.push(of),
                }
            }
        }
        assert_eq!(fields.len(), 4 + 6 + 2 + 2 * 9);
        for field in fields {
            let field = field.as_str().unwrap();
            assert!(at(recipe, field).is_some(), "{field}");
        }
    }

    #[test]
    fn a_value_is_of_the_enum_the_server_reads_it_as() {
        let all = meanings();
        let of = |path: &str| -> Vec<&str> {
            said(&all, "weenie")
                .filter(|m| m["path"] == path)
                .filter_map(|m| m["enum"].as_str())
                .collect()
        };
        assert_eq!(of("int.WeaponSkill"), ["Skill"]);
        assert_eq!(of("int.DamageType"), ["DamageType"]);
        assert_eq!(of("int.TargetingTactic"), ["TargetingTactic"]);
        assert_eq!(of("int.WieldSkillType"), ["Skill", "Attribute", "Vital"]);
        assert_eq!(of("int.Level"), [""; 0]);
        // A spell's number names an item, not a value.
        assert_eq!(of("did.Spell"), [""; 0]);
        let enums = enums();
        assert!(enums["DamageType"].is_flags() && !enums["Skill"].is_flags());
        assert_eq!(enums["Vital"].type_name(), "PropertyAttribute2nd");
        assert_eq!(words()["Skill"]["47"], "Missile Weapons");
        assert_eq!(words()["DamageType"]["1"], "Slashing");
    }

    #[test]
    fn a_skill_is_in_the_game_with_the_system_that_brings_it() {
        let e = exists();
        let consolidated = "consolidated_weapon_skills";
        assert_eq!(e["Skill"]["1"]["without"], consolidated, "Axe");
        assert_eq!(e["Skill"]["47"]["with"], consolidated, "Missile Weapons");
        assert_eq!(e["Skill"]["54"]["with"], "summoning");
        assert_eq!(e["HeritageGroup"]["6"]["with"], "heritage_gear_knight");
        assert!(e["Skill"].get("14").is_none(), "Arcane Lore");
        for v in e.as_object().unwrap().values() {
            for (value, w) in v.as_object().unwrap() {
                let system = w.get("with").or_else(|| w.get("without")).unwrap();
                let system = system.as_str().unwrap();
                assert!(EraFeatures::NAMES.contains(&system), "{value}: {system}");
            }
        }
    }

    #[test]
    fn a_kept_field_is_one_of_a_value_that_leaves_the_game() {
        let (kept, exists) = (kept(), exists());
        assert_eq!(kept, json!({ "weenie": ["skill.UnarmedCombat"] }));
        assert!(at(&rows()["weenie"], "skill.UnarmedCombat").is_some());
        assert!(exists["Skill"]["13"].get("without").is_some());
    }

    #[test]
    fn what_must_be_given_is_of_a_kind_something_gives() {
        let all = meanings();
        let gives: BTreeSet<&str> = all
            .as_object()
            .unwrap()
            .values()
            .flat_map(|m| m.as_array().unwrap())
            .filter(|m| m["gives"] == true)
            .flat_map(|m| said(m, "names"))
            .filter_map(|n| n.as_str()?.split(' ').next())
            .collect();
        let given = given();
        for (kind, tests) in given.as_object().unwrap() {
            let k = &rows()[kind];
            let word = k["item"].as_str().unwrap().split(' ').next().unwrap();
            assert!(gives.contains(word), "{kind}");
            for t in tests.as_array().unwrap() {
                assert!(at(k, t["field"].as_str().unwrap()).is_some(), "{kind}");
            }
        }
    }

    #[test]
    fn a_body_is_a_field_of_its_kind() {
        for (kind, field) in bodies().as_object().unwrap() {
            let k = &rows()[kind];
            assert!(at(k, field.as_str().unwrap()).is_some(), "{kind}: {field}");
        }
    }

    #[test]
    fn the_servers_own_tables_make_what_no_row_names() {
        let made = made();
        let has = |class: u64| said(&made, "weenie {value}").any(|c| *c == class);
        // A bag of salvaged iron, and a class of the loot tables.
        let iron = MATERIAL_SALVAGE
            .iter()
            .find(|(m, _)| i64::from(**m) == i64::from(MaterialType::Iron.0));
        assert!(has(u64::try_from(*iron.unwrap().1).unwrap()));
        assert!(has(ace_rows().0[0].entries[0].class.into()));
        assert!(!has(0));
    }

    #[test]
    fn every_score_is_a_table_its_kind_has() {
        for (kind, all) in scores().as_object().unwrap() {
            let k = &rows()[kind];
            let part = |path: &str, part: &str| {
                let (table, key) = path.split_once('.').unwrap();
                let map = &k["maps"][table];
                assert!(!map["value"]["fields"][part].is_null(), "{path} {part}");
                (
                    map["key"]["name"].as_str().unwrap().to_owned(),
                    key.to_owned(),
                )
            };
            let named = |(of, key): (String, String)| {
                let own = match &*of {
                    "Attribute" => EnumNames::of::<PropertyAttribute>(),
                    "Vital" => EnumNames::of::<PropertyAttribute2nd>(),
                    _ => EnumNames::of::<Skill>(),
                };
                let is = own.members().iter().any(|(_, n)| *n == key);
                assert!(key == "*" || is, "{of} {key}");
            };
            for s in all.as_array().unwrap() {
                let (path, own) = (s["path"].as_str().unwrap(), s["in"].as_str().unwrap());
                named(part(path, own));
                let new = s["new"]
                    .as_object()
                    .into_iter()
                    .flatten()
                    .map(|n| n.0.as_str());
                for p in s["also"].as_str().into_iter().chain(new) {
                    part(path, p);
                }
                if let Some(from) = s["from"]["field"].as_str() {
                    named(part(from, own));
                }
            }
        }
    }

    #[test]
    fn a_spells_page_comes_to_what_the_server_rolls() {
        use empyrean_world::world_objects::monster_magic::spell_probability;
        let says = |of: &str| spell_pages()[of].as_f64().unwrap();
        for (written, chance) in [(2.0, says("two")), (1.06, 1.06 * says("below")), (0.0, 0.0)] {
            assert!((f64::from(spell_probability(written)) - chance).abs() < 1e-6);
        }
    }

    #[test]
    fn every_title_is_of_fields_its_kind_has() {
        for (kind, patterns) in titles().as_object().unwrap() {
            let k = &rows()[kind];
            assert!(!k.is_null(), "{kind}");
            if k["open"] == true {
                continue;
            }
            for p in patterns.as_array().unwrap() {
                for f in p.as_str().unwrap().split('{').skip(1) {
                    let f = f.split([':', '}', ' ']).next().unwrap();
                    assert!(at(k, f).is_some(), "{kind} {f}");
                }
            }
        }
        // Every kind has one.
        for kind in rows().as_object().unwrap().keys() {
            assert!(titles().get(kind).is_some(), "{kind}");
        }
    }
}
