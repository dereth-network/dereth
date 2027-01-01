//! Acts and rules: what they do to a world, done over again, and what undo makes of them.

use std::collections::{BTreeMap, BTreeSet};

use lyceum_annals::change::{did, About, Terms};
use lyceum_annals::patterns::{alike as alike_of, Shape};
use lyceum_annals::tell::Told;
use lyceum_annals::{Act, Annals, Change, End, Read, Reason, Rule, Sum, Turn, View, What, Work};

use crate::scratch::Scratch;
use crate::toy::{self, Chance};
use crate::world::drafts::{names, open, world, Shown};

/// The whole world of `view` at every layer.
pub fn all(view: &View<'_>) -> Vec<BTreeMap<String, Shown>> {
    world(view, &|n| view.item(n))
}

pub fn turn(field: &str, now: Option<toml::Value>) -> Turn {
    Turn {
        field: field.into(),
        now,
        ..Turn::default()
    }
}

/// `text` as the value it writes.
pub fn value(text: &str) -> toml::Value {
    format!("v = {text}").parse::<toml::Table>().unwrap()["v"].clone()
}

pub fn table(text: &str) -> toml::Table {
    text.parse().unwrap()
}

pub fn rule(text: &str) -> Rule {
    lyceum_annals::work::read_rule(&table(text)).unwrap_or_else(|e| panic!("{text}: {e}"))
}

// ---- a small world, by hand ----------------------------------------------------------------------

/// A world of a base and four patches, a known world at the third: bows and swords, a smith who
/// sells them, and a guard who knows how to use them.
pub fn small() -> (Scratch, Annals) {
    let s = Scratch::new("work");
    let ids = ["2001-01-a", "2001-02-b", "2001-03-c", "2001-04-d"];
    let list = ids.map(|i| format!("\"{i}\"")).join(", ");
    s.put(
        "world.toml",
        &format!("format_version = 1\nname = \"small\"\npacks = [\"base\"]\nlineage = [{list}]\n"),
    );
    let base = r#"
[[thing]]
id = 1
name = "Short Bow"
int.skill = 2
int.power = 10
price = 12.5

[[thing]]
id = 2
name = "Long Bow"
int.skill = 2
int.power = 25
price = 40.0

[[thing]]
id = 3
name = "Broad Sword"
int.skill = 11
int.power = 30

[[thing]]
id = 4
name = "Smith"
wares = [{ class = 1 }, { class = 3 }]

[[thing]]
id = 5
name = "Guard"
skill.Bow = { sac = 3, level = 120 }
skill.Sword = { sac = 2, level = 200 }
skill.Axe = { sac = 2, level = 90 }
"#;
    s.put("base/things.toml", base);
    let patches = [
        "",
        // The smith's list written out whole again, with one more on it.
        "[[thing]]\nid = 4\nwares = [{ class = 1 }, { class = 3 }, { class = 2 }]\n",
        "[[thing]]\nid = 1\nint.power = 12\n",
        "[[thing]]\nid = 6\nname = \"Crossbow\"\nint.skill = 3\n",
    ];
    for (n, (id, rows)) in ids.iter().zip(patches).enumerate() {
        let after = n.checked_sub(1).map_or("", |b| ids[b]);
        s.put(
            &format!("patches/{id}/patch.toml"),
            &format!(
                "format_version = 1\nid = \"{id}\"\ntitle = \"{id}\"\ndate = \"{}-01\"\nafter = \"{after}\"\npacks = [\"rows\"]\n",
                &id[..7]
            ),
        );
        s.put(&format!("patches/{id}/packs/rows/things.toml"), rows);
    }
    let a = open(&s);
    (s, a)
}

const B: usize = 2;

pub fn at(month: &str, what: What) -> Act {
    Act {
        month: month.into(),
        what,
        ..Act::default()
    }
}

pub fn set(item: &str, fields: &[(&str, Option<&str>)]) -> What {
    What::Set {
        item: item.into(),
        fields: fields.iter().map(|(f, v)| turn(f, v.map(value))).collect(),
    }
}

/// What `item`'s field reads at layer `at`, as text.
pub fn reads(view: &View<'_>, item: &str, field: &str, at: usize) -> Option<String> {
    let s = view.state(view.item(item)?, at);
    Some(
        view.value(s.get(view.name_id(field)?)?.value)
            .to_toml()
            .to_string(),
    )
}

#[test]
fn a_new_row_goes_where_its_month_keeps_such_rows_and_says_whose_it_is() {
    let s = Scratch::new("home");
    s.put("world.toml", "format_version = 1\nname = \"w\"\npacks = [\"base\"]\nlineage = [\"2001-01-a\", \"2001-02-bare\"]\n[ids]\nclasses = [900, 903]\n");
    s.put(
        "base/pack.toml",
        "name = \"base\"\nlicense = \"MIT\"\nauthors = [\"elsewhere\", \"The World\"]\n",
    );
    s.put(
        "base/things.toml",
        "[[thing]]\nid = 1\nint.a = 1\n[[spot]]\nguid = 1\ncell = 0x10001\n",
    );
    let patch = |id: &str, after: &str, packs: &str| {
        let day = &id[..7];
        s.put(
            &format!("patches/{id}/patch.toml"),
            &format!("format_version = 1\nid = \"{id}\"\ntitle = \"A {id}\"\ndate = \"{day}-01\"\nafter = \"{after}\"\npacks = [{packs}]\n"),
        );
    };
    patch("2001-01-a", "", "\"things\", \"spots\"");
    patch("2001-02-bare", "2001-01-a", "");
    let at_a = "patches/2001-01-a/packs";
    s.put(
        &format!("{at_a}/things/pack.toml"),
        "name = \"things\"\nauthors = [\"The World\"]\n",
    );
    s.put(
        &format!("{at_a}/things/t.toml"),
        "[[thing]]\nid = 900\nint.a = 1\n[[spot]]\nguid = 9\ncell = 0x10001\n",
    );
    s.put(
        &format!("{at_a}/spots/s.toml"),
        "[[spot]]\nguid = 2\ncell = 0x10001\n[[spot]]\nguid = 3\ncell = 0x10001\n",
    );
    let a = open(&s);
    let mut w = Work::by("someone");
    let make = |item: &str, field: &str, v: i64| What::Make {
        item: item.into(),
        like: None,
        fields: vec![turn(field, Some(v.into()))],
    };
    // The next number of the world's own, whatever month took the one before.
    let own = lyceum_annals::repository::own_classes(&a.world).unwrap();
    let kind = a.schema.kind("thing").unwrap();
    assert_eq!(w.over(&a).free_number(kind, own.clone()), Some(901));
    for act in [
        at("2001-01-a", make("thing 901", "int.a", 4)),
        at("2001-01-a", make("spot 0x0004", "cell", 0x1_0001)),
        at("2001-02-bare", set("thing 1", &[("int.a", Some("5"))])),
    ] {
        assert_eq!(w.act_on(&a, act), Ok(true));
    }
    assert_eq!(w.over(&a).free_number(kind, own.clone()), Some(902));
    assert_eq!(w.over(&a).free_number(kind, 900..=901), None);
    // A person's new things stay together, wherever the first of them went.
    assert_eq!(w.over(&a).new_number(kind), Some(902));
    // The first of them goes anywhere after those there are.
    let first = Work::by("ada").over(&a).new_number(kind).unwrap();
    assert!(first > 900, "{first}");
    let files: BTreeMap<String, String> = w
        .over(&a)
        .files()
        .unwrap()
        .into_iter()
        .map(|(p, t)| {
            let p = p
                .strip_prefix(s.path())
                .unwrap()
                .to_string_lossy()
                .replace('\\', "/");
            (p, t.unwrap())
        })
        .collect();
    let names: Vec<&str> = files.keys().map(String::as_str).collect();
    assert_eq!(
        names,
        [
            "patches/2001-01-a/packs/spots/landblock/0001.toml",
            "patches/2001-01-a/packs/things/thing/901.toml",
            // The bare month has a pack now, named as it is, in the world's own name.
            "patches/2001-02-bare/packs/bare/pack.toml",
            "patches/2001-02-bare/packs/bare/thing/001.toml",
            "patches/2001-02-bare/patch.toml",
        ]
    );
    let header = table(&files[names[2]]);
    assert_eq!(header["license"].as_str(), Some("MIT"));
    assert_eq!(header["authors"].to_string(), "[\"The World\"]");
    assert!(files[names[4]].contains("packs = [\"bare\"]"));
    // A row is by the author its pack names; one whose pack names none, by the person.
    assert!(
        files[names[1]].contains("by = \"The World\""),
        "{}",
        files[names[1]]
    );
    assert!(
        files[names[0]].contains("by = \"someone\""),
        "{}",
        files[names[0]]
    );
    lyceum_annals::save::write(&w.over(&a).files().unwrap()).unwrap();
    let b = open(&s);
    assert_eq!(world(&b, &|n| b.item(n)), all(&w.over(&a)));
}

/// A rule done at patch `b`, over the small world.
fn ruled(text: &str) -> (Annals, Work) {
    let (_s, a) = small();
    let mut w = Work::by("someone");
    let done = w.act_on(&a, at("2001-02-b", What::Rule(rule(text))));
    assert_eq!(done, Ok(true), "{text}");
    (a, w)
}

