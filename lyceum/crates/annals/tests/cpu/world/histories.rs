//! What happened to a thing month by month, and the reasons a world gives for it.

use std::collections::{BTreeMap, BTreeSet};

use lyceum_annals::repository::lineage;
use lyceum_annals::work::{Act, What};
use lyceum_annals::{Annals, Ask, Draft, NameId, Read, Reason, Schema, Sure, Timeline, View, Work};

use crate::scratch::Scratch;
use crate::toy;

#[test]
fn the_moments_of_a_life_are_where_it_reads_otherwise_than_the_month_before() {
    let mut some = 0;
    for seed in 1..=40 {
        let s = Scratch::new("life");
        toy::world_of(seed, 6, &s, false);
        let a = open(&s, toy::SCHEMA);
        let last = a.layers.len() - 1;
        let items = (0..a.schema.kinds.len()).flat_map(|k| a.of_kind(u8::try_from(k).unwrap()));
        for item in items.copied() {
            let life = Timeline::of(&a, item, last);
            let moments = life.moments(None);
            let reads = |at: usize| -> (bool, BTreeMap<NameId, String>) {
                let s = a.state(item, at);
                let all = s.fields.iter().filter(|_| s.present);
                let all = all.map(|f| (f.name, a.value(f.value).to_toml().to_string()));
                (s.present, all.collect())
            };
            let mut before = (false, BTreeMap::new());
            for at in 0..=last {
                let now = reads(at);
                let m = moments.iter().find(|m| usize::from(m.layer) == at);
                assert_eq!(m.is_some(), now != before, "seed {seed}, {at}");
                if let Some(m) = m {
                    assert_eq!(m.there, (before.0, now.0));
                    let names: BTreeSet<_> = before.1.keys().chain(now.1.keys()).collect();
                    let want = names
                        .into_iter()
                        .filter(|n| before.1.get(n) != now.1.get(n));
                    let turns = m.turns.iter().map(|t| &t.0);
                    assert_eq!(turns.collect::<Vec<_>>(), want.collect::<Vec<_>>());
                    some += m.turns.len();
                    // Of one field there is the same, and nothing else.
                    for turn in &m.turns {
                        let one = life.moments(Some(turn.0));
                        let one = one.iter().find(|o| o.layer == m.layer).unwrap();
                        assert_eq!(one.turns, [*turn]);
                    }
                }
                before = now;
            }
        }
    }
    assert!(some > 1000, "{some}");
}

const SCHEMA: &str = r#"{ "rows": { "thing": { "item": "thing {id}", "file": "thing/{id:03}.toml",
    "key": ["id"], "fields": { "id": "int", "a": "int", "b": "int" } } } }"#;

const BASE: &str = r#"
[[thing]]
id = 1
a = 1
b = 1
prov = { from = "source", source = "Kept", revision = "v1", note = "dated: its page (https://a.example/w/One_Thing)" }
[[thing]]
id = 2
a = 2
prov = { from = "source", source = "Kept", revision = "v1", note = "inferred, weak: by its room" }
[[thing]]
id = 3
a = 3
"#;

const NEXT: &str = r#"
[[thing]]
id = 1
a = 5
b = 6
prov = { from = "source", source = "Kept", revision = "v2", note = "inferred: with the room", fields = { b = { from = "authored", by = "Ada" } } }
"#;

/// Two months, whose rows say why they are there.
fn world(s: &Scratch) -> Annals {
    let head = "name = \"own\"\nformat_version = 1\ndescription = \"What it all began with.\"\n";
    s.put(
        "world.toml",
        "format_version = 1\nname = \"small\"\npacks = [\"base\"]\nlineage = [\"2001-01-next\"]\n",
    );
    s.put("base/pack.toml", &head.replace("own", "base"));
    s.put("base/rows.toml", BASE);
    s.put(
        "patches/2001-01-next/patch.toml",
        "id = \"2001-01-next\"\ntitle = \"Next\"\ndate = \"2001-01-15\"\npacks = [\"own\"]\n",
    );
    s.put("patches/2001-01-next/packs/own/pack.toml", head);
    s.put("patches/2001-01-next/packs/own/rows.toml", NEXT);
    open(s, SCHEMA)
}

