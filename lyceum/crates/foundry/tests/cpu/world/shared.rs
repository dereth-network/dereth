//! Behaviour: none (tooling: what files people share say, read into the world's rows)
//!
//! The files are made up here, in the forms people's own have: EmoteScript, a JSON weenie, a list
//! of emotes as JSON, and the server's SQL.

use lyceum_annals::taken::{File, Remark};
use lyceum_foundry::content::Schema;
use lyceum_foundry::shared::{files, read, Names};
use serde_json::json;
use toml::Value as T;

use crate::common::Fixture;

/// The names of the server's test world, and the few more these files use.
fn schema() -> Schema {
    let mut all: serde_json::Value =
        serde_json::from_str(include_str!("row_sql_pair/schema.json")).expect("the schema");
    let more = json!({
        "EmoteType": { "3": "Give", "5": "Motion", "8": "Say", "10": "Tell", "11": "Turn",
            "14": "CastSpell", "18": "DirectBroadcast", "21": "InqQuest", "22": "StampQuest",
            "62": "AwardNoShareXP", "67": "Goto", "74": "TakeItems", "76": "InqOwnsItems",
            "118": "SetFloatStat" },
        "EmoteCategory": { "5": "HeartBeat", "6": "Give", "7": "Use", "12": "QuestSuccess",
            "13": "QuestFailure", "22": "TestSuccess", "23": "TestFailure", "32": "GotoSet" },
        "Motion": { "268435463": "Wave" },
    });
    for (name, of) in more.as_object().expect("names") {
        let to = &mut all["enums"][name];
        if to.is_null() {
            *to = json!({});
        }
        let of = of.as_object().expect("numbers").clone();
        to.as_object_mut().expect("numbers").extend(of);
    }
    all["meanings"] = json!({ "weenie": [
        { "path": "emote[].action[].motion", "enum": "Motion" },
    ] });
    Schema::read(&all.to_string()).expect("a schema")
}

fn of(name: &str, bytes: &[u8]) -> Result<File, String> {
    let schema = schema();
    let names = Names {
        schema: &schema,
        spell: &|name| (name == "Strength Self I").then_some(2),
    };
    read(&names, name, bytes)
}

fn file(name: &str, text: &str) -> File {
    of(name, text.as_bytes()).unwrap_or_else(|why| panic!("{name}: {why}"))
}

/// The emotes of the only thing in `f`.
fn emotes(f: &File) -> &Vec<T> {
    assert_eq!(f.things.len(), 1, "{f:?}");
    f.things[0].row["emote"].as_array().expect("emotes")
}

fn told(f: &File) -> Vec<String> {
    f.remarks.iter().map(Remark::say).collect()
}

const SCRIPT: &str = "\
Use:
    - TurnToStone
    - Delay: 1, Tell: Hello, and welcome!
    - InqQuest: Errand
        QuestSuccess:
            - Tell: You were here before.
        QuestFailure:
            - Give: Red Apple (4021), 2
            - AwardNoShareXP: 25,000
            - StampQuest: Errand
            - Motion: Wave
            - Goto: bye
GotoSet: bye, Probability: 25%
    - CastSpell: Strength Self I
";

#[test]
fn a_script_is_read_with_its_questions_answered() {
    let f = file("5000 Ada.es", SCRIPT);
    // Nothing is called `TurnToStone`: it is told of, never guessed.
    let told = told(&f);
    assert_eq!(told.len(), 1, "{told:?}");
    assert!(told[0].contains("line 2") && told[0].contains("TurnToStone"));
    assert!(f.remarks[0].left);
    assert_eq!(f.things[0].item.as_deref(), Some("weenie 5000"));
    assert!(!f.things[0].whole);
    let sets = emotes(&f);
    let of = |i: usize, k: &str| sets[i].get(k).cloned();
    let text = |s: &str| Some(T::String(s.to_owned()));
    let categories: Vec<_> = (0..sets.len()).map(|i| of(i, "category")).collect();
    let wanted = ["Use", "QuestSuccess", "QuestFailure", "GotoSet"].map(text);
    assert_eq!(categories, wanted);
    assert_eq!(
        [1, 2].map(|i| of(i, "quest")),
        [text("Errand"), text("Errand")]
    );
    assert_eq!(
        (of(3, "quest"), of(3, "probability")),
        (text("bye"), Some(T::Float(0.25)))
    );
    let action = |i: usize, n: usize| &sets[i]["action"][n];
    let hello = action(0, 0);
    assert_eq!(hello["message"].as_str(), Some("Hello, and welcome!"));
    assert_eq!(hello["delay"].as_float(), Some(1.0));
    let give = action(2, 0);
    let number = |v: &T, k: &str| v[k].as_integer();
    assert_eq!(number(give, "weenie_class_id"), Some(4021));
    assert_eq!(number(give, "stack_size"), Some(2));
    assert_eq!(number(action(2, 1), "amount_64"), Some(25_000));
    assert_eq!(number(action(2, 3), "motion"), Some(268_435_463));
    assert_eq!(number(action(3, 0), "spell_id"), Some(2));
}