#[test]
fn a_rule_sets_a_field_of_all_it_is_about_and_leaves_its_exceptions() {
    let (a, w) =
        ruled("of = 'int.skill = 2'\nbut = ['thing 2']\ndo = [{ set = 'int.skill', to = 47 }]");
    let v = w.over(&a);
    assert_eq!(reads(&v, "thing 1", "int.skill", B).as_deref(), Some("47"));
    assert_eq!(
        reads(&v, "thing 1", "int.skill", B - 1).as_deref(),
        Some("2")
    );
    assert_eq!(reads(&v, "thing 2", "int.skill", 4).as_deref(), Some("2"));
    assert_eq!(reads(&v, "thing 3", "int.skill", 4).as_deref(), Some("11"));
    // One the world gets later isn't there to be changed yet.
    assert_eq!(reads(&v, "thing 6", "int.skill", 4).as_deref(), Some("3"));

    let r =
        rule("of = 'int.skill = 2, 47'\nbut = ['thing 2']\ndo = [{ set = 'int.skill', to = 47 }]");
    let p = r.plan(&v, B).unwrap();
    assert!(p.changes.is_empty());
    let name = |i: &lyceum_annals::ItemId| v.item_name(*i).to_owned();
    assert_eq!(
        p.so_already.iter().map(name).collect::<Vec<_>>(),
        ["thing 1"]
    );
    assert_eq!(p.left.iter().map(name).collect::<Vec<_>>(), ["thing 2"]);
}

#[test]
fn a_rule_reckons_numbers_and_keeps_them_in_bounds() {
    let (a, w) = ruled(
        "of = 'has:power'\ndo = [{ reckon = 'power', times = 1.5, plus = 1, most = 40 }, { reckon = 'price', times = 0.5 }]",
    );
    let v = w.over(&a);
    let power = |n: &str, at| reads(&v, n, "int.power", at).unwrap();
    assert_eq!(
        [1, 2, 3].map(|n| power(&format!("thing {n}"), B)),
        ["16", "39", "40"]
    );
    // The next patch says something else of the first, and says it still.
    assert_eq!(power("thing 1", 3), "12");
    assert_eq!(reads(&v, "thing 1", "price", B).as_deref(), Some("6.25"));
    assert_eq!(reads(&v, "thing 3", "price", B), None);
}

#[test]
fn deeds_of_one_rule_read_the_thing_as_it_was() {
    // Each takes what the other had; a list of old and new goes by another field.
    let (a, w) = ruled(
        "of = 'kind:thing skill = 2, 11'\n[[do]]\ncopy = 'int.power'\nto = 'int.skill'\n[[do]]\ncopy = 'int.skill'\nto = 'int.power'\n[[do]]\ntrade = 'name'\nby = 'int.skill'\nlist = [[2, 'Bow'], [11, 'Sword']]",
    );
    let v = w.over(&a);
    assert_eq!(reads(&v, "thing 2", "int.skill", B).as_deref(), Some("25"));
    assert_eq!(reads(&v, "thing 2", "int.power", B).as_deref(), Some("2"));
    assert_eq!(reads(&v, "thing 2", "name", B).as_deref(), Some("\"Bow\""));
    assert_eq!(
        reads(&v, "thing 3", "name", B).as_deref(),
        Some("\"Sword\"")
    );
}

#[test]
fn entries_of_a_table_come_to_new_names_and_the_best_of_them_stays() {
    let (a, w) = ruled(
        "of = 'has:skill.Sword'\n[[do]]\nrename = 'skill'\nbest = 'level'\nlist = [['Sword', 'Heavy'], ['Axe', 'Heavy'], ['Bow', 'Missile'], ['Dagger', 'Finesse']]",
    );
    let v = w.over(&a);
    let skill = |n: &str| reads(&v, "thing 5", &format!("skill.{n}"), B);
    assert_eq!(skill("Heavy").as_deref(), Some("{ level = 200, sac = 2 }"));
    assert_eq!(
        skill("Missile").as_deref(),
        Some("{ level = 120, sac = 3 }")
    );
    assert_eq!(skill("Finesse"), None);
    for old in ["Sword", "Axe", "Bow"] {
        assert_eq!(skill(old), None, "{old}");
    }
    assert!(reads(&v, "thing 5", "skill.Axe", B - 1).is_some());
}

#[test]
fn words_and_entries_change_where_they_stand() {
    let (a, w) = ruled("of = 'Bow'\n[[do]]\nwords = 'name'\nold = 'Bow'\nnew = 'Yew Bow'");
    let v = w.over(&a);
    assert_eq!(
        reads(&v, "thing 1", "name", B).as_deref(),
        Some("\"Short Yew Bow\"")
    );
    let (a, w) = ruled(
        "of = 'wares.class = 3'\n[[do]]\nentries = 'wares'\nput = [{ class = 9 }, { class = 1 }]\ntake = [{ class = 3 }]",
    );
    let v = w.over(&a);
    let wares = |at| reads(&v, "thing 4", "wares", at).unwrap();
    assert_eq!(wares(B), "[{ class = 1 }, { class = 2 }, { class = 9 }]");
    // A part of an entry, there in each.
    let (a, w) = ruled("of = 'has:wares'\n[[do]]\ntrade = 'wares.class'\nlist = [[1, 100]]");
    let v = w.over(&a);
    let wares = reads(&v, "thing 4", "wares", B).unwrap();
    assert_eq!(wares, "[{ class = 100 }, { class = 3 }, { class = 2 }]");
}

#[test]
fn an_entry_gets_other_parts_where_it_stands_and_keeps_the_rest() {
    // It is where the old one was; one that the list has already isn't there twice.
    for (list, want) in [
        (
            "[[{ class = 1 }, { class = 8, many = 5 }]]",
            "[{ class = 8, many = 5 }, { class = 3 }, { class = 2 }]",
        ),
        (
            "[[{ class = 1 }, { many = 5 }], [{ class = 2 }, { class = 1 }]]",
            "[{ class = 1, many = 5 }, { class = 3 }, { class = 1 }]",
        ),
        // Two change places, and one that is so already stays.
        (
            "[[{ class = 1 }, { class = 3 }], [{ class = 3 }, { class = 1 }]]",
            "[{ class = 3 }, { class = 1 }, { class = 2 }]",
        ),
        (
            "[[{ class = 1 }, { class = 1 }], [{ class = 3 }, { class = 1 }]]",
            "[{ class = 1 }, { class = 2 }]",
        ),
        // Both come to be one thing, which is there once.
        (
            "[[{ class = 1 }, { class = 9 }], [{ class = 3 }, { class = 9 }]]",
            "[{ class = 9 }, { class = 2 }]",
        ),
        (
            "[[{ class = 1 }, { class = 2 }]]",
            "[{ class = 3 }, { class = 2 }]",
        ),
        (
            "[[{ class = 1, many = 2 }, { class = 8 }], [{ class = 3 }, { class = 4 }]]",
            "[{ class = 1 }, { class = 4 }, { class = 2 }]",
        ),
    ] {
        let text = format!("of = 'has:wares'\n[[do]]\nswap = 'wares'\nlist = {list}");
        let (a, w) = ruled(&text);
        let v = w.over(&a);
        assert_eq!(reads(&v, "thing 4", "wares", B).unwrap(), want, "{list}");
        // The months before it are as they were.
        let before = reads(&v, "thing 4", "wares", B - 1);
        assert_eq!(
            before,
            reads(&Work::default().over(&a), "thing 4", "wares", B - 1)
        );
    }
}

#[test]
fn as_many_entries_as_were_alike_are_alike_after() {
    let (a, mut w) = ruled(
        "of = 'thing 4'\n[[do]]\nset = 'wares'\nto = [{ class = 1 }, { class = 1 }, { class = 3 }]",
    );
    let swap = "of = 'thing 4'\n[[do]]\nswap = 'wares'\nlist = [[{ class = 1 }, { class = 8 }]]";
    w.act_on(&a, at("2001-02-b", What::Rule(rule(swap))))
        .unwrap();
    let wares = reads(&w.over(&a), "thing 4", "wares", B).unwrap();
    assert_eq!(wares, "[{ class = 8 }, { class = 8 }, { class = 3 }]");
}

#[test]
fn two_entries_of_a_table_change_names() {
    let (a, w) = ruled(
        "of = 'thing 5'\n[[do]]\nrename = 'skill'\nbest = 'level'\nlist = [['Sword', 'Axe'], ['Axe', 'Sword'], ['Bow', 'Bow']]",
    );
    let v = w.over(&a);
    let skill = |n: &str| reads(&v, "thing 5", &format!("skill.{n}"), B).unwrap();
    assert_eq!(skill("Axe"), "{ level = 200, sac = 2 }");
    assert_eq!(skill("Sword"), "{ level = 90, sac = 2 }");
    assert_eq!(skill("Bow"), "{ level = 120, sac = 3 }");
}

#[test]
fn a_rule_takes_things_out_and_says_what_it_cannot_do() {
    let (a, w) = ruled("of = 'skill = 2'\ndo = [{ take_out = true }]");
    let v = w.over(&a);
    for n in ["thing 1", "thing 2"] {
        assert!(!v.state(v.item(n).unwrap(), 4).present, "{n}");
        assert!(v.state(v.item(n).unwrap(), B - 1).present, "{n}");
    }
    let mut w = Work::default();
    for (text, why) in [
        (
            "of = 'skill = 2'\ndo = [{ reckon = 'powre', plus = 1 }]",
            "no field called powre",
        ),
        ("of = 'skill >'\ndo = []", ""),
    ] {
        let e = w
            .act_on(&a, at("2001-02-b", What::Rule(rule(text))))
            .unwrap_err();
        assert!(e.contains(why), "{e}");
    }
    assert_eq!(w.acts().len(), 0);
    assert!(w.draft().is_empty());
}

