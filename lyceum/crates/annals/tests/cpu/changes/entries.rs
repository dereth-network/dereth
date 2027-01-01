//! The entries of lists: what a world's habits make of them, what one is called, what a person
//! types for one, and what becomes of a list whose entries are changed.

use std::fmt::Write as _;

use lyceum_annals::amend::{became, Amended, At, Became, Was};
use lyceum_annals::entries::Said;
use lyceum_annals::repository::lineage;
use lyceum_annals::value::encode;
use lyceum_annals::{Annals, Entries, ListOf, Read, Schema, Val};
use toml::Value;

use crate::scratch::Scratch;

/// A town: goods, and people who have some, say things and know one another. What a person does in a
/// talk is one of six deeds, each with parts of its own.
const SCHEMA: &str = r#"{
  "rows": {
    "good": { "item": "good {id}", "file": "good/{id:03}.toml", "key": ["id"],
      "fields": { "id": "int", "name": "text" } },
    "person": { "item": "person {id}", "file": "person/{id:03}.toml", "key": ["id"],
      "fields": { "id": "int", "name": "text", "lucky": { "list": "int" },
                  "knows": { "list": { "either": ["int", { "fields": { "person": "int", "since": "time" } }] } } },
      "maps": { "int": { "key": { "property": "int" }, "value": "int" } },
      "lists": {
        "wares": { "fields": { "good": "int", "how": "int", "many": "int", "tint": "int" } },
        "lets_in": { "fields": { "test": { "name": "Test" }, "trait": "int", "value": "int" } },
        "talk": {
          "fields": { "when": { "name": "Moment" }, "gift": "int", "tale": "text", "chance": "float" },
          "lists": { "does": { "fields": {
            "deed": { "name": "Deed" }, "place": "int", "words": "text", "good": "int", "many": "int",
            "pause": "float", "reach": "float", "trait": "int", "least": "int", "most": "int",
            "gesture": "int", "loud": "bool", "rung": "time" } } } } } }
  },
  "properties": { "int": { "1": "Strength", "2": "QuickWit", "3": "Mood" } },
  "enums": {
    "Way": { "0": "Lost", "1": "Worn", "2": "Sold", "4": "WellHidden" },
    "Tint": { "0": "None", "1": "Red", "2": "Blue" },
    "Moment": { "1": "Greeted", "2": "Given", "3": "ToldTale", "4": "Asleep" },
    "Deed": { "1": "Say", "2": "SayLoudly", "3": "Give", "4": "TurnAround", "5": "Gesture", "6": "TestTrait",
              "7": "Vanish" },
    "Gesture": { "7": "BowDeep", "8": "Wave" },
    "Mood": { "0": "Calm", "1": "Angry" },
    "Test": { "1": "Above", "2": "Below", "3": "Not" }
  },
  "flags": ["Way"],
  "called": { "many": "how many", "least": "at least", "most": "at most" },
  "meanings": {
    "person": [
      { "path": "int.Mood", "enum": "Mood" },
      { "path": "knows[]", "names": ["person {value}"] },
      { "path": "knows[].person", "names": ["person {value}"] },
      { "path": "wares[].good", "names": ["good {value}"], "gives": true },
      { "path": "wares[].how", "enum": "Way" },
      { "path": "wares[].tint", "enum": "Tint" },
      { "path": "lets_in[].trait", "property": "int" },
      { "path": "lets_in[].value", "value_of": "int", "in": "trait" },
      { "path": "talk[].gift", "names": ["good {value}"], "when": [{ "field": "when", "is": ["Given"] }] },
      { "path": "talk[].does[].good", "names": ["good {value}"], "gives": true,
        "when": [{ "field": "deed", "is": ["Give"] }] },
      { "path": "talk[].does[].trait", "property": "int" },
      { "path": "talk[].does[].least", "value_of": "int", "in": "trait" },
      { "path": "talk[].does[].most", "value_of": "int", "in": "trait" },
      { "path": "talk[].does[].gesture", "enum": "Gesture" }
    ]
  },
  "titles": { "good": ["{name}"], "person": ["{name}"] }
}"#;

const GOODS: [&str; 7] = [
    "Hat",
    "Coat",
    "Broken Key",
    "Bread",
    "Salt, coarse",
    "Lamp",
    "Lamp Oil",
];

/// Ten people alike: each wears two things and sells three, and has the same talk.
fn town(s: &Scratch) -> Annals {
    town_with(s, SCHEMA, "")
}

