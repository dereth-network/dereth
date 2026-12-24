//! What is offered for the part of a question, or of a rule's line, that is typed: it takes that
//! part's place, and what comes of it is a question, or a line, again.

use lyceum_annals::asking::Part;
use lyceum_annals::typing::Counts;
use lyceum_annals::{Annals, Ask, Asking, Lines, Work};

use crate::scratch::Scratch;
use crate::words::typings::blades;

fn asking(a: &Annals) -> Asking<'_, Annals> {
    Asking {
        read: a,
        words: a.words(),
        at: 0,
        most: 12,
        counts: None,
        places: None,
    }
}

/// `text` with `plain` in the place of the part.
fn taken(text: &str, part: &Part, plain: &str) -> String {
    format!(
        "{}{plain}{}",
        &text[..part.range.start],
        &text[part.range.end..]
    )
}

#[test]
fn the_part_that_is_typed_is_offered_what_begins_so() {
    let s = Scratch::new("asking");
    let a = blades(&s);
    // What is typed, and what it is with each offer taken, in their order.
    for (text, want) in [
        ("cr", &["Craft = "][..]),
        // A word in the middle of a name comes after those at its beginning.
        ("long blade cr", &["long blade Craft = "]),
        ("-fla", &["-Flaming = "]),
        ("not fla", &["not Flaming = "]),
        ("lost not fla", &["lost not Flaming = "]),
        ("flaming = ", &["flaming = yes", "flaming = no"]),
        ("craft = fi", &["craft = Fine Smithing"]),
        ("craft = fine sm", &["craft = Fine Smithing"]),
        ("craft = \"fine sm", &["craft = Fine Smithing"]),
        ("craft != smithing, ta", &["craft != smithing, Tailoring"]),
        ("craft = smithing wei", &["craft = smithing Weight = "]),
        (
            "craft = fine smithing wei",
            &["craft = fine smithing Weight = "],
        ),
        ("like = long", &["like = \"Long Blade\""]),
        ("k", &["kind:"]),
        ("lost ha", &["lost has:"]),
        ("kind:t", &["kind:tale"]),
        ("kind:blade,t", &["kind:blade,tale"]),
        ("kind:blade is:c", &["kind:blade is:changed"]),
        ("uses:long", &["uses:\"blade 4\""]),
        ("has:pi", &["has:Picture"]),
        ("has:craft", &["has:Craft", "has:Crafts"]),
        // Nothing where nothing is typed, or it can't be guessed.
        ("kind:blade ", &[]),
        ("craft = smithing ", &[]),
        ("weight > 1", &[]),
        ("says:old", &[]),
        ("xyz", &[]),
        ("\"cr", &[]),
    ] {
        let part = asking(&a).part(text, text.len());
        let all: Vec<String> = (part.meant.iter())
            .map(|m| taken(text, &part, &m.plain))
            .collect();
        assert_eq!(all, want, "{text:?}");
    }
    // Before anything is typed, every way to ask.
    let keys = asking(&a).part("", 0).meant;
    assert_eq!(keys.len(), 8);
}

#[test]
fn whatever_is_offered_makes_a_question() {
    let s = Scratch::new("asking");
    let a = blades(&s);
    let mut taken_ones = 0;
    for whole in [
        "long kind:blade craft = Fine Smithing, Tailoring weight > 2 -metal = iron",
        "is:new,changed uses:\"blade 2\" flaming = yes no:craft skill.Smithing.level = 3",
        "\"door blade\" like = \"Long Blade\" picture = 0x10 says:\"old friend\" in:A9B4",
        "kind:tale name ~ \"The*\" after = TheEnd größe",
    ] {
        for (to, _) in whole.char_indices().chain([(whole.len(), ' ')]) {
            let part = asking(&a).part(whole, to);
            assert!(part.range.start <= part.range.end && part.range.end <= to);
            assert!(whole.is_char_boundary(part.range.start));
            for m in &part.meant {
                // What stands before is typed; what is taken may want a value yet.
                let mut text = taken(&whole[..to], &part, &m.plain);
                if text.ends_with(['=', ' ', ':']) {
                    let next = asking(&a).part(&text, text.len());
                    let value = next.meant.first().map_or("1", |m| &m.plain);
                    let value = if text.ends_with("in:") { "A9B4" } else { value };
                    text = taken(&text, &next, value);
                }
                let read = Ask::read(&text, &a.schema);
                assert!(read.is_ok(), "{text:?}: {read:?}");
                taken_ones += 1;
            }
        }
    }
    assert!(taken_ones > 200, "{taken_ones}");
}