#[test]
fn a_rule_brings_what_comes_later_and_what_later_months_say() {
    let (_s, a) = small();
    let mut w = Work::by("someone");
    let bring = rule("of = 'kind:thing is:later'\ndo = [{ bring = true }]");
    assert_eq!(w.act_on(&a, at("2001-01-a", What::Rule(bring))), Ok(true));
    let v = w.over(&a);
    assert_eq!(reads(&v, "thing 6", "int.skill", 1).as_deref(), Some("3"));
    assert_eq!(reads(&v, "thing 6", "int.skill", 0), None);
    // The first bow's power, and the smith's wares, as the third patch has them; what isn't there
    // then stays as it is.
    let then = rule(
        "of = 'kind:thing'\ndo = [{ as = 'int', in = '2001-03-c' }, { as = 'wares', in = '2001-03-c' }]",
    );
    assert_eq!(w.act_on(&a, at("2001-01-a", What::Rule(then))), Ok(true));
    let v = w.over(&a);
    assert_eq!(reads(&v, "thing 1", "int.power", 1).as_deref(), Some("12"));
    assert_eq!(reads(&v, "thing 1", "int.power", 0).as_deref(), Some("10"));
    assert!(reads(&v, "thing 4", "wares", 1).is_some_and(|w| w.contains("class = 2")));
    let e = rule("of = 'kind:thing'\ndo = [{ as = 'int', in = 'never' }]")
        .plan(&v, 1)
        .unwrap_err();
    assert!(e.contains("no month never"), "{e}");
}

#[test]
fn a_new_thing_is_like_another_and_its_number_is_its_name() {
    let (_s, a) = small();
    let mut w = Work::by("someone");
    let make = |item: &str, like: &str, month: &str| {
        at(
            month,
            What::Make {
                item: item.into(),
                like: Some(like.into()),
                fields: vec![turn("name", Some("Yew Bow".into()))],
            },
        )
    };
    assert_eq!(
        w.act_on(&a, make("thing 900", "thing 2", "2001-02-b")),
        Ok(true)
    );
    let v = w.over(&a);
    let thing = |f: &str| reads(&v, "thing 900", f, 4);
    assert_eq!(thing("id").as_deref(), Some("900"));
    assert_eq!(thing("name").as_deref(), Some("\"Yew Bow\""));
    assert_eq!(thing("int.power").as_deref(), Some("25"));
    assert!(!v.state(v.item("thing 900").unwrap(), B - 1).present);
    // A number somebody has, and one a later month gives.
    for (item, why) in [("thing 3", "already"), ("thing 6", "added in April 2001")] {
        let e = w
            .act_on(&a, make(item, "thing 2", "2001-02-b"))
            .unwrap_err();
        assert!(e.contains(why), "{e}");
    }
    // One that was taken out comes again as it last was.
    assert_eq!(
        w.act_on(
            &a,
            at(
                "2001-01-a",
                What::TakeOut {
                    item: "thing 3".into()
                }
            )
        ),
        Ok(true)
    );
    let again = What::Make {
        item: "thing 3".into(),
        like: Some("thing 3".into()),
        fields: Vec::new(),
    };
    assert_eq!(w.act_on(&a, at("2001-03-c", again)), Ok(true));
    let v = w.over(&a);
    let there: Vec<bool> = (0..5)
        .map(|k| v.state(v.item("thing 3").unwrap(), k).present)
        .collect();
    assert_eq!(there, [true, false, false, true, true]);
    assert_eq!(reads(&v, "thing 3", "int.power", 4).as_deref(), Some("30"));
}

#[test]
fn what_an_act_does_can_end() {
    let (_s, a) = small();
    let mut w = Work::by("someone");
    // For two months the smith has something else to sell, and is dearer.
    let ware = "[{ class = 8 }, { class = 1 }, { class = 3 }]";
    let fair = Act {
        until: Some("2001-03-c".into()),
        ..at(
            "2001-01-a",
            What::Several(vec![
                set("thing 4", &[("wares", Some(ware)), ("price", Some("2.0"))]),
                What::TakeOut {
                    item: "thing 5".into(),
                },
            ]),
        )
    };
    assert_eq!(w.act_on(&a, fair), Ok(true));
    let v = w.over(&a);
    let wares: Vec<String> = (0..5)
        .map(|k| reads(&v, "thing 4", "wares", k).unwrap())
        .collect();
    let (was, now) = (
        "[{ class = 1 }, { class = 3 }",
        "[{ class = 8 }, { class = 1 }, { class = 3 }",
    );
    assert_eq!(
        wares,
        [
            format!("{was}]"),
            format!("{now}]"),
            format!("{now}, {{ class = 2 }}]"),
            format!("{was}, {{ class = 2 }}]"),
            format!("{was}, {{ class = 2 }}]"),
        ]
    );
    let price = |k| reads(&v, "thing 4", "price", k);
    assert_eq!(
        [0, 1, 2, 3, 4].map(price).map(|p| p.is_some()),
        [false, true, true, false, false]
    );
    let there = |k| v.state(v.item("thing 5").unwrap(), k).present;
    assert_eq!([0, 1, 2, 3, 4].map(there), [true, false, false, true, true]);
    // An end before the start isn't one.
    let e = w
        .act_on(
            &a,
            Act {
                until: Some("2001-01-a".into()),
                ..at(
                    "2001-02-b",
                    What::TakeOut {
                        item: "thing 1".into(),
                    },
                )
            },
        )
        .unwrap_err();
    assert!(e.contains("must end after"), "{e}");
}

#[test]
fn an_act_changed_or_dropped_has_what_follows_done_again() {
    let (_s, a) = small();
    let mut w = Work::by("someone");
    let make = What::Make {
        item: "thing 900".into(),
        like: Some("thing 2".into()),
        fields: Vec::new(),
    };
    let ware = "[{ class = 1 }, { class = 3 }, { class = 2 }, { class = 900 }]";
    let acts = [
        at("2001-02-b", make),
        at("2001-02-b", set("thing 4", &[("wares", Some(ware))])),
        at("2001-02-b", set("thing 900", &[("int.power", Some("70"))])),
        at(
            "2001-02-b",
            What::Rule(rule(
                "of = 'power = 70'\ndo = [{ reckon = 'power', plus = 5 }]",
            )),
        ),
    ];
    for act in &acts {
        assert_eq!(w.act_on(&a, act.clone()), Ok(true));
    }
    let done = all(&w.over(&a));
    let power = |w: &Work| reads(&w.over(&a), "thing 900", "int.power", 4);
    assert_eq!(power(&w).as_deref(), Some("75"));
    // Another number earlier: the rule after it finds nothing.
    let lower = at("2001-02-b", set("thing 900", &[("int.power", Some("60"))]));
    w.change_act(&a, 2, lower).unwrap();
    assert_eq!(power(&w).as_deref(), Some("60"));
    assert_eq!(w.acts().len(), 4);
    assert!(w.items_of(3).is_empty());
    // Without the thing itself, what changes it can't be done; the shop's list still can.
    w.drop_act(&a, 0);
    assert_eq!(w.refused(0), None);
    assert_eq!(
        w.refused(1),
        Some("thing 900 doesn't exist in February 2001")
    );
    assert_eq!(power(&w), None);
    // And all of it back.
    assert!(w.undo(&a).is_some());
    assert!(w.undo(&a).is_some());
    assert_eq!(all(&w.over(&a)), done);
    assert_eq!(w.acts().cloned().collect::<Vec<_>>().len(), 4);
    // An act that is refused changes nothing.
    let bad = at(
        "2001-02-b",
        What::TakeOut {
            item: "thing 6".into(),
        },
    );
    assert!(w.change_act(&a, 1, bad).is_err());
    assert_eq!(all(&w.over(&a)), done);
    // What act a value is from.
    let v = w.over(&a);
    let (item, f) = (v.item("thing 900").unwrap(), v.name_id("int.power"));
    assert_eq!(w.act_of(item, B, f), Some(3));
    assert_eq!(w.act_of(item, B, None), Some(0));
    assert_eq!(w.items_of(3), [item]);
}

#[test]
fn a_hand_still_moving_is_one_act() {
    let (_s, a) = small();
    let mut w = Work::by("someone");
    let first = all(&w.over(&a));
    let power = |n: &str| at("2001-02-b", set("thing 3", &[("int.power", Some(n))]));
    assert_eq!(w.act_on(&a, power("31")), Ok(true));
    for n in ["32", "33", "34"] {
        assert_eq!(w.act_again(&a, power(n)), Ok(true));
    }
    assert_eq!(w.acts().len(), 1);
    let What::Set { fields, .. } = &w.act(0).unwrap().what else {
        panic!("another act");
    };
    assert_eq!(
        (&fields[0].was, &fields[0].now),
        (&Some(value("30")), &Some(value("34")))
    );
    // Back where it began, it has done nothing.
    assert_eq!(w.act_again(&a, power("30")), Ok(false));
    assert_eq!(w.acts().len(), 0);
    assert_eq!(all(&w.over(&a)), first);
}

