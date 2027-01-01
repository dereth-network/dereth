//! What belongs to a thing that comes earlier than it did: what gives it, up to where something
//! stands in the world, and what any of that needs.

use std::fmt::Write as _;

use lyceum_annals::along::Along;
use lyceum_annals::repository::lineage;
use lyceum_annals::script;
use lyceum_annals::work::{Act, What};
use lyceum_annals::{Annals, Read, Schema, View, Work};

use crate::scratch::Scratch;

const SCHEMA: &str = r#"{
  "rows": {
    "spot": { "item": "spot {id}", "file": "spot/{id:03}.toml", "key": ["id"],
              "fields": { "id": "int", "class": "int" } },
    "thing": { "item": "thing {id}", "file": "thing/{id:03}.toml", "key": ["id"],
               "fields": { "id": "int", "name": "text", "like": "int", "of": "int", "one": "int" },
               "lists": { "wares": { "fields": { "class": "int" } },
                          "does": { "fields": { "when": "int" }, "lists": {
                              "gives": { "fields": { "class": "int" } } } } } }
  },
  "meanings": {
    "spot": [{ "path": "class", "names": ["thing {value}"] }],
    "thing": [
      { "path": "wares[].class", "names": ["thing {value}"], "gives": true },
      { "path": "does[].gives[].class", "names": ["thing {value}"], "gives": true },
      { "path": "one", "names": ["thing {value}"], "gives": true },
      { "path": "of", "names": ["thing {value}"] },
      { "path": "like", "names": ["thing {value}"], "loose": true }
    ]
  },
  "titles": { "thing": ["{name}"], "spot": ["{class:title}"] }
}"#;

/// Four months. In the third comes the blade (20), made of an ingot (21): a chest (30) has it,
/// which stands in a spot, the smith (10) sells it, and so does the peddler (40), who came the month
/// before; the giver (11) hands it out, the well (12) has it instead of a coin, and a picture (50)
/// is only like it. The chest has a lock (31) as well, which has nothing to do with the blade but
/// which it can't be without, and the lock is had from a drawer (32) nobody asks for.
const MONTHS: [(&str, &str); 4] = [
    (
        "base",
        r#"
[[thing]]
id = 1
name = "Nail"
[[thing]]
id = 10
name = "Smith"
wares = [{ class = 1 }]
[[thing]]
id = 11
name = "Giver"
does = [{ when = 1, gives = [{ class = 1 }] }]
[[thing]]
id = 12
name = "Well"
one = 1
"#,
    ),
    (
        "2000-01-one",
        r#"
[[thing]]
id = 10
wares = [{ class = 1 }, { class = 1 }]
"#,
    ),
    (
        "2000-02-two",
        r#"
[[thing]]
id = 40
name = "Peddler"
wares = [{ class = 1 }]
"#,
    ),
    (
        "2000-03-three",
        r#"
[[thing]]
id = 20
name = "Blade"
of = 21
[[thing]]
id = 21
name = "Ingot"
[[thing]]
id = 30
name = "Chest"
wares = [{ class = 20 }]
of = 31
[[thing]]
id = 31
name = "Lock"
[[thing]]
id = 32
name = "Drawer"
wares = [{ class = 31 }]
[[thing]]
id = 50
name = "Picture"
like = 20
[[thing]]
id = 10
wares = [{ class = 1 }, { class = 20 }, { class = 1 }]
[[thing]]
id = 11
does = [{ when = 1, gives = [{ class = 1 }] }, { when = 2, gives = [{ class = 20 }] }]
[[thing]]
id = 12
one = 20
[[thing]]
id = 40
wares = [{ class = 1 }, { class = 20 }]
[[spot]]
id = 5
class = 30
"#,
    ),
];

fn months(s: &Scratch) -> Annals {
    let mut lines = String::new();
    for (n, (id, rows)) in MONTHS.iter().enumerate() {
        if n == 0 {
            s.put("base/pack.toml", "name = \"base\"\nformat_version = 1\n");
            s.put("base/rows.toml", rows);
            continue;
        }
        let after = if n > 1 { MONTHS[n - 1].0 } else { "" };
        let patch = format!(
            "id = \"{id}\"\ntitle = \"{id}\"\ndate = \"2000-0{n}-10\"\nafter = \"{after}\"\n\
             packs = [\"own\"]\n"
        );
        s.put(&format!("patches/{id}/patch.toml"), &patch);
        let pack = format!("name = \"{id}-own\"\nformat_version = 1\n");
        s.put(&format!("patches/{id}/packs/own/pack.toml"), &pack);
        s.put(&format!("patches/{id}/packs/own/rows.toml"), rows);
        write!(lines, "\"{id}\", ").unwrap();
    }
    let world =
        format!("format_version = 1\nname = \"toy\"\npacks = [\"base\"]\nlineage = [{lines}]\n");
    s.put("world.toml", &world);
    let schema = Schema::of_text(SCHEMA).unwrap();
    let lineage = lineage(&s.path().join("world.toml")).unwrap();
    let a = Annals::open(&lineage, schema, None, &|_| Err("none".into())).unwrap();
    assert!(a.problems.is_empty(), "{:?}", a.problems);
    a
}

fn act(a: &Annals, work: &mut Work, at: usize, what: What) {
    let month = a.layers[at].id.clone();
    let act = Act {
        month,
        what,
        ..Act::default()
    };
    work.act_on(a, act).unwrap();
}

fn bring(n: i64) -> What {
    let item = format!("thing {n}");
    What::Bring { item }
}

