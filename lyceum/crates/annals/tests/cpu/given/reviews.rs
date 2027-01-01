//! What whoever keeps a world reads of a change someone sent, what it takes from the world and
//! leaves alone, and what they answer.

use std::collections::BTreeSet;
use std::fmt::Write as _;

use dereth_pack::lineage::LayerDef;
use lyceum_annals::answer::{Answer, Sent};
use lyceum_annals::change::About;
use lyceum_annals::lost::{lost, Lost};
use lyceum_annals::patterns::{alike, Common};
use lyceum_annals::related::{related, Related};
use lyceum_annals::repository::Home;
use lyceum_annals::tell::Told;
use lyceum_annals::{Annals, Read, Say, Schema, Sum, Turn, Verdict, What, Work};

use crate::changes::works::{at, rule, set};
use crate::scratch::Scratch;
use crate::words::names::SCHEMA;

pub(super) const MONTH: &str = "2001-01-a";
const A: usize = 1;

/// A world of ten bows and a smith; two bows and the smith stand in one landblock, two swords
/// alone in another, and two more bows with a sword in a third.
pub(super) fn world() -> (Scratch, Annals) {
    let s = Scratch::new("reviews");
    s.put(
        "world.toml",
        &format!("format_version = 1\nname = \"w\"\npacks = [\"base\"]\nlineage = [\"{MONTH}\"]\n"),
    );
    let mut rows = String::new();
    for n in 1..=10 {
        let (name, c) = if n <= 8 { ("Bow", 1) } else { ("Sword", 2) };
        let b = if n == 7 { 90 } else { 10 * n };
        writeln!(
            rows,
            "[[thing]]\nid = {n}\nname = \"{name} {n}\"\nint.b = {b}\nint.c = {c}"
        )
        .unwrap();
    }
    rows.push_str(
        "[[thing]]\nid = 20\nname = \"Smith\"\nwares = [{ class = 1 }, { class = 2 }, { class = 9 }]\nlike = 3\n",
    );
    let spots = [
        (1, 1, 1),
        (2, 1, 2),
        (3, 1, 20),
        (4, 2, 9),
        (5, 2, 10),
        (6, 3, 3),
        (7, 3, 4),
        (8, 3, 9),
    ];
    for (guid, block, class) in spots {
        let cell = block << 16 | 1;
        writeln!(
            rows,
            "[[spot]]\nguid = {guid}\ncell = {cell}\nclass = {class}"
        )
        .unwrap();
    }
    s.put("base/rows.toml", &rows);
    s.put(
        &format!("patches/{MONTH}/patch.toml"),
        &format!("format_version = 1\nid = \"{MONTH}\"\ntitle = \"The Forge\"\ndate = \"2001-01-01\"\nafter = \"\"\npacks = [\"rows\"]\n"),
    );
    s.put(&format!("patches/{MONTH}/packs/rows/rows.toml"), "");
    let schema = Schema::of_text(SCHEMA).unwrap();
    let lineage = lyceum_annals::repository::lineage(&s.path().join("world.toml")).unwrap();
    let a = Annals::open(&lineage, schema, None, &|_: &LayerDef| Err("none".into())).unwrap();
    assert!(a.problems.is_empty(), "{:?}", a.problems);
    (s, a)
}

pub(super) fn does(a: &Annals, whats: Vec<What>) -> Work {
    let mut w = Work::by("someone");
    for what in whats {
        let act = at(MONTH, what);
        assert_eq!(w.act_on(a, act.clone()), Ok(true), "{act:?}");
    }
    w
}

fn out(item: &str) -> What {
    What::TakeOut { item: item.into() }
}

fn new(item: &str, fields: &[(&str, &str)]) -> What {
    let turn = |(f, v): &(&str, &str)| Turn {
        field: (*f).to_owned(),
        now: Some(format!("v = {v}").parse::<toml::Table>().unwrap()["v"].clone()),
        ..Turn::default()
    };
    What::Make {
        item: item.into(),
        like: None,
        fields: fields.iter().map(turn).collect(),
    }
}

