//! Changes written in a plain text: they are done as the same ones by hand are, and what can't be
//! read or done says in which line.

use lyceum_annals::draft::How;
use lyceum_annals::laws;
use lyceum_annals::script::{add, Did, Slip};
use lyceum_annals::{repository, Act, Annals, Law, Reason, Schema, Turn, Val, What, Work};

use crate::changes::works::{at, rule, set};
use crate::scratch::Scratch;
use crate::toy::SCHEMA;
use crate::words::names::made;

/// The small world, whose numbers are known by name.
fn small() -> (Scratch, Annals) {
    let (s, _) = crate::changes::works::small();
    let named = SCHEMA.replace(
        r#""int": { "key": "text","#,
        r#""int": { "key": { "property": "int" },"#,
    );
    let known = r#""properties": { "int": { "1": "skill", "2": "power" } }, "rows""#;
    let schema = Schema::of_text(&named.replacen(r#""rows""#, known, 1)).unwrap();
    let lineage = repository::lineage(&s.path().join("world.toml")).unwrap();
    let a = Annals::open(&lineage, schema, None, &|_| Err("none".into())).unwrap();
    (s, a)
}

fn done(a: &Annals, text: &str) -> (Work, Vec<Did>) {
    let mut work = Work::by("someone");
    let did = add(a, &mut work, None, text);
    let did = did.unwrap_or_else(|s| panic!("line {}: {}", s.line, s.why));
    (work, did)
}

fn slip(a: &Annals, text: &str) -> Slip {
    let mut work = Work::by("someone");
    add(a, &mut work, None, text).expect_err(text)
}

#[test]
fn what_a_text_says_is_done_as_by_hand() {
    let (_s, a) = small();
    let text = "\
in 2001-02-b
because everyone says so
see https://example.org/all

# Bows are of another skill
for kind:thing int.skill = 2
but thing 2
int.power by int.skill: 2 becomes 14;
    3 becomes 15
int.skill = 47

# It costs more
for name:\"Long Bow\"
in 2001-03-c
until 2001-04-d
stays past the world on file
because I was there,
because and it did
see https://example.org/bows
price × 2

# A hammer
new thing 9 like thing 3
name = \"Hammer\"
int.power = 40
# What is so already is no change
for thing 3
int.skill = 11
";
    let (work, did) = done(&a, text);
    let by_hand = {
        let mut w = Work::by("someone");
        let why = |text: &str, links: &[&str]| Reason {
            text: text.to_owned(),
            how: How::Documented,
            links: links.iter().map(|l| (*l).to_owned()).collect(),
        };
        let all = why("everyone says so", &["https://example.org/all"]);
        let bows = What::Rule(rule(
            r#"
of = "kind:thing int.skill = 2"
but = ["thing 2"]
do = [
  { trade = "int.power", by = "int.skill", list = [[2, 14], [3, 15]] },
  { set = "int.skill", to = 47 },
]"#,
        ));
        let cost = What::Rule(rule(
            "of = 'name:\"Long Bow\"'\ndo = [{ reckon = \"price\", times = 2.0 }]",
        ));
        let mut hammer = set(
            "thing 9",
            &[("name", Some("\"Hammer\"")), ("int.power", Some("40"))],
        );
        if let What::Set { item, fields } = hammer {
            hammer = What::Make {
                item,
                like: Some("thing 3".to_owned()),
                fields,
            };
        }
        for act in [
            Act {
                title: "Bows are of another skill".to_owned(),
                why: all.clone(),
                ..at("2001-02-b", bows)
            },
            Act {
                title: "It costs more".to_owned(),
                why: why(
                    "I was there, and it did",
                    &["https://example.org/all", "https://example.org/bows"],
                ),
                until: Some("2001-04-d".to_owned()),
                stays: true,
                ..at("2001-03-c", cost)
            },
            Act {
                title: "A hammer".to_owned(),
                why: all,
                ..at("2001-02-b", hammer)
            },
        ] {
            assert_eq!(w.act_on(&a, act.clone()), Ok(true), "{act:?}");
        }
        w
    };
    assert_eq!(work.text(), by_hand.text());
    let things: Vec<(usize, usize, usize)> =
        did.iter().map(|d| (d.acts.0, d.acts.1, d.things)).collect();
    assert_eq!(things, [(0, 1, 1), (1, 1, 1), (2, 1, 1), (3, 0, 0)]);
    assert_eq!(did[3].title, "What is so already is no change");
}

#[test]
fn a_change_is_done_in_the_world_as_those_before_it_leave_it() {
    let (_s, a) = small();
    let text = "\
in 2001-01-a
# One
for int.skill = 2
int.skill = 60
# Two
for int.skill = 60
int.power = 1
# Three
for int.skill = 2
int.power = 2
";
    let (_, did) = done(&a, text);
    let things: Vec<usize> = did.iter().map(|d| d.things).collect();
    assert_eq!(things, [2, 2, 0]);
}

#[test]
fn what_cannot_be_read_or_done_says_in_which_line() {
    let (_s, a) = small();
    for (text, line, why) in [
        ("# One\nfor thing 1\nprice = 1", 1, "in which month?"),
        (
            "in 1999\n# One\nfor thing 1\nprice = 1",
            1,
            "no month called 1999",
        ),
        ("price = 1", 1, "begins with a line `#"),
        ("in 2001-02-b\n# One\nprice = 1", 2, "which things?"),
        (
            "in 2001-02-b\n\n# One\nfor thing 1",
            4,
            "what becomes of them?",
        ),
        (
            "in 2001-02-b\n# One\nfor thing 1\nfor thing 2\nprice = 1",
            4,
            "already",
        ),
        (
            "in 2001-02-b\n# One\nfor thing 1\nnew thing 9\nprice = 1",
            4,
            "not both",
        ),
        (
            "in 2001-02-b\n# One\nfor thing 1\nbut thing 77\nprice = 1",
            4,
            "never has thing 77",
        ),
        (
            "in 2001-02-b\n# One\nfor thing 1\nprice = 1\nprize = 1",
            5,
            "prize",
        ),
        (
            "in 2001-02-b\n# One\nfor thing 1\nuntil 2001-01-a\nprice = 1",
            4,
            "after its own",
        ),
        (
            "in 2001-02-b\n# One\nfor thing 1\nstays forever\nprice = 1",
            4,
            "past the world on file",
        ),
        (
            "in 2001-02-b\n# One\nnew thing 1\nname = \"Bow\"",
            3,
            "thing 1",
        ),
        (
            "in 2001-02-b\n# One\nnew thing 9\nprice × 2",
            4,
            "only what a field reads",
        ),
    ] {
        let slip = slip(&a, text);
        assert_eq!(slip.line, line, "{text}\n{}", slip.why);
        assert!(slip.why.contains(why), "{text}\n{}", slip.why);
    }
}

#[test]
fn a_rule_of_the_game_holds_until_the_world_has_news_of_it() {
    let (mut ended, mut held) = (0, 0);
    for seed in 0..60 {
        let s = Scratch::new(&format!("script-laws-{seed}"));
        let (a, _) = made(seed, &s);
        let name = "features.trade";
        let on = |l: &Law<'_>, k| matches!(l.at(k).value, Some(Val::Bool(true)));
        let all = laws::all(&a);
        let was = all.iter().find(|l| l.name == name).expect("a rule");
        for k in 1..a.layers.len() {
            let turned = if on(was, k) { "no" } else { "yes" };
            let month = &a.layers[k].id;
            let text = format!("in {month}\n# Trade\nfor kind:rules\n{name} = {turned}\n");
            let (work, _) = done(&a, &text);
            let last = work.acts().last().expect("it is a change");
            let ends = was
                .next(k)
                .map(|s| a.layers[usize::from(s.from)].id.clone());
            assert_eq!(last.until, ends, "seed {seed}: {k}");
            let What::Set { fields, .. } = &last.what else {
                panic!("a turn of the world's own rules");
            };
            let now = Some((turned == "yes").into());
            assert!(matches!(&fields[..], [Turn { now: n, .. }] if *n == now));
            let view = work.over(&a);
            let after = laws::all(&view);
            let is = after.iter().find(|l| l.name == name).expect("a rule");
            assert_eq!(on(is, k), turned == "yes", "seed {seed}: {k}");
            ended += usize::from(ends.is_some());
            held += usize::from(ends.is_none());
        }
    }
    assert!(ended > 20 && held > 20, "{ended} ended, {held} held");
}