#[test]
fn what_goes_on_with_a_thing_is_part_of_the_act_before() {
    let (_s, a) = small();
    let mut w = Work::by("someone");
    let first = all(&w.over(&a));
    let one = |fields: &[(&str, Option<&str>)]| at("2001-02-b", set("thing 3", fields));
    let power = |w: &Work| reads(&w.over(&a), "thing 3", "int.power", B);
    assert_eq!(w.act_on(&a, one(&[("int.power", Some("31"))])), Ok(true));
    assert_eq!(w.act_on(&a, one(&[("int.speed", Some("5"))])), Ok(true));
    assert_eq!(w.act_on(&a, one(&[("int.power", Some("32"))])), Ok(true));
    // One act: each field as it was before the first, and as it is after the last.
    assert_eq!(w.acts().len(), 1);
    let What::Set { fields, .. } = &w.act(0).unwrap().what else {
        panic!("another act");
    };
    let turned: Vec<_> = fields.iter().map(|t| (&*t.field, &t.was, &t.now)).collect();
    assert_eq!(
        turned,
        [
            ("int.power", &Some(value("30")), &Some(value("32"))),
            ("int.speed", &None, &Some(value("5"))),
        ]
    );
    // What it says already is no change, and each edit is taken back by itself.
    assert_eq!(w.act_on(&a, one(&[("int.power", Some("32"))])), Ok(false));
    let done = all(&w.over(&a));
    assert!(w.undo(&a).is_some());
    assert_eq!(power(&w).as_deref(), Some("31"));
    assert!(w.undo(&a).is_some() && w.undo(&a).is_some());
    assert_eq!((all(&w.over(&a)), w.can()), (first.clone(), (false, true)));
    assert!(w.redo(&a).is_some() && w.redo(&a).is_some() && w.redo(&a).is_some());
    assert_eq!(all(&w.over(&a)), done);
    // A hand that moves on with it is one step more, however often it moves.
    for (n, moved) in [("33", false), ("34", true), ("35", true)] {
        let act = one(&[("int.power", Some(n))]);
        let did = if moved {
            w.act_again(&a, act)
        } else {
            w.act_on(&a, act)
        };
        assert_eq!(did, Ok(true));
    }
    assert_eq!((w.acts().len(), power(&w).as_deref()), (1, Some("35")));
    assert!(w.undo(&a).is_some());
    assert_eq!(all(&w.over(&a)), done);
    // Typed back as it was, nothing of it is left.
    assert_eq!(w.act_on(&a, one(&[("int.power", Some("30"))])), Ok(true));
    assert_eq!(w.act_on(&a, one(&[("int.speed", None)])), Ok(true));
    assert_eq!((w.acts().len(), all(&w.over(&a))), (0, first));
    assert!(w.undo(&a).is_some());
    assert_eq!(w.acts().len(), 1);
    // Another month, another thing, or one that says why, is an act of its own.
    let early = at("2001-01-a", set("thing 3", &[("int.power", Some("29"))]));
    assert_eq!(w.act_on(&a, early), Ok(true));
    let mut said = one(&[("int.power", Some("36"))]);
    said.title = "Stronger".to_owned();
    assert_eq!(w.act_on(&a, said), Ok(true));
    assert_eq!(w.act_on(&a, one(&[("int.power", Some("37"))])), Ok(true));
    let n = w.acts().len();
    assert_eq!((n, w.act(n - 1).unwrap().title.as_str()), (3, "Stronger"));
    // What goes on with one that stays past the world on file stays too; one that stays begins
    // an act of its own after one that doesn't.
    let stays = |fields| Act {
        stays: true,
        ..one(fields)
    };
    assert_eq!(w.act_on(&a, stays(&[("int.power", Some("38"))])), Ok(true));
    assert_eq!(w.act_on(&a, one(&[("int.speed", Some("6"))])), Ok(true));
    assert_eq!(w.acts().len(), 4);
    let what = set(
        "thing 3",
        &[("int.power", Some("38")), ("int.speed", Some("6"))],
    );
    let What::Set { fields, .. } = &w.act(3).unwrap().what else {
        panic!("another act");
    };
    let What::Set { fields: want, .. } = what else {
        unreachable!()
    };
    let now = |all: &[Turn]| -> Vec<_> { all.iter().map(|t| t.now.clone()).collect() };
    assert_eq!((now(fields), w.act(3).unwrap().stays), (now(&want), true));
}

#[test]
fn a_new_thing_is_made_with_what_is_typed_into_it() {
    let (_s, a) = small();
    let mut w = Work::by("someone");
    let make = What::Make {
        item: "thing 900".into(),
        like: Some("thing 2".into()),
        fields: Vec::new(),
    };
    assert_eq!(w.act_on(&a, at("2001-02-b", make)), Ok(true));
    for power in ["7", "8"] {
        let edit = set("thing 900", &[("int.power", Some(power))]);
        assert_eq!(w.act_on(&a, at("2001-02-b", edit)), Ok(true));
    }
    let What::Make { fields, .. } = &w.act(0).unwrap().what else {
        panic!("another act");
    };
    assert_eq!((w.acts().len(), fields.len()), (1, 1));
    let power = |w: &Work| reads(&w.over(&a), "thing 900", "int.power", B);
    assert_eq!(power(&w).as_deref(), Some("8"));
    let (again, moved) = Work::read(&a, &w.text()).unwrap();
    assert!(moved.is_empty());
    assert_eq!(all(&again.over(&a)), all(&w.over(&a)));
    assert!(w.undo(&a).is_some());
    assert_eq!(power(&w).as_deref(), Some("7"));
}

#[test]
fn what_became_of_a_month_since_is_counted_by_acts() {
    let (_s, a) = small();
    let mut w = Work::default();
    let damage = |item: &str, v: &str| set(item, &[("int.power", Some(v))]);
    for (month, item) in [
        ("2001-01-a", "thing 1"),
        ("2001-01-a", "thing 2"),
        ("2001-02-b", "thing 3"),
    ] {
        w.act_on(&a, at(month, damage(item, "50"))).unwrap();
    }
    let then: Vec<Act> = w.acts().cloned().collect();
    assert_eq!(w.since(&a, &then, B), 0);
    // One more, one that does something else, one that is no more.
    w.act_on(&a, at("2001-02-b", damage("thing 1", "60")))
        .unwrap();
    assert_eq!(w.since(&a, &then, B), 1);
    let other = at("2001-01-a", damage("thing 2", "51"));
    w.change_act(&a, 1, other).unwrap();
    assert_eq!(w.since(&a, &then, B), 2);
    w.drop_act(&a, 0);
    assert_eq!(w.since(&a, &then, B), 3);
    // A month is none of what is done after it.
    assert_eq!(w.since(&a, &then, B - 1), 2);
    assert_eq!(w.since(&a, &then, 0), 0);
    // A reason changes nothing in it, nor does reading the work from its file.
    let now: Vec<Act> = w.acts().cloned().collect();
    w.explain(0, "Stronger", &Reason::default());
    let (read, _) = Work::read(&a, &w.text()).unwrap();
    assert_eq!((w.since(&a, &now, B), read.since(&a, &now, B)), (0, 0));
    w.undo(&a);
    w.undo(&a);
    assert_eq!(w.since(&a, &now, B), 1);
    w.redo(&a);
    assert_eq!(w.since(&a, &now, B), 0);
}

#[test]
fn acts_that_are_one_idea_are_made_one() {
    let (_s, a) = small();
    let mut w = Work::by("someone");
    let power = |thing: &str, n: &str| at("2001-02-b", set(thing, &[("int.power", Some(n))]));
    let mut why = power("thing 2", "22");
    why.why.text = "They were too weak".to_owned();
    for act in [
        power("thing 1", "11"),
        why,
        power("thing 3", "33"),
        power("thing 1", "12"),
        at("2001-01-a", set("thing 2", &[("int.speed", Some("1"))])),
    ] {
        assert_eq!(w.act_on(&a, act), Ok(true));
    }
    let done = all(&w.over(&a));
    // Of two months, or with one between that is about the same thing, they stay apart.
    let e = w.join(&a, &[0, 4]).unwrap_err();
    assert!(e.contains("the same month"), "{e}");
    assert_eq!(w.acts().len(), 5);
    // The two edits of the first thing are one in it, and the reason one of them gave is all's.
    let touched = w.join(&a, &[0, 1, 3]).unwrap();
    assert!(touched.len() >= 2);
    let act = w.act(0).unwrap();
    let What::Several(all_of_it) = &act.what else {
        panic!("another act");
    };
    assert_eq!(all_of_it.len(), 2);
    assert_eq!(act.why.text, "They were too weak");
    assert_eq!((w.acts().len(), all(&w.over(&a))), (3, done.clone()));
    let e = {
        let mut w = w.clone();
        assert_eq!(w.act_on(&a, power("thing 3", "34")), Ok(true));
        assert_eq!(w.act_on(&a, power("thing 1", "13")), Ok(true));
        // Between the two of thing 3 nothing else is about it: they are one. Not so of thing 1.
        assert!(w.clone().join(&a, &[1, 3]).is_ok());
        w.act_on(&a, power("thing 3", "35")).unwrap();
        w.join(&a, &[1, 5]).unwrap_err()
    };
    assert!(e.contains("the same content"), "{e}");
    assert!(w.undo(&a).is_some());
    assert_eq!((w.acts().len(), all(&w.over(&a))), (5, done));
}

/// What was done in between a rule, or a thing put back, stays there when all of it is made one.
#[test]
fn acts_made_one_do_what_they_did_one_after_the_other() {
    let (_s, a) = small();
    let month = |what| at("2001-02-b", what);
    let wares = |classes: &[i64]| {
        let all: Vec<String> = classes
            .iter()
            .map(|c| format!("{{ class = {c} }}"))
            .collect();
        let all = format!("[{}]", all.join(", "));
        month(set("thing 4", &[("wares", Some(&all))]))
    };
    let power = |n: &str| month(set("thing 1", &[("int.power", Some(n))]));
    let bows = "of = 'skill = 2'\ndo = [{ set = 'int.skill', to = 47 }]";
    let back = What::PutBack {
        item: "thing 1".into(),
    };
    for acts in [
        [
            wares(&[1, 3, 2, 8]),
            month(What::Rule(rule(bows))),
            wares(&[1, 3, 2, 8, 9]),
        ],
        [power("11"), month(back), power("14")],
    ] {
        let mut w = Work::by("someone");
        for act in acts {
            assert_eq!(w.act_on(&a, act), Ok(true));
        }
        let done = all(&w.over(&a));
        assert!(w.join(&a, &[0, 1, 2]).is_ok());
        assert_eq!((w.acts().len(), all(&w.over(&a))), (1, done.clone()));
        let (again, moved) = Work::read(&a, &w.text()).unwrap();
        assert_eq!((all(&again.over(&a)), moved), (done, vec![]));
    }
}

/// Whatever acts of a month are made one, the world with them in is the same.
#[test]
fn acts_by_chance_made_one_do_what_they_did() {
    let mut joined = 0;
    for seed in 0..120 {
        let s = Scratch::new("joined");
        toy::world_of(seed, 7, &s, false);
        let a = open(&s);
        let mut c = Chance::new(seed ^ 0x701E);
        let month = a.layers[c.below(a.layers.len())].id.clone();
        let mut w = Work::by("someone");
        for _ in 0..7 {
            let act = some_act(&mut c, &a);
            let act = at(&month, act.what);
            let _ = w.act_on(&a, act);
        }
        let done = all(&w.over(&a));
        let n = w.acts().len();
        let some: Vec<usize> = (0..n).filter(|_| !c.once_in(4)).collect();
        if some.len() < 2 || w.join(&a, &some).is_err() {
            continue;
        }
        assert_eq!(w.acts().len(), n + 1 - some.len());
        same(
            &all(&w.over(&a)),
            &done,
            &format!("seed {seed}: {some:?} of {:?}", w.text()),
        );
        joined += 1;
    }
    assert!(joined > 60, "{joined}");
}