fn open(s: &Scratch, schema: &str) -> Annals {
    let lineage = lineage(&s.path().join("world.toml")).unwrap();
    let schema = Schema::of_text(schema).unwrap();
    let a = Annals::open(&lineage, schema, None, &|_| Err("not kept".to_owned())).unwrap();
    assert!(a.problems.is_empty(), "{:?}", a.problems);
    a
}

#[test]
fn a_value_says_where_it_is_from() {
    let s = Scratch::new("from");
    let a = world(&s);
    let draft = Draft::default();
    let view = View {
        annals: &a,
        draft: &draft,
    };
    let of = |item: &str, field: &str, at: usize| {
        let name = view.name_id(field).unwrap();
        let life = Timeline::of(&view, view.item(item).unwrap(), 1);
        let step = *life.at(name, at).unwrap();
        view.evidence(step.row.unwrap(), Some(name))
    };
    let e = of("thing 1", "a", 0);
    assert_eq!((e.sure, e.from.as_str()), (Some(Sure::Dated), "Kept v1"));
    assert_eq!(e.says[1].text, "One Thing");
    assert_eq!(
        e.says[1].to.as_deref(),
        Some("https://a.example/w/One_Thing")
    );
    let e = of("thing 1", "a", 1);
    assert_eq!((e.sure, e.from.as_str()), (Some(Sure::Guess), "Kept v2"));
    // A field with a source of its own has that one, and what its pack is for as its reason.
    let e = of("thing 1", "b", 1);
    assert_eq!((e.sure, e.from.as_str()), (None, "Ada"));
    assert_eq!(e.says[0].text, "What it all began with.");
    // A row that says nothing was written by a person.
    let e = of("thing 3", "a", 1);
    assert_eq!(
        (e.says[0].text.as_str(), e.from.as_str()),
        ("What it all began with.", "")
    );
}

#[test]
fn things_are_found_by_the_reason_a_month_gives_for_them() {
    let s = Scratch::new("why");
    let a = world(&s);
    let mut work = Work::by("someone");
    let found = |work: &Work, question: &str, at: usize| {
        let view = work.over(&a);
        let ask = Ask::read(question, &a.schema).unwrap();
        let all = ask.find(&view, at).into_iter();
        let mut all: Vec<String> = all.map(|i| view.item_name(i).to_owned()).collect();
        all.sort();
        all
    };
    let none: [&str; 0] = [];
    assert_eq!(found(&work, "why:guess", 0), ["thing 2"]);
    assert_eq!(found(&work, "why:\"a weak guess\"", 0), ["thing 2"]);
    assert_eq!(found(&work, "why:Inferred", 0), ["thing 2"]);
    assert_eq!(found(&work, "why:one_thing", 0), ["thing 1"]);
    assert_eq!(found(&work, "why:kept", 0), ["thing 1", "thing 2"]);
    assert_eq!(found(&work, "not why:kept", 0), ["thing 3"]);
    assert_eq!(found(&work, "why:began", 0), ["thing 3"]);
    // Only what this month says counts, not what an earlier one said.
    assert_eq!(found(&work, "why:guess", 1), ["thing 1"]);
    assert_eq!(found(&work, "why:weak", 1), none);

    // A person's own reason is one as well.
    let act = Act {
        month: a.layers[1].id.clone(),
        why: Reason {
            text: "Its Letter names it".to_owned(),
            ..Reason::default()
        },
        what: What::TakeOut {
            item: "thing 2".to_owned(),
        },
        ..Act::default()
    };
    work.act_on(&a, act).unwrap();
    assert_eq!(found(&work, "is:out why:letter", 1), ["thing 2"]);
    assert_eq!(found(&work, "why:letter", 0), none);
}
