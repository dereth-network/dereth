//! Changes written in a plain text: they are done as the same ones by hand are, and what can't be
//! read or done says in which line.

use lyceum_annals::draft::How;
use lyceum_annals::laws;
use lyceum_annals::script::{add, Did, Slip};
use lyceum_annals::{repository, Act, Annals, Law, Reason, Schema, Turn, Val, What, Work};

use crate::changes::works::{at, reads, rule, set};
use crate::scratch::Scratch;
use crate::toy::SCHEMA;
use crate::words::names::made;

/// The small world, whose numbers are known by name.
fn small() -> (Scratch, Annals) {
    small_of(SCHEMA)
}

fn small_of(schema: &str) -> (Scratch, Annals) {
    let (s, _) = crate::changes::works::small();
    let named = schema.replace(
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
fn a_new_thing_has_a_name_of_its_own_for_the_game_to_find_it_by() {
    let schema = SCHEMA
        .replacen(r#""name": "text""#, r#""name": "text", "tag": "text""#, 1)
        .replacen('{', r#"{ "own_names": { "thing": "tag" },"#, 1);
    let (_s, a) = small_of(&schema);
    let tag = |does: &str, thing: &str| {
        let (work, _) = done(&a, &format!("in 2001-02-b\nbecause so\n# One\n{does}"));
        reads(&work.over(&a), thing, "tag", 2)
    };
    let is = |tag: &str| Some(format!("{tag:?}"));
    // Of its own name, whatever the one it is copied from is called; and of that one's, else.
    let renamed = "new thing 9 copied from thing 3\nname = \"The Smith's Hammer\"\n";
    assert_eq!(tag(renamed, "thing 9"), is("thesmithshammer-9"));
    let same = "new thing 9 copied from thing 3\nint.power = 40\n";
    assert_eq!(tag(same, "thing 9"), is("broadsword-9"));
    // A copy of a copy hasn't the copy's.
    let twice = format!("{same}# Another\nnew thing 10 copied from thing 9\nint.power = 41\n");
    assert_eq!(tag(&twice, "thing 10"), is("broadsword-10"));
    // From nothing it has one too; and the one it is given, when somebody gives it one.
    assert_eq!(
        tag("new thing 9\nint.power = 40\n", "thing 9"),
        is("thing-9")
    );
    let given = "new thing 9 copied from thing 3\ntag = \"mine\"\n";
    assert_eq!(tag(given, "thing 9"), is("mine"));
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
except thing 2
int.power based on int.skill: 2 -> 14;
    3 → 15
int.skill = 47

# It costs more
for name:\"Long Bow\"
in 2001-03-c
until 2001-04-d
keep in reference worlds
because I was there,
because and it did
see https://example.org/bows
price × 2

# A hammer
new thing 9 copied from thing 3
name = \"Hammer\"
int.power = 40
# What is so already is no change
for thing 3
int.skill = 11
";
    let (work, did) = done(&a, text);
    // In the words used before it says the same.
    let before = [
        ("except thing 2", "but thing 2"),
        ("based on", "by"),
        ("2 -> 14", "2 becomes 14"),
        ("3 → 15", "3 becomes 15"),
        ("keep in reference worlds", "stays past the world on file"),
        ("copied from", "like"),
    ];
    let mut old = text.to_owned();
    for (now, was) in before {
        assert!(old.contains(now), "{now}");
        old = old.replace(now, was);
    }
    assert_eq!(done(&a, &old).0.text(), work.text());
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
        (
            "in 2001-01-a\n# One\nfor thing 1\nint.power = 3\nin 2001-02-b\nint.power = 4",
            5,
            "`in` must come before the lines that make changes",
        ),
        (
            "in 2001-01-a\n# One\nfor thing 1\nint.power = 3\nuntil 2001-02-b",
            5,
            "`until` must come before the lines that make changes",
        ),
        (
            "in 2001-01-a\nin 2001-02-b\n# One\nfor thing 1\nint.power = 3",
            2,
            "already on line 1",
        ),
        ("# One\nfor thing 1\nprice = 1", 1, "no month given"),
        ("in 1999\n# One\nfor thing 1\nprice = 1", 1, "no month 1999"),
        (
            "price = 1",
            1,
            "must start with a line `# Name of the change`",
        ),
        (
            "in 2001-02-b\n# One\nprice = 1",
            2,
            "Add `for` and a search",
        ),
        (
            "in 2001-02-b\n\n# One\nfor thing 1",
            4,
            "no changes given. Add a line below it, such as `Damage = 5`",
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
            "thing 77 doesn't exist in any month",
        ),
        (
            "in 2001-02-b\n# One\nfor thing 1\nprice = 1\nprize = 1",
            5,
            "prize",
        ),
        (
            "in 2001-02-b\n# One\nfor thing 1\nuntil 2001-01-a\nprice = 1",
            4,
            "after the change's own month",
        ),
        (
            "in 2001-02-b\n# One\nfor thing 1\nstays forever\nprice = 1",
            4,
            "write it as `keep in reference worlds`",
        ),
        (
            "in 2001-02-b\n# One\nfor thing 1\nkeep it\nprice = 1",
            4,
            "write it as `keep in reference worlds`",
        ),
        (
            "in 2001-02-b\n# One\nnew thing 1\nname = \"Bow\"",
            3,
            "thing 1",
        ),
        (
            "in 2001-02-b\n# One\nnew thing 9\nprice × 2",
            4,
            "only field values",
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
