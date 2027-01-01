//! The page of a recipe: what is used on what, how likely it works, what comes of it, and a new one.

use std::sync::Arc;

use egui::{Key, Modifiers};
use lyceum_annals::repository::lineage;
use lyceum_annals::{Annals, Schema};
use lyceum_desk::{Opening, Page, Recipe};

use crate::small::{acts, at, open_as, opening, press, reads, rest, Scratch, Window};

/// A brew says what comes of it, and a mix which two things are that brew.
const SCHEMA: &str = r#"{
  "rows": {
    "brew": { "item": "brew {id}", "file": "brew/{id}.toml", "key": ["id"],
      "fields": { "id": "int", "craft": "int", "hard": "int", "by_stuff": "int", "makes": "int",
        "makes_many": "int", "says": "text", "spoils": "int", "spoils_many": "int", "sighs": "text",
        "good_with": "float", "good_with_many": "int", "good_with_says": "text",
        "good_on": "float", "good_on_many": "int", "good_on_says": "text",
        "bad_with": "float", "bad_with_many": "int", "bad_with_says": "text",
        "bad_on": "float", "bad_on_many": "int", "bad_on_says": "text" },
      "lists": { "needs": { "fields": { "least": "int", "message": "text" } },
                 "then": { "fields": { "sets": "int" } } } },
    "mix": { "item": "mix {brew} {what} {into}", "file": "mix/{what}.toml", "key": ["brew", "what", "into"],
      "fields": { "brew": "int", "what": "int", "into": "int" } },
    "thing": { "item": "thing {class}", "file": "thing/{class:03}.toml", "key": ["class"],
      "fields": { "class": "int", "name": "text" } }
  },
  "titles": { "thing": ["{name}"], "brew": ["{makes:title}"], "mix": ["{what:title} on {into:title}"] },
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
      "with": { "chance": "good_with", "many": "good_with_many", "says": "good_with_says" },
      "on": { "chance": "good_on", "many": "good_on_many", "says": "good_on_says" } },
    "fails": { "makes": "spoils", "many": "spoils_many", "says": "sighs",
      "with": { "chance": "bad_with", "many": "bad_with_many", "says": "bad_with_says" },
      "on": { "chance": "bad_on", "many": "bad_on_many", "says": "bad_on_says" } },
    "refused": ["needs"],
    "does": "then"
  }
}"#;

/// Hops go into water and into tea; a stone into water makes soup.
const BASE: &str = r#"
thing = [
  { class = 1, name = "Hops" }, { class = 2, name = "Water" }, { class = 3, name = "Tea" },
  { class = 4, name = "Ale" }, { class = 5, name = "Stone" }, { class = 6, name = "Soup" },
  { class = 7, name = "Mud" }, { class = 8, name = "Cloud" },
]
brew = [
  { id = 1, craft = 39, hard = 50, makes = 4, makes_many = 2, spoils = 7, good_with = 1.0, bad_on = 0.25,
    needs = [{ least = 3, message = "The hops are too few." }] },
  { id = 2, makes = 6 },
]
mix = [
  { brew = 1, what = 1, into = 3 },
  { brew = 1, what = 1, into = 2 },
  { brew = 2, what = 5, into = 2 },
]
"#;

fn read(folder: &Scratch, schema: &str) -> Result<Annals, String> {
    let lineage = lineage(&folder.path().join("small/world.toml"))?;
    let none = |_: &_| Err("none".into());
    Annals::open(&lineage, Schema::of_text(schema)?, None, &none)
}

/// The workspace on a world that has recipes, as `schema` describes its rows.
fn brews(s: &Scratch, schema: &'static str) -> Window {
    let world =
        "format_version = 1\nname = \"small\"\npacks = [\"base\"]\nlineage = [\"2001-01-new\"]\n";
    s.put("small/world.toml", world);
    s.put(
        "small/base/pack.toml",
        "name = \"base\"\nformat_version = 1\n",
    );
    s.put("small/base/rows.toml", BASE);
    let patch =
        "id = \"2001-01-new\"\ntitle = \"New\"\ndate = \"2001-01-15\"\nafter = \"\"\npacks = []\n";
    s.put("small/patches/2001-01-new/patch.toml", patch);
    let from = s.lent();
    open_as(Opening {
        open: Arc::new(move |_| read(&from, schema)),
        ..opening(s)
    })
}