/// A thing moved for a long time leaves what moving it once leaves.
#[test]
fn a_hand_that_moves_for_long_leaves_nothing_behind() {
    let left = |steps: i64| {
        let (_s, a) = small();
        let mut w = Work::by("someone");
        for n in 0..steps {
            let to = (n % 2 + 50).to_string();
            let act = at("2001-02-b", set("thing 1", &[("int.power", Some(&to))]));
            let did = match n {
                0 => w.act_on(&a, act),
                _ => w.act_again(&a, act),
            };
            assert_eq!(did, Ok(true));
        }
        assert_eq!(w.acts().len(), 1);
        format!("{:?}", w.draft()).len()
    };
    assert_eq!(left(2), left(500));
}

#[test]
fn work_done_over_a_world_that_moved_on_says_what_moved() {
    let (s, a) = small();
    let mut w = Work::by("someone");
    let ware = "[{ class = 1 }, { class = 3 }, { class = 2 }, { class = 8 }]";
    for what in [
        set("thing 3", &[("int.power", Some("35"))]),
        set("thing 4", &[("wares", Some(ware))]),
        set("thing 5", &[("int.power", Some("5"))]),
        set("thing 2", &[("price", Some("41.0"))]),
    ] {
        assert_eq!(w.act_on(&a, at("2001-02-b", what)), Ok(true));
    }
    let text = w.text();
    let (same, moved) = Work::read(&a, &text).unwrap();
    assert_eq!(moved, []);
    assert_eq!(all(&same.over(&a)), all(&w.over(&a)));
    // Someone else changed the sword, the smith's list and the bow, and took out the guard.
    s.put(
        "patches/2001-02-b/packs/rows/things.toml",
        "[[thing]]\nid = 4\nwares = [{ class = 3 }, { class = 2 }, { class = 5 }]\n\n[[thing]]\nid = 3\nint.power = 33\n\n[[thing]]\nid = 2\nprice = 41.0\n\n[[remove]]\nitems = [\"thing 5\"]\n",
    );
    let b = open(&s);
    let (w, moved) = Work::read(&b, &text).unwrap();
    let v = w.over(&b);
    assert_eq!(reads(&v, "thing 3", "int.power", B).as_deref(), Some("35"));
    let wares = reads(&v, "thing 4", "wares", B).unwrap();
    assert_eq!(
        wares,
        "[{ class = 3 }, { class = 2 }, { class = 8 }, { class = 5 }]"
    );
    let said: Vec<_> = moved
        .iter()
        .map(|m| {
            (
                m.act,
                m.item.as_str(),
                m.both,
                m.theirs.clone().map(|t| t.to_string()),
            )
        })
        .collect();
    assert_eq!(
        said,
        [
            (0, "thing 3", false, Some("33".to_owned())),
            (
                1,
                "thing 4",
                true,
                Some("[{ class = 3 }, { class = 2 }, { class = 5 }]".to_owned())
            ),
        ]
    );
    let refused: Vec<bool> = (0..4).map(|n| w.refused(n).is_some()).collect();
    assert_eq!(refused, [false, false, true, false]);
    // What others changed is what the acts are changes of now: written and read again, no more
    // has moved. But which of two values stands is open until someone says so.
    let (mut w, moved) = Work::read(&b, &w.text()).unwrap();
    assert_eq!(moved, []);
    let open = |w: &Work| -> Vec<(String, String)> {
        let (v, words) = (w.over(&b), b.words().with(&w.over(&b)));
        let open = Sum::of(&v, w).open(&v, w);
        open.iter().map(|o| o.said(&v, &words)).collect()
    };
    let sword = (
        "Broad Sword (thing 3): Int: power".to_owned(),
        "it was 30, this change makes it 35, but someone else changed it to 33".to_owned(),
    );
    let guard = "Change 3 can't be applied".to_owned();
    let all = open(&w);
    assert_eq!(all[0], sword);
    assert_eq!((all.len(), &all[1].0), (2, &guard));
    // Theirs stands: the act says nothing of it any more, and that was all it did.
    let act = w.act(0).unwrap().clone();
    assert_eq!(act.settled("thing 3", "int.power", false), None);
    let other = act.settled("thing 3", "price", false).unwrap();
    assert_eq!(other, act);
    // The person's stands: that is what the act does, and nothing is open.
    let mine = act.settled("thing 3", "int.power", true).unwrap();
    w.change_act(&b, 0, mine).unwrap();
    let power = |w: &Work| reads(&w.over(&b), "thing 3", "int.power", B);
    assert_eq!(power(&w).as_deref(), Some("35"));
    assert_eq!(open(&w).len(), 1);
    assert_eq!(open(&w)[0].0, guard);
    // Taken back, it is open again; and so it is when a later act touches something else, but not
    // when that says what it is.
    w.undo(&b).unwrap();
    assert_eq!(open(&w)[0], sword);
    let more = |f, v| at("2001-02-b", set("thing 3", &[(f, Some(v))]));
    assert_eq!(w.act_on(&b, more("price", "2.0")), Ok(true));
    assert_eq!(open(&w)[0], sword);
    assert_eq!(w.act_on(&b, more("int.power", "36")), Ok(true));
    assert_eq!(open(&w).len(), 1);
    assert_eq!(open(&w)[0].0, guard);
}

#[test]
fn a_search_written_down_in_the_words_used_before_finds_the_same() {
    let (_s, a) = small();
    let done = |of: &str| {
        let text = format!(
            "format = 1\n[[act]]\nmonth = '2001-02-b'\n[act.rule]\nof = '{of}'\n\
             do = [{{ set = 'price', to = 77.0 }}]\n"
        );
        let (work, moved) = Work::read(&a, &text).unwrap();
        assert_eq!(moved, []);
        all(&work.over(&a))
    };
    let nothing = all(&Work::by("someone").over(&a));
    for (now, before) in [
        ("kind:thing is:added,changed", "kind:thing is:new,changed"),
        ("kind:thing -is:added,removed", "kind:thing -is:new,out"),
    ] {
        assert_eq!(done(now), done(before));
        assert_ne!(done(now), nothing, "{now}");
    }
}

#[test]
fn work_reads_as_it_was_written() {
    let (_s, a) = small();
    let rules = [
        "of = 'skill = 2'\nbut = ['thing 1']\ndo = [{ set = 'int.skill', to = 47 }, { set = 'price' }]",
        "of = 'has:power'\ndo = [{ reckon = 'power', times = 1.5, plus = -1.0, least = 1.0, most = 40.0 }]",
        "of = 'has:power'\ndo = [{ copy = 'power', to = 'int.old' }, { trade = 'name', by = 'skill', list = [[2, 'Bow']] }]",
        "of = 'has:skill'\ndo = [{ rename = 'skill', best = 'level', list = [['Bow', 'Missile']] }]",
        "of = 'smith'\ndo = [{ words = 'name', old = 'Smith', new = 'Smithy' }, { entries = 'wares', put = [{ class = 9 }], take = [{ class = 1 }] }]",
        "of = 'guard'\ndo = [{ take_out = true }]",
        "of = 'is:later'\ndo = [{ bring = true }, { as = 'skill', in = '2001-03-c' }]",
    ];
    for r in rules {
        let r = rule(r);
        let t = lyceum_annals::work::rule_to(&r);
        assert_eq!(lyceum_annals::work::read_rule(&t).unwrap(), r, "{t}");
    }
    let mut w = Work::by("someone");
    w.say(Reason {
        text: "The notes of the patch".into(),
        how: lyceum_annals::How::Documented,
        links: vec!["https://example.com/notes".into()],
    });
    let some = |s: &str| Some(s.to_owned());
    for what in [
        What::Several(vec![
            set(
                "thing 3",
                &[("int.power", Some("35")), ("price", Some("1.5"))],
            ),
            What::Make {
                item: "thing 900".into(),
                like: some("thing 1"),
                fields: vec![turn("name", Some("Odd Bow".into()))],
            },
        ]),
        What::Bring {
            item: "thing 6".into(),
        },
        What::TakeOut {
            item: "thing 2".into(),
        },
        What::Rule(rule(rules[4])),
        What::PutBack {
            item: "thing 3".into(),
        },
    ] {
        let act = Act {
            title: "One of them".into(),
            why: Reason {
                text: "It says so".into(),
                ..Reason::default()
            },
            pack: some("rows"),
            ..at("2001-02-b", what)
        };
        assert_eq!(w.act_on(&a, act), Ok(true));
    }
    let text = w.text();
    let (again, moved) = Work::read(&a, &text).unwrap();
    assert_eq!(moved, []);
    assert_eq!(
        again.acts().collect::<Vec<_>>(),
        w.acts().collect::<Vec<_>>()
    );
    assert_eq!(again.reason(), w.reason());
    assert_eq!(again.text(), text);
    assert_eq!(all(&again.over(&a)), all(&w.over(&a)));
    assert!(Work::read(&a, "format = 4").is_err_and(|e| e.contains("newer")));
    assert!(Work::read(&a, "x = 2").is_err());
    // Nothing a person mistyped goes by unheard.
    let act = "format = 1\n[[act]]\nmonth = '2001-02-b'\n";
    for (more, says) in [
        (
            "sett = { item = 'thing 1' }",
            "change 1: a change can't have `sett`",
        ),
        (
            "set = { item = 'thing 1', field = [] }",
            "`set` can't have `field`",
        ),
        (
            "set = { item = 'thing 1', fields = [{ field = 'price', to = 2 }] }",
            "a field change can't have `to`",
        ),
        (
            "take_out = 'thing 1'\nbring = 'thing 6'",
            "more than one action",
        ),
        (
            "take_out = 'thing 1'\nhow = 'heard'",
            "`how` must be one of documented, measured",
        ),
        (
            "rule = { of = 'bow', do = [{ reckon = 'power', add = 1 }] }",
            "an action with `reckon` can't have `add`. Allowed: reckon, times, plus",
        ),
        (
            "rule = { of = 'bow', do = [{ add = 1 }] }",
            "an action must have one of set, reckon",
        ),
        ("rule = { off = 'bow', do = [] }", "a rule can't have `off`"),
    ] {
        let e = Work::read(&a, &format!("{act}{more}")).unwrap_err();
        assert!(e.contains(says), "{more}: {e}");
    }
}

