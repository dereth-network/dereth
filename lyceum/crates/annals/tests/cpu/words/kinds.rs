//! A field that is called otherwise in one kind of row than in others: a weenie's own number is its
//! WCID, and what names a weenie by that number is called Weenie. The field's own name goes on
//! meaning all of them.

use std::collections::BTreeSet;

use lyceum_annals::script::add;
use lyceum_annals::{repository, Annals, Ask, Fields, Lines, Read, Rule, Schema, View, Work};

use crate::changes::works::{at, reads, set};
use crate::scratch::Scratch;

const SCHEMA: &str = r#"{
  "rows": {
    "weenie": { "item": "weenie {class}", "file": "w/{class}.toml", "key": ["class"],
      "fields": { "class": "int", "name": "text", "power": "int" }, "names": "name" },
    "placement": { "item": "placement {guid}", "file": "p/{guid}.toml", "key": ["guid"],
      "fields": { "guid": "int", "class": "int" } },
    "pool": { "item": "pool {id}", "file": "l/{id}.toml", "key": ["id"],
      "fields": { "id": "int" },
      "lists": { "entry": { "fields": { "class": "int", "weight": "int" } } } }
  },
  "enums": {},
  "called": { "class": "weenie", "weenie": { "class": "WCID" } }
}"#;

fn world() -> (Scratch, Annals) {
    let s = Scratch::new("kinds");
    s.put(
        "world.toml",
        "format_version = 1\nname = \"small\"\npacks = [\"base\"]\nlineage = [\"2001-01-a\"]\n",
    );
    s.put(
        "patches/2001-01-a/patch.toml",
        "format_version = 1\nid = \"2001-01-a\"\ntitle = \"a\"\ndate = \"2001-01-01\"\nafter = \"\"\npacks = []\n",
    );
    s.put(
        "base/all.toml",
        r#"
[[weenie]]
class = 7
name = "Drudge"
power = 1

[[weenie]]
class = 8
name = "Lugian"
power = 2

[[placement]]
guid = 70
class = 7

[[placement]]
guid = 80
class = 8

[[pool]]
id = 1
entry = [{ class = 7, weight = 3 }, { class = 8, weight = 4 }]
"#,
    );
    let lineage = repository::lineage(&s.path().join("world.toml")).unwrap();
    let schema = Schema::of_text(SCHEMA).unwrap();
    let a = Annals::open(&lineage, schema, None, &|_| Err("none".into())).unwrap();
    assert!(a.problems.is_empty(), "{:?}", a.problems);
    (s, a)
}

fn found(view: &View<'_>, question: &str) -> BTreeSet<String> {
    let ask = Ask::read(question, &view.annals.schema).unwrap();
    let all = ask.find(view, 1);
    all.iter().map(|i| view.item_name(*i).to_owned()).collect()
}

fn names(all: &[&str]) -> BTreeSet<String> {
    all.iter().map(|n| (*n).to_owned()).collect()
}

#[test]
fn a_field_is_called_what_its_kind_of_row_calls_it() {
    let (_s, a) = world();
    let s = &a.schema;
    let kind = |k: &str| s.kind(k).unwrap();
    assert_eq!(s.word_in(kind("weenie"), "class"), "WCID");
    assert_eq!(s.word_in(kind("placement"), "class"), "Weenie");
    assert_eq!(s.word("class"), "Weenie", "of an entry");
    // By either word, and by what the person typed where that is neither.
    for (said, called) in [("wcid", "WCID"), ("weenie", "Weenie"), ("class", "Class")] {
        assert_eq!(s.called(said), called);
    }
    let among = |kinds: &[&str]| s.word_among(kinds.iter().map(|k| kind(k)), "class");
    assert_eq!(among(&["weenie"]), "WCID");
    assert_eq!(among(&["placement"]), "Weenie");
    assert_eq!(among(&["weenie", "placement"]), "Class");
}

#[test]
fn what_has_no_name_of_its_own_is_found_by_what_its_kind_is_called() {
    let (_s, a) = world();
    let work = Work::default();
    let view = work.over(&a);
    for (question, is) in [
        ("pool", names(&["pool 1"])),
        ("Pool 1", names(&["pool 1"])),
        ("pool 2", names(&[])),
        ("pool drudge", names(&[])),
        // A placement is called what stands there is, and isn't among those of that name.
        ("drudge", names(&["weenie 7"])),
        ("poo", names(&[])),
    ] {
        assert_eq!(found(&view, question), is, "{question}");
    }
}

#[test]
fn a_search_finds_by_the_own_name_of_a_field_and_by_what_each_kind_calls_it() {
    let (_s, a) = world();
    let work = Work::default();
    let view = work.over(&a);
    let (weenie, placed) = (names(&["weenie 7"]), names(&["placement 70"]));
    let both: BTreeSet<String> = weenie.union(&placed).cloned().collect();
    for (question, is) in [
        ("class = 7", &both),
        ("kind:weenie class = 7", &weenie),
        ("kind:placement class = 7", &placed),
        ("wcid = 7", &weenie),
        ("WCID = 7", &weenie),
        ("kind:weenie wcid = 7", &weenie),
        ("weenie = 7", &placed),
        ("kind:placement Weenie = 7", &placed),
        ("entry.class = 7", &names(&["pool 1"])),
        ("entry.weenie = 7", &names(&["pool 1"])),
    ] {
        assert_eq!(found(&view, question), *is, "{question}");
    }
    assert_eq!(found(&view, "has:wcid"), names(&["weenie 7", "weenie 8"]));
    let placed = names(&["placement 70", "placement 80"]);
    assert_eq!(found(&view, "has:weenie"), placed);
    // What is left out by one word isn't by the other's.
    for not in ["-wcid = 7", "-has:wcid", "no:wcid"] {
        let question = format!("kind:placement {not}");
        assert_eq!(found(&view, &question), placed, "{question}");
    }
    // What a kind calls otherwise it hasn't by the other's word.
    let why = |question: &str| {
        let ask = Ask::read(question, &a.schema).unwrap();
        ask.slips(&view, 1)
    };
    assert_eq!(why("kind:placement class = 7"), Vec::<String>::new());
    assert_eq!(
        why("kind:placement wcid = 7"),
        ["a placement has no field called wcid"]
    );
    assert!(!Fields::called(&view, "wcid").is_empty());
}