#[test]
fn what_a_change_takes_from_a_world_is_told_first_and_what_makes_way_isnt_lost() {
    let (_s, a) = world();
    let w = does(
        &a,
        vec![
            // Everything of one landblock, and all the bows of another.
            What::Several(vec![out("spot 0x0004"), out("spot 0x0005")]),
            What::Several(vec![out("spot 0x0006"), out("spot 0x0007")]),
            // One that makes way for another of its name, and one that doesn't.
            What::Several(vec![
                out("thing 1"),
                new("thing 31", &[("name", "'Bow 1'")]),
            ]),
            out("thing 2"),
            // One of the wares goes, and one is another now.
            set(
                "thing 20",
                &[
                    ("wares", Some("[{ class = 1 }, { class = 4 }]")),
                    ("like", None),
                ],
            ),
        ],
    );
    let v = w.over(&a);
    let sum = Sum::of(&v, &w);
    let (words, refs) = (a.words().with(&v), a.refs().with(&v));
    // A thing is of the type its number `c` says, and what stands somewhere of what it is of.
    let type_of = |item, at: usize, now: bool| {
        let read = |i, f: &str| {
            let s = if now { v.state(i, at) } else { a.state(i, at) };
            v.value(s.get(v.name_id(f)?)?.value).int()
        };
        let of = match read(item, "class") {
            Some(n) => a.item(&format!("thing {n}"))?,
            None => item,
        };
        Some(["", "bow", "sword"][usize::try_from(read(of, "int.c")?).unwrap()].to_owned())
    };
    let all = lost(&v, &refs, &words, &sum, &type_of);
    let said: Vec<String> = all
        .iter()
        .map(|l| {
            let who: BTreeSet<&str> = l
                .which
                .iter()
                .map(|n| v.item_name(sum.did[*n].changed.item))
                .collect();
            let who = who.into_iter().collect::<Vec<_>>().join(", ");
            let of = |of: &Option<String>| of.clone().unwrap_or_default();
            match &l.what {
                Lost::Things { kind, of: t } => {
                    let kind = &a.schema.kinds[usize::from(*kind)].name;
                    format!("{kind} {}: {who}", of(t))
                }
                Lost::Place { block, of: t } => format!("in {block:04X} {}: {who}", of(t)),
                Lost::Entries { field, took, .. } => {
                    format!("{} loses {}: {who}", v.name(*field), took.len())
                }
                Lost::Value { field, .. } => format!("{} goes: {who}", v.name(*field)),
            }
        })
        .collect();
    assert_eq!(
        said,
        [
            "spot bow: spot 0x0006, spot 0x0007",
            "spot sword: spot 0x0004, spot 0x0005",
            "thing bow: thing 2",
            "in 0002 : spot 0x0004, spot 0x0005",
            "in 0003 bow: spot 0x0006, spot 0x0007",
            "wares loses 2: thing 20",
            "like goes: thing 20",
        ]
    );
}

