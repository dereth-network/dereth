//! The same change sent a second time, after some of it was taken into the world.

use lyceum_annals::answer::{Answer, Answered};
use lyceum_annals::change::About;
use lyceum_annals::rounds::{begin_alike, carried, held, Then};
use lyceum_annals::save::write;
use lyceum_annals::tell::Told;
use lyceum_annals::{Annals, Change, Open, Read, Reply, Say, Sum, Verdict, Verdicts, What, Work};

use crate::changes::works::{all, at, reads, rule, set, small, turn, value};
use crate::scratch::Scratch;
use crate::world::drafts::open;

const MONTH: &str = "2001-02-b";
const B: usize = 2;

/// A rule that reckons, a thing made and sold by a smith, one taken out, and one with another
/// price.
fn first(a: &Annals) -> Work {
    let mut w = Work::by("someone");
    for what in [
        What::Rule(rule(
            "of = 'int.skill = 2'\ndo = [{ reckon = 'int.power', times = 10 }]",
        )),
        What::Several(vec![
            What::Make {
                item: "thing 9".to_owned(),
                like: Some("thing 1".to_owned()),
                fields: vec![turn("name", Some("Yew Bow".into()))],
            },
            set(
                "thing 4",
                &[(
                    "wares",
                    Some("[{ class = 1 }, { class = 3 }, { class = 2 }, { class = 9 }]"),
                )],
            ),
        ]),
        What::TakeOut {
            item: "thing 5".to_owned(),
        },
        set("thing 3", &[("price", Some("7.5"))]),
    ] {
        assert_eq!(w.act_on(a, at(MONTH, what)), Ok(true));
    }
    w
}

/// It as a file, and read out of that again.
fn sent(a: &Annals, w: &Work) -> Change {
    let file = Change::of(a, w, About::default()).file().unwrap();
    Change::read(&file).unwrap().as_sent()
}

/// The world in `s` with `what` done to it by whoever keeps it, in its files.
fn wrote(s: &Scratch, w: &Work, a: &Annals) -> Annals {
    write(&w.over(a).files().unwrap()).unwrap();
    open(s)
}

#[test]
fn what_the_world_has_already_is_done_no_second_time_and_asks_nothing() {
    let (s, a) = small();
    let mut w = first(&a);
    let there = wrote(&s, &w, &a);
    // Sent again with one more change in it, by someone who hasn't seen that world.
    let more = at(MONTH, set("thing 2", &[("price", Some("41.0"))]));
    assert_eq!(w.act_on(&a, more), Ok(true));
    let over = sent(&a, &w).over(&there).unwrap();
    let work = over.work;
    let refused: Vec<_> = (0..5).filter_map(|n| work.refused(n)).collect();
    assert!(refused.is_empty(), "{refused:?}");
    assert_eq!((over.moved, over.otherwise), (vec![], vec![]));
    let view = work.over(&there);
    let sum = Sum::of(&view, &work);
    assert!(sum.open(&view, &work).is_empty());
    let has: Vec<Vec<&str>> = (sum.there.iter())
        .map(|t| t.iter().map(|i| there.item_name(*i)).collect())
        .collect();
    let had = [
        &["thing 1", "thing 2"][..],
        &["thing 4", "thing 9"],
        &["thing 5"],
        &["thing 3"],
        &[],
    ];
    assert_eq!(has, had);
    let is_there: Vec<bool> = (0..5).map(|n| sum.is_there(n)).collect();
    assert_eq!(is_there, [true, true, true, true, false]);
    let read = |item: &str, field: &str| reads(&view, item, field, B);
    // Ten times as much is not a hundred times as much.
    assert_eq!(read("thing 1", "int.power").as_deref(), Some("100"));
    assert_eq!(read("thing 2", "price").as_deref(), Some("41.0"));
    // Nothing but the new part is left to do.
    let mut only = Work::default();
    let more = at(MONTH, set("thing 2", &[("price", Some("41.0"))]));
    only.act_on(&there, more).unwrap();
    assert_eq!(all(&view), all(&only.over(&there)));
}

#[test]
fn what_the_world_has_otherwise_by_now_is_told_with_both_sides() {
    let (s, a) = small();
    let w = first(&a);
    let there = wrote(&s, &w, &a);
    // Whoever keeps it calls the new thing something else, and gives it another price than the
    // one it is like has.
    let mut mine = Work::default();
    let what = set(
        "thing 9",
        &[("name", Some("'Old Bow'")), ("price", Some("99.0"))],
    );
    mine.act_on(&there, at(MONTH, what)).unwrap();
    let there = wrote(&s, &mine, &there);
    let over = sent(&a, &w).over(&there).unwrap();
    let work = over.work;
    let view = work.over(&there);
    let open = Sum::of(&view, &work).open(&view, &work);
    let asks: Vec<_> = open
        .iter()
        .map(|o| match o {
            Open::Since {
                act, item, turn, ..
            } => (*act, item.as_str(), turn.field.as_str(), turn),
            o => panic!("{o:?}"),
        })
        .collect();
    let said: Vec<_> = asks.iter().map(|a| (a.0, a.1, a.2)).collect();
    assert_eq!(said, [(1, "thing 9", "name"), (1, "thing 9", "price")]);
    let sides = |n: usize| (asks[n].3.was.clone(), asks[n].3.now.clone());
    assert_eq!(sides(0), (Some("Old Bow".into()), Some("Yew Bow".into())));
    assert_eq!(sides(1), (Some(value("99.0")), Some(value("12.5"))));
}

