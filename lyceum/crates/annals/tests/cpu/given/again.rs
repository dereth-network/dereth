//! A change of which some was taken in comes again: what the world has of it by then is what each
//! of its acts made, not only what all of them came to.

use std::sync::Arc;

use lyceum_annals::change::About;
use lyceum_annals::save::write;
use lyceum_annals::{Act, Annals, Change, Say, Sum, Verdict, What, Work};

use crate::changes::works::{at, reads, rule, set, small, some_act, turn};
use crate::scratch::Scratch;
use crate::toy::{self, Chance};
use crate::world::drafts::open;

const MONTH: &str = "2001-02-b";
const B: usize = 2;

fn sent(a: &Annals, w: &Work) -> Change {
    let file = Change::of(a, w, About::default()).file().unwrap();
    Change::read(&file).unwrap()
}

/// The world of `a` with `w` written into its files, read again.
fn wrote(s: &Scratch, w: &Work, a: &Annals) -> Annals {
    write(&w.over(a).files().unwrap()).unwrap();
    open(s)
}

/// `c` as whoever keeps the world has it before them, when that of `said` is said of its acts and
/// `then` is what became of it before.
fn judged(world: &Annals, c: &Change, said: &[(usize, Say)], then: &[&Change]) -> Work {
    let came = c.outcome(world);
    let came = then
        .iter()
        .fold(came, |came, then| came.after(world, then, &c.work));
    let kept = c.clone().received();
    let (mut work, _) = Work::of_sent(world, &kept.work, &Arc::new(came), c.acts()).unwrap();
    let verdict = |say| Verdict {
        say,
        ..Verdict::default()
    };
    let all: Vec<_> = said.iter().map(|(n, say)| (*n, verdict(*say))).collect();
    work.judge(world, &all);
    work
}

fn power(world: &Annals, work: &Work, item: &str) -> Option<String> {
    reads(&work.over(world), item, "int.power", B)
}

fn ten_times() -> Act {
    let of = "of = 'int.skill = 2'\ndo = [{ reckon = 'int.power', times = 10 }]";
    at(MONTH, What::Rule(rule(of)))
}

fn make() -> Act {
    let what = What::Make {
        item: "thing 9".to_owned(),
        like: Some("thing 1".to_owned()),
        fields: vec![turn("name", Some("Yew Bow".into()))],
    };
    at(MONTH, what)
}

/// The world with a new bow in, and the change that made it with `next` after it, which was sent
/// when the bow was in already.
fn a_bow_and(next: Act) -> (Scratch, Annals, Change) {
    let (s, a) = small();
    let mut w = Work::by("someone");
    assert_eq!(w.act_on(&a, make()), Ok(true));
    let there = wrote(&s, &w, &a);
    assert_eq!(w.act_on(&a, next), Ok(true));
    assert_eq!(w.acts().len(), 2);
    let c = sent(&a, &w);
    (s, there, c)
}

#[test]
fn a_rule_that_was_taken_isnt_done_again_whatever_became_of_what_came_after_it() {
    let (s, a) = small();
    let mut w = Work::by("someone");
    let odd = at(MONTH, set("thing 1", &[("int.power", Some("50"))]));
    assert_eq!(w.act_on(&a, ten_times()), Ok(true));
    assert_eq!(w.act_on(&a, odd), Ok(true));
    let c = sent(&a, &w);
    // What its first act made of the one thing is said, and nothing of the others: they stayed so.
    let passed: Vec<_> = c.passed.iter().map(|p| (&*p.item, p.act)).collect();
    assert_eq!(passed, [("thing 1", Some(0))]);
    assert_eq!(c.passed[0].now["int.power"].as_integer(), Some(100));

    let says = [(0, Say::Take), (1, Say::Leave)];
    let first = judged(&a, &c, &says, &[]);
    assert_eq!(power(&a, &first, "thing 1").as_deref(), Some("100"));
    let there = wrote(&s, &first, &a);
    let again = judged(&there, &c, &says, &[]);
    assert_eq!(power(&there, &again, "thing 1").as_deref(), Some("100"));
    let view = again.over(&there);
    let sum = Sum::of(&view, &again);
    assert!(sum.did.is_empty() && sum.is_there(0), "{:?}", sum.did);
    // Taken now, what was left is done to it.
    let both = judged(&there, &c, &[(0, Say::Take), (1, Say::Take)], &[]);
    assert_eq!(power(&there, &both, "thing 1").as_deref(), Some("50"));
}

#[test]
fn a_change_of_a_new_thing_that_is_left_isnt_done_by_what_made_the_thing() {
    // By a name of its own it isn't a part of the bow's making.
    let dearer = Act {
        title: "It is dearer".to_owned(),
        ..at(MONTH, set("thing 9", &[("price", Some("999.0"))]))
    };
    let (_s, there, c) = a_bow_and(dearer);
    let price = |work: &Work| reads(&work.over(&there), "thing 9", "price", B);
    let left = judged(&there, &c, &[(0, Say::Take), (1, Say::Leave)], &[]);
    assert_eq!(price(&left).as_deref(), Some("12.5"));
    assert!(Sum::of(&left.over(&there), &left).is_there(0));
    let taken = judged(&there, &c, &[(0, Say::Take), (1, Say::Take)], &[]);
    assert_eq!(price(&taken).as_deref(), Some("999.0"));
    // Over a world without it both are done.
    let (_s, a) = small();
    let all = judged(&a, &c, &[(0, Say::Take), (1, Say::Take)], &[]);
    let price = reads(&all.over(&a), "thing 9", "price", B);
    assert_eq!(price.as_deref(), Some("999.0"));
}

