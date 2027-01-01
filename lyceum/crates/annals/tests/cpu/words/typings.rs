//! What a person types for a value: whatever a value is typed as reads as it, and what is no value
//! says why.

use lyceum_annals::repository::lineage;
use lyceum_annals::typing::{reads_alike, Around};
use lyceum_annals::value::encode;
use lyceum_annals::words::Spot;
use lyceum_annals::{Annals, Read, Schema, State, Val};

use crate::scratch::Scratch;
use crate::words::names::made;

/// What `state` has in the field called so.
fn field<'r>(read: &'r impl Read, state: &State, name: &str) -> Option<Val<'r>> {
    let s = state.get(read.find_name(name)?)?;
    Some(read.value(s.value))
}

/// A blade is `flaming` or not, made of some of three metals, as heavy as it is, of a craft, and
/// drops things; a smith wants one of the other two.
const SCHEMA: &str = r#"{
  "rows": {
    "blade": { "item": "blade {id}", "file": "blade/{id:03}.toml", "key": ["id"],
      "fields": { "id": "int", "name": "text", "made": "time", "metal": "int", "craft": "int",
                  "picture": "hex", "weight": "float", "flaming": "bool", "wearer": { "name": "Body" },
                  "like": "int", "at": { "list": "float", "len": 3 }, "crafts": { "list": "int" },
                  "for": { "either": ["text", { "list": { "name": "Body" } }] } },
      "maps": { "skill": { "key": { "name": "Craft" },
                           "value": { "fields": { "level": "int", "share": "float" } } } },
      "lists": { "drops": { "fields": { "blade": "int", "many": "int", "shade": "float" } } } },
    "tale": { "item": "tale {name:lower}", "file": "tale/{name:file}.toml", "key": ["name"],
      "fields": { "name": "text", "after": "text" } }
  },
  "enums": { "Craft": { "1": "Smithing", "2": "FineSmithing", "3": "Tailoring", "4": "Other" },
             "Metal": { "0": "None", "1": "Iron", "2": "Copper", "4": "FineSilver" },
             "Body": { "1": "Head", "2": "LowerArm" } },
  "words": { "Craft": { "4": "3" } },
  "flags": ["Metal"],
  "meanings": {
    "blade": [
      { "path": "craft", "enum": "Craft" },
      { "path": "crafts[]", "enum": "Craft" },
      { "path": "metal", "enum": "Metal" },
      { "path": "like", "names": ["blade {value}"] },
      { "path": "drops[].blade", "names": ["blade {value}"], "gives": true }
    ],
    "tale": [{ "path": "after", "names": ["tale {value:lower}"] }]
  },
  "titles": { "blade": ["{name}"], "tale": ["{name}"] }
}"#;

const BLADES: &str = r#"
[[blade]]
id = 1
name = "Short Blade"
metal = 5
craft = 1
like = 2
drops = [{ blade = 2, many = 3 }, { blade = 3 }]
[[blade]]
id = 2
name = "Door Blade"
[[blade]]
id = 3
name = "Door Blade"
[[blade]]
id = 4
name = "Long Blade"
[[tale]]
name = "TheEnd"
[[tale]]
name = "TheOtherEnd"
after = "TheEnd"
"#;

pub(crate) fn blades(s: &Scratch) -> Annals {
    blades_of(s, SCHEMA, BLADES)
}

