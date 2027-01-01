//! What is made of what: who is used on whom, as a month and a change have it, and how likely a
//! recipe works for whom.

use lyceum_annals::crafts::{Pair, Try};
use lyceum_annals::repository::lineage;
use lyceum_annals::{Annals, Crafts, Read, Schema, View, Work};

use crate::changes::works::{at as act, reads};
use crate::scratch::Scratch;

/// Things are brewed: a brew says what comes of it, and a mix which two things are that brew.
const SCHEMA: &str = r#"{
  "rows": {
    "brew": { "item": "brew {id}", "file": "brew/{id}.toml", "key": ["id"],
      "fields": { "id": "int", "craft": "int", "hard": "int", "by_stuff": "int", "makes": "int", "makes_many": "int",
        "says": "text", "spoils": "int", "spoils_many": "int", "sighs": "text", "with_goes": "float",
        "with_many": "int", "with_says": "text", "on_goes": "float", "on_many": "int", "on_says": "text" } },
    "mix": { "item": "mix {brew} {what} {into}", "file": "mix/{what}.toml", "key": ["brew", "what", "into"],
      "fields": { "brew": "int", "what": "int", "into": "int" } },
    "thing": { "item": "thing {class}", "file": "thing/{class:03}.toml", "key": ["class"],
      "fields": { "class": "int", "name": "text" } }
  },
  "titles": { "thing": ["{name}"] },
  "meanings": {
    "brew": [ { "path": "makes", "names": ["thing {value}"], "gives": true },
              { "path": "spoils", "names": ["thing {value}"], "gives": true } ],
    "mix": [ { "path": "brew", "names": ["brew {value}"], "gives": true },
             { "path": "what", "names": ["thing {value}"] }, { "path": "into", "names": ["thing {value}"] } ]
  },
  "crafts": {
    "recipe": "brew",
    "pair": { "kind": "mix", "recipe": "brew", "with": "what", "on": "into" },
    "skill": "craft", "difficulty": "hard", "steep": 0.03, "reckons": "by_stuff",
    "sure_without": ["craft", "hard"],
    "works": { "makes": "makes", "many": "makes_many", "says": "says",
      "with": { "chance": "with_goes", "many": "with_many", "says": "with_says" },
      "on": { "chance": "on_goes", "many": "on_many", "says": "on_says" } },
    "fails": { "makes": "spoils", "many": "spoils_many", "says": "sighs",
      "with": { "chance": "with_goes", "many": "with_many", "says": "with_says" },
      "on": { "chance": "on_goes", "many": "on_many", "says": "on_says" } }
  }
}"#;

/// Hops go into water and into tea, which make ale; a stone into water makes soup, or mud. In the
/// second month hops don't go into tea any more.
const BASE: &str = r#"
thing = [
  { class = 1, name = "Hops" }, { class = 2, name = "Water" }, { class = 3, name = "Tea" },
  { class = 4, name = "Ale" }, { class = 5, name = "Stone" }, { class = 6, name = "Soup" },
  { class = 7, name = "Mud" }, { class = 8, name = "Cloud" },
]
brew = [
  { id = 1, craft = 39, hard = 50, makes = 4 },
  { id = 2, makes = 6, spoils = 7 },
  { id = 3, craft = 18, by_stuff = 2 },
]
mix = [
  { brew = 1, what = 1, into = 3 },
  { brew = 1, what = 1, into = 2 },
  { brew = 2, what = 5, into = 2 },
]
"#;
const LATER: &str = "[[remove]]\nitems = [\"mix 1 1 3\"]\n";

fn world(s: &Scratch, schema: &str) -> Annals {
    s.put(
        "world.toml",
        "format_version = 1\nname = \"toy\"\npacks = [\"base\"]\nlineage = [\"2001-01-new\"]\n",
    );
    let pack = |name: &str| format!("name = \"{name}\"\nformat_version = 1\n");
    s.put("base/pack.toml", &pack("base"));
    s.put("base/rows.toml", BASE);
    let dir = "patches/2001-01-new";
    let patch = "id = \"2001-01-new\"\ntitle = \"New\"\ndate = \"2001-01-15\"\nafter = \"\"\n";
    s.put(
        &format!("{dir}/patch.toml"),
        &format!("{patch}packs = [\"own\"]\n"),
    );
    s.put(&format!("{dir}/packs/own/pack.toml"), &pack("own"));
    s.put(&format!("{dir}/packs/own/rows.toml"), LATER);
    let lineage = lineage(&s.path().join("world.toml")).unwrap();
    let schema = Schema::of_text(schema).unwrap();
    let a = Annals::open(&lineage, schema, None, &|_| Err("none".into())).unwrap();
    assert!(a.problems.is_empty(), "{:?}", a.problems);
    a
}

fn crafts(a: &Annals) -> &Crafts {
    a.schema.crafts.as_ref().expect("the schema says how")
}

/// The numbers of the things the recipe `of` is used with and on.
fn pairs(view: &View<'_>, of: &str, at: usize) -> Vec<(i64, i64)> {
    let refs = view.annals.refs().with(view);
    let all = crafts(view.annals).pairs(view, &refs, view.item(of).unwrap(), at);
    all.iter().map(|p| (p.with, p.on)).collect()
}