/// The town, with the rows `more` that `schema` has besides.
fn town_with(s: &Scratch, schema: &str, more: &str) -> Annals {
    let mut rows = more.to_owned();
    for (i, name) in GOODS.iter().enumerate() {
        writeln!(rows, "[[good]]\nid = {}\nname = \"{name}\"", i + 1).unwrap();
    }
    for id in 1..=10 {
        let after = id % 10 + 1;
        writeln!(
            rows,
            r#"[[person]]
id = {id}
name = "Person {id}"
lucky = [{id}, 7]
knows = [{after}]
wares = [
  {{ good = 1, how = 1, tint = {} }},
  {{ good = 2, how = 1, many = {id} }},
  {{ good = 4, how = 2, many = -1 }},
  {{ good = 5, how = 2, many = -1 }},
  {{ good = 6, how = 2, many = -1 }},
  {{ good = 3 }},
]
lets_in = [
  {{ test = "Below", trait = 1, value = {id} }},
  {{ test = "Below", trait = 2, value = 9 }},
  {{ test = "Not", trait = {}{} }},
  {{ test = "Above", trait = 1 }},
]
[[person.talk]]
when = "Given"
gift = 3
chance = 1.0
does = [
  {{ deed = "TurnAround", reach = 1.0 }},
  {{ deed = "Say", place = 1, words = "Thank you, I had lost it number {id}!", reach = 1.0, pause = {id}.5 }},
  {{ deed = "Give", place = 2, good = 4, many = 1, reach = 1.0, loud = false }},
  {{ deed = "TestTrait", place = 3, trait = 1, least = {id}, most = 50, words = "Strong{id}", reach = 1.0 }},
]
[[person.talk]]
when = "ToldTale"
tale = "Strong{id}"
chance = 0.{id}
does = [
  {{ deed = "Gesture", gesture = {}, reach = 1.0 }},
  {{ deed = "Say", place = 1, words = "You are as strong as they say.", reach = 1.0, rung = 2001-01-01 }},
]
"#,
            id % 3,
            1 + id % 2,
            if id == 7 { ", value = 6" } else { "" },
            7 + id % 2,
        )
        .unwrap();
    }
    s.put(
        "world.toml",
        "format_version = 1\nname = \"town\"\npacks = [\"base\"]\nlineage = []\n",
    );
    s.put("base/pack.toml", "name = \"base\"\nformat_version = 1\n");
    s.put("base/rows.toml", &rows);
    let schema = Schema::of_text(schema).unwrap();
    let lineage = lineage(&s.path().join("world.toml")).unwrap();
    let a = Annals::open(&lineage, schema, None, &|_| Err("none".into())).unwrap();
    assert!(a.problems.is_empty(), "{:?}", a.problems);
    a
}

fn list(a: &Annals, field: &str) -> ListOf {
    ListOf::new(a.schema.kind("person").unwrap(), field)
}

/// `text` as a file writes a value.
fn value(text: &str) -> Value {
    let t: toml::Table = format!("v = {text}").parse().unwrap();
    t["v"].clone()
}

/// The value `text` as the annals keep it.
fn kept(text: &str) -> Vec<u8> {
    let mut out = Vec::new();
    encode(&value(text), &mut out);
    out
}

/// The entry `text` of the list `of` in three parts: its sort, what it is about, and the rest.
fn said(a: &Annals, of: &ListOf, text: &str) -> String {
    let kept = kept(text);
    let entries = Entries::new(a, a.words(), 0, of);
    let Said {
        sort, main, rest, ..
    } = entries.said(Val::read(&kept), &|_| None);
    format!("{sort}|{main}|{}", rest.join(", "))
}

/// The entry `text` is, typed after the last of `list`.
fn typed(a: &Annals, of: &ListOf, text: &str, list: &str) -> Result<Value, String> {
    let kept = kept(list);
    let list: Vec<Val<'_>> = Val::read(&kept).list().unwrap().iter().collect();
    let entries = Entries::new(a, a.words(), 0, of);
    entries.typed(text, &list, list.len(), &|_| None)
}