#[test]
fn a_question_without_a_name_is_given_one_its_answers_have_too() {
    let text =
        "Use:\n    - InqOwnsItems: 273, 5\n        TestSuccess:\n            - Say: Rich!\n    \
                - InqOwnsItems: 273, 9\n        TestSuccess:\n            - Say: Richer!\n";
    let f = file("7.es", text);
    let sets = emotes(&f);
    let asked: Vec<_> = (sets[0]["action"].as_array().expect("actions").iter())
        .map(|a| a["message"].as_str().expect("a name").to_owned())
        .collect();
    assert_ne!(asked[0], asked[1]);
    let answered: Vec<_> = sets[1..].iter().map(|s| s["quest"].as_str()).collect();
    assert_eq!(answered, [Some(&*asked[0]), Some(&*asked[1])]);
    assert_eq!(f.things[0].named, asked);
}

#[test]
fn what_a_script_says_that_cant_be_read_is_told_and_not_guessed() {
    let text =
        "Use:\n    - Turn: 90\n    - SetFloatStat: 5, 2.0\n    - CastSpell: No Such Spell\n    \
                - Dance: wildly\n        TestSuccess:\n            - Say: lost\n    - Say: kept\n";
    let f = file("7.es", text);
    let sets = emotes(&f);
    assert_eq!(sets.len(), 1);
    assert_eq!(sets[0]["action"].as_array().map(Vec::len), Some(1));
    let left: Vec<usize> = f
        .remarks
        .iter()
        .filter(|r| r.left)
        .map(|r| r.line)
        .collect();
    assert_eq!(left, [2, 3, 4, 5], "{:?}", told(&f));
    assert!(told(&f)[3].contains("2 lines under it"), "{:?}", told(&f));
}

#[test]
fn a_script_whose_name_has_no_number_is_for_a_thing_to_be_named() {
    let f = file("Ada says hello.es", "Use:\n    - Say: Hello\n");
    assert_eq!(f.things[0].item, None);
}

#[test]
fn a_json_weenie_becomes_a_whole_row() {
    let weenie = json!({
        "wcid": 5000, "weenieType": 1,
        "intStats": [{ "key": 1, "value": 128 }],
        "stringStats": [{ "key": 1, "value": "Ada's Apple" }],
        "emoteTable": [{ "key": 7, "value": [{ "category": 7, "probability": 1, "emotes": [
            { "type": 8, "delay": 0, "extent": 1, "msg": "Crunch" },
            { "type": 3, "delay": 0, "extent": 1 },
        ] }] }],
        "somethingElse": 3,
    });
    let f = file("5000.json", &weenie.to_string());
    let t = &f.things[0];
    assert_eq!((t.item.as_deref(), t.whole), (Some("weenie 5000"), true));
    assert_eq!(t.row["string"]["Name"].as_str(), Some("Ada's Apple"));
    let class = t.unsaid["class_name"].as_ref().and_then(T::as_str);
    assert_eq!(class, Some("ace5000-adasapple"));
    assert_eq!(
        emotes(&f)[0]["action"][0]["message"].as_str(),
        Some("Crunch")
    );
    // A field nobody knows is left out; a gift that isn't said is taken and told of.
    let told: Vec<(bool, String)> = f.remarks.iter().map(|r| (r.left, r.say())).collect();
    assert_eq!(told.len(), 2, "{told:?}");
    assert!(told.iter().any(|t| t.0 && t.1.contains("somethingElse")));
    assert!(told.iter().any(|t| !t.0 && t.1.contains("Give")));
}

