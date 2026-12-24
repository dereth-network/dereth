//! A change someone sent, taken, left and asked piece by piece by whoever keeps the world.

use lyceum_annals::{Act, Annals, Open, Say, Sum, Verdict, What, Work};

use crate::changes::works::{all, at, reads, rule, set, small, some_act};
use crate::scratch::Scratch;
use crate::toy::{self, Chance};
use crate::world::drafts::{names, open};

const A: usize = 1;

fn said(say: Say, things: &[&str], field: Option<&str>) -> Verdict {
    Verdict {
        say,
        why: "because".to_owned(),
        things: things.iter().map(|t| (*t).to_owned()).collect(),
        field: field.map(str::to_owned),
    }
}

/// What someone sent: a rule for the bows, two things set at once, and one made.
fn sent(a: &Annals) -> Work {
    let mut w = Work::by("someone");
    for what in [
        What::Rule(rule(
            "of = 'int.skill = 2'\ndo = [{ set = 'int.skill', to = 47 }, { reckon = 'int.power', plus = 1 }]",
        )),
        What::Several(vec![
            set("thing 3", &[("int.skill", Some("44")), ("name", Some("'Sword'"))]),
            set("thing 4", &[("name", Some("'Trader'"))]),
        ]),
        What::Make {
            item: "thing 9".to_owned(),
            like: Some("thing 1".to_owned()),
            fields: Vec::new(),
        },
        What::Several(vec![
            set("thing 9", &[("name", Some("'Odd Bow'"))]),
            set("thing 5", &[("name", Some("'Watch'"))]),
        ]),
    ] {
        assert_eq!(w.act_on(a, at("2001-01-a", what)), Ok(true));
    }
    w.receive();
    w
}

#[test]
fn what_is_left_or_asked_isnt_done_and_what_is_taken_is() {
    let (_s, a) = small();
    let mut w = sent(&a);
    let read = |w: &Work, item: &str, field: &str| reads(&w.over(&a), item, field, A);
    let text = |t: &str| Some(format!("{t:?}"));
    let whole = all(&w.over(&a));
    let came: Vec<Act> = w.acts().cloned().collect();
    // A thing of a rule, a field of another, and one of two things set at once.
    let touched = w.judge(&a, &[(0, said(Say::Leave, &["thing 1"], None))]);
    assert!(touched.contains(&a.item("thing 1").unwrap()));
    assert_eq!(read(&w, "thing 1", "int.skill").as_deref(), Some("2"));
    assert_eq!(read(&w, "thing 1", "int.power").as_deref(), Some("10"));
    assert_eq!(read(&w, "thing 2", "int.skill").as_deref(), Some("47"));
    assert_eq!(w.since(&a, &came, A), 1);
    w.judge(&a, &[(0, said(Say::Ask, &["thing 2"], Some("int.power")))]);
    assert_eq!(read(&w, "thing 2", "int.power").as_deref(), Some("25"));
    assert_eq!(read(&w, "thing 2", "int.skill").as_deref(), Some("47"));
    w.judge(&a, &[(1, said(Say::Leave, &["thing 3"], Some("name")))]);
    assert_eq!(read(&w, "thing 3", "name"), text("Broad Sword"));
    assert_eq!(read(&w, "thing 3", "int.skill").as_deref(), Some("44"));
    assert_eq!(read(&w, "thing 4", "name"), text("Trader"));

    // A whole act; what goes on with the thing it was to make has nothing to go on with, and what
    // else that does is done.
    w.judge(&a, &[(2, said(Say::Leave, &[], None))]);
    assert!(w.over(&a).annals.item("thing 9").is_none());
    assert_eq!(read(&w, "thing 9", "name"), None);
    assert_eq!(w.refused(3), None);
    assert_eq!(read(&w, "thing 5", "name"), text("Watch"));

    // Kept and read again, it is as it was.
    let (again, _) = Work::read(&a, &w.text()).unwrap();
    assert_eq!(again.received(), 4);
    assert_eq!(all(&again.over(&a)), all(&w.over(&a)));
    assert!(again.acts().eq(w.acts()));

    // Taken after all, and each verdict taken back in turn.
    w.judge(&a, &[(2, said(Say::Take, &[], None))]);
    assert_eq!(read(&w, "thing 9", "name"), text("Odd Bow"));
    let judged = all(&w.over(&a));
    while w.can().0 {
        w.undo(&a).unwrap();
    }
    assert_eq!(all(&w.over(&a)), whole);
    assert!(w.acts().all(|a| a.verdicts.is_empty()));
    while w.redo(&a).is_some() {}
    assert_eq!(all(&w.over(&a)), judged);
    // Said nothing of any more, it is as it came.
    w.unjudge(&a, &[(0, said(Say::Leave, &["thing 1"], None))]);
    assert_eq!(read(&w, "thing 1", "int.skill").as_deref(), Some("47"));
}