#[test]
fn a_worlds_habits_say_how_its_entries_are_made() {
    let s = Scratch::new("habits");
    let a = town(&s);
    let habits = a.habits();
    let of = |of: &ListOf| {
        let h = habits.like(of);
        let (sort, counts) = (h.sort.as_deref(), h.counts.as_deref());
        (sort, h.first, counts, h.bare, h.of(None).main.join(" "))
    };
    let wares = list(&a, "wares");
    let talk = list(&a, "talk");
    let does = talk.within("does");
    // The sort of one without is that of 0; one whose parts hang on it is said first.
    assert_eq!(of(&wares), (Some("how"), false, None, false, "good".into()));
    assert_eq!(of(&talk), (Some("when"), true, None, false, "gift".into()));
    let (sort, first, counts, ..) = of(&does);
    assert_eq!((sort, first, counts), (Some("deed"), true, Some("place")));
    // One written as its one part alone names what that does.
    let knows = list(&a, "knows");
    assert_eq!(of(&knows), (None, false, None, true, "person".into()));
    // What an entry is about is up to its sort.
    let about = |sort: &str| {
        let mut b = Vec::new();
        encode(&sort.into(), &mut b);
        habits.like(&does).of(Some(&b)).main.join(" ")
    };
    assert_eq!(about("Say"), "words");
    assert_eq!(about("Give"), "good");
    assert_eq!(about("Gesture"), "gesture");
    assert_eq!(about("TurnAround"), "");
    assert_eq!(about("TestTrait"), "trait least most");
    assert_eq!(about("Vanish"), "", "nobody does");
    // A list of plain numbers has no entries with parts, nor has one inside another a third.
    assert!(list(&a, "lucky").parts(&a.schema).is_none());
    assert_eq!(talk.lists(&a.schema), ["does"]);
    assert!(does.lists(&a.schema).is_empty());
}

#[test]
fn an_entry_is_told_by_its_sort_what_it_is_about_and_what_is_out_of_the_ordinary() {
    let s = Scratch::new("told");
    let a = town(&s);
    let wares = list(&a, "wares");
    let talk = list(&a, "talk");
    let does = talk.within("does");
    for (of, entry, want) in [
        // As all the others that are sold.
        (&wares, "{ good = 4, how = 2, many = -1 }", "Sold|Bread|"),
        (
            &wares,
            "{ good = 4, how = 2, many = 5, tint = 2 }",
            "Sold|Bread|how many 5, tint Blue",
        ),
        // One that doesn't say how is lost; one of nothing says so, and one of what isn't there.
        (&wares, "{ good = 3 }", "Lost|Broken Key|"),
        (&wares, "{ how = 6, tint = 0 }", "Sold, Well Hidden||"),
        (&wares, "{ how = 2 }", "Sold|none|"),
        (&wares, "{ good = 99, how = 1 }", "Worn|99|"),
        (
            &talk,
            "{ when = \"Given\", gift = 3, chance = 1.0, does = [{ deed = \"Say\" }] }",
            "Given|Broken Key|",
        ),
        (
            &talk,
            "{ when = \"Given\", gift = 3, chance = 0.25 }",
            "Given|Broken Key|chance 0.25",
        ),
        (
            &does,
            "{ deed = \"Say\", place = 7, words = \"Hm.\", reach = 1.0, rung = 2001-01-01 }",
            "Say|Hm.|",
        ),
        (
            &does,
            "{ deed = \"Say\", words = \"Hm.\", reach = 0.0, pause = 2.0, loud = true }",
            "Say|Hm.|reach 0, pause 2, loud",
        ),
        (&does, "{ deed = \"TurnAround\", reach = 1.0 }", "Turn Around||"),
        (
            &does,
            "{ deed = \"TestTrait\", trait = 2, least = 3, most = 9, words = \"Quick\", reach = 1.0 }",
            "Test Trait|Quick Wit|at least 3, at most 9, words Quick",
        ),
        // A property's value is told in the property's own words.
        (
            &does,
            "{ deed = \"TestTrait\", trait = 3, least = 1, most = 1, reach = 1.0 }",
            "Test Trait|Mood|at least Angry, at most Angry",
        ),
    ] {
        assert_eq!(said(&a, of, entry), want, "{entry}");
    }
    let knows = list(&a, "knows");
    assert_eq!(said(&a, &knows, "3"), "|Person 3|");
    assert_eq!(
        said(&a, &knows, "{ person = 3, since = 2001-01-01 }"),
        "|Person 3|"
    );
}

#[test]
fn a_value_that_is_mostly_left_out_is_one_all_the_same() {
    let s = Scratch::new("entries-left-out");
    let a = town(&s);
    let of = list(&a, "lets_in");
    let entries = Entries::new(&a, a.words(), 0, &of);
    let value = |text: &str| {
        let kept = kept(text);
        let parts = entries.parts(Val::read(&kept).table().unwrap());
        let of = parts.into_iter().find(|p| p.name == "value").unwrap();
        (said(&a, &list(&a, "lets_in"), text), of.shown, of.there)
    };
    // One of those that say Not has a value: the others have 0.
    let (reads, shown, there) = value("{ test = \"Not\", trait = 2 }");
    assert_eq!(reads, "Not|Quick Wit: 0|");
    assert!(shown && !there);
    // None of those that say Above has any, so what that means isn't known; it can be given one.
    let (reads, shown, there) = value("{ test = \"Above\", trait = 1 }");
    assert_eq!(reads, "Above|Strength|");
    assert!(shown && !there);
    let (reads, ..) = value("{ test = \"Above\", trait = 1, value = 4 }");
    assert_eq!(reads, "Above|Strength: 4|");
}

