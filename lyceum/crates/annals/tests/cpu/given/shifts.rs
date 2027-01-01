//! Leaving one part of what was sent makes another part do something else.

use lyceum_annals::answer::{Answer, Sent};
use lyceum_annals::change::About;
use lyceum_annals::repository::Home;
use lyceum_annals::shifts::{shifts, Shift};
use lyceum_annals::{Annals, Say, Sum, What, Work};

use super::reviews::{does, verdict, world};
use crate::changes::works::{rule, set};

/// The first sword is one no more; and whatever is a sword is ten times as strong.
fn sent(a: &Annals) -> Work {
    let of = "of = 'int.c = 2'\ndo = [{ reckon = 'int.b', times = 10 }]";
    let mut w = does(
        a,
        vec![
            set("thing 9", &[("int.c", Some("1"))]),
            What::Rule(rule(of)),
        ],
    );
    w.receive();
    w
}

fn names(all: &[&str]) -> std::collections::BTreeSet<String> {
    all.iter().map(|n| (*n).to_owned()).collect()
}

#[test]
fn leaving_a_part_tells_what_another_part_does_for_it() {
    let (_s, a) = world();
    let theirs = sent(&a);
    let mut w = theirs.clone();
    let base = theirs.over(&a);
    assert_eq!(shifts((&base, &theirs), (&w.over(&a), &w)), []);

    // With both taken nothing is another than it was sent.
    w.judge(&a, &[(0, verdict(Say::Take, "", &[], None))]);
    assert_eq!(shifts((&base, &theirs), (&w.over(&a), &w)), []);

    w.judge(&a, &[(0, verdict(Say::Leave, "", &[], None))]);
    let view = w.over(&a);
    let all = shifts((&base, &theirs), (&view, &w));
    let more = Shift {
        act: 1,
        sent: 1,
        now: 2,
        more: names(&["thing 9"]),
        ..Shift::default()
    };
    assert_eq!(all, [more]);
    let words = a.words().with(&view);
    assert_eq!(
        all[0].told((&view, &words), (&base, &words), 1),
        "it now also changes Sword 9 (2 entries, 1 when sent)"
    );

    // Whoever sent it is told, and reads the same out of the file.
    let about = About::default();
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
    let text = answer.markdown();
    let line =
        "Because of the other decisions, it now also changes Sword 9 (thing 9) (2 entries, 1 \
                when sent)";
    assert!(text.contains(line), "{text}");
    assert_eq!(Answer::read(&answer.file().unwrap()), Ok(answer));

    // What is left itself is no news.
    w.judge(&a, &[(1, verdict(Say::Leave, "", &[], None))]);
    assert_eq!(shifts((&base, &theirs), (&w.over(&a), &w)), []);
}