/// Those a smith wants of a craft (`of` is 1) or worn somewhere (2).
pub(crate) fn wanted(s: &Scratch) -> Annals {
    let says = r#""blade": [
      { "path": "want", "enum": "Craft", "when": [{ "field": "of", "is": [1] }] },
      { "path": "want", "enum": "Body", "when": [{ "field": "of", "is": [2] }] },
      { "path": "want", "enum": "Metal", "when": [{ "field": "of", "is": [3] }] },"#;
    let schema = SCHEMA
        .replace(
            r#""like": "int""#,
            r#""like": "int", "want": "int", "of": "int""#,
        )
        .replace(r#""blade": ["#, says)
        .replace(r#""2": "LowerArm""#, r#""2": "LowerArm", "7": "Iron""#);
    let rows = [(1, 1, 2), (2, 2, 2), (3, 1, 3), (4, 2, 1)];
    let row = |(id, of, want)| format!("[[blade]]\nid = {id}\nof = {of}\nwant = {want}\n");
    blades_of(s, &schema, &rows.map(row).concat())
}

fn blades_of(s: &Scratch, schema: &str, rows: &str) -> Annals {
    s.put(
        "world.toml",
        "format_version = 1\nname = \"toy\"\npacks = [\"base\"]\nlineage = []\n",
    );
    s.put("base/pack.toml", "name = \"base\"\nformat_version = 1\n");
    s.put("base/rows.toml", rows);
    let schema = Schema::of_text(schema).unwrap();
    let lineage = lineage(&s.path().join("world.toml")).unwrap();
    let a = Annals::open(&lineage, schema, None, &|_| Err("none".into())).unwrap();
    assert!(a.problems.is_empty(), "{:?}", a.problems);
    a
}

#[test]
fn whatever_a_value_is_typed_as_reads_as_it() {
    let mut values = 0;
    let mut words = 0;
    for seed in 1..=40 {
        let s = Scratch::new("typed");
        let (a, _) = made(seed, &s);
        for (at, kind) in (0..a.layers.len()).flat_map(|at| [(at, "thing"), (at, "spot")]) {
            let kind = a.schema.kind(kind).unwrap();
            for item in a.of_kind(kind) {
                let state = a.state(*item, at);
                let row = |f: &str| field(&a, &state, f);
                for f in &state.fields {
                    let (name, v) = (a.name(f.name), a.value(f.value));
                    let mut same = |spot: Spot<'_>, v: Val<'_>| {
                        let text = a.words().plain(&a, spot, v, &row);
                        let again = a.words().typed(&a, spot, &text, &row, at);
                        let mut kept = Vec::new();
                        encode(&again.unwrap().unwrap(), &mut kept);
                        let again = Val::read(&kept);
                        let said = format!("seed {seed}, {} {name}: {text}", a.item_name(*item));
                        assert!(reads_alike(v, again), "{said}: {again:?}");
                        values += 1;
                        words += usize::from(v.int().is_some_and(|n| text != n.to_string()));
                    };
                    same(Spot::whole(kind, name), v);
                    // And every value of its entries.
                    let tables = v.list().into_iter().flat_map(|l| l.iter());
                    for t in tables.filter_map(Val::table) {
                        for (part, v) in t.iter() {
                            let path = [part.to_owned()];
                            let spot = Spot {
                                path: &path,
                                beside: Some(t),
                                ..Spot::whole(kind, name)
                            };
                            same(spot, v);
                        }
                    }
                }
            }
        }
    }
    assert!(values > 10_000 && words > 500, "{values}, {words}");
}

#[test]
fn what_is_typed_is_the_value_its_field_takes() {
    let s = Scratch::new("blades");
    let a = blades(&s);
    let kind = a.schema.kind("blade").unwrap();
    let row = |_: &str| None;
    let typed = |name: &str, text: &str| {
        let v = a.words().typed(&a, Spot::whole(kind, name), text, &row, 0);
        v.map(|v| v.map_or_else(|| "nothing".to_owned(), |v| v.to_string()))
    };
    for (name, text, value) in [
        ("craft", "", "nothing"),
        ("craft", " ", "nothing"),
        ("craft", "smithing", "1"),
        ("craft", "Fine Smithing", "2"),
        ("craft", "finesmithing", "2"),
        // A number before a word that looks like one, unless it is the word.
        ("craft", "7", "7"),
        ("craft", "3", "4"),
        ("metal", "iron, fine silver", "5"),
        ("metal", "0x5", "5"),
        ("picture", "0x06000001", "100663297"),
        ("picture", "17", "17"),
        ("weight", "12", "12.0"),
        ("weight", "-0.5", "-0.5"),
        ("weight", "85 %", "0.85"),
        ("flaming", "Yes", "true"),
        ("flaming", "false", "false"),
        ("made", "2000-01-02 03:04:05", "\"2000-01-02 03:04:05\""),
        ("name", " a  b ", "\" a  b \""),
        ("name", " ", "\" \""),
        ("name", "\"\"", "\"\""),
        ("wearer", "lower arm", "\"LowerArm\""),
        ("wearer", "1", "\"Head\""),
        ("like", "4", "4"),
        ("like", "long blade", "4"),
        ("like", "blade 3", "3"),
        ("like", "Door Blade (3)", "3"),
        ("at", "1, 2.5,3", "[1.0, 2.5, 3.0]"),
        ("at", "[1, 2, 3]", "[1.0, 2.0, 3.0]"),
        ("crafts", "tailoring, 2", "[3, 2]"),
        ("for", "everyone", "\"everyone\""),
        ("for", "head, Lower arm", "[\"Head\", \"LowerArm\"]"),
        (
            "skill.Tailoring",
            "{ level = 3, share = 1 }",
            "{ level = 3, share = 1.0 }",
        ),
        (
            "drops",
            "[{ blade = 2, shade = 0 }]",
            "[{ blade = 2, shade = 0.0 }]",
        ),
    ] {
        assert_eq!(typed(name, text).as_deref(), Ok(value), "{name}: {text}");
    }
    for (name, text, why) in [
        ("craft", "wizardry", "wizardry isn't a valid Craft"),
        ("metal", "iron, wood", "iron, wood isn't a valid Metal"),
        ("picture", "red", "red isn't a whole number"),
        ("weight", "heavy", "heavy isn't a number"),
        ("flaming", "maybe", "maybe isn't yes or no"),
        ("made", "long ago", "long ago isn't a valid time"),
        ("wearer", "foot", "foot isn't a valid Wearer"),
        ("like", "wide blade", "there's nothing called wide blade"),
        (
            "like",
            "door blade",
            "2 entries are called door blade. Enter an ID, such as 2 or 3.",
        ),
        ("at", "1, 2", "needs 3 values, not 2"),
        ("at", "1, 2,", "a value is missing between two commas"),
        (
            "drops",
            "iron",
            "that isn't a valid list or table. Check its brackets, quotes and \
                           commas.",
        ),
        ("drops", "[{ shape = 2 }]", "there's no field called shape"),
        (
            "drops",
            "[{ many = 2.5 }]",
            "many: 2.5 isn't a whole number",
        ),
    ] {
        assert_eq!(typed(name, text), Err(why.to_owned()), "{name}: {text}");
    }
}

#[test]
fn a_value_reads_as_its_words_and_a_list_as_what_is_in_it() {
    let s = Scratch::new("shown");
    let a = blades(&s);
    let kind = a.schema.kind("blade").unwrap();
    let of = |name: &str, text: &str| {
        let v: toml::Table = format!("v = {text}").parse().unwrap();
        let mut b = Vec::new();
        encode(&v["v"], &mut b);
        let spot = Spot::whole(kind, name);
        a.words().shown(&a, spot, Val::read(&b), &|_| None, 0)
    };
    for (name, value, reads) in [
        ("craft", "2", "Fine Smithing"),
        ("craft", "9", "9"),
        ("metal", "6", "Copper, Fine Silver"),
        ("picture", "0x06000001", "0x06000001"),
        ("weight", "0.300000012", "0.3"),
        ("weight", "12.0", "12"),
        ("weight", "0.00001", "1e-5"),
        ("flaming", "true", "yes"),
        ("like", "4", "Long Blade"),
        ("like", "40", "40"),
        ("at", "[1.0, 2.5, 0.0]", "1, 2.5, 0"),
        ("crafts", "[1, 3]", "Smithing, Tailoring"),
        (
            "drops",
            "[{ blade = 1 }, { many = 2, shade = 0.5 }]",
            "Short Blade, many 2, shade 0.5",
        ),
        (
            "crafts",
            "[1, 1, 1, 1, 1, 1, 1, 1]",
            "Smithing, Smithing, Smithing, Smithing, Smithing, Smithing and 2 more",
        ),
        ("skill.Smithing", "{ level = 30, share = 0.0 }", "level 30"),
        ("skill.Smithing", "{ level = 0 }", "none"),
    ] {
        assert_eq!(of(name, value).text, reads, "{name}: {value}");
    }
    assert_eq!(of("like", "4").item, a.item("blade 4"));
}

#[test]
fn what_is_typed_so_far_may_be_any_word_or_thing_like_it() {
    let s = Scratch::new("offers");
    let a = blades(&s);
    let offers = |kind: &str, name: &str, text: &str| -> Vec<(String, String)> {
        let spot = Spot::whole(a.schema.kind(kind).unwrap(), name);
        let around = Around {
            row: &|_| None,
            at: 0,
            counts: None,
            most: 3,
        };
        let all = a.words().offers(&a, spot, text, around);
        let all = all.into_iter().take(3);
        all.map(|o| (o.text, o.plain)).collect()
    };
    let own = |all: &[(&str, &str)]| -> Vec<(String, String)> {
        all.iter()
            .map(|(a, b)| ((*a).to_owned(), (*b).to_owned()))
            .collect()
    };
    for (kind, name, text, all) in [
        // The whole word, then those that start so, then those with a word that does.
        (
            "blade",
            "craft",
            "smithing",
            &[("Smithing", "Smithing"), ("Fine Smithing", "Fine Smithing")][..],
        ),
        ("blade", "craft", "lor", &[("Tailoring", "Tailoring")]),
        ("blade", "craft", "wiz", &[]),
        (
            "blade",
            "metal",
            "iron, si",
            &[("Fine Silver", "iron, Fine Silver")],
        ),
        ("blade", "wearer", "lo", &[("Lower Arm", "Lower Arm")]),
        ("blade", "flaming", "y", &[("yes", "yes")]),
        (
            "blade",
            "like",
            "blade",
            &[
                ("Door Blade", "2"),
                ("Door Blade", "3"),
                ("Long Blade", "4"),
            ],
        ),
        ("blade", "like", "4", &[("Long Blade", "4")]),
        (
            "tale",
            "after",
            "end",
            &[("TheEnd", "TheEnd"), ("TheOtherEnd", "TheOtherEnd")],
        ),
        ("blade", "weight", "1", &[]),
    ] {
        assert_eq!(offers(kind, name, text), own(all), "{name}: {text}");
    }
    assert_eq!(offers("blade", "craft", "").len(), 3);
}