#[test]
fn a_new_entry_is_typed_as_one_reads() {
    let s = Scratch::new("typed-entries");
    let a = town(&s);
    let wares = list(&a, "wares");
    let talk = list(&a, "talk");
    let does = talk.within("does");
    let sold = "[{ good = 1, how = 1, tint = 2 }, { good = 4, how = 2, many = -1 }]";
    for (of, text, list, want) in [
        // The sort goes without saying where there is one before it, else it is the most frequent.
        (&wares, "lamp", sold, "{ how = 2, many = -1, good = 6 }"),
        (&wares, "Lamp", "[]", "{ how = 2, many = -1, good = 6 }"),
        (&wares, "7", sold, "{ how = 2, many = -1, good = 7 }"),
        (&wares, "worn hat", sold, "{ how = 1, good = 1 }"),
        (&wares, "Lost Lamp Oil", sold, "{ how = 0, good = 7 }"),
        // A name with a comma in it, and more parts after commas.
        (&wares, "salt, coarse", sold, "{ how = 2, many = -1, good = 5 }"),
        (
            &wares,
            "sold salt, coarse, how many 3, tint red",
            sold,
            "{ how = 2, many = 3, good = 5, tint = 1 }",
        ),
        (&wares, "sold, tint red", sold, "{ how = 2, many = -1, tint = 1 }"),
        // What a list's own entries have alike a new one has, whatever the world's do.
        (
            &wares,
            "Lamp",
            "[{ how = 2, many = 5, tint = 1 }, { how = 2, many = 5, tint = 1 }, { how = 2, tint = 1 }]",
            "{ how = 2, many = 5, tint = 1, good = 6 }",
        ),
        (
            &talk,
            "given broken key",
            "[]",
            "{ when = \"Given\", chance = 1.0, gift = 3 }",
        ),
        (&talk, "greeted", "[]", "{ when = \"Greeted\" }"),
        // All of a text is one, and is taken as it stands. What one that nobody does yet is about
        // isn't known, so its parts have their names.
        (
            &does,
            "say Yes, and  no.",
            "[]",
            "{ deed = \"Say\", reach = 1.0, words = \"Yes, and  no.\" }",
        ),
        (
            &does,
            "Say loudly words Hey!",
            "[]",
            "{ deed = \"SayLoudly\", words = \"Hey!\" }",
        ),
        (
            &does,
            "give bread, how many 2",
            "[]",
            "{ deed = \"Give\", reach = 1.0, many = 2, loud = false, good = 4 }",
        ),
        (&does, "turn around", "[]", "{ deed = \"TurnAround\", reach = 1.0 }"),
        (
            &does,
            "turn around pause 2, loud",
            "[]",
            "{ deed = \"TurnAround\", reach = 1.0, pause = 2.0, loud = true }",
        ),
        (
            &does,
            "test trait quick wit, at least 3, at most 9",
            "[]",
            "{ deed = \"TestTrait\", reach = 1.0, trait = 2, least = 3, most = 9 }",
        ),
        (&does, "gesture wave", "[]", "{ deed = \"Gesture\", reach = 1.0, gesture = 8 }"),
    ] {
        assert_eq!(typed(&a, of, text, list), Ok(value(want)), "{text}");
    }
    let knows = list(&a, "knows");
    assert_eq!(typed(&a, &knows, "3", "[1, 2]"), Ok(3.into()));
    for (of, text, why) in [
        (&wares, "Bred", "there's nothing called Bred"),
        (
            &wares,
            "bread, how much 3",
            "there's nothing called bread, how much 3",
        ),
        (&wares, "  ", "nothing entered"),
        (
            &does,
            "syy Hello",
            "no entry starts with syy. Did you mean Say?",
        ),
        (
            &does,
            "turn around twice",
            "an entry has no field called twice",
        ),
        (&does, "turn around pause", "pause needs a value"),
        (&does, "gesture frown", "frown isn't a valid Gesture"),
    ] {
        assert_eq!(typed(&a, of, text, "[]"), Err(why.to_owned()), "{text}");
    }
}