/// What a rule about blades may be typed to do in `a`.
fn lined<T>(a: &Annals, each: impl FnOnce(&Lines<'_>) -> T) -> T {
    let work = Work::default();
    let view = work.over(a);
    let of = Ask::read("kind:blade", &a.schema).unwrap();
    each(&Lines::new(&view, a.words(), &of, 0))
}

#[test]
fn the_part_of_a_line_that_is_typed_is_offered_what_begins_so() {
    let s = Scratch::new("asking");
    let a = blades(&s);
    let all = |text: &str| -> Vec<String> {
        lined(&a, |lines| {
            let part = lines.part(text, text.len(), 12);
            let meant = part.meant.iter();
            meant.map(|m| taken(text, &part, &m.plain)).collect()
        })
    };
    for (text, want) in [
        ("", &["take out", "bring", "no "][..]),
        ("ta", &["take out", "Tailoring "]),
        ("cra", &["Craft = ", "Crafts: "]),
        // What can be said of a field is told by typing its name.
        (
            "craft",
            &[
                "Craft = ",
                "Craft: ",
                "Craft by ",
                "Craft as in ",
                "Crafts: ",
            ],
        ),
        ("craft a", &["Craft as in "]),
        (
            "weight ",
            &[
                "Weight = ",
                "Weight × ",
                "Weight: ",
                "Weight by ",
                "Weight as in ",
            ],
        ),
        (
            "crafts ",
            &["Crafts: add ", "Crafts: take out ", "Crafts as in "],
        ),
        ("skill ", &["Skill: ", "Skill as in "]),
        ("smithing l", &["Smithing level = "]),
        ("no cra", &["no Craft", "no Crafts"]),
        ("craft = fi", &["craft = Fine Smithing"]),
        ("craft = \"fine", &["craft = Fine Smithing"]),
        ("craft = no", &["craft = nothing"]),
        (
            "craft = the we",
            &["craft = the Wearer", "craft = the Weight"],
        ),
        (
            "flaming = ",
            &[
                "flaming = yes",
                "flaming = no",
                "flaming = nothing",
                "flaming = the ",
            ],
        ),
        ("metal = iron, fi", &["metal = \"iron, Fine Silver\""]),
        ("like = long", &["like = Long Blade"]),
        ("smithing level = the wei", &["smithing level = the Weight"]),
        ("weight × 2", &[]),
        (
            "weight × 2, ",
            &["weight × 2, at least ", "weight × 2, at most "],
        ),
        (
            "weight × 2, at least 1, a",
            &["weight × 2, at least 1, at most "],
        ),
        ("weight as in ", &[]),
        ("craft: ta", &["craft: Tailoring"]),
        ("craft: tailoring ", &["craft: tailoring becomes "]),
        (
            "craft: tailoring, smithing be",
            &["craft: tailoring, smithing become "],
        ),
        (
            "craft: tailoring becomes smi",
            &[
                "craft: tailoring becomes Smithing",
                "craft: tailoring becomes Fine Smithing",
            ],
        ),
        (
            "craft: tailoring becomes smithing; fi",
            &["craft: tailoring becomes smithing; Fine Smithing"],
        ),
        ("craft by li", &["craft by Like: "]),
        ("craft by metal: iro", &["craft by metal: Iron"]),
        (
            "craft by metal: iron becomes ta",
            &["craft by metal: iron becomes Tailoring"],
        ),
        ("skill: tail", &["skill: Tailoring"]),
        (
            "skill: tailoring becomes smithing; hi",
            &[
                "skill: tailoring becomes smithing; highest ",
                "skill: tailoring becomes smithing; Smithing",
                "skill: tailoring becomes smithing; Fine Smithing",
            ],
        ),
        (
            "skill: tailoring becomes smithing; highest ",
            &[
                "skill: tailoring becomes smithing; highest level stays",
                "skill: tailoring becomes smithing; highest share stays",
            ],
        ),
        ("name: wh", &["name: wh becomes ", "name: whole "]),
        ("name: \"Old; ", &[]),
        ("drops: ", &["drops: add ", "drops: take out ", "drops: { "]),
        ("crafts: ", &["crafts: add ", "crafts: take out "]),
        ("drops: { blade = 3 }", &["drops: { blade = 3 } becomes { "]),
        (
            "drops: { blade = 3 } bec",
            &["drops: { blade = 3 } becomes { "],
        ),
        (
            "drops: add ",
            &[
                "drops: add { blade = ",
                "drops: add { many = ",
                "drops: add { shade = ",
            ],
        ),
        (
            "drops: add { blade = long",
            &["drops: add { blade = Long Blade"],
        ),
        (
            "drops: add { blade = 2, ma",
            &["drops: add { blade = 2, many = "],
        ),
        (
            "drops: add { blade = 2 }, ",
            &[
                "drops: add { blade = 2 }, { blade = ",
                "drops: add { blade = 2 }, { many = ",
                "drops: add { blade = 2 }, { shade = ",
            ],
        ),
        (
            "drops: add { many = 2",
            &["drops: add { many = 2 }", "drops: add { many = 2, "],
        ),
        ("crafts: add ta", &["crafts: add Tailoring"]),
        ("xyz", &[]),
        ("xyz = 5", &[]),
    ] {
        assert_eq!(all(text), want, "{text:?}");
    }
    // Only the line that is typed in is looked at, up to where that is.
    let text = "no like\ncraft = fine and so on\nbring";
    let to = text.find(" and").unwrap();
    let part = lined(&a, |lines| lines.part(text, to, 12));
    let whole = taken(text, &part, &part.meant[0].plain);
    assert_eq!(whole, "no like\ncraft = Fine Smithing and so on\nbring");
}

#[test]
fn whatever_is_offered_makes_a_line() {
    let s = Scratch::new("asking");
    let a = blades(&s);
    let mut taken_ones = 0;
    let all = [
        "craft = fine smithing",
        "metal = \"iron, fine silver\"",
        "no picture",
        "like = the craft",
        "weight × 1.1 + 2, at least 1, at most 90",
        "skill as in the start",
        "craft: smithing, tailoring become fine smithing; other becomes smithing",
        "craft by metal: iron, copper become tailoring",
        "skill: smithing, tailoring become fine smithing; highest level stays",
        "name: whole \"Old Blade\" becomes \"New; Blade\"",
        "name: blade becomes sword",
        "drops: add { blade = long blade, many = 3 }, { blade = 2 }; take out { blade = 3, shade = 0.5 }",
        "crafts: add tailoring; take out smithing",
        "drops: { blade = 3, many = 2 } becomes { blade = long blade }; { many = 1 } becomes { many = 2 }",
        "smithing level = 5",
        "wearer größe",
    ];
    lined(&a, |lines| {
        for whole in all {
            for (to, _) in whole.char_indices().chain([(whole.len(), ' ')]) {
                let part = lines.part(whole, to, 12);
                assert!(part.range.start <= part.range.end && part.range.end == to);
                assert!(whole.is_char_boundary(part.range.start));
                for m in &part.meant {
                    // Whoever goes on taking what is offered comes to a line that reads.
                    let mut text = taken(&whole[..to], &part, &m.plain);
                    let mut steps = vec![text.clone()];
                    while let Err(why) = lines.line(&text) {
                        assert!(steps.len() < 9, "{steps:?}: {why}");
                        let next = lines.part(&text, text.len(), 12);
                        text = match next.meant.first() {
                            Some(m) => taken(&text, &next, &m.plain),
                            // Nothing is offered for a name before a letter of it is there.
                            None if ["no ", "the ", " by "].iter().any(|w| text.ends_with(w)) => {
                                text + "craft"
                            }
                            None if text.ends_with(" as in ") => text + "the start",
                            // An open bracket is closed, and any number or text is one.
                            None if text.contains('{') && !text.ends_with([' ', '}']) => {
                                text + " }"
                            }
                            None if text.contains("Made") => text + "2001-02-03",
                            None => text + "1",
                        };
                        steps.push(text.clone());
                    }
                    taken_ones += 1;
                }
            }
        }
    });
    assert!(taken_ones > 300, "{taken_ones}");
}

/// Twenty blades have a craft, twelve of them tailoring; seven are flaming.
#[derive(Debug)]
struct Counted;

impl Counts for Counted {
    fn have(&self, _: u8, field: &str) -> Option<u32> {
        Some(match field {
            "craft" => 20,
            "flaming" => 7,
            "skill.Tailoring" => 3,
            _ => 0,
        })
    }

    fn read(&self, _: u8, field: &str, value: i64) -> Option<u32> {
        (field == "craft").then_some(match value {
            1 => 1,
            3 => 12,
            _ => 0,
        })
    }
}

#[test]
fn what_most_things_have_is_offered_first() {
    let s = Scratch::new("asking");
    let a = blades(&s);
    let asking = Asking {
        counts: Some(&Counted),
        ..asking(&a)
    };
    let told = |part: Part| -> Vec<(String, String)> {
        let all = part.meant.into_iter();
        all.map(|m| (m.text, m.note)).collect()
    };
    let is = |all: &[(&str, &str)]| -> Vec<(String, String)> {
        let own = |(a, b): &(&str, &str)| ((*a).to_owned(), (*b).to_owned());
        all.iter().map(own).collect()
    };
    let crafts = is(&[
        ("Tailoring", "12"),
        ("Smithing", "1"),
        ("Fine Smithing", ""),
        ("3", ""),
    ]);
    assert_eq!(told(asking.part("craft = ", 8)), crafts);
    // What begins as it is typed may be what nothing has: something has the other.
    let like = is(&[("Smithing", "1"), ("Fine Smithing", "")]);
    assert_eq!(told(asking.part("craft = smi", 11)), like);
    let like = is(&[("Smithing", "1"), ("Tailoring", "12")]);
    let two = told(asking.part("craft = i", 9));
    assert!(two.contains(&like[0]) && two[0] == like[1], "{two:?}");
    lined(&a, |lines| {
        let lines = lines.clone().counted(Some(&Counted));
        let part = |text: &str| told(lines.part(text, text.len(), 12));
        assert_eq!(part("craft: "), crafts);
        let names = is(&[("Craft", "20 blades"), ("Crafts", "blade")]);
        assert_eq!(part("no cr"), names);
        // The entries of a table are counted as fields are.
        assert_eq!(part("skill: ")[0], is(&[("Tailoring", "3")])[0]);
    });
}