#[test]
fn verdicts_said_together_are_taken_back_one_by_one() {
    let (_s, a) = small();
    let (mut one, mut each) = (sent(&a), sent(&a));
    let steps = [
        vec![(0, said(Say::Leave, &["thing 1"], None))],
        vec![
            (2, said(Say::Ask, &[], None)),
            (1, said(Say::Take, &[], None)),
        ],
        // One that says what was said is none.
        vec![(0, said(Say::Leave, &["thing 1"], None))],
        vec![(0, said(Say::Take, &["thing 1"], Some("int.power")))],
    ];
    for s in &steps {
        one.judge(&a, s);
    }
    let all_at_once: Vec<_> = steps.iter().map(Vec::as_slice).collect();
    let touched = each.judge_each(&a, &all_at_once);
    assert!(touched.contains(&a.item("thing 1").unwrap()));
    loop {
        assert!(one.acts().eq(each.acts()));
        assert_eq!(all(&one.over(&a)), all(&each.over(&a)));
        let back = [&mut one, &mut each].map(|w| w.undo(&a).is_some());
        assert_eq!(back[0], back[1]);
        if !back[0] {
            break;
        }
    }
    // Nothing more is said of it than before, and what is said back is kept with it.
    assert!(each.judge_each(&a, &[&[], &[]]).is_empty() && !each.can().0);
    each.say_back("Thank you!");
    let again = Work::read(&a, &each.text()).unwrap().0;
    assert_eq!((again.reply(), again.received()), ("Thank you!", 4));
}

#[test]
fn what_someone_sent_stays_in_its_acts() {
    let (_s, a) = small();
    let mut w = sent(&a);
    // What the one who looks at it changes goes on with nothing of theirs.
    let mine = at("2001-01-a", set("thing 9", &[("name", Some("'My Bow'"))]));
    assert_eq!(w.act_on(&a, mine.clone()), Ok(true));
    assert_eq!(w.acts().len(), 5);
    let more = at("2001-01-a", set("thing 9", &[("price", Some("3.5"))]));
    assert_eq!(w.act_on(&a, more), Ok(true));
    assert_eq!(w.acts().len(), 5);
    // It is no act of theirs that is said to be by them.
    let files = w.over(&a).files().unwrap();
    let row = files.values().flatten().find(|t| t.contains("My Bow"));
    let row = row.unwrap();
    assert!(row.contains("by = \"someone\""), "{row}");
    assert!(row.contains("name = { from = \"authored\" }"), "{row}");

    assert!(w.join(&a, &[0, 1]).unwrap_err().contains("sent"));
    assert!(w.join(&a, &[3, 4]).unwrap_err().contains("sent"));
    // To drop one of theirs is to leave it.
    w.drop_acts(&a, &[0, 4]);
    assert_eq!(w.acts().len(), 4);
    assert!(w.act(0).unwrap().verdicts.leaves_all());
    assert_eq!(
        reads(&w.over(&a), "thing 1", "int.skill", A).as_deref(),
        Some("2")
    );
    // And nothing is judged that isn't theirs.
    w.act_on(&a, mine).unwrap();
    w.judge(&a, &[(4, said(Say::Leave, &[], None))]);
    assert!(w.act(4).unwrap().verdicts.is_empty());
}

