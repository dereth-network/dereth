//! Words changed wherever someone says them, however deep in what they do.

use lyceum_annals::repository::lineage;
use lyceum_annals::{script, Annals, Read, Schema, Work};

use crate::scratch::Scratch;

const SCHEMA: &str = r#"{
  "rows": {
    "person": { "item": "person {id}", "file": "person/{id:03}.toml", "key": ["id"],
      "fields": { "id": "int", "name": "text", "calls": { "list": "text" } },
      "lists": { "talk": { "fields": { "when": { "name": "Moment" }, "quest": "text" },
        "lists": { "does": { "fields": { "deed": { "name": "Deed" }, "words": "text" } } } } } }
  },
  "meanings": { "person": [
    { "path": "talk[].quest", "names": ["person {value}"], "loose": true },
    { "path": "talk[].does[].words", "names": ["person {value}"], "loose": true,
      "when": [{ "field": "deed", "is": ["Recieve"] }] }] },
  "enums": { "Moment": { "1": "Given" }, "Deed": { "1": "Say", "2": "Recieve" } },
  "titles": { "person": ["{name}"] }
}"#;

const ROWS: &str = r#"
[[person]]
id = 1
name = "Recieve"
calls = ["recieve", "take"]
talk = [
  { when = "Given", quest = "recieve", does = [
    { deed = "Say", words = "You recieve a coin. Do recieve it." }, { deed = "Recieve", words = "Do recieve" }] },
  { when = "Given", does = [{ deed = "Say", words = "Good day." }] },
]
[[person]]
id = 2
name = "Mute"
"#;

fn world(s: &Scratch) -> Annals {
    s.put("base/pack.toml", "name = \"base\"\nformat_version = 1\n");
    s.put("base/rows.toml", ROWS);
    let world = "format_version = 1\nname = \"toy\"\npacks = [\"base\"]\nlineage = []\n";
    s.put("world.toml", world);
    let schema = Schema::of_text(SCHEMA).unwrap();
    let lineage = lineage(&s.path().join("world.toml")).unwrap();
    Annals::open(&lineage, schema, None, &|_| Err("none".into())).unwrap()
}

/// What the field `field` of the first person is after the line `line` for everyone.
fn after(a: &Annals, line: &str, field: &str) -> Result<String, String> {
    let mut work = Work::by("someone");
    let text = format!("# Spelling\nfor kind:person\n{line}\n");
    script::add(a, &mut work, Some(0), &text).map_err(|e| format!("{e:?}"))?;
    let view = work.over(a);
    let state = view.state(view.item("person 1").unwrap(), 0);
    let v = state.get(view.name_id(field).unwrap()).unwrap().value;
    Ok(view.value(v).to_toml().to_string())
}

#[test]
fn a_word_is_another_in_everything_someone_says_and_nowhere_else() {
    let s = Scratch::new("speech");
    let a = world(&s);
    let talk = after(&a, "Talk: recieve -> receive", "talk").unwrap();
    assert!(
        talk.contains("You receive a coin. Do receive it."),
        "{talk}"
    );
    // What only names something is no word anybody hears.
    assert!(talk.contains("quest = \"recieve\""), "{talk}");
    assert!(talk.contains("words = \"Do recieve\""), "{talk}");
    // What is done is a word of the game, not of a text; and other texts aren't talk.
    assert!(
        talk.contains("\"Recieve\"") && talk.contains("Good day."),
        "{talk}"
    );
    let name = after(&a, "Talk: recieve -> receive", "name").unwrap();
    assert_eq!(name, "\"Recieve\"");
    // One part of it alone, which can be a name when that is what is said, and a list of plain texts, whose entries they are.
    let talk = after(&a, "Talk.Quest: recieve becomes receive", "talk").unwrap();
    assert!(talk.contains("quest = \"receive\"") && talk.contains("You recieve a coin"));
    let calls = after(&a, "Calls: recieve -> receive", "calls").unwrap();
    assert_eq!(calls, "[\"receive\", \"take\"]");
}