// ---- a change to send -----------------------------------------------------------------------------

pub fn about() -> About {
    About {
        id: "a1b2".into(),
        revision: 2,
        title: "Stronger swords".into(),
        made_with: "a test".into(),
        world: "small".into(),
        release: "1.2.0".into(),
        commit: "abc".into(),
        credit: "Someone".into(),
        account: String::new(),
        terms: Some(Terms {
            license: "MIT".into(),
            text: "I share it so".into(),
            agreed: "2026-01-02".into(),
        }),
        replies: vec![lyceum_annals::Reply {
            revision: 1,
            act: 0,
            things: ["thing 1".to_owned()].into(),
            field: Some("price".into()),
            asked: "So much?".into(),
            text: "The shops of the time asked it.".into(),
        }],
    }
}

#[test]
fn a_change_says_what_came_of_it_and_is_done_again_elsewhere() {
    let (s, a) = small();
    let mut w = Work::by("someone");
    let mut act = |month: &str, what| assert_eq!(w.act_on(&a, at(month, what)), Ok(true));
    act("2001-01-a", set("thing 1", &[("int.power", Some("11"))]));
    act(
        "2001-01-a",
        set("thing 4", &[("wares", Some("[{ class = 1 }]"))]),
    );
    act(
        "2001-02-b",
        What::TakeOut {
            item: "thing 3".into(),
        },
    );
    act(
        "2001-02-b",
        What::Make {
            item: "thing 9".into(),
            like: Some("thing 1".into()),
            fields: vec![turn("name", Some("Odd Bow".into()))],
        },
    );
    let change = Change::of(&a, &w, about());
    let came: Vec<_> = change
        .came
        .iter()
        .map(|c| {
            (
                c.item.as_str(),
                c.month.as_str(),
                c.act,
                c.there,
                c.kept.join(" "),
                c.until.clone(),
            )
        })
        .collect();
    let there = (true, true);
    assert_eq!(
        came,
        [
            // The bow has another power from the third patch on.
            (
                "thing 1",
                "2001-01-a",
                Some(0),
                there,
                String::new(),
                Some(("2001-03-c".to_owned(), false))
            ),
            // The next patch writes the smith's list out whole: it goes on without the sword.
            (
                "thing 4",
                "2001-01-a",
                Some(1),
                there,
                "2001-02-b".to_owned(),
                None
            ),
            (
                "thing 3",
                "2001-02-b",
                Some(2),
                (true, false),
                String::new(),
                None
            ),
            (
                "thing 9",
                "2001-02-b",
                Some(3),
                (false, true),
                String::new(),
                None
            ),
        ]
    );
    assert_eq!(change.came[1].took, table("wares = [{ class = 3 }]"));
    assert!(change.came[1].put.is_empty() && change.came[1].now.is_empty());
    assert_eq!(change.came[2].was["name"].as_str(), Some("Broad Sword"));
    assert_eq!(change.came[3].now["int.power"].as_integer(), Some(11));

    // Sent and read, packed and plain, it is the same.
    let file = change.file().unwrap();
    assert!(file.starts_with(b"PK"));
    assert_eq!(file, change.file().unwrap());
    assert_eq!(Change::read(&file).unwrap(), change);
    assert_eq!(Change::read(change.text().as_bytes()).unwrap(), change);
    let over = change.over(&a).unwrap();
    assert_eq!((over.moved.len(), over.otherwise.len()), (0, 0));
    assert_eq!(all(&over.work.over(&a)), all(&w.over(&a)));

    // Over a world where the bow's power is changed in a second patch already, that one thing
    // comes out otherwise, and is said.
    s.put(
        "patches/2001-02-b/packs/rows/more.toml",
        "[[thing]]\nid = 1\nint.power = 15\n",
    );
    let b = open(&s);
    let over = change.over(&b).unwrap();
    let said: Vec<_> = over
        .otherwise
        .iter()
        .map(|o| (o.item.as_str(), o.month.as_str()))
        .collect();
    assert_eq!(said, [("thing 9", "2001-02-b")]);
    let power =
        |c: &Option<lyceum_annals::change::Came>| c.as_ref().unwrap().now["int.power"].as_integer();
    assert_eq!(power(&over.otherwise[0].theirs), Some(11));
    assert_eq!(power(&over.otherwise[0].here), Some(15));

    for (bytes, says) in [
        (&b"PK but no zip"[..], "zip"),
        (b"format = 4", "newer"),
        (b"what = 1", "isn't a change"),
        (b"\xFF\xFE", "text"),
    ] {
        let e = Change::read(bytes).unwrap_err();
        assert!(e.contains(says), "{e}");
    }
    assert!(Change::read(&vec![b' '; (64 << 20) + 1])
        .unwrap_err()
        .contains("too large"));
}

