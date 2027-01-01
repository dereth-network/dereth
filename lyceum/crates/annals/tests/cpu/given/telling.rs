//! What is told of a change is so: a place keeps the order of its numbers, what a list names is
//! named, and what a change leaves alone is what it was asked of.

use lyceum_annals::related::{related, Related};
use lyceum_annals::tell::Told;
use lyceum_annals::{Annals, Schema, Sum, What, Work};

use crate::changes::works::{rule, set};
use crate::scratch::Scratch;

use super::reviews::{does, MONTH};

const SCHEMA: &str = r#"{
  "rows": {
    "thing": { "item": "thing {id}", "file": "thing/{id:03}.toml", "key": ["id"],
      "fields": { "id": "int", "name": "text", "price": "float" },
      "lists": { "talk": { "fields": { "when": { "name": "Moment" }, "gift": "int" },
        "lists": { "does": { "fields": { "aim": { "name": "Aim" }, "deed": { "name": "Deed" }, "class": "int", "words": "text" } } } } } },
    "spot": { "item": "spot {guid:#06X}", "file": "landblock/{cell >> 16:04X}.toml", "key": ["guid"],
      "fields": { "guid": "hex", "cell": "hex", "class": "int", "links": { "list": "hex" },
                  "at": { "list": "float", "len": 3 } } }
  },
  "properties": {},
  "enums": { "Moment": { "1": "Greeted", "2": "Given" }, "Deed": { "1": "Say", "2": "Give" },
    "Aim": { "0": "Undef", "1": "Hand" } },
  "meanings": {
    "thing": [
      { "path": "talk[].gift", "names": ["thing {value}"], "when": [{ "field": "when", "is": ["Given"] }] },
      { "path": "talk[].does[].class", "names": ["thing {value}"], "gives": true,
        "when": [{ "field": "deed", "is": ["Give"] }] }
    ],
    "spot": [ { "path": "cell", "names": ["landblock {value >> 16:04X}"] },
              { "path": "class", "names": ["thing {value}"], "gives": true },
              { "path": "links[]", "names": ["spot {value:#06X}"], "gives": true } ]
  },
  "titles": { "thing": ["{name}"], "spot": ["{class:title} in {cell >> 16:04X}"] },
  "given": { "thing": [] },
  "stands": { "spot": { "cell": "cell", "at": "at", "what": "class" } }
}"#;

/// Five things, the fourth of which has something to say when it is given the first; and two rats that a third
/// spot holds together.
fn world() -> (Scratch, Annals) {
    let s = Scratch::new("telling");
    s.put(
        "world.toml",
        &format!("format_version = 1\nname = \"w\"\npacks = [\"base\"]\nlineage = [\"{MONTH}\"]\n"),
    );
    s.put(
        "base/rows.toml",
        r#"
[[thing]]
id = 1
name = "Charm"
price = 1.0
[[thing]]
id = 2
name = "Dagger"
price = 2.0
[[thing]]
id = 3
name = "Agent"
[[thing]]
id = 4
name = "Rat"
talk = [{ when = "Given", gift = 1, does = [{ deed = "Say", words = "Squeak!" }] }]
[[thing]]
id = 5
name = "The rats on the hill have turned gray as ash, so put one of them down"
[[thing.talk]]
when = "Greeted"
does = [{ deed = "Say", words = "The rats on the hill have turned gray as ash. Put one down and come back to me." }]
[[spot]]
guid = 1
cell = 0x00010001
class = 4
at = [3.5, 2.25, 1.0]
[[spot]]
guid = 2
cell = 0x00010001
class = 4
at = [4.0, 5.0, 6.0]
[[spot]]
guid = 3
cell = 0x00010001
class = 3
at = [9.0, 1.0, 5.0]
links = [1, 2]
"#,
    );
    s.put(
        &format!("patches/{MONTH}/patch.toml"),
        &format!("format_version = 1\nid = \"{MONTH}\"\ntitle = \"The Forge\"\ndate = \"2001-01-01\"\nafter = \"\"\npacks = [\"rows\"]\n"),
    );
    s.put(&format!("patches/{MONTH}/packs/rows/rows.toml"), "");
    let schema = Schema::of_text(SCHEMA).unwrap();
    let lineage = lyceum_annals::repository::lineage(&s.path().join("world.toml")).unwrap();
    let a = Annals::open(&lineage, schema, None, &|_| Err("none".into())).unwrap();
    assert!(a.problems.is_empty(), "{:?}", a.problems);
    (s, a)
}