/// What `text` does to the weenies placements 70 and 80 are of.
fn placed(a: &Annals, text: &str) -> [Option<String>; 2] {
    let mut work = Work::by("someone");
    let whole = format!("in 2001-01-a\nbecause so\n# One\n{text}");
    add(a, &mut work, None, &whole).unwrap_or_else(|s| panic!("{text}: {}", s.why));
    let view = work.over(a);
    ["placement 70", "placement 80"].map(|p| reads(&view, p, "class", 1))
}

#[test]
fn a_typed_change_reads_in_the_old_word_and_in_the_new_and_is_said_in_the_new() {
    let (_s, a) = world();
    let is = |n: &str, m: &str| [Some(n.to_owned()), Some(m.to_owned())];
    for (text, then) in [
        ("for kind:placement class = 7\nclass = 8", is("8", "8")),
        ("for kind:placement weenie = 7\nweenie = 8", is("8", "8")),
        ("for kind:placement\nweenie: 7 → 8; 8 → 7", is("8", "7")),
        ("for placement 70\nWeenie = 8", is("8", "8")),
    ] {
        assert_eq!(placed(&a, text), then, "{text}");
    }
    // A line is said in the word of its kind, and reads as the same again.
    let work = Work::default();
    let view = work.over(&a);
    let by = "Power based on WCID: 7 → 3";
    let entry = "Entry: add { weenie = 9, weight = 1 }";
    for (of, line, said) in [
        ("kind:placement", "class = 8", "Weenie = 8"),
        ("kind:placement", "weenie = 8", "Weenie = 8"),
        ("kind:pool", "entry: add { class = 9, weight = 1 }", entry),
        ("kind:pool", entry, entry),
        ("kind:weenie", "power based on class: 7 → 3", by),
        ("kind:weenie", by, by),
    ] {
        let ask = Ask::read(of, &a.schema).unwrap();
        let lines = Lines::new(&view, a.words(), &ask, 1);
        let deeds = lines.line(line).unwrap_or_else(|e| panic!("{line}: {e}"));
        let now = lines.said(&deeds[0]);
        assert_eq!(now, said, "{line}");
        assert_eq!(lines.line(&now).as_ref(), Ok(&deeds), "{now}");
    }
    // Of weenies and placements at once each word is kept: only the field's own name means both.
    let ask = Ask::read("kind:weenie,placement", &a.schema).unwrap();
    let lines = Lines::new(&view, a.words(), &ask, 1);
    for line in ["class = 8", "weenie = 8", "wcid = 8"] {
        let deeds = lines.line(line).unwrap();
        let now = lines.said(&deeds[0]);
        assert_eq!(lines.line(&now).as_ref(), Ok(&deeds), "{line}: {now}");
        let rule = Rule {
            of: "kind:weenie,placement".to_owned(),
            deeds,
            ..Rule::default()
        };
        let plan = rule.plan(&view, 1).unwrap();
        let changed = plan.changes.iter();
        let changed = changed.map(|w| view.item_name(w.item).to_owned());
        let changed: BTreeSet<String> = changed.collect();
        let is: &[&str] = match line {
            "class = 8" => &["weenie 7", "placement 70"],
            "weenie = 8" => &["placement 70"],
            _ => &["weenie 7"],
        };
        assert_eq!(changed, names(is), "{line}");
    }
}

#[test]
fn changes_saved_before_do_the_same_and_what_is_sent_reads_back() {
    let (_s, a) = world();
    for (of, by) in [
        ("kind:placement class = 7", "class"),
        ("kind:placement weenie = 7", "weenie"),
    ] {
        let text = format!(
            "format = 1\n[[act]]\nmonth = '2001-01-a'\n[act.rule]\nof = '{of}'\n\
             do = [{{ set = '{by}', to = 8 }}]\n"
        );
        let (work, moved) = Work::read(&a, &text).unwrap();
        assert_eq!(moved, []);
        let now = |w: &Work| reads(&w.over(&a), "placement 70", "class", 1);
        assert_eq!(now(&work).as_deref(), Some("8"), "{of}");
        let (again, moved) = Work::read(&a, &work.text()).unwrap();
        assert_eq!(moved, []);
        assert_eq!((again.text(), now(&again)), (work.text(), now(&work)));
    }
    // The fields of one thing go by their own names there, whatever a person calls them.
    let mut work = Work::by("someone");
    let fields = [("class", Some("8"))];
    work.act_on(&a, at("2001-01-a", set("placement 70", &fields)))
        .unwrap();
    let text = work.text();
    assert!(!text.to_lowercase().contains("wcid"), "{text}");
    let (again, moved) = Work::read(&a, &text).unwrap();
    assert_eq!((moved, again.text()), (vec![], text));
}