/// What belongs to the things `items` in the month at `at`.
fn along(a: &Annals, work: &Work, items: &[&str], at: usize) -> Along {
    let view = work.over(a);
    let refs = a.refs().with(&view);
    let items: Vec<_> = items.iter().map(|i| a.item(i).unwrap()).collect();
    Along::of(&view, &refs, &items, at)
}

fn names(a: &Annals, items: &[lyceum_annals::ItemId]) -> Vec<String> {
    let mut all: Vec<String> = items.iter().map(|i| a.item_name(*i).to_owned()).collect();
    all.sort();
    all
}

/// The classes of the wares of `thing` in each month from the second on; empty, it isn't there.
fn wares(view: &View<'_>, thing: i64) -> [String; 3] {
    let item = view.item(&format!("thing {thing}")).unwrap();
    [1, 2, 3].map(|at| {
        let state = view.state(item, at);
        let list = view.name_id("wares").and_then(|n| state.get(n));
        let list = list.map(|s| view.value(s.value).to_toml());
        let all = list.iter().flat_map(|l| l.as_array().into_iter().flatten());
        let all = all.map(|e| e["class"].to_string());
        all.collect::<Vec<_>>().join(" ")
    })
}

#[test]
fn what_gives_a_thing_belongs_to_it_and_what_they_need() {
    let s = Scratch::new("along");
    let a = months(&s);
    let mut work = Work::by("someone");
    // Nothing belongs to what isn't earlier than it was.
    assert_eq!(along(&a, &work, &["thing 20"], 1), Along::default());
    act(&a, &mut work, 1, bring(20));
    assert_eq!(along(&a, &work, &["thing 20"], 3), Along::default());
    let found = along(&a, &work, &["thing 20"], 1);
    let things = ["spot 5", "thing 21", "thing 30", "thing 31"];
    assert_eq!(names(&a, &found.things), things);
    // The smith gets the one entry; the peddler isn't there yet, and wasn't with it when he came.
    assert_eq!(found.lists.len(), 1);
    assert_eq!(a.item_name(found.lists[0].item), "thing 10");
    assert_eq!(found.lists[0].gets, 1);
    // Who hands it out by what they do, or has it in the place of something, is told of.
    assert_eq!(
        names(&a, &found.others),
        ["thing 11", "thing 12", "thing 40"]
    );
    assert!(!found.more && !found.is_empty());
}

#[test]
fn all_of_it_is_brought_at_once_and_then_nothing_is_missing() {
    let s = Scratch::new("along");
    let a = months(&s);
    let mut work = Work::by("someone");
    act(&a, &mut work, 1, bring(20));
    let found = along(&a, &work, &["thing 20"], 1);
    let acts = found.acts(&work.over(&a));
    act(&a, &mut work, 1, What::Several(acts));
    let view = work.over(&a);
    for item in ["spot 5", "thing 20", "thing 21", "thing 30", "thing 31"] {
        let i = view.item(item).unwrap();
        let there = [0, 1, 2, 3].map(|at| view.state(i, at).present);
        assert_eq!(there, [false, true, true, true], "{item}");
    }
    // To the end of what he sold then; and what he sells later is as the world has it.
    assert_eq!(wares(&view, 10), ["1 1 20", "1 1 20", "1 20 1"]);
    assert_eq!(wares(&view, 40), ["", "1", "1 20"]);
    assert!(along(&a, &work, &["thing 20"], 1).is_empty());
}

#[test]
fn a_text_brings_a_thing_with_all_that_belongs_to_it() {
    let s = Scratch::new("along-text");
    let a = months(&s);
    let text = |does: &str| format!("# The blade is early\nfor is:later thing 20\n{does}");
    let mut alone = Work::by("someone");
    let did = script::add(&a, &mut alone, Some(1), &text("bring it")).unwrap();
    assert_eq!((did[0].acts, did[0].things), ((0, 1), 1));
    for does in [
        "move to this month, with related content",
        "Bring them with what belongs to them",
    ] {
        let mut work = Work::by("someone");
        let did = script::add(&a, &mut work, Some(1), &text(does)).unwrap();
        // The blade, and then the ingot, the chest, its spot, its lock and the smith's list.
        assert_eq!((did[0].acts, did[0].things), ((0, 2), 6));
        assert!(work.acts().all(|d| d.title == "The blade is early"));
        assert_eq!(wares(&work.over(&a), 10), ["1 1 20", "1 1 20", "1 20 1"]);
        assert!(along(&a, &work, &["thing 20"], 1).is_empty());
    }
    // It is said of what is brought, not of what is changed.
    let mut work = Work::by("someone");
    let both = text("name = Sword\nbring, with what belongs to it");
    let slip = script::add(&a, &mut work, Some(1), &both).unwrap_err();
    assert_eq!(slip.line, 3);
}

#[test]
fn things_that_come_together_need_each_other_only_once() {
    let s = Scratch::new("along");
    let a = months(&s);
    let mut work = Work::by("someone");
    act(
        &a,
        &mut work,
        2,
        What::Several(vec![bring(20), bring(30), bring(21)]),
    );
    let all = ["thing 20", "thing 30", "thing 21"];
    let found = along(&a, &work, &all, 2);
    assert_eq!(names(&a, &found.things), ["spot 5", "thing 31"]);
    let sellers: Vec<_> = found.lists.iter().map(|l| l.item).collect();
    assert_eq!(names(&a, &sellers), ["thing 10", "thing 40"]);
}