fn told(a: &Annals, w: &Work) -> String {
    Told::of(a, w, &[], &[]).markdown(&lyceum_annals::change::About::default())
}

#[test]
fn a_place_is_told_in_the_order_of_its_numbers_and_as_standing_by_itself() {
    let (_s, a) = world();
    let turns = [
        ("cell", "0x00020001"),
        ("class", "4"),
        ("at", "[65.363, 134.41, 22.0]"),
    ];
    let turns =
        turns.map(|(f, v)| crate::changes::works::turn(f, Some(crate::changes::works::value(v))));
    let make = What::Make {
        item: "spot 0x0009".to_owned(),
        like: None,
        fields: turns.to_vec(),
    };
    let text = told(&a, &does(&a, vec![make]));
    assert!(text.contains("65.363, 134.41, 22"), "{text}");
    assert!(!text.contains("nothing gives"), "{text}");

    let moves = set("spot 0x0001", &[("at", Some("[1.0, 2.25, 3.5]"))]);
    let w = does(&a, vec![moves]);
    let text = told(&a, &w);
    assert!(text.contains("3.5, 2.25, 1 → 1, 2.25, 3.5"), "{text}");
    // Whoever reads the file is told both places, not which numbers one has and the other hasn't.
    let c = &lyceum_annals::Change::of(&a, &w, <_>::default()).came[0];
    assert_eq!(c.was["at"].to_string(), "[3.5, 2.25, 1.0]");
    assert_eq!(c.now["at"].to_string(), "[1.0, 2.25, 3.5]");
    assert!(c.put.is_empty() && c.took.is_empty(), "{c:?}");
}

#[test]
fn what_a_list_names_is_told_by_its_name_and_what_is_given_for_it() {
    let (_s, a) = world();
    let out = What::TakeOut {
        item: "spot 0x0001".to_owned(),
    };
    let links = set("spot 0x0003", &[("links", Some("[2]"))]);
    let text = told(&a, &does(&a, vec![What::Several(vec![out, links])]));
    assert!(
        text.contains("`Links` lost Rat in 0001 (spot 0x0001)"),
        "{text}"
    );

    let talk = "[{ when = 'Given', gift = 1, does = [{ deed = 'Say', words = 'Ah!' }, \
                { aim = 'Undef', deed = 'Give', class = 2 }] }]";
    let w = does(&a, vec![set("thing 3", &[("talk", Some(talk))])]);
    let view = w.over(&a);
    let sum = Sum::of(&view, &w);
    let words = a.words().with(&view);
    let say = lyceum_annals::shapes::Sayer {
        view: &view,
        words: &words,
        marked: false,
    };
    let all: Vec<_> = sum.did.iter().map(|d| d.changed.clone()).collect();
    let alike = lyceum_annals::patterns::Alike {
        kind: lyceum_annals::Read::kind_of(&view, all[0].item),
        at: 1,
        shape: lyceum_annals::patterns::shape(&view, &all[0]),
        which: vec![0],
    };
    let (_, values) = say.brief(&alike, &all, &<_>::default());
    assert_eq!(values, "Talk gained Given: Charm, then Give: Dagger");
    // In the text for others too, which had the entry as it is in a file.
    let text = told(&a, &w);
    assert!(
        text.contains("gained Given: Charm, then Give: Dagger"),
        "{text}"
    );
}

/// What is told of a change of what the rat says when it is given a charm.
fn of_talk(entry: &str) -> String {
    let (_s, a) = world();
    let text = told(
        &a,
        &does(&a, vec![set("thing 4", &[("talk", Some(entry))])]),
    );
    let line = text
        .lines()
        .find(|l| l.starts_with("- ") && l.contains("`Talk`"));
    let line = line.unwrap_or_else(|| panic!("nothing of its talk: {text}"));
    line.split_once("`Talk`").map(|l| l.1.to_owned()).unwrap()
}