#[test]
fn a_rule_added_after_a_new_thing_was_taken_is_done_to_it_once() {
    let (s, there, c) = a_bow_and(ten_times());
    let over = c.as_sent().over(&there).unwrap();
    assert_eq!(power(&there, &over.work, "thing 9").as_deref(), Some("100"));
    let then = wrote(&s, &over.work, &there);
    let mut w = Work::by("someone");
    let (_, a) = small();
    assert_eq!(w.act_on(&a, make()), Ok(true));
    assert_eq!(w.act_on(&a, ten_times()), Ok(true));
    let over = sent(&a, &w).over(&then).unwrap();
    assert_eq!(power(&then, &over.work, "thing 9").as_deref(), Some("100"));
}

/// What whoever keeps the world made of it themselves is nowhere in the file that is sent.
#[test]
fn what_was_taken_as_something_else_isnt_done_again() {
    let (s, a) = small();
    let mut w = Work::by("someone");
    assert_eq!(w.act_on(&a, ten_times()), Ok(true));
    let more = What::Rule(rule(
        "of = 'int.skill = 2'\ndo = [{ reckon = 'int.power', plus = 5 }]",
    ));
    assert_eq!(w.act_on(&a, at(MONTH, more)), Ok(true));
    let c = sent(&a, &w);
    // The first is left, and one thing is made what neither would.
    let says = [(0, Say::Leave), (1, Say::Take)];
    let mut first = judged(&a, &c, &says, &[]);
    let own = at(MONTH, set("thing 2", &[("int.power", Some("44"))]));
    assert_eq!(first.act_on(&a, own), Ok(true));
    let all = ["thing 1", "thing 2"];
    let powers = |world: &Annals, work: &Work| all.map(|i| power(world, work, i).unwrap());
    let is = powers(&a, &first);
    assert_eq!(is[1], "44");
    let then = Change {
        work: first.table(),
        ..Change::of(&a, &first, About::default())
    };
    let then = Change::of_text(&then.text()).unwrap();
    let there = wrote(&s, &first, &a);

    let again = judged(&there, &c, &says, &[&then]);
    assert_eq!(powers(&there, &again), is);
    // Without what was kept of it, nothing says that it is in already.
    let none = judged(&there, &c, &says, &[]);
    assert_ne!(powers(&there, &none), is);
    // What was left is no less left for what came after it.
    let both = judged(&there, &c, &[(0, Say::Take), (1, Say::Take)], &[&then]);
    assert_ne!(powers(&there, &both), is);
}

/// Whatever is sent, and whatever of it is taken: when the same comes again and the same is said of
/// it, nothing happens.
#[test]
fn the_same_said_of_the_same_again_changes_nothing() {
    const THREADS: u64 = 8;
    /// Whether it is so in the world of `seed`; none, when what is taken can't be written.
    fn nothing(seed: u64) -> Option<bool> {
        let s = Scratch::new("again");
        toy::world_of(seed, 6, &s, false);
        let a = open(&s);
        let mut c = Chance::new(seed ^ 0xA6A1);
        let mut w = Work::by("someone");
        for _ in 0..(2 + c.below(5)) {
            let _ = w.act_on(&a, some_act(&mut c, &a));
        }
        let sent = sent(&a, &w);
        let says: Vec<(usize, Say)> = (0..sent.acts())
            .map(|n| (n, [Say::Take, Say::Leave][usize::from(c.once_in(3))]))
            .collect();
        let mut first = judged(&a, &sent, &says, &[]);
        if c.once_in(3) {
            // And something of their own after it.
            let _ = first.act_on(&a, some_act(&mut c, &a));
        }
        let files = first.over(&a).files().ok()?;
        let then = Change {
            work: first.table(),
            ..Change::of(&a, &first, About::default())
        };
        write(&files).unwrap();
        let there = open(&s);
        let again = judged(&there, &sent, &says, &[&then]);
        let sum = Sum::of(&again.over(&there), &again);
        Some(sum.did.is_empty())
    }
    let all: Vec<(u64, bool)> = std::thread::scope(|s| {
        let run = |t| {
            move || {
                let seeds = (0..50).map(move |n| t + n * THREADS);
                let of = seeds.filter_map(|seed| Some((seed, nothing(seed)?)));
                of.collect::<Vec<_>>()
            }
        };
        let runs: Vec<_> = (0..THREADS).map(|t| s.spawn(run(t))).collect();
        runs.into_iter().flat_map(|r| r.join().unwrap()).collect()
    });
    let wrong: Vec<u64> = all.iter().filter(|a| !a.1).map(|a| a.0).collect();
    assert!(all.len() > 300, "{}", all.len());
    assert!(wrong.is_empty(), "{wrong:?} of {}", all.len());
}