#[test]
fn a_list_of_emotes_as_json_says_what_its_script_does() {
    let script = file("7.es", "Use:\n    - Say: Hello\n    - Give: 273\n");
    let list = json!([{ "category": 7, "probability": 1.0, "emotes": [
        { "type": 8, "delay": 0.0, "extent": 1.0, "msg": "Hello" },
        { "type": 3, "delay": 0.0, "extent": 1.0, "classID": 273 },
    ] }]);
    let list = file("7.json", &list.to_string());
    assert_eq!(list.remarks, []);
    assert_eq!(list.things[0].row, script.things[0].row);
    assert_eq!(list.things[0].item, script.things[0].item);
}

#[test]
fn sql_is_read_and_what_isnt_a_row_of_it_is_told() {
    let sql = include_str!("row_sql_pair/weenie-300.sql");
    let f = file("300.sql", sql);
    let t = &f.things[0];
    assert_eq!((t.item.as_deref(), t.whole), (Some("weenie 300"), true));
    assert_eq!(told(&f), Vec::<String>::new());
    let more = format!("{sql}\nINSERT INTO `event` (`name`) VALUES ('x');\n");
    let more = file("300.sql", &more);
    assert_eq!(more.things, f.things);
    assert!(told(&more)[0].contains("event"), "{:?}", told(&more));
    // Emotes without their weenie aren't one.
    let part = "INSERT INTO `weenie_properties_emote` (`object_Id`, `category`) VALUES (7, 7);";
    assert!(of("7.sql", part.as_bytes()).is_err());
}

#[test]
fn a_file_windows_wrote_wide_is_read_as_any_other() {
    let plain = file("7.es", "Use:\n    - Say: Grüße\n");
    let wide: Vec<u8> = [0xFF, 0xFE]
        .into_iter()
        .chain(
            "Use:\r\n    - Say: Grüße\r\n"
                .encode_utf16()
                .flat_map(u16::to_le_bytes),
        )
        .collect();
    assert_eq!(of("7.es", &wide).expect("it is read"), plain);
}

#[test]
fn files_of_no_use_say_why() {
    for (name, text) in [
        ("a.txt", "Use:"),
        ("a.json", "{"),
        ("a.json", "{\"key\": 1}"),
        ("a.json", "[1, 2]"),
        ("a.sql", ""),
        ("a.es", "\0\0"),
    ] {
        let why = of(name, text.as_bytes()).expect_err(name);
        assert!(!why.is_empty(), "{name}: {text}");
    }
}

#[test]
fn a_folder_stands_for_the_files_in_it() {
    let fixture = Fixture::new("shared");
    let (a, b) = (
        fixture.write("given/a/2.SQL", ""),
        fixture.write("given/b.es", ""),
    );
    fixture.write("given/a/notes.txt", "");
    let all = files(&[fixture.path().join("given")]).expect("the files");
    assert_eq!(all, [a, b]);
}

/// A file somebody wrote by hand may leave out anything: what it lacks is told.
#[test]
fn a_json_weenie_whose_entries_lack_their_keys_is_read() {
    let empty = json!([{}]);
    let weenie = json!({
        "wcid": 5000, "weenieType": 1,
        "intStats": empty, "skills": empty, "spellbook": [{}, { "value": {} }, { "key": 1 }],
        "body": { "body_part_table": [{}, { "key": 1 }] },
        "generatorTable": [{}, { "wcid": 7 }], "createList": empty,
        "pageDataList": { "pages": empty },
        "emoteTable": [{}, { "key": 7, "value": [{}] }],
    });
    let f = file("5000.json", &weenie.to_string());
    let told = told(&f).join("\n");
    for of in ["intStats", "skills", "spellbook", "body"] {
        assert!(told.contains(of), "{of}: {told}");
    }
}