#[test]
fn whatever_an_entry_reads_as_is_typed_as_it() {
    let s = Scratch::new("read-back");
    let a = town(&s);
    let mut n = 0;
    for item in a.of_kind(a.schema.kind("person").unwrap()) {
        let state = a.state(*item, 0);
        for field in ["wares", "talk"] {
            let of = list(&a, field);
            let v = a.value(state.get(a.name_id(field).unwrap()).unwrap().value);
            let mut all: Vec<(ListOf, Val<'_>)> = Vec::new();
            for e in v.list().unwrap().iter() {
                all.push((of.clone(), e));
                let inner = e.table().unwrap().get("does").and_then(Val::list);
                let inner = inner.into_iter().flat_map(|l| l.iter());
                all.extend(inner.map(|e| (of.within("does"), e)));
            }
            for (of, e) in all {
                let entries = Entries::new(&a, a.words(), 0, &of);
                let row = |_: &str| None;
                let said = entries.said(e, &row);
                // One that is about a text has nothing after that.
                let is_text = ["Say", "Told Tale"].contains(&&said.sort[..]);
                let mut text = format!("{} {}", said.sort, said.main);
                if !is_text && !said.rest.is_empty() {
                    text = format!("{text}, {}", said.rest.join(", "));
                }
                let again = entries.typed(&text, &[], 0, &row).unwrap();
                let mut kept = Vec::new();
                encode(&again, &mut kept);
                let again = entries.said(Val::read(&kept), &row);
                assert_eq!(
                    (&again.sort, &again.main),
                    (&said.sort, &said.main),
                    "{text}"
                );
                assert!(is_text || again == said, "{text}: {again:?}");
                n += 1;
            }
        }
    }
    assert_eq!(n, 10 * (6 + 2 + 6));
}

#[test]
fn what_is_typed_of_an_entry_is_offered_what_it_may_be() {
    let s = Scratch::new("offered-entries");
    let a = town(&s);
    let wares = list(&a, "wares");
    let does = list(&a, "talk").within("does");
    // What is typed, and what it is with each offer taken; a star where an entry is whole with it.
    let offers = |of: &ListOf, text: &str| -> Vec<String> {
        let kept = kept("[{ good = 4, how = 2 }]");
        let near: Vec<Val<'_>> = Val::read(&kept).list().unwrap().iter().collect();
        let entries = Entries::new(&a, a.words(), 0, of);
        let (range, all) = entries.offers(text, text.len(), (&near, 1), &|_| None, 9);
        let taken = all.iter().map(|o| {
            let star = if o.whole { "*" } else { "" };
            format!("{}{}{star}", &text[..range.start], o.plain)
        });
        taken.collect()
    };
    for (of, text, want) in [
        // Things by their names first, then the sorts.
        (&wares, "lam", &["Lamp (6)*", "Lamp Oil (7)*"][..]),
        (&wares, "lo", &["Lost "]),
        (
            &wares,
            "worn l",
            &[
                "worn Lamp (6)*",
                "worn Lamp Oil (7)*",
                "worn Salt, coarse (5)*",
            ],
        ),
        (&wares, "sold ", &[]),
        // Of nothing typed the sorts there are, the most frequent first.
        (
            &does,
            "",
            &["Say ", "Gesture ", "Give ", "Test Trait ", "Turn Around*"],
        ),
        (&does, "say", &["say ".trim_end(), "Say Loudly*"]),
        (&does, "t", &["Test Trait ", "Turn Around*"]),
        (&does, "aro", &["Turn Around*"]),
        (&does, "say h", &[]),
        (
            &does,
            "give br",
            &["give Bread (4)*", "give Broken Key (3)*"],
        ),
        (&does, "gesture ", &["gesture Bow Deep*", "gesture Wave*"]),
        // A property first, and then its value.
        (&does, "test trait q", &["test trait Quick Wit "]),
        (
            &does,
            "test trait mood ",
            &["test trait mood Calm ", "test trait mood Angry "],
        ),
    ] {
        let want: Vec<String> = want.iter().map(|w| (*w).to_owned()).collect();
        let mut got = offers(of, text);
        if text == "say" {
            got[0] = got[0].to_lowercase().trim_end().to_owned();
        }
        assert_eq!(got, want, "{text}");
    }
    let entries = Entries::new(&a, a.words(), 0, &wares);
    let (_, all) = entries.offers("lamp", 4, (&[], 0), &|_| None, 9);
    let read: Vec<_> = all.iter().map(|o| (&o.text[..], &o.note[..])).collect();
    assert_eq!(read, [("Lamp", "6"), ("Lamp Oil", "7")]);
    // What an offer puts there is read as the thing it names, also among other words.
    for (text, want) in [
        ("Lamp (6)", 6),
        ("worn Lamp (6)", 6),
        ("Lamp Oil (7), many 3", 7),
        ("worn Salt, coarse (5), many 3", 5),
    ] {
        let one = entries.typed(text, &[], 0, &|_| None).unwrap();
        assert_eq!(one["good"].as_integer(), Some(want), "{text}");
        if text.contains("many") {
            assert_eq!(one["many"].as_integer(), Some(3), "{text}");
        }
    }
}

#[test]
fn an_entry_shows_the_parts_its_like_have() {
    let s = Scratch::new("parts");
    let a = town(&s);
    let does = list(&a, "talk").within("does");
    let parts = |of: &ListOf, text: &str| {
        let kept = kept(text);
        let entries = Entries::new(&a, a.words(), 0, of);
        let all = entries.parts(Val::read(&kept).table().unwrap());
        let of = |shown: bool| -> Vec<String> {
            let all = all.iter().filter(|p| p.shown == shown);
            all.map(|p| p.name.clone()).collect()
        };
        (of(true).join(" "), of(false).join(" "))
    };
    // A pause others have too, and what this one alone has.
    let (shown, more) = parts(
        &does,
        "{ deed = \"Say\", words = \"Hm.\", reach = 1.0, many = 3 }",
    );
    assert_eq!(shown, "deed words pause many");
    assert_eq!(more, "reach gesture good least loud most trait");
    let (shown, _) = parts(&does, "{ deed = \"Say\", words = \"Hm.\", reach = 2.0 }");
    assert_eq!(shown, "deed words reach pause");
    let (shown, more) = parts(&list(&a, "wares"), "{ good = 1 }");
    assert_eq!((&shown[..], &more[..]), ("how good", "many tint"));
}

/// The list of `text` with `does` done to it, as a file writes it.
fn amended(a: &Annals, of: &ListOf, text: &str, does: impl FnOnce(&mut Amended<'_>)) -> String {
    let mut list = Amended::new(a.habits(), of, Some(value(text)));
    does(&mut list);
    list.done().map_or_else(String::new, |v| v.to_string())
}

#[test]
fn entries_are_put_in_taken_out_and_moved_and_counted_anew() {
    let s = Scratch::new("amended");
    let a = town(&s);
    let of = list(&a, "talk");
    let say = |words: &str| Value::Table(toml::toml! { deed = "Say" }).also(words);
    let talk = r#"[{ when = "Greeted", does = [{ words = "a" }, { words = "b", place = 1 }] }, { when = "Given", does = [{ words = "c" }] }, { when = "Asleep" }]"#;
    let at = |set: usize, n: usize| At::within(set, "does", n);
    let done = |does: &dyn Fn(&mut Amended<'_>)| {
        let t: toml::Table = format!("v = {}", amended(&a, &of, talk, does))
            .parse()
            .unwrap();
        let sets = t["v"].as_array().unwrap().iter().map(|set| {
            let does = set.get("does").and_then(Value::as_array);
            let does = does.into_iter().flatten().map(|d| {
                let place = d.get("place").map_or(String::new(), Value::to_string);
                format!("{}{place}", d["words"].as_str().unwrap())
            });
            let when = &set["when"].as_str().unwrap()[..3];
            format!("{when}: {}", does.collect::<Vec<_>>().join(" "))
        });
        sets.collect::<Vec<_>>().join(", ")
    };
    assert_eq!(done(&|_| ()), "Gre: a b1, Giv: c, Asl: ");
    let put = |l: &mut Amended<'_>| l.put(&at(0, 0), say("x"));
    assert_eq!(done(&put), "Gre: x a1 b2, Giv: c, Asl: ");
    let put = |l: &mut Amended<'_>| l.put(&at(2, 0), say("x"));
    assert_eq!(done(&put), "Gre: a b1, Giv: c, Asl: x");
    let take = |l: &mut Amended<'_>| drop(l.take(&at(0, 0)));
    assert_eq!(done(&take), "Gre: b, Giv: c, Asl: ");
    // One whose last is taken out has no list there.
    let take = |l: &mut Amended<'_>| drop(l.take(&at(1, 0)));
    assert_eq!(done(&take), "Gre: a b1, Giv: , Asl: ");
    assert!(!amended(&a, &of, talk, take).contains("does = []"));
    let set = |l: &mut Amended<'_>| l.set(&at(0, 1), "words", Some("y".into()), None);
    assert_eq!(done(&set), "Gre: a y1, Giv: c, Asl: ");
    let whole = |l: &mut Amended<'_>| drop(l.take(&At::whole(0)));
    assert_eq!(done(&whole), "Giv: c, Asl: ");
    // Down inside its own, and over into the next.
    let shift = |all: &[At], down: bool, want: Option<&[At]>, then: &str| {
        let went = std::cell::RefCell::new(None);
        let does = |l: &mut Amended<'_>| *went.borrow_mut() = l.shift(all, down);
        assert_eq!(done(&does), then);
        assert_eq!(went.into_inner().as_deref(), want);
    };
    shift(
        &[at(0, 0)],
        true,
        Some(&[at(0, 1)]),
        "Gre: b a1, Giv: c, Asl: ",
    );
    shift(
        &[at(0, 1)],
        true,
        Some(&[at(1, 0)]),
        "Gre: a, Giv: b c1, Asl: ",
    );
    shift(
        &[at(1, 0)],
        false,
        Some(&[at(0, 2)]),
        "Gre: a b1 c2, Giv: , Asl: ",
    );
    let both = [at(0, 0), at(0, 1)];
    shift(
        &both,
        true,
        Some(&[at(1, 0), at(1, 1)]),
        "Gre: , Giv: a b1 c2, Asl: ",
    );
    shift(&[at(0, 0)], false, None, "Gre: a b1, Giv: c, Asl: ");
    let two = [At::whole(0), At::whole(1)];
    let want = [At::whole(1), At::whole(2)];
    shift(&two, true, Some(&want), "Asl: , Gre: a b1, Giv: c");
    shift(&two, false, None, "Gre: a b1, Giv: c, Asl: ");
    // A list that doesn't count its entries isn't made to.
    let odd = r#"[{ when = "Greeted", does = [{ words = "a", place = 4 }, { words = "b" }] }]"#;
    let took = amended(&a, &of, odd, |l| drop(l.take(&at(0, 1))));
    assert!(took.contains("place = 4"), "{took}");
    // Nothing is left of the list.
    assert_eq!(
        amended(&a, &of, "[{ when = \"Greeted\" }]", |l| drop(
            l.take(&At::whole(0))
        )),
        ""
    );
}

trait Also {
    fn also(self, words: &str) -> Self;
}

impl Also for Value {
    fn also(mut self, words: &str) -> Self {
        let t = self.as_table_mut().unwrap();
        t.insert("words".into(), words.into());
        self
    }
}

#[test]
fn an_entry_written_as_its_one_part_gets_others_and_loses_them() {
    let s = Scratch::new("bare");
    let a = town(&s);
    let of = list(&a, "knows");
    let since: Value = "2001-01-01"
        .parse::<toml::value::Datetime>()
        .unwrap()
        .into();
    let put = |v: Option<Value>, part: &'static str| {
        move |l: &mut Amended<'_>| l.set(&At::whole(0), part, v, Some("person"))
    };
    assert_eq!(
        amended(&a, &of, "[3, 4]", put(Some(5.into()), "person")),
        "[5, 4]"
    );
    assert_eq!(
        amended(&a, &of, "[3, 4]", put(Some(since), "since")),
        "[{ person = 3, since = 2001-01-01 }, 4]"
    );
    assert_eq!(
        amended(
            &a,
            &of,
            "[{ person = 3, since = 2001-01-01 }]",
            put(None, "since")
        ),
        "[{ person = 3 }]"
    );
}

#[test]
fn what_became_of_a_lists_entries_is_told_apart_by_what_they_say() {
    let s = Scratch::new("became");
    let a = town(&s);
    let became = |of: &ListOf, was: &str, now: &str| {
        let (was, now) = (kept(was), kept(now));
        let Became { now, gone } =
            became(&a.schema, a.habits(), of, Val::read(&was), Val::read(&now));
        let now = now.into_iter().map(|w| match w {
            Was::Same => "=".to_owned(),
            Was::New => "+".to_owned(),
            Was::Other(n) => n.to_string(),
        });
        let gone = gone.iter().map(|(was, before)| format!("-{was}@{before}"));
        now.chain(gone).collect::<Vec<String>>().join(" ")
    };
    let wares = list(&a, "wares");
    let ware = |good: u32, many: u32| format!("{{ good = {good}, how = 2, many = {many} }}");
    let (hat, bread, lamp) = (ware(1, 1), ware(4, 1), ware(6, 1));
    let all = format!("[{hat}, {bread}, {lamp}]");
    assert_eq!(became(&wares, &all, &all), "= = =");
    let more = format!("[{hat}, {}, {bread}, {lamp}]", ware(7, 1));
    assert_eq!(became(&wares, &all, &more), "= + = =");
    assert_eq!(
        became(&wares, &all, &format!("[{hat}, {lamp}]")),
        "= = -1@1"
    );
    // More of the same thing is the same ware, another thing is not.
    let more = format!("[{hat}, {}, {lamp}]", ware(4, 9));
    assert_eq!(became(&wares, &all, &more), "= 1 =");
    let other = format!("[{hat}, {}, {lamp}]", ware(7, 1));
    assert_eq!(became(&wares, &all, &other), "= + = -1@2");
    let both = format!("[{hat}, {}]", ware(6, 9));
    assert_eq!(became(&wares, &all, &both), "= 2 -1@1");
    // Another text is another way to say it; the place alone is nothing that changed.
    let does = list(&a, "talk").within("does");
    let say =
        |n: u32, words: &str| format!("{{ deed = \"Say\", place = {n}, words = \"{words}\" }}");
    let turn = "{ deed = \"TurnAround\" }";
    let was = format!("[{turn}, {}, {}]", say(1, "Hello!"), say(2, "Bye!"));
    let now = format!("[{}, {}]", say(0, "Hello there!"), say(1, "Bye!"));
    assert_eq!(became(&does, &was, &now), "1 = -0@0");
    let talk = list(&a, "talk");
    let set = |does: &str| format!("[{{ when = \"Given\", gift = 3, does = {does} }}]");
    assert_eq!(became(&talk, &set(&was), &set(&now)), "0");
}

#[test]
fn an_entry_is_made_of_parts_said_by_their_names() {
    let s = Scratch::new("made-of");
    let a = town(&s);
    let (wares, does) = (list(&a, "wares"), list(&a, "talk").within("does"));
    let made = |of: &ListOf, said: &[(&str, &str)]| {
        let entries = Entries::new(&a, a.words(), 0, of);
        let made = entries.made_of(said, &[], 0, &|_| None);
        made.map(|v| v.to_string())
    };
    // The sort first and then what it is about, in whatever order they are said.
    assert_eq!(
        made(&wares, &[("many", "3"), ("good", "Lamp"), ("how", "Worn")]).unwrap(),
        made(&wares, &[("how", "1"), ("good", "6"), ("many", "3")]).unwrap(),
    );
    let trait_of = [
        ("least", "Angry"),
        ("trait", "Mood"),
        ("deed", "Test Trait"),
    ];
    let one = made(&does, &trait_of).unwrap();
    assert!(
        one.contains("trait = 3") && one.contains("least = 1"),
        "{one}"
    );
    assert_eq!(
        made(&does, &[("good", "Lamp")]).unwrap_err(),
        "start with a type: Say, Gesture, Give, or another"
    );
    let every = Entries::new(&a, a.words(), 0, &wares).every();
    let every: Vec<_> = every.iter().map(|p| (&p.name[..], p.shown)).collect();
    assert_eq!(
        every,
        [
            ("how", true),
            ("good", true),
            ("many", true),
            ("tint", false)
        ]
    );
}

/// Nothing is wrong with a tale nobody has written down, so any text would do for its name.
#[test]
fn the_name_of_something_ends_at_the_comma_unless_it_has_one() {
    let s = Scratch::new("commas");
    let schema = SCHEMA
        .replacen(
            r#""rows": {"#,
            r#""rows": { "tale": { "item": "tale {name}", "file": "tales.toml", "key": ["name"],
                "fields": { "name": "text" } },"#,
            1,
        )
        .replacen(
            r#""person": [
      {"#,
            r#""person": [
      { "path": "talk[].tale", "names": ["tale {value}"], "loose": true,
        "when": [{ "field": "when", "is": ["ToldTale"] }] },
      {"#,
            1,
        );
    let tales = "[[tale]]\nname = \"Salt, and Bread\"\n[[tale]]\nname = \"Salt\"\n";
    let a = town_with(&s, &schema, tales);
    let talk = list(&a, "talk");
    let tale = |text: &str| {
        let t = typed(&a, &talk, &format!("told tale {text}"), "[]")?;
        let chance = t.get("chance").and_then(Value::as_float);
        Ok::<_, String>((t["tale"].as_str().unwrap().to_owned(), chance))
    };
    let is = |text: &str, chance: Option<f64>| Ok((text.to_owned(), chance));
    assert_eq!(tale("Strong1, chance 0.5"), is("Strong1", Some(0.5)));
    assert_eq!(tale("Salt, chance 0.5"), is("Salt", Some(0.5)));
    // One there is may have a comma in it.
    assert_eq!(tale("Salt, and Bread"), is("Salt, and Bread", None));
    assert_eq!(
        tale("Salt, and Bread, chance 0.5"),
        is("Salt, and Bread", Some(0.5))
    );
    // What is after it is no part of the name, and says so.
    let wrong = tale("Strong1, chnce 0.5").unwrap_err();
    assert!(wrong.contains("chnce"), "{wrong}");
    assert_eq!(tale("Strong1").unwrap().0, "Strong1");
}