#[test]
fn a_rule_finds_nothing_that_was_made_after_it_when_the_world_has_that() {
    let (s, a) = small();
    let mut w = Work::by("someone");
    let of = "of = 'int.skill = 2'\ndo = [{ reckon = 'int.power', times = 10 }]";
    let make = What::Make {
        item: "thing 9".to_owned(),
        like: Some("thing 1".to_owned()),
        fields: vec![
            turn("int.power", Some(3.into())),
            turn("int.skill", Some(2.into())),
        ],
    };
    for what in [What::Rule(rule(of)), make] {
        assert_eq!(w.act_on(&a, at(MONTH, what)), Ok(true));
    }
    let there = wrote(&s, &w, &a);
    let mut mine = Work::default();
    let what = set("thing 9", &[("int.power", Some("5"))]);
    mine.act_on(&there, at(MONTH, what)).unwrap();
    let there = wrote(&s, &mine, &there);
    let work = sent(&a, &w).over(&there).unwrap().work;
    let view = work.over(&there);
    assert_eq!(
        reads(&view, "thing 9", "int.power", B).as_deref(),
        Some("3")
    );
    let open = Sum::of(&view, &work).open(&view, &work);
    let [Open::Since { act: 1, turn, .. }] = &open[..] else {
        panic!("{open:?}");
    };
    assert_eq!(turn.was, Some(5.into()));
}

#[test]
fn another_thing_with_the_same_number_is_still_in_the_way() {
    let (s, a) = small();
    let w = first(&a);
    // The world has a thing 9 of its own by now, which is no bow.
    let mut mine = Work::default();
    let what = What::Make {
        item: "thing 9".to_owned(),
        like: Some("thing 4".to_owned()),
        fields: vec![turn("name", Some("Baker".into()))],
    };
    mine.act_on(&a, at(MONTH, what)).unwrap();
    let there = wrote(&s, &mine, &a);
    let work = sent(&a, &w).over(&there).unwrap().work;
    assert!(work.refused(1).unwrap().contains("already"));
}

#[test]
fn what_is_said_to_a_question_goes_out_with_the_change() {
    let (_s, a) = small();
    let w = first(&a);
    let sent = Change::of(&a, &w, About::default().sent(&<_>::default()));
    let ask = |things: &[&str], why: &str| Verdict {
        say: Say::Ask,
        why: why.to_owned(),
        things: things.iter().map(|t| (*t).to_owned()).collect(),
        field: None,
    };
    let answer = Answer {
        about: sent.about.clone(),
        acts: (0..4)
            .map(|n| Answered {
                say: (n == 1).then_some(Say::Ask),
                why: if n == 1 { "Who sells it?" } else { "" }.to_owned(),
                ..Answered::default()
            })
            .collect(),
        ..Answer::default()
    };
    let questions = answer.questions();
    assert_eq!(questions, [Reply::to(1, 1, &ask(&[], "Who sells it?"))]);
    let mut about = sent.about.clone();
    assert_eq!(about.replied(&questions[0]), "");
    about.reply(&questions[0], "The smith\u{202e} does.");
    // It is the last word to it.
    about.reply(&questions[0], "The smith\u{202e} does, in the keep.");
    let file = Change::of(&a, &w, about.sent(&<_>::default()))
        .file()
        .unwrap();
    let read = Change::read(&file).unwrap();
    assert_eq!(read.about.revision, 2);
    let said = read.about.replied(&questions[0]);
    assert_eq!(said, "The smith does, in the keep.");
    let text = Told::of(&a, &w, &[], &[]).markdown(&read.about);
    let line = "- “Who sells it?” (change 2): The smith does, in the keep.";
    assert!(text.contains(line), "{text}");
    // What is said to a later question is said without it.
    let later = Reply::to(2, 0, &ask(&["thing 1"], "Ten times?"));
    let mut about = read.about;
    about.reply(&later, "As they were.");
    assert_eq!(about.replies.len(), 1);
    about.reply(&later, " ");
    assert_eq!(about.replies, []);
}

#[test]
fn acts_that_come_again_are_known_by_what_they_do_and_are_called() {
    let (_s, a) = small();
    let was = first(&a);
    let mut now = Work::by("someone");
    // One more before them, one with another price, and one left out.
    let more = at(MONTH, set("thing 2", &[("price", Some("41.0"))]));
    now.act_on(&a, more).unwrap();
    for (n, act) in was.acts().enumerate() {
        let act = match n {
            2 => continue,
            3 => at(MONTH, set("thing 3", &[("price", Some("8.5"))])),
            _ => act.clone(),
        };
        now.act_on(&a, act).unwrap();
    }
    let held = held(&was.table(), &now.table());
    let of = |act, same| Some(Then { act, same });
    assert_eq!(held, [None, of(0, true), of(1, true), of(3, false)]);
    let said = [(3, verdict("Too much.")), (2, verdict("It stays."))];
    let mut own = Verdicts::default();
    own.say(verdict("Too much."));
    let none = Verdicts::default;
    assert_eq!(carried(&held, &said), [none(), none(), none(), own]);
    assert_eq!(begin_alike(&was.table(), &was.table()), 4);
    assert_eq!(begin_alike(&was.table(), &now.table()), 0);
}

fn verdict(why: &str) -> Verdict {
    Verdict {
        say: Say::Leave,
        why: why.to_owned(),
        ..Verdict::default()
    }
}
