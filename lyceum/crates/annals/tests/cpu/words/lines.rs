//! What a rule does, said in words: a line reads as what it says, what it reads as is said in the
//! same words again, and what can't be read says why.

use lyceum_annals::{Ask, Deed, Fate, Lines, Read, Rule, View, Work};
use toml::Value as V;

use crate::scratch::Scratch;
use crate::words::typings::{blades, wanted};

fn whole(n: i64) -> V {
    V::Integer(n)
}

fn text(t: &str) -> V {
    V::String(t.to_owned())
}

/// A table of these.
fn table(all: &[(&str, V)]) -> V {
    V::Table(
        all.iter()
            .map(|(k, v)| ((*k).to_owned(), v.clone()))
            .collect(),
    )
}

fn with<T>(of: &str, each: impl FnOnce(&Lines<'_>) -> T) -> T {
    let s = Scratch::new("lines");
    let a = blades(&s);
    let work = Work::default();
    let view: View<'_> = work.over(&a);
    let ask = Ask::read(of, &a.schema).unwrap();
    each(&Lines::new(&view, a.words(), &ask, 0))
}

#[test]
fn a_line_reads_as_what_it_says_and_is_said_so_again() {
    let set = |field: &str, to: Option<V>| Deed::Set {
        field: field.to_owned(),
        to,
    };
    let trade = |field: &str, by: Option<&str>, list: &[(V, V)]| Deed::Trade {
        field: field.to_owned(),
        by: by.map(str::to_owned),
        sense: None,
        list: list.to_vec(),
    };
    let reckon = |times: f64, plus: f64, least: Option<f64>, most: Option<f64>| Deed::Reckon {
        field: "weight".to_owned(),
        times,
        plus,
        least,
        most,
    };
    let words = |old: &str, new: &str| Deed::Words {
        field: "name".to_owned(),
        old: old.to_owned(),
        new: new.to_owned(),
    };
    let rename = |list: &[(&str, &str)], best: &str| Deed::Rename {
        table: "skill".to_owned(),
        list: (list.iter())
            .map(|(a, b)| ((*a).to_owned(), (*b).to_owned()))
            .collect(),
        best: best.to_owned(),
    };
    // Each as a person may write it, what it does, and as it is said again.
    let all = [
        (
            "craft = Tailoring",
            set("craft", Some(whole(3))),
            "Craft = Tailoring",
        ),
        (
            "Craft=2",
            set("craft", Some(whole(2))),
            "Craft = Fine Smithing",
        ),
        ("no craft", set("craft", None), "Craft = none"),
        ("CRAFT = Nothing", set("craft", None), "Craft = none"),
        (
            "metal = \"iron, fine silver\"",
            set("metal", Some(whole(5))),
            "Metal = \"Iron, Fine Silver\"",
        ),
        ("name = \"\"", set("name", Some(text(""))), "Name = \"\""),
        ("name = nothing", set("name", None), "Name = none"),
        (
            "name = \"nothing\"",
            set("name", Some(text("nothing"))),
            "Name = \"nothing\"",
        ),
        (
            "name = \"The \\\"Edge\\\"; a blade\"",
            set("name", Some(text("The \"Edge\"; a blade"))),
            "Name = \"The \\\"Edge\\\"; a blade\"",
        ),
        (
            "flaming = yes",
            set("flaming", Some(V::Boolean(true))),
            "Flaming = yes",
        ),
        (
            "like = Long Blade",
            set("like", Some(whole(4))),
            "Like = Long Blade (4)",
        ),
        (
            "smithing level = 5",
            set("skill.Smithing.level", Some(whole(5))),
            "Smithing level = 5",
        ),
        (
            "Skill: Smithing level = 5",
            set("skill.Smithing.level", Some(whole(5))),
            "Smithing level = 5",
        ),
        (
            "like = the craft",
            Deed::Copy {
                field: "like".into(),
                from: "craft".into(),
            },
            "Like = same as Craft",
        ),
        (
            "weight as in the start",
            Deed::As {
                field: "weight".into(),
                month: "base".into(),
            },
            "Weight = same as in Launch",
        ),
        (
            "skill as in base",
            Deed::As {
                field: "skill".into(),
                month: "base".into(),
            },
            "Skill = same as in Launch",
        ),
        ("weight * 1.5", reckon(1.5, 0.0, None, None), "Weight × 1.5"),
        (
            "weight / 2 + 3",
            reckon(0.5, 3.0, None, None),
            "Weight × 0.5 + 3",
        ),
        (
            "weight + 3 × 2",
            reckon(2.0, 6.0, None, None),
            "Weight × 2 + 6",
        ),
        ("weight - 1", reckon(1.0, -1.0, None, None), "Weight - 1"),
        // As it is typed: no keyboard has the sign.
        ("weight x 1.1", reckon(1.1, 0.0, None, None), "Weight × 1.1"),
        ("weight X2", reckon(2.0, 0.0, None, None), "Weight × 2"),
        (
            "weight + 3 x.5, at most 9",
            reckon(0.5, 1.5, None, Some(9.0)),
            "Weight × 0.5 + 1.5, at most 9",
        ),
        (
            "weight Times 3 + 1",
            reckon(3.0, 1.0, None, None),
            "Weight × 3 + 1",
        ),
        (
            "weight + 14%",
            reckon(1.14, 0.0, None, None),
            "Weight × 1.14",
        ),
        (
            "weight - 10 %",
            reckon(0.9, 0.0, None, None),
            "Weight × 0.9",
        ),
        (
            "weight x 50% + 0x10",
            reckon(0.5, 16.0, None, None),
            "Weight × 0.5 + 16",
        ),
        (
            "weight × 2, at least 1, at most 9.5",
            reckon(2.0, 0.0, Some(1.0), Some(9.5)),
            "Weight × 2, at least 1, at most 9.5",
        ),
        (
            "craft: smithing, fine smithing become tailoring; Tailoring becomes Other",
            trade(
                "craft",
                None,
                &[
                    (whole(1), whole(3)),
                    (whole(2), whole(3)),
                    (whole(3), whole(4)),
                ],
            ),
            "Craft: Smithing, Fine Smithing → Tailoring; Tailoring → 3",
        ),
        (
            "metal by craft: Smithing becomes Iron",
            trade("metal", Some("craft"), &[(whole(1), whole(1))]),
            "Metal based on Craft: Smithing → Iron",
        ),
        (
            "name: whole \"Door Blade\" becomes Gate",
            trade("name", None, &[(text("Door Blade"), text("Gate"))]),
            "Name: whole Door Blade → Gate",
        ),
        (
            "name: Door becomes Gate",
            words("Door", "Gate"),
            "Name: Door → Gate",
        ),
        (
            "name: \"a, b\" becomes \"becomes\"",
            words("a, b", "becomes"),
            "Name: \"a, b\" → \"becomes\"",
        ),
        (
            "skill: smithing, tailoring become fine smithing; highest share stays",
            rename(
                &[("Smithing", "FineSmithing"), ("Tailoring", "FineSmithing")],
                "share",
            ),
            "Skill: Smithing, Tailoring → Fine Smithing; keep highest Share",
        ),
        (
            "skill: smithing becomes tailoring",
            rename(&[("Smithing", "Tailoring")], "level"),
            "Skill: Smithing → Tailoring; keep highest Level",
        ),
        (
            "drops: add { blade = Long Blade, many = 2 }; take out { blade = 3 }",
            Deed::Entries {
                field: "drops".into(),
                put: vec![table(&[("blade", whole(4)), ("many", whole(2))])],
                take: vec![table(&[("blade", whole(3))])],
            },
            "Drops: add { blade = Long Blade (4), many = 2 }; remove { blade = Door Blade (3) }",
        ),
        (
            "crafts: add Tailoring, Smithing",
            Deed::Entries {
                field: "crafts".into(),
                put: vec![whole(3), whole(1)],
                take: vec![],
            },
            "Crafts: add Tailoring, Smithing",
        ),
        (
            "drops: { blade = 3 }, { blade = Long Blade, many = 2 } become { many = 1 }",
            Deed::Swap {
                field: "drops".into(),
                list: vec![
                    (table(&[("blade", whole(3))]), table(&[("many", whole(1))])),
                    (
                        table(&[("blade", whole(4)), ("many", whole(2))]),
                        table(&[("many", whole(1))]),
                    ),
                ],
            },
            "Drops: { blade = Door Blade (3) }, { blade = Long Blade (4), many = 2 } \
             → { many = 1 }",
        ),
        (
            "crafts: tailoring becomes smithing",
            Deed::Swap {
                field: "crafts".into(),
                list: vec![(whole(3), whole(1))],
            },
            "Crafts: Tailoring → Smithing",
        ),
        ("take them out", Deed::TakeOut, "remove"),
        ("Bring", Deed::Bring, "move to this month"),
    ];
    with("kind:blade", |lines| {
        for (typed, deed, said) in &all {
            let read = lines.line(typed).unwrap_or_else(|e| panic!("{typed}: {e}"));
            assert_eq!(read, std::slice::from_ref(deed), "{typed}");
            assert_eq!(lines.said(deed), *said, "{typed}");
            assert_eq!(lines.line(said).as_ref(), Ok(&read), "{said}");
        }
    });
}

#[test]
fn several_words_of_a_text_are_a_deed_each() {
    let words = |old: &str, new: &str| Deed::Words {
        field: "name".to_owned(),
        old: old.to_owned(),
        new: new.to_owned(),
    };
    with("kind:blade", |lines| {
        let read = lines.line("name: Door, Gate become Wall; Long becomes Short");
        let all = vec![
            words("Door", "Wall"),
            words("Gate", "Wall"),
            words("Long", "Short"),
        ];
        assert_eq!(read, Ok(all));
    });
}

#[test]
fn a_field_two_kinds_have_is_kept_as_it_was_called() {
    let field = |of: &str| {
        with(of, |lines| match &lines.line("NAME = x").unwrap()[0] {
            Deed::Set { field, .. } => field.clone(),
            d => panic!("{d:?}"),
        })
    };
    // A blade and a tale have one field of that whole name.
    assert_eq!(field("kind:blade,tale"), "name");
    assert_eq!(field("kind:tale"), "name");
}

#[test]
fn a_word_of_a_field_that_goes_by_another_changes_only_what_it_is_a_word_of() {
    let s = Scratch::new("senses");
    let a = wanted(&s);
    let work = Work::default();
    let view = work.over(&a);
    let of = "kind:blade";
    let ask = Ask::read(of, &a.schema).unwrap();
    let lines = Lines::new(&view, a.words(), &ask, 0);
    // Each line, as it is said again, and what comes of it: which blades want something else.
    type Case = (&'static str, &'static str, &'static [(&'static str, i64)]);
    let all: [Case; 5] = [
        // The second is worn at the arm, which is a 2 as well.
        (
            "want: Fine Smithing becomes Other",
            "Want: Fine Smithing → 4",
            &[("blade 1", 4)],
        ),
        (
            "want: Lower Arm becomes Head",
            "Want: Lower Arm → Head",
            &[("blade 2", 1)],
        ),
        // A number is whatever has it.
        (
            "want: 2 becomes 7",
            "Want: 2 → 7",
            &[("blade 1", 7), ("blade 2", 7)],
        ),
        (
            "id by want: Tailoring becomes 9; 2 becomes 8",
            "Id based on Want: Tailoring → 9; Fine Smithing → 8",
            &[("blade 1", 8), ("blade 3", 9)],
        ),
        (
            "want = Tailoring",
            "Want = Tailoring",
            &[("blade 1", 3), ("blade 2", 3), ("blade 4", 3)],
        ),
    ];
    for (typed, said, changes) in all {
        let deeds = lines.line(typed).unwrap_or_else(|e| panic!("{typed}: {e}"));
        assert_eq!(lines.said(&deeds[0]), said, "{typed}");
        assert_eq!(lines.line(said).as_ref(), Ok(&deeds), "{said}");
        let rule = Rule {
            of: of.to_owned(),
            deeds,
            ..Rule::default()
        };
        let again = lyceum_annals::work::rule_to(&rule);
        assert_eq!(lyceum_annals::work::read_rule(&again), Ok(rule.clone()));
        let plan = rule.plan(&view, 0).unwrap();
        let found: Vec<(&str, i64)> = (plan.changes.iter())
            .map(|w| match &w.what {
                Fate::Reads(f) => match &f[..] {
                    [(_, Some(V::Integer(n)))] => (view.item_name(w.item), *n),
                    f => panic!("{typed}: {f:?}"),
                },
                f => panic!("{typed}: {f:?}"),
            })
            .collect();
        assert_eq!(found, changes, "{typed}");
    }
    for (typed, why) in [
        (
            "want: Head, Tailoring become 1",
            "Put them on separate lines",
        ),
        ("want: Tailoring becomes Head", "Head isn't a valid Want"),
        (
            "want: Iron becomes 2",
            "Iron can mean 7 (Body) and 1 (Metal). Enter the number.",
        ),
        ("want = Wizardry", "Wizardry isn't a whole number"),
    ] {
        let e = lines.line(typed).unwrap_err();
        assert!(e.contains(why), "{typed}: {e}");
    }
}