#[test]
fn the_few_that_do_otherwise_than_the_rest_are_found() {
    let (_s, a) = world();
    let more = "of = 'int.c = 1'\ndo = [{ reckon = 'int.b', plus = 5 }]";
    let odd = |whats: Vec<What>| {
        let w = does(&a, whats);
        let v = w.over(&a);
        let sum = Sum::of(&v, &w);
        let all: Vec<_> = sum.did.iter().map(|d| d.changed.clone()).collect();
        let told = alike(&v, &all);
        let odd = told[0].odd(&v, &all).into_iter().map(|o| {
            let who = o.which.iter().map(|n| v.item_name(all[*n].item).to_owned());
            (o.common, who.collect::<Vec<_>>().join(", "))
        });
        odd.collect::<Vec<_>>()
    };
    // Every one of eight does the same: none is odd.
    assert_eq!(odd(vec![What::Rule(rule(more))]), []);
    let but = set("thing 3", &[("int.b", Some("200"))]);
    let found = odd(vec![What::Rule(rule(more)), but]);
    assert_eq!(found, [(Common::More(5.0), "thing 3".to_owned())]);
    // The same value for all but one of ten.
    let same = "of = 'kind:thing'\nbut = ['thing 20']\ndo = [{ set = 'int.b', to = 7 }]";
    let but = set("thing 4", &[("int.b", Some("8"))]);
    let found = odd(vec![What::Rule(rule(same)), but]);
    assert!(
        matches!(found[..], [(Common::To(_), ref who)] if who == "thing 4"),
        "{found:?}"
    );
    // Times as many, and what is nearly half of them isn't odd.
    let twice = "of = 'int.c = 1'\ndo = [{ reckon = 'int.b', times = 2 }]";
    let but = set("thing 5", &[("int.b", Some("1"))]);
    let found = odd(vec![What::Rule(rule(twice)), but]);
    assert_eq!(found, [(Common::Times(2.0), "thing 5".to_owned())]);
    let some = (3..=5).map(|n| set(&format!("thing {n}"), &[("int.b", Some("1"))]));
    assert_eq!(
        odd([What::Rule(rule(twice))].into_iter().chain(some).collect()),
        []
    );
}

#[test]
fn what_a_rule_leaves_and_what_names_something_changed_is_told() {
    let (_s, a) = world();
    let w = does(
        &a,
        vec![What::Rule(rule(
            "of = 'int.c = 1'\nbut = ['thing 5']\ndo = [{ set = 'price', to = 2.5 }]",
        ))],
    );
    let v = w.over(&a);
    let sum = Sum::of(&v, &w);
    let refs = a.refs().with(&v);
    let all = related(&v, &refs, &w, &sum);
    let who = |r: &Related| -> Vec<&str> { r.items().iter().map(|i| v.item_name(*i)).collect() };
    let [left, names @ ..] = &all[..] else {
        panic!("nothing is left alone")
    };
    assert!(
        matches!(left, Related::Left { act: 0, but: 1, .. }),
        "{left:?}"
    );
    assert_eq!(who(left), ["thing 5"]);
    let named = |f: &str| {
        let of = |r: &&Related| matches!(r, Related::Names { field, .. } if field == f);
        names.iter().find(of).map(who).unwrap_or_default()
    };
    assert_eq!(named("wares"), ["thing 20"]);
    assert_eq!(named("like"), ["thing 20"]);
    assert_eq!(named("class").len(), 4);
}

pub(super) fn verdict(say: Say, why: &str, things: &[&str], field: Option<&str>) -> Verdict {
    Verdict {
        say,
        why: why.to_owned(),
        things: things.iter().map(|t| (*t).to_owned()).collect(),
        field: field.map(str::to_owned),
    }
}