/// The pairs `of` has to do with, by name.
fn about(view: &View<'_>, of: &str, at: usize) -> Vec<String> {
    let refs = view.annals.refs().with(view);
    let all = crafts(view.annals).about(view, &refs, view.item(of).unwrap(), at);
    let mut all: Vec<String> = all.iter().map(|i| view.item_name(*i).to_owned()).collect();
    all.sort();
    all
}

#[test]
fn a_recipe_has_the_pairs_of_its_month_and_of_the_changes() {
    let s = Scratch::new("crafts");
    let a = world(&s, SCHEMA);
    let mut work = Work::default();
    assert_eq!(pairs(&work.over(&a), "brew 1", 0), [(1, 2), (1, 3)]);
    assert_eq!(pairs(&work.over(&a), "brew 1", 1), [(1, 2)]);
    let made = crafts(&a).add(&a.schema, 1, 8, 2).unwrap();
    assert!(work.act_on(&a, act("2001-01-new", made)).unwrap());
    assert_eq!(pairs(&work.over(&a), "brew 1", 0), [(1, 2), (1, 3)]);
    assert_eq!(pairs(&work.over(&a), "brew 1", 1), [(1, 2), (8, 2)]);
}

#[test]
fn a_new_recipe_always_works_and_uses_up_what_it_is_made_of() {
    let s = Scratch::new("crafts-new");
    let a = world(&s, SCHEMA);
    let mut work = Work::default();
    let (made, number) = {
        let view = work.over(&a);
        crafts(&a).invent(&view, (5, 3), 8).unwrap()
    };
    assert!(work.act_on(&a, act("2001-01-new", made)).unwrap());
    let view = work.over(&a);
    let brew = format!("brew {number}");
    assert!(number > 3);
    assert_eq!(pairs(&view, &brew, 1), [(5, 3)]);
    let state = view.state(view.item(&brew).unwrap(), 1);
    assert_eq!(crafts(&a).tried(&view, &state), Try::Sure);
    for (field, is) in [
        ("makes", "8"),
        ("makes_many", "1"),
        ("with_goes", "1.0"),
        ("on_many", "1"),
    ] {
        assert_eq!(
            reads(&view, &brew, field, 1).as_deref(),
            Some(is),
            "{field}"
        );
    }
    assert_eq!(about(&view, "thing 8", 1), [format!("mix {number} 5 3")]);
    // It is none before the month it was made in.
    assert!(pairs(&view, &brew, 0).is_empty());
}

#[test]
fn a_thing_has_the_pairs_it_is_used_in_and_those_that_make_it() {
    let s = Scratch::new("crafts-about");
    let a = world(&s, SCHEMA);
    let none = Work::default();
    let view = none.over(&a);
    assert_eq!(about(&view, "thing 1", 0), ["mix 1 1 2", "mix 1 1 3"]);
    assert_eq!(about(&view, "thing 2", 0), ["mix 1 1 2", "mix 2 5 2"]);
    // What it makes when it works, and what is left when it doesn't.
    assert_eq!(about(&view, "thing 4", 1), ["mix 1 1 2"]);
    assert_eq!(about(&view, "thing 7", 0), ["mix 2 5 2"]);
    assert!(about(&view, "thing 8", 0).is_empty());
    let c = crafts(&a);
    let of = |name: &str| c.recipe_of(&view, view.item(name).unwrap(), 0);
    assert_eq!(of("mix 2 5 2"), view.item("brew 2"));
    assert_eq!(of("brew 2"), view.item("brew 2"));
    assert_eq!(of("thing 2"), None);
    let pair = c.pair_of(&view, view.item("mix 1 1 3").unwrap(), 0);
    assert_eq!(pair.map(|p: Pair| (p.with, p.on)), Some((1, 3)));
    let gone = c.pair_of(&view, view.item("mix 1 1 3").unwrap(), 1);
    assert_eq!(gone, None);
}

#[test]
fn how_likely_it_works_is_said_for_every_skill_and_the_skill_for_every_chance() {
    let s = Scratch::new("crafts-chance");
    let a = world(&s, SCHEMA);
    let none = Work::default();
    let view = none.over(&a);
    let c = crafts(&a);
    let tried = |name: &str| c.tried(&view, &view.state(view.item(name).unwrap(), 0));
    assert_eq!(tried("brew 1"), Try::Hard(50));
    assert_eq!(tried("brew 2"), Try::Sure);
    assert_eq!(tried("brew 3"), Try::Reckoned);
    assert!((c.chance(50, 50) - 0.5).abs() < 1e-12);
    assert!((c.chance(150, 50) - 0.952_574).abs() < 1e-6);
    assert!((c.chance(0, 50) - 0.182_426).abs() < 1e-6);
    assert_eq!(c.skill_for(0.5, 50), 50);
    assert_eq!(c.skill_for(0.1, 50), 0);
    for hard in [1, 50, 333] {
        for often in [0.25, 0.75, 0.9, 0.99] {
            let skill = c.skill_for(often, hard);
            assert!(c.chance(skill, hard) >= often - 1e-6);
            assert!(skill == 0 || c.chance(skill - 1, hard) < often);
        }
    }
}

#[test]
fn a_schema_that_says_nothing_of_crafting_or_too_little_has_none() {
    for (from, to) in [
        ("\"crafts\"", "\"other\""),
        ("\"brew\",\n    \"pair\"", "\"brews\",\n    \"pair\""),
    ] {
        assert!(SCHEMA.contains(from));
        let schema = Schema::of_text(&SCHEMA.replace(from, to)).unwrap();
        assert_eq!(schema.crafts, None);
    }
}