#[test]
fn what_cant_be_done_and_what_the_world_moved_on_from_is_answered_by_a_verdict() {
    let (s, a) = small();
    let mut w = Work::default();
    let set = |i: &str, v: &str| set(i, &[("int.power", Some(v))]);
    for what in [
        set("thing 1", "11"),
        What::TakeOut {
            item: "thing 5".to_owned(),
        },
    ] {
        w.act_on(&a, at("2001-01-a", what)).unwrap();
    }
    let text = w.text();
    let base = "base/things.toml";
    let was = std::fs::read_to_string(s.path().join(base)).unwrap();
    let now = was.replace("int.power = 10", "int.power = 14");
    s.put(base, now.split("[[thing]]\nid = 5").next().unwrap());
    let b = open(&s);
    let (mut w, moved) = Work::read(&b, &text).unwrap();
    w.receive();
    assert_eq!(moved.len(), 1);
    let asks = |w: &Work| {
        let view = w.over(&b);
        let open = Sum::of(&view, w).open(&view, w);
        let what = open.iter().map(|o| match o {
            Open::Since { act, .. } => ("since", *act),
            Open::Refused { act, .. } => ("refused", *act),
            Open::Wrong { .. } => ("wrong", 0),
        });
        what.collect::<Vec<_>>()
    };
    assert_eq!(asks(&w), [("since", 0), ("refused", 1)]);
    // To take the act is no answer to which of two values stands.
    w.judge(&b, &[(0, said(Say::Take, &[], None))]);
    assert_eq!(asks(&w), [("since", 0), ("refused", 1)]);
    let field = |say| (0, said(say, &["thing 1"], Some("int.power")));
    w.judge(&b, &[field(Say::Take)]);
    assert_eq!(asks(&w), [("refused", 1)]);
    let power = |w: &Work| reads(&w.over(&b), "thing 1", "int.power", A).unwrap();
    assert_eq!(power(&w), "11");
    // The same as Changes says it.
    let (thing, name) = ("thing 1".to_owned(), "int.power".to_owned());
    w.settle(&b, &[(0, thing, name)], false);
    assert_eq!(
        (asks(&w), power(&w)),
        (vec![("refused", 1)], "14".to_owned())
    );
    w.judge(&b, &[(1, said(Say::Ask, &[], None))]);
    assert_eq!(asks(&w), []);
    // Kept, neither is asked again.
    let (again, moved) = Work::read(&b, &w.text()).unwrap();
    assert_eq!((asks(&again), moved.len()), (vec![], 0));
}

/// Judged, unjudged and gone on with by chance, over the world of `seed`; how many verdicts left
/// something.
fn judged(seed: u64) -> usize {
    let s = Scratch::new("judged");
    toy::world_of(seed, 6, &s, false);
    let a = open(&s);
    let mut c = Chance::new(seed ^ 0xC3C3);
    let mut w = Work::by("someone");
    for _ in 0..(2 + c.below(5)) {
        let _ = w.act_on(&a, some_act(&mut c, &a));
    }
    let (sent, none) = (all(&w.over(&a)), all(&Work::default().over(&a)));
    w.receive();
    let things = names();
    let fields = ["int.a", "int.b", "wares", "class"];
    let mut worlds = vec![sent.clone()];
    let mut left = 0;
    for _ in 0..(4 + c.below(8)) {
        let n = c.below(w.received().max(1));
        let some = c.below(4);
        let some: Vec<&str> = (0..some)
            .map(|_| things[c.below(things.len())].as_str())
            .collect();
        let field = (!some.is_empty() && c.once_in(2)).then(|| fields[c.below(4)]);
        let verdict = said(Say::ALL[c.below(3)], &some, field);
        match c.below(6) {
            0 => drop(w.unjudge(&a, &[(n, verdict)])),
            1 => drop(w.act_on(&a, some_act(&mut c, &a))),
            _ => {
                let before = all(&w.over(&a));
                w.judge(&a, &[(n, verdict)]);
                left += usize::from(all(&w.over(&a)) != before);
            }
        }
        let now = all(&w.over(&a));
        // However it came to be so, it is what its text says.
        let (again, _) = Work::read(&a, &w.text()).unwrap();
        assert_eq!(all(&again.over(&a)), now, "seed {seed}");
        assert!(again.acts().eq(w.acts()), "seed {seed}");
        worlds.push(now);
    }
    // Back through all of it: every world it goes through was there, the last as it was sent.
    while w.undo(&a).is_some() {
        assert!(worlds.contains(&all(&w.over(&a))), "seed {seed}");
    }
    assert!(w.acts().all(|a| a.verdicts.is_empty()));
    assert_eq!(w.acts().len(), w.received(), "seed {seed}");
    assert_eq!(all(&w.over(&a)), sent, "seed {seed}: as it was sent");
    // All of it left is the world without it.
    let whole: Vec<_> = (0..w.received())
        .map(|n| (n, said(Say::Leave, &[], None)))
        .collect();
    w.judge(&a, &whole);
    assert_eq!(all(&w.over(&a)), none, "seed {seed}: all left");
    let files = w.over(&a).files().unwrap();
    assert!(files.is_empty(), "seed {seed}: {files:?}");
    left
}

#[test]
fn verdicts_come_to_the_same_however_they_were_said() {
    let left: usize = (1..=80).map(judged).sum();
    assert!(left > 50, "{left}");
}