#[test]
fn an_answer_says_what_was_taken_left_asked_and_made_something_else() {
    let (_s, a) = world();
    let theirs = does(
        &a,
        vec![
            What::Rule(rule(
                "of = 'int.c = 1'\ndo = [{ reckon = 'int.b', plus = 5 }]",
            )),
            new("thing 40", &[("name", "'Hammer'"), ("int.b", "3")]),
            out("thing 9"),
            set("thing 10", &[("price", Some("9.5"))]),
        ],
    );
    let about = About {
        id: "wc-1".to_owned(),
        revision: 2,
        title: "Bows that hit".to_owned(),
        credit: "Ada".to_owned(),
        ..About::default()
    };
    let mut w = Work::of(&a, &theirs.table()).unwrap().0;
    w.receive();
    w.judge(
        &a,
        &[
            (0, verdict(Say::Take, "", &[], None)),
            (
                0,
                verdict(
                    Say::Leave,
                    "It is strong enough.",
                    &["thing 7", "thing 8"],
                    None,
                ),
            ),
            (0, verdict(Say::Ask, "Was it?", &["thing 1"], Some("int.b"))),
            (1, verdict(Say::Take, "", &[], None)),
            (2, verdict(Say::Leave, "A smith still sells it.", &[], None)),
        ],
    );
    for (item, value) in [("thing 2", "26"), ("thing 40", "4"), ("thing 20", "1")] {
        let act = at(MONTH, set(item, &[("int.b", Some(value))]));
        assert_eq!(w.act_on(&a, act), Ok(true));
    }
    w.say_back(" Thank you! \n");
    let (base, view) = (theirs.over(&a), w.over(&a));
    let words = a.words().with(&base);
    let sum = Sum::of(&base, &theirs);
    let sent = Sent {
        about: &about,
        view: &base,
        words: &words,
        work: &theirs,
        sum: &sum,
    };
    let answer = Answer::of(sent, &view, &w, &Home::default());
    assert_eq!(
        answer.counts().said(),
        "1 change accepted, 1 rejected, 1 not reviewed yet, 1 partly accepted (2 entries \
         rejected, 1 partly accepted), 2 entries accepted with edits, 1 question asked"
    );
    // Nothing else waits, and that does.
    let mut waits = answer.clone();
    waits.acts.retain(|a| a.say.is_some());
    assert_eq!(waits.counts().things.unsaid, 0);
    assert!(!waits.counts().is_over());
    waits
        .acts
        .iter_mut()
        .for_each(|a| a.but.retain(|o| o.say != Say::Ask));
    assert!(waits.counts().is_over(), "{}", waits.counts().said());
    let text = answer.markdown();
    assert_eq!(
        text.lines().skip(2).collect::<Vec<_>>().join("\n"),
        "\
Version 2: 1 change accepted, 1 rejected, 1 not reviewed yet, 1 partly accepted \
(2 entries rejected, 1 partly accepted), 2 entries accepted with edits, 1 question asked.

Thank you!

## 1. B + 5

5 entries accepted, 2 rejected, 1 partly accepted, in January 2001 (2001-01-a)
- Rejected: Bow 7 (thing 7), Bow 8 (thing 8): It is strong enough.
- Asked about: Bow 1 (thing 1), Int: b: Was it?

## 2. Hammer (thing 40) added

Accepted: 1 entry, in January 2001 (2001-01-a)

## 3. Sword 9 (thing 9) removed

Rejected: 1 entry, in January 2001 (2001-01-a): A smith still sells it.

## 4. Sword 10 (thing 10): `Price`

Not reviewed yet: 1 entry, in January 2001 (2001-01-a)

## Accepted with edits

- Hammer (thing 40), Int: b: 4, sent as 3, in January 2001 (2001-01-a)
- Bow 2 (thing 2), Int: b: 26, sent as 25, in January 2001 (2001-01-a)

Also changed by the reviewer: Smith (thing 20).",
        "{text}"
    );

    // Sent back and read, it is the same; and it names nobody.
    let file = answer.file().unwrap();
    assert_eq!(Answer::read(&file).as_ref(), Ok(&answer));
    assert_eq!(Answer::read(answer.text().as_bytes()), Ok(answer.clone()));
    assert!(!answer.text().contains("Ada") && !text.contains("Ada"));
    assert_eq!(answer.file_name(), "bows-that-hit-2.world-answer.zip");
    assert!(Answer::read(b"format = 1\n").is_ok());
    assert!(Answer::read(b"what = 1")
        .unwrap_err()
        .contains("isn't a review file"));

    // What goes in says what waits, what became something else, and whom it is by.
    let message = Told::of(&a, &w, &[], &[]).message(&about, Some(&answer));
    assert_eq!(
        message,
        "\
January 2001: Bows that hit

Not included: Bow 7 (thing 7), Bow 8 (thing 8) of B + 5; Sword 9 (thing 9) removed.

Follow-up: open question about Bow 1 (thing 1), Int: b: Was it?
Follow-up: Hammer (thing 40), Int: b: 4, sent as 3
Follow-up: Bow 2 (thing 2), Int: b: 26, sent as 25
Co-authored-by: Ada"
    );
    // Taken as it was sent, there is nothing more to say.
    let mut w = Work::of(&a, &theirs.table()).unwrap().0;
    w.receive();
    let all: Vec<_> = (0..4)
        .map(|n| (n, verdict(Say::Take, "", &[], None)))
        .collect();
    w.judge(&a, &all);
    let answer = Answer::of(sent, &w.over(&a), &w, &Home::default());
    assert_eq!(answer.counts().said(), "4 changes accepted");
    assert_eq!(answer.follow_ups(), Vec::<String>::new());
    assert_eq!(a.layers[A].id, MONTH);
}