#[test]
fn things_that_changed_alike_are_told_as_one() {
    let (_s, a) = small();
    let mut w = Work::by("someone");
    for what in [
        What::Rule(rule(
            "of = 'int.skill = 2'\ndo = [{ set = 'int.skill', to = 47 }]",
        )),
        What::Rule(rule(
            "of = 'thing 5'\ndo = [{ rename = 'skill', list = [['Axe', 'Heavy']] }]",
        )),
        set("thing 3", &[("int.skill", Some("44"))]),
        set(
            "thing 4",
            &[("wares", Some("[{ class = 3 }, { class = 9 }]"))],
        ),
    ] {
        assert_eq!(w.act_on(&a, at("2001-01-a", what)), Ok(true));
    }
    let v = w.over(&a);
    let changes: Vec<_> = did(&v).into_iter().map(|d| d.changed).collect();
    let told = alike_of(&v, &changes);
    let name = |n| v.name(n).to_owned();
    let said: Vec<(Vec<String>, Vec<&str>)> = told
        .iter()
        .map(|t| {
            let shape = t
                .shape
                .iter()
                .map(|s| match s {
                    Shape::Other(f) => format!("{} is another", name(*f)),
                    Shape::Becomes(a, b) => format!("{} becomes {}", name(*a), name(*b)),
                    Shape::Entries { field, put, took } => {
                        format!("{} +{} -{}", name(*field), put.len(), took.len())
                    }
                    s => format!("{s:?}"),
                })
                .collect();
            let which = t.which.iter().map(|n| v.item_name(changes[*n].item));
            (shape, which.collect())
        })
        .collect();
    let line = |shape: &str, which: &[&'static str]| (vec![shape.to_owned()], which.to_vec());
    assert_eq!(said.len(), 3);
    assert_eq!(
        said[0],
        line("int.skill is another", &["thing 1", "thing 2", "thing 3"])
    );
    assert!(said.contains(&line("wares +1 -1", &["thing 4"])));
    assert!(said.contains(&line("skill.Axe becomes skill.Heavy", &["thing 5"])));
    // Two bows have the one skill and a sword another: the odd one stands out.
    let skill = v.name_id("int.skill").unwrap();
    let counts: Vec<usize> = told[0]
        .values(&changes, skill, skill)
        .iter()
        .map(|p| p.1)
        .collect();
    assert_eq!(counts, [2, 1]);
}

// ---- worlds and work by chance -------------------------------------------------------------------

/// An act by chance.
pub fn some_act(c: &mut Chance, a: &Annals) -> Act {
    let all = names();
    let ids: Vec<&str> = a.layers.iter().map(|l| l.id.as_str()).collect();
    let k = c.below(ids.len());
    let int = |c: &mut Chance| toml::Value::Integer(i64::try_from(c.below(3)).unwrap());
    let wares = |c: &mut Chance| -> toml::Value {
        (0..c.below(4))
            .map(|_| {
                let class: i64 = [0, 1, 2, 7, 9][c.below(5)];
                toml::Value::Table([("class".to_owned(), class.into())].into_iter().collect())
            })
            .collect::<Vec<_>>()
            .into()
    };
    let one = |c: &mut Chance| {
        let kind = c.below(11);
        // A thing is most often made of a number nothing has.
        let item = if kind >= 9 {
            ["thing 6", "thing 7", "spot 0x0004"][c.below(3)].to_owned()
        } else {
            all[c.below(all.len())].clone()
        };
        match kind {
            0..=2 => {
                let thing = item.starts_with("thing");
                let fields = if thing {
                    let f = ["int.a", "int.b", "wares"][c.below(3)];
                    let v = if f == "wares" { wares(c) } else { int(c) };
                    vec![turn(f, (!c.once_in(5)).then_some(v))]
                } else {
                    vec![turn("class", Some(int(c)))]
                };
                What::Set { item, fields }
            }
            3 | 9.. => What::Make {
                like: c.once_in(2).then(|| {
                    let kind = &item[..5];
                    let of: Vec<&String> = all.iter().filter(|n| n.starts_with(kind)).collect();
                    of[c.below(of.len())].clone()
                }),
                fields: if item.starts_with("spot") {
                    vec![turn("cell", Some(0x1_0001.into()))]
                } else {
                    vec![turn("int.a", Some(int(c)))]
                },
                item,
            },
            4 => What::TakeOut { item },
            5 => What::PutBack { item },
            6 => What::Bring { item },
            7 => What::Hold {
                item,
                field: c.once_in(2).then(|| "int.a".to_owned()),
            },
            _ => What::Rule(rule(
                [
                    "of = 'kind:thing a = 1'\nbut = ['thing 2']\ndo = [{ reckon = 'a', plus = 1 }]",
                    "of = 'kind:thing'\ndo = [{ copy = 'a', to = 'int.b' }]",
                    "of = 'wares.class = 2'\ndo = [{ entries = 'wares', put = [{ class = 9 }], take = [{ class = 2 }] }]",
                    "of = 'kind:spot class = 1'\ndo = [{ take_out = true }]",
                ][c.below(4)],
            )),
        }
    };
    let what = if c.once_in(5) {
        What::Several((0..2).map(|_| one(c)).collect())
    } else {
        one(c)
    };
    Act {
        until: (k + 1 < ids.len() && c.once_in(4))
            .then(|| ids[k + 1 + c.below(ids.len() - k - 1)].to_owned()),
        stays: c.once_in(4),
        ..at(ids[k], what)
    }
}

/// Behaviour: none (tooling: an editor's changes past a world whose state is known)
#[test]
fn what_stays_ends_at_no_world_on_file() {
    let [mut past, mut ended] = [0, 0];
    for seed in 0..60 {
        let s = Scratch::new("stays");
        toy::world_of(seed, 8, &s, false);
        let a = open(&s);
        let mut c = Chance::new(seed ^ 0x57A1);
        for _ in 0..12 {
            let act = Act {
                until: None,
                stays: false,
                ..some_act(&mut c, &a)
            };
            // What a world on file is told is not for an act to hold.
            if matches!(
                act.what,
                What::Hold { .. } | What::Yield { .. } | What::PutBack { .. }
            ) {
                continue;
            }
            // Of a thing that goes and comes again, another layer may say otherwise by itself.
            let from = a.layer(&act.month).unwrap();
            let ends = |stays: bool| {
                let act = Act {
                    stays,
                    ..act.clone()
                };
                let mut w = Work::by("someone");
                let did = w.act_on(&a, act) == Ok(true);
                let sum = Sum::of(&w.over(&a), &w);
                let here = sum.did.iter().filter(|d| d.changed.at == from);
                let ends: Vec<End> = here
                    .flat_map(|d| &d.outlook)
                    .map(|o| End::of(o, |_| false))
                    .collect();
                (did, ends)
            };
            let (does, without) = ends(false);
            let (did, with) = ends(true);
            // What reads so already may still stay so later.
            assert!(did || !does, "seed {seed}: {act:?}");
            let on_file = |e: &End| matches!(e, End::File(_));
            // Two deeds in one may be of one thing, the second ending the first.
            if !matches!(act.what, What::Several(_)) {
                assert!(!with.iter().any(on_file), "seed {seed}: {act:?} {with:?}");
            }
            past += usize::from(without.iter().any(on_file));
            ended += usize::from(with.iter().any(|e| matches!(e, End::Later(_))));
        }
    }
    assert!(past > 40 && ended > 20, "{past} {ended}");
}

/// Work by chance over the world of `seed`.
fn alike(seed: u64) -> [usize; 5] {
    let s = Scratch::new("works");
    toy::world_of(seed, 7, &s, false);
    let a = open(&s);
    let mut c = Chance::new(seed ^ 0x5A5A);
    let mut w = Work::by("someone");
    let mut tried = [0; 5];
    // What the world was after each thing done, to undo to.
    let mut seen = vec![all(&w.over(&a))];
    for _ in 0..(3 + c.below(10)) {
        let n = w.acts().len();
        if n > 0 && c.once_in(6) {
            // One that makes a thing, if there is one: what is done to it after can't be then.
            let makes = w
                .acts()
                .position(|act| matches!(act.what, What::Make { .. }));
            let any = c.below(n);
            w.drop_act(&a, makes.unwrap_or(any));
            tried[1] += 1;
            tried[4] += (0..n - 1).filter(|n| w.refused(*n).is_some()).count();
        } else if n > 0 && c.once_in(6) {
            if w.change_act(&a, c.below(n), some_act(&mut c, &a)).is_err() {
                assert_eq!(&all(&w.over(&a)), seen.last().unwrap(), "seed {seed}");
                continue;
            }
            tried[2] += 1;
        } else {
            let act = some_act(&mut c, &a);
            // Half the time, more is done to the thing last made.
            let made = w.acts().rev().find_map(|act| match &act.what {
                What::Make { item, .. } if item.starts_with("thing") => Some((item, &act.month)),
                _ => None,
            });
            let act = match made.filter(|_| c.once_in(2)) {
                Some((item, month)) => at(month, set(item, &[("int.b", Some("7"))])),
                None => act,
            };
            let was = all(&w.over(&a));
            if w.act_on(&a, act.clone()) != Ok(true) {
                assert_eq!(all(&w.over(&a)), was, "seed {seed}: {act:?}");
                continue;
            }
            tried[0] += 1;
            if let Some(end) = &act.until {
                // From its end on it is as it was before; until then as if it had none.
                let now = all(&w.over(&a));
                let end = a.layer(end).unwrap();
                same(
                    &now[end..],
                    &was[end..],
                    &format!("seed {seed}: {act:?} after its end"),
                );
                w.undo(&a);
                let endless = Act {
                    until: None,
                    ..act.clone()
                };
                assert_eq!(w.act_on(&a, endless), Ok(true));
                let long = all(&w.over(&a));
                w.undo(&a);
                assert_eq!(w.act_on(&a, act.clone()), Ok(true));
                same(
                    &now[..end],
                    &long[..end],
                    &format!("seed {seed}: {act:?} before its end"),
                );
                tried[3] += 1;
            }
        }
        seen.push(all(&w.over(&a)));
    }
    let now = all(&w.over(&a));
    // Read again from what is kept of it, it is the same work on the same world.
    let (again, moved) = Work::read(&a, &w.text()).unwrap();
    assert_eq!(all(&again.over(&a)), now, "seed {seed}: read again");
    assert_eq!(moved, [], "seed {seed}");
    let kept = |w: &Work| -> Vec<(Act, bool)> {
        w.acts()
            .enumerate()
            .map(|(n, act)| (act.clone(), w.refused(n).is_some()))
            .collect()
    };
    assert_eq!(kept(&again), kept(&w), "seed {seed}");
    // Sent, it says all it does, and does it again where it came from.
    let change = Change::of(&a, &w, about());
    let read = Change::read(&change.file().unwrap()).unwrap();
    assert_eq!(read, change, "seed {seed}");
    let over = read.over(&a).unwrap();
    assert_eq!((over.moved, over.otherwise), (vec![], vec![]), "{seed}");
    assert_eq!(all(&over.work.over(&a)), now, "seed {seed}: sent");
    said_whole(&w.over(&a), seed);
    dealt(&w, &a, seed);
    // Its files hold the world it shows.
    let files = w
        .over(&a)
        .files()
        .unwrap_or_else(|e| panic!("seed {seed}: {e}"));
    lyceum_annals::save::write(&files).unwrap();
    let b = open(&s);
    assert_eq!(world(&b, &|n| b.item(n)), now, "seed {seed}: saved");
    // Back through all of it, and forward again.
    for was in seen.iter().rev().skip(1) {
        assert!(w.undo(&a).is_some());
        assert_eq!(&all(&w.over(&a)), was, "seed {seed}: undone");
    }
    assert_eq!(w.can(), (false, seen.len() > 1));
    assert!(w.draft().is_empty(), "seed {seed}");
    for is in &seen[1..] {
        assert!(w.redo(&a).is_some());
        assert_eq!(&all(&w.over(&a)), is, "seed {seed}: done again");
    }
    tried
}

/// Everything that changed is one act's doing, and all of it is somebody's; and what others did to
/// a thing that one makes is theirs.
fn dealt(w: &Work, a: &Annals, seed: u64) {
    let sum = Sum::of(&w.over(a), w);
    let view = w.over(a);
    for (of, d) in sum.did.iter().enumerate() {
        let parts = sum.acts.iter().flatten().filter(|p| p.of == of);
        if d.changed.there != (true, true) {
            let (whole, rest): (Vec<_>, Vec<_>) = parts.partition(|p| p.changed == d.changed);
            assert_eq!(whole.len(), 1, "seed {seed}: {d:?}");
            let state = view.state(d.changed.item, d.changed.at);
            let mut seen = BTreeSet::new();
            for (f, was, now) in rest.iter().flat_map(|p| &p.changed.fields) {
                assert!(
                    d.changed.there == (false, true) && was != now,
                    "seed {seed}"
                );
                assert!(seen.insert(*f), "seed {seed}: {d:?}");
                assert_eq!(state.get(*f).map(|s| s.value), *now, "seed {seed}");
            }
            continue;
        }
        let mut fields: Vec<_> = parts.flat_map(|p| p.changed.fields.clone()).collect();
        let mut all = d.changed.fields.clone();
        fields.sort_unstable();
        all.sort_unstable();
        assert_eq!(fields, all, "seed {seed}: {d:?}");
    }
    let held: usize = sum.holds(None).until.values().map(BTreeSet::len).sum();
    assert!(held >= sum.things().len(), "seed {seed}");
    // And it can be told, whatever it is.
    let told = Told::of(a, w, &[], &[]);
    let text = told.markdown(&about());
    let acts = text.matches("\n## ").count();
    assert!(acts >= w.acts().len(), "seed {seed}: {text}");
}

/// Everything that reads otherwise with the work in is said by a change of it: where it comes to,
/// or where it was carried to.
fn said_whole(view: &View<'_>, seed: u64) {
    let mut said: BTreeSet<(usize, String, Option<String>)> = BTreeSet::new();
    for d in did(view) {
        let item = view.item_name(d.changed.item).to_owned();
        for o in &d.outlook {
            let field = o.field.map(|f| view.name(f).to_owned());
            said.insert((d.changed.at, item.clone(), field.clone()));
            for k in &o.kept {
                said.insert((usize::from(*k), item.clone(), field.clone()));
            }
        }
    }
    let values = |s: &Shown, f: &str| s.as_ref().and_then(|s| s.get(f)).map(|v| v.0.clone());
    let (was, now) = (world(view.annals, &|n| view.annals.item(n)), all(view));
    for item in names() {
        let differs = |at: usize, f: Option<&str>| match f {
            None => was[at][&item].is_some() != now[at][&item].is_some(),
            Some(f) => {
                was[at][&item].is_some() == now[at][&item].is_some()
                    && values(&was[at][&item], f) != values(&now[at][&item], f)
            }
        };
        let fields: BTreeSet<String> = was
            .iter()
            .chain(&now)
            .filter_map(|m| m[&item].as_ref())
            .flat_map(|s| s.keys().cloned())
            .collect();
        let each = fields.iter().map(|f| Some(f.as_str())).chain([None]);
        for field in each {
            // A difference that starts at a layer is of something said there.
            for at in (0..now.len()).filter(|at| differs(*at, field)) {
                if at > 0 && differs(at - 1, field) {
                    continue;
                }
                let key = (at, item.clone(), field.map(str::to_owned));
                assert!(said.contains(&key), "seed {seed}: {key:?} of {said:?}");
            }
            // Of a thing only the work has, what is done to it later.
            let (Some(f), true) = (field, view.item(&item).is_some()) else {
                continue;
            };
            for at in 1..now.len() {
                let only = |at: usize| was[at][&item].is_none() && now[at][&item].is_some();
                let (a, b) = (&now[at - 1][&item], &now[at][&item]);
                if only(at - 1) && only(at) && values(a, f) != values(b, f) {
                    let key = (at, item.clone(), Some(f.to_owned()));
                    assert!(said.contains(&key), "seed {seed}: {key:?} of {said:?}");
                }
            }
        }
    }
}

/// A world of `many` things, five patches and a known world at the third, made by chance.
fn large(seed: u64, many: usize) -> (Scratch, Annals) {
    use std::fmt::Write as _;
    let s = Scratch::new("large");
    let mut c = Chance::new(seed);
    let ids: Vec<String> = (1..=5).map(|n| format!("2001-0{n}-patch")).collect();
    let list = ids.iter().map(|i| format!("\"{i}\"")).collect::<Vec<_>>();
    s.put(
        "world.toml",
        &format!(
            "format_version = 1\nname = \"large\"\npacks = [\"base\"]\nlineage = [{}]\n",
            list.join(", ")
        ),
    );
    s.put(
        "base/pack.toml",
        "name = \"base\"\nprov = { from = \"source\", source = \"elsewhere\", revision = \"1\" }\n",
    );
    let rows = |c: &mut Chance, one_in: usize| {
        let mut out = String::new();
        for n in 1..=many {
            if !c.once_in(one_in) {
                continue;
            }
            writeln!(out, "[[thing]]\nid = {n}\nint.a = {}", c.below(4)).unwrap();
            if c.once_in(2) {
                writeln!(
                    out,
                    "int.b = {}\nskill.Bow = {{ level = {} }}",
                    c.below(3),
                    n
                )
                .unwrap();
            }
            if c.once_in(3) {
                writeln!(
                    out,
                    "wares = [{{ class = {} }}, {{ class = 2 }}]",
                    c.below(3)
                )
                .unwrap();
            }
        }
        out
    };
    s.put("base/things.toml", &rows(&mut c, 1));
    for (n, id) in ids.iter().enumerate() {
        let after = n.checked_sub(1).map_or("", |b| ids[b].as_str());
        // One patch has no pack yet.
        let packs = if n == 3 {
            String::new()
        } else {
            format!("\"dated-{n}\"")
        };
        s.put(
            &format!("patches/{id}/patch.toml"),
            &format!(
                "format_version = 1\nid = \"{id}\"\ntitle = \"{id}\"\ndate = \"{}-01\"\nafter = \"{after}\"\npacks = [{packs}]\n",
                &id[..7]
            ),
        );
        if n != 3 {
            s.put(
                &format!("patches/{id}/packs/dated-{n}/rows.toml"),
                &rows(&mut c, 4),
            );
        }
        if n == 2 {
            s.put(
                &format!("patches/{id}/checkpoint.toml"),
                "source = \"KNOWN\"\nrevision = \"1\"\n",
            );
            s.put(&format!("known/{id}/rows.toml"), &rows(&mut c, 1));
            // Each drift there is already is settled one way or the other, by the layer that made it.
            let drift: String = ids[..n]
                .iter()
                .map(|l| format!("[[drift]]\nlayer = \"{l}\"\ntake = \"keep\"\n"))
                .collect();
            s.put(&format!("patches/{id}/drift.toml"), &drift);
        }
    }
    let a = open(&s);
    (s, a)
}

/// Every thing of the world at every layer, each field with its value and its pack.
fn whole(read: &View<'_>, many: usize) -> Vec<BTreeMap<String, Shown>> {
    let last = read.annals.layers.len();
    (0..last)
        .map(|at| {
            (1..=many)
                .map(|n| {
                    let name = format!("thing {n}");
                    let s = read.state(read.item(&name).unwrap(), at);
                    let shown = s.present.then(|| {
                        let field = |f: &lyceum_annals::Standing| {
                            let v = read.value(f.value).to_toml();
                            let said = format!("{v} by {}", read.row(f.row).1);
                            (read.name(f.name).to_owned(), (said, f.layer))
                        };
                        s.fields.iter().map(field).collect()
                    });
                    (name, shown)
                })
                .collect()
        })
        .collect()
}

#[test]
fn a_rule_of_many_things_does_what_doing_each_alone_does() {
    const MANY: usize = 700;
    let deeds = [
        "[{ reckon = 'a', times = 3.0, plus = 100.0 }, { rename = 'skill', best = 'level', list = [['Bow', 'Missile']] }]",
        "[{ copy = 'b', to = 'int.another' }, { entries = 'wares', put = [{ class = 9 }], take = [{ class = 2 }] }]",
        "[{ take_out = true }]",
    ];
    for (seed, deed) in (1..).zip(deeds) {
        let (_s, a) = large(seed, MANY);
        let text =
            |n: usize, deeds: &str| format!("of = 'a < {n}'\nbut = ['thing 7']\ndo = {deeds}");
        // Something done before, whose rows and answers the rule's things have already.
        let first = at("2001-01-patch", What::Rule(rule(&text(2, deeds[0]))));
        let then = rule(&text(400, deed));
        let mut w = Work::by("someone");
        assert_eq!(w.act_on(&a, first), Ok(true));
        let before = whole(&w.over(&a), MANY);
        let k = 2;
        // Each thing by an act of its own, one after the other.
        let mut alone = w.clone();
        let plan = then.plan(&w.over(&a), k).unwrap();
        assert!(plan.changes.len() > 400, "{}", plan.changes.len());
        for c in &plan.changes {
            let item = w.over(&a).item_name(c.item).to_owned();
            let what = match &c.what {
                lyceum_annals::Fate::Out => What::TakeOut { item },
                lyceum_annals::Fate::Comes => What::Bring { item },
                lyceum_annals::Fate::Reads(fields) => What::Set {
                    item,
                    fields: fields.iter().map(|(f, v)| turn(f, v.clone())).collect(),
                },
            };
            assert_eq!(alone.act_on(&a, at("2001-02-patch", what)), Ok(true));
        }
        assert_eq!(
            w.act_on(&a, at("2001-02-patch", What::Rule(then))),
            Ok(true)
        );
        let (one, many) = (alone.over(&a), w.over(&a));
        assert_eq!(whole(&one, MANY), whole(&many, MANY), "{deed}");
        assert_ne!(whole(&many, MANY), before);
        let words =
            |v: &View<'_>| -> BTreeMap<std::path::PathBuf, Option<String>> { v.files().unwrap() };
        assert!(words(&one) == words(&many), "{deed}: the files differ");
        // Undone, it is as it was.
        w.undo(&a);
        assert_eq!(whole(&w.over(&a), MANY), before);
    }
}

/// Both worlds the same but for which layer says what.
fn same(a: &[BTreeMap<String, Shown>], b: &[BTreeMap<String, Shown>], what: &str) {
    let values =
        |w: &[BTreeMap<String, Shown>]| -> Vec<BTreeMap<String, Option<BTreeSet<String>>>> {
            w.iter()
                .map(|m| {
                    m.iter()
                        .map(|(n, s)| {
                            let fields = s
                                .as_ref()
                                .map(|s| s.iter().map(|(f, v)| format!("{f} = {}", v.0)).collect());
                            (n.clone(), fields)
                        })
                        .collect()
                })
                .collect()
        };
    assert_eq!(values(a), values(b), "{what}");
}

/// Behaviour: edit-content.changes.are-undone-redone-and-opened-again-as-they-were
#[test]
fn work_is_undone_done_again_and_read_again_as_it_was() {
    const THREADS: u64 = 8;
    let tried = std::thread::scope(|s| {
        let runs: Vec<_> = (0..THREADS)
            .map(|t| {
                s.spawn(move || {
                    let mut all = [0; 5];
                    for n in 0..50 {
                        for (a, b) in all.iter_mut().zip(alike(1 + t + n * THREADS)) {
                            *a += b;
                        }
                    }
                    all
                })
            })
            .collect();
        let mut all = [0; 5];
        for r in runs {
            for (a, b) in all.iter_mut().zip(r.join().unwrap()) {
                *a += b;
            }
        }
        all
    });
    // Done, dropped, changed, ended, refused.
    let enough = [50, 50, 50, 50, 10];
    assert!(tried.iter().zip(enough).all(|(n, e)| *n > e), "{tried:?}");
}