/// Shows the page of the recipe `name` in the new month.
fn recipe(w: &mut Window, name: &str) {
    let room = w.app().room().expect("the world is open");
    let item = room.picture().view().item(name).expect("a recipe");
    at(w, 1, &Page::Recipe(Recipe::Of(item)));
}

fn int(w: &Window, item: &str, field: &str) -> Option<i64> {
    reads(w, item, field, 1)?.as_integer()
}

/// Types `text` in the field `name`, the one at `which` of those so called, in place of what is there.
fn types(w: &mut Window, name: &str, which: usize, text: &str) {
    w.click(lyceum_window::At::nth(name, which));
    w.key_with(Modifiers::COMMAND, Key::A);
    w.type_text(text).key(Key::Enter);
    rest(w);
}

#[test]
fn a_recipe_says_what_is_used_on_what_and_what_comes_of_it() {
    let s = Scratch::new();
    let mut w = brews(&s, SCHEMA);
    recipe(&mut w, "brew 1");
    let says =
        "Each of 2 pairs makes 2 Ale and consumes Hops. On failure, it makes Mud and consumes the \
         target item (25% of the time).";
    assert!(w.has(says), "{:?}", w.names());
    assert!(w.has("Ingredient pairs (2)"));
    assert!(w.has("Water") && w.has("Tea"));
    w.right_click(lyceum_window::At::role(egui::accesskit::Role::Label, "Ale"));
    assert!(w.has("Copy ID"), "{:?}", w.names());
    w.key(Key::Escape);
    // One of the two is always the same, so it is called by its name.
    assert!(w.has("Consume Hops"));
    assert!(w.has("Consume the target item"));
    // What refuses it is told, and what else it could do is offered.
    assert!(w.has("None."));
    // One that always works isn't said to fail.
    recipe(&mut w, "brew 2");
    let says = "Stone on Water makes Soup and consumes neither item.";
    assert!(w.has(says), "{:?}", w.names());
    assert!(w.has("Always succeeds, because its skill or difficulty isn't set."));
}

#[test]
fn how_likely_it_works_is_told_for_the_skill_somebody_has() {
    let s = Scratch::new();
    let mut w = brews(&s, SCHEMA);
    recipe(&mut w, "brew 1");
    let all = "25% at skill 14, 50% at 50, 75% at 87, 90% at 124, 99% at 204.";
    assert!(w.has(all), "{:?}", w.names());
    types(&mut w, "At skill", 0, "150");
    assert!(w.has("95.3% at skill 150."));
    // Never sure, however great the skill.
    types(&mut w, "At skill", 0, "900");
    assert!(w.has("over 99.9% at skill 900."));
    assert_eq!(acts(&w), 0);
    // It is asked of the recipe as it is changed to be.
    types(&mut w, "Hard", 0, "900");
    assert_eq!(int(&w, "brew 1", "hard"), Some(900));
    assert!(w.has("50% at skill 900."));
    // One that goes by what it is made of has no one chance.
    types(&mut w, "By stuff", 0, "2");
    assert!(!w.has("At skill"));
}

#[test]
fn what_comes_of_it_is_changed_where_it_is_told() {
    let s = Scratch::new();
    let mut w = brews(&s, SCHEMA);
    recipe(&mut w, "brew 1");
    // What it hadn't yet is given to it. The two ends stand side by side: this is the one when it
    // fails.
    types(&mut w, "Chance", 1, "0.5");
    let chance = reads(&w, "brew 1", "bad_with", 1).and_then(|v| v.as_float());
    assert_eq!(chance, Some(0.5));
    types(&mut w, "Makes", 0, "Soup");
    assert_eq!(int(&w, "brew 1", "makes"), Some(6));
    assert_eq!(int(&w, "brew 1", "spoils"), Some(7));
    // Both are one change of the recipe.
    assert_eq!(acts(&w), 1);
}