/// `work` as it was sent, with what it comes to in the world of `a`.
fn answered(a: &Annals, theirs: &Work, now: &Work) -> Answer {
    let (base, about) = (theirs.over(a), About::default());
    let words = a.words().with(&base);
    let sum = Sum::of(&base, theirs);
    let sent = Sent {
        about: &about,
        view: &base,
        words: &words,
        work: theirs,
        sum: &sum,
    };
    Answer::of(sent, &now.over(a), now, &Home::default())
}

#[test]
fn what_a_later_change_makes_of_a_new_thing_is_that_ones() {
    let (_s, a) = world();
    let theirs = does(
        &a,
        vec![
            What::Make {
                item: "thing 30".to_owned(),
                like: Some("thing 1".to_owned()),
                fields: vec![crate::changes::works::turn("name", Some("Yew".into()))],
            },
            What::Rule(rule("of = 'int.b = 20'\ndo = [{ set = 'int.c', to = 5 }]")),
            What::Rule(rule("of = 'name = Yew'\ndo = [{ set = 'int.b', to = 77 }]")),
        ],
    );
    let view = theirs.over(&a);
    let sum = Sum::of(&view, &theirs);
    let thing = view.item("thing 30").unwrap();
    let share = |n: usize| {
        let of = sum.acts[n].iter().find(|p| p.changed.item == thing)?;
        let read = |v: Option<lyceum_annals::store::ValueId>| v.map(|v| view.value(v).to_toml());
        let fields = of.changed.fields.iter();
        let fields = fields.map(|(f, was, now)| (view.name(*f), read(*was), read(*now)));
        Some((of.changed.there, fields.collect::<Vec<_>>()))
    };
    assert_eq!(share(0), Some(((false, true), Vec::new())));
    assert_eq!(share(1), None);
    let turned = ("int.b", Some(10.into()), Some(77.into()));
    assert_eq!(share(2), Some(((true, true), vec![turned])));
    // It is counted, told and judged as any other.
    let text = Told::of(&a, &theirs, &[], &[]).markdown(&About::default());
    let last = text.split("\n## 3. ").nth(1).expect("the third change");
    assert!(last.contains("(2001-01-a): 1 entry."), "{text}");
    assert!(last.contains("77"), "{text}");
    let mut now = theirs.clone();
    now.receive();
    let answer = answered(&a, &theirs, &now);
    assert_eq!(
        answer.acts.iter().map(|a| a.things).collect::<Vec<_>>(),
        [1, 1, 1]
    );
    assert_eq!(answer.counts().acts.unsaid, 3);
}

#[test]
fn a_change_that_leaves_a_name_the_server_needs_without_its_thing_is_told_so() {
    let (_s, a) = world();
    let checked = |w: &Work| {
        let told = Told::of(&a, w, &[], &[]);
        (told.refused(), told.markdown(&About::default()))
    };
    let heading = "Errors that stop the server from loading";
    // The smith sells the thing, and it stands in two places.
    let gone = does(&a, vec![out("thing 9")]);
    let (n, text) = checked(&gone);
    assert_eq!(n, 3, "{text}");
    assert!(text.contains(heading), "{text}");
    // With what named it gone too, nothing is refused.
    let rest = ["thing 20", "spot 0x0003", "spot 0x0004", "spot 0x0008"].map(out);
    let gone = does(&a, [out("thing 9")].into_iter().chain(rest).collect());
    let (n, text) = checked(&gone);
    assert_eq!((n, text.contains(heading)), (0, false), "{text}");
    // Something that the server does without isn't there.
    let odd = does(&a, vec![set("thing 1", &[("like", Some("77"))])]);
    let (n, text) = checked(&odd);
    assert_eq!((n, text.contains("Warnings")), (0, true), "{text}");
}