#[test]
fn what_cant_be_read_says_why() {
    with("kind:blade", |lines| {
        for (typed, why) in [
            ("colour = red", "there's no field called colour"),
            ("after = 5", "a blade has no field called after"),
            ("craft = Cooking", "Cooking isn't a valid Craft"),
            ("craft =", "Craft needs a value"),
            (
                "craft",
                "craft is incomplete. Enter a value, such as craft = 5",
            ),
            ("weight × heavy", "heavy isn't a number"),
            ("weight / 0", "can't divide by 0"),
            ("weight x heavy", "there's no field called weight x heavy"),
            ("weight + heavy%", "heavy isn't a number"),
            ("colour x 2", "there's no field called colour"),
            (
                "weight × 2, more",
                "more isn't valid. Use at least 1, or at most 90",
            ),
            ("weight as in Smarch", "the world has no month Smarch"),
            (
                "Smithing becomes Tailoring",
                "start with a field, as in  Weapon Skill: Axe -> Light Weapons",
            ),
            ("colour: red becomes blue", "there's no field called colour"),
            (
                "craft: Smithing becomes",
                "Smithing becomes needs a new value",
            ),
            ("craft: Smithing ->", "Smithing -> needs a new value"),
            (
                "craft: -> Smithing",
                "-> Smithing: enter a value before and after “->”",
            ),
            (
                "drops: put { many = 1 }",
                "drops: put { many = 1 } is missing “->” and a new value",
            ),
            (
                "drops: add { many = 1 }; drop { many = 2 }",
                "drop { many = 2 } must start with “add” or “remove”",
            ),
            ("remove colour", "there's no field called colour"),
            (
                "weight = same as in Smarch",
                "the world has no month Smarch",
            ),
            (
                "craft: Smithing; Tailoring becomes Other",
                "Smithing is missing “->” and a new value",
            ),
            (
                "skill: Smithing becomes Cooking",
                "Cooking isn't a valid Skill",
            ),
            (
                "skill: Smithing becomes Tailoring; highest price stays",
                "an entry of Skill has no field called price",
            ),
            (
                "craft: Smithing becomes Other; highest level stays",
                "“keep highest level” only works when renaming the entries of a table",
            ),
            (
                "drops: add { colour = 1 }",
                "an entry has no field called colour. Its fields: Blade, Many, Shade",
            ),
            ("weight: add 5", "Weight isn't a list"),
        ] {
            assert_eq!(lines.line(typed), Err(why.to_owned()), "{typed}");
        }
    });
}

#[test]
fn every_line_is_read_by_itself() {
    with("kind:blade", |lines| {
        let all = lines.read("craft = Other\n\n  no name\ncolour = red\n");
        let said: Vec<(usize, bool)> = all.iter().map(|(n, d)| (*n, d.is_ok())).collect();
        assert_eq!(said, [(0, true), (2, true), (3, false)]);
    });
}