#[test]
fn two_more_things_are_added_and_two_taken_out() {
    let s = Scratch::new();
    let mut w = brews(&s, SCHEMA);
    recipe(&mut w, "brew 1");
    w.click("Use").type_text("Cloud").key(Key::Enter);
    w.click("On").type_text("Water").key(Key::Enter);
    press(&mut w, "Add Pair");
    assert_eq!(int(&w, "mix 1 8 2", "into"), Some(2));
    assert_eq!(reads(&w, "mix 1 8 2", "into", 0), None);
    assert!(w.has("Ingredient pairs (3)"));
    // Two that are a recipe already aren't made one again.
    types(&mut w, "Use", 0, "Stone");
    types(&mut w, "On", 0, "Water");
    assert!(
        w.has("These two already have a recipe: Soup"),
        "{:?}",
        w.names()
    );
    press(&mut w, "Add Pair");
    assert_eq!(acts(&w), 1);
    press(&mut w, "Remove");
    assert_eq!(acts(&w), 2);
    assert!(w.has("Ingredient pairs (2)"));
}

#[test]
fn a_new_recipe_is_made_and_then_shown() {
    let s = Scratch::new();
    let mut w = brews(&s, SCHEMA);
    at(&mut w, 1, &Page::Recipe(Recipe::New(None)));
    press(&mut w, "Create");
    assert_eq!(acts(&w), 0);
    w.click("Use").type_text("Stone").key(Key::Enter);
    w.click("On").type_text("Tea").key(Key::Enter);
    w.click("Makes").type_text("Mud").key(Key::Enter);
    rest(&mut w);
    press(&mut w, "Create");
    assert_eq!(acts(&w), 1);
    let says = "Stone on Tea makes Mud and consumes Stone and Tea.";
    assert!(w.has(says), "{:?}", w.names());
    // One step takes all of it back.
    w.key_with(Modifiers::COMMAND, Key::Z);
    rest(&mut w);
    assert_eq!(acts(&w), 0);
    assert!(!w.has(says));
}

#[test]
fn a_things_recipes_are_found_from_the_thing() {
    let s = Scratch::new();
    let mut w = brews(&s, SCHEMA);
    let from = |w: &mut Window, name: &str| {
        at(w, 1, &Page::list(format!("kind:thing {name}")));
        w.click("Name, row 1");
        rest(w);
        press(w, "Recipes");
    };
    // The only one.
    from(&mut w, "Soup");
    assert!(w.has("Stone on Water makes Soup and consumes neither item."));
    // One of several.
    from(&mut w, "Water");
    assert!(w.has("2 recipes with Water"), "{:?}", w.names());
    assert!(w.has("Hops on Water") && w.has("Stone on Water"));
    // None: one is begun with it.
    from(&mut w, "Cloud");
    assert!(w.has("New Recipe"));
    w.click("On").type_text("Water").key(Key::Enter);
    w.click(lyceum_window::At::nth("Makes", 0)).type_text("Mud");
    w.key(Key::Enter);
    rest(&mut w);
    press(&mut w, "Create");
    assert!(w.has("Cloud on Water makes Mud and consumes Cloud and Water."));
}

#[test]
fn a_world_without_recipes_offers_none() {
    let s = Scratch::new();
    let none = SCHEMA.replace("\"crafts\"", "\"other\"");
    let mut w = brews(&s, Box::leak(none.into_boxed_str()));
    at(&mut w, 1, &Page::list("kind:thing Soup"));
    w.click("Name, row 1");
    rest(&mut w);
    assert!(w.has("Duplicate"));
    assert!(!w.has("Recipes"));
}