#[test]
fn a_change_decided_thing_by_thing_is_decided() {
    let (_s, a) = world();
    let theirs = does(
        &a,
        vec![
            set("thing 1", &[("int.b", Some("11"))]),
            What::Rule(rule("of = 'int.c = 2'\ndo = [{ set = 'int.b', to = 5 }]")),
            set("thing 1", &[("int.b", Some("12"))]),
        ],
    );
    let mut w = theirs.clone();
    w.receive();
    let of = |say: Say, things: &[&str]| Verdict {
        say,
        things: things.iter().map(|t| (*t).to_owned()).collect(),
        ..Verdict::default()
    };
    // The first does nothing, as the third says otherwise of all of it: nobody need say anything
    // of that.
    w.judge(&a, &[(1, of(Say::Take, &["thing 9", "thing 10"]))]);
    w.judge(&a, &[(2, of(Say::Take, &["thing 1"]))]);
    let answer = answered(&a, &theirs, &w);
    assert!(answer.acts[0].is_idle(), "{:?}", answer.acts[0]);
    let counts = answer.counts();
    assert_eq!(
        (counts.acts.taken, counts.acts.idle, counts.open),
        (2, 1, 0)
    );
    assert_eq!(counts.said(), "2 changes accepted, 1 with no effect");
    assert_eq!(answer.acts[1].said().0, "Accepted: 2 entries");
    assert_eq!(Answer::read(&answer.file().unwrap()), Ok(answer));
    // Of some taken and some left, it is in part.
    w.judge(&a, &[(1, of(Say::Leave, &["thing 9"]))]);
    let answer = answered(&a, &theirs, &w);
    assert_eq!(answer.acts[1].one_say(), None);
    assert_eq!(answer.counts().acts.part, 1);
    // Without the third the first does something after all, and that is to be decided.
    w.judge(&a, &[(2, of(Say::Leave, &["thing 1"]))]);
    let answer = answered(&a, &theirs, &w);
    assert!(!answer.acts[0].is_idle(), "{:?}", answer.acts[0]);
    assert_eq!(answer.counts().open, 1);
}

#[test]
fn a_new_thing_is_told_by_what_it_was_made_like_and_what_it_is_had_from() {
    let (_s, a) = world();
    let like = |item: &str, like: &str, fields: &[(&str, &str)]| {
        let What::Make { item, fields, .. } = new(item, fields) else {
            unreachable!("it makes one")
        };
        let like = Some(like.to_owned());
        What::Make { item, like, fields }
    };
    let w = does(
        &a,
        vec![
            like(
                "thing 31",
                "thing 3",
                &[("name", "'Yew Bow'"), ("int.b", "35")],
            ),
            new("thing 32", &[("name", "'Rock'")]),
            // What is done to it afterwards is a part of what it is.
            set("thing 31", &[("int.c", None)]),
            set(
                "thing 20",
                &[(
                    "wares",
                    Some("[{ class = 1 }, { class = 2 }, { class = 9 }, { class = 31 }]"),
                )],
            ),
            like("thing 33", "thing 4", &[]),
        ],
    );
    let text = Told::of(&a, &w, &[], &[]).markdown(&About::default());
    let yew = "\
- Yew Bow (thing 31): added, copied from Bow 3 (thing 3)
  - `Name`: “Bow 3” → “Yew Bow”
  - `Int: b`: 30 → 35
  - `Int: c`: 1 removed
  - comes from Smith (thing 20)
";
    assert!(text.contains(yew), "{text}");
    let rock = "\
- Rock (thing 32): added, created from scratch
  - `Name`: “Rock”
  - unused: nothing gives, sells, drops, crafts or places it
";
    assert!(text.contains(rock), "{text}");
    let same = "Bow 4 (thing 33): added, copied from Bow 4 (thing 4)\n  - no differences\n";
    assert!(text.contains(same), "{text}");
    assert!(!text.contains("1 thing: added"), "{text}");
}