#[test]
fn a_talk_that_changed_is_told_by_the_line_that_changed() {
    let entry = |does: &str| format!("[{{ when = 'Given', gift = 1, does = [{does}] }}]");
    let first = "{ deed = 'Say', words = 'Squeak!' }";
    assert_eq!(
        of_talk(&entry("{ deed = 'Say', words = 'Squeak squeak!' }")),
        ": Given: Charm, then Say: “Squeak!” → “Squeak squeak!”"
    );
    assert_eq!(
        of_talk(&entry(&format!("{first}, {{ deed = 'Give', class = 2 }}"))),
        ": Given: Charm gained Give: Dagger"
    );
    assert_eq!(of_talk(&entry("")), ": Given: Charm lost Say: “Squeak!”");
    let other = "{ deed = 'Say', words = 'Eek!' }, { deed = 'Say', words = 'Ah!' }";
    assert_eq!(
        of_talk(&entry(other)),
        ": Given: Charm, then Say: “Squeak!” → “Eek!”; gained Say: “Ah!”"
    );
    // Another answer beside it is one more, and says nothing of the one there was.
    let two = format!(
        "[{{ when = 'Given', gift = 1, does = [{first}] }}, \
         {{ when = 'Greeted', does = [{{ deed = 'Give', class = 2 }}] }}]"
    );
    assert_eq!(of_talk(&two), " gained Greeted, then Give: Dagger");
}

#[test]
fn a_commit_says_what_all_the_changes_did() {
    let (_s, a) = world();
    let message = |all: Vec<What>| {
        let w = does(&a, all);
        Told::of(&a, &w, &[], &[]).message(&lyceum_annals::change::About::default(), None)
    };
    let price = |n: u8| set(&format!("thing {n}"), &[("price", Some("7.5"))]);
    let gone = |n: u8| What::TakeOut {
        item: format!("thing {n}"),
    };
    let one = message(vec![price(1)]);
    assert_eq!(one, "January 2001: Charm (thing 1): `Price`");
    let two = message(vec![price(1), price(2)]);
    assert_eq!(two, "January 2001: Charm and Dagger changed");
    let more = message(vec![price(1), price(2), gone(3), price(4)]);
    assert_eq!(more, "January 2001: Charm, Dagger and 2 more changed");
    let out = message(vec![gone(1), gone(2), gone(3)]);
    assert_eq!(out, "January 2001: Charm, Dagger and Agent removed");
    // Two that are called the same are named once.
    let spot = |n: u8| What::TakeOut {
        item: format!("spot 0x000{n}"),
    };
    let spots = message(vec![spot(1), spot(2)]);
    assert_eq!(spots, "January 2001: Rat in 0001 removed");
}

#[test]
fn long_texts_are_told_where_they_differ() {
    let (_s, a) = world();
    let entry = |end: &str| {
        format!(
            "[{{ when = 'Greeted', does = [{{ deed = 'Say', words = 'The rats on the hill have \
             turned gray as ash. Put one down and come back to me.{end}' }}] }}]"
        )
    };
    let talk = entry(" Now cinders fall, and there are more of them than before.");
    let text = told(
        &a,
        &does(&a, vec![set("thing 5", &[("talk", Some(&talk))])]),
    );
    let said = "`Talk`: Greeted, then Say: “…one down and come back to me.” → “…one down and \
                come back to me. Now cinders fall, and there …”";
    assert!(text.contains(said), "{text}");
    // A field of its own as well.
    let name = "'The rats on the hill have turned gray as ash, so put one of them down twice'";
    let turns = set("thing 5", &[("name", Some(name))]);
    let text = told(&a, &does(&a, vec![turns]));
    assert!(text.contains("of them down” → “…"), "{text}");
}

#[test]
fn a_rule_asked_of_some_things_leaves_no_others_alone() {
    let (_s, a) = world();
    let w = does(
        &a,
        vec![What::Rule(rule(
            "of = 'kind:thing'\nonly = ['thing 1', 'thing 3']\ndo = [{ set = 'price', to = 7.5 }]",
        ))],
    );
    let v = w.over(&a);
    let sum = Sum::of(&v, &w);
    let all = related(&v, &a.refs().with(&v), &w, &sum);
    let left = all.iter().filter(|r| matches!(r, Related::Left { .. }));
    let left: Vec<usize> = left.map(|r| r.items().len()).collect();
    assert_eq!(
        left, [0; 0],
        "it says nothing of the thing it wasn't asked of"
    );
}
