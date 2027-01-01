//! A change told in words: what a person reads of it before it goes in.

use lyceum_annals::change::About;
use lyceum_annals::draft::How;
use lyceum_annals::tell::{count, many, number, said, Told};
use lyceum_annals::{Act, Change, Reason, What, Work};

use crate::changes::works::{at, rule, set, small};

const TOLD: &str = "\
# Stronger bows

by Someone

3 changes to 4 entries.
Bows were stronger then. (remembered)

## Removed or unused

- Broad Sword (thing 3) is removed, in 2001-02-b
- Smith (thing 4) loses entries from `Wares`, in 2001-01-a: { class = 3 }

## 1. Every bow hits harder

2001-01-a: 2 entries.
A page says so (documented) <https://example.org/bows>

All results of `int.skill = 2`:

    int.power + 1

- 2 things: `Int: power`: 10 → 11, 25 → 26
  Short Bow (thing 1), Long Bow (thing 2)

## 2. Smith (thing 4): `Wares`

2001-01-a: 1 entry.

- Smith (thing 4): `Wares` lost { class = 3 }

## 3. Broad Sword (thing 3) removed

2001-02-b: 1 entry.

- Broad Sword (thing 3): removed

## How long changes last

- 3 entries in all later months
- 1 entry until the next change in 2001-03-c
- 1 entry also changed in 2001-02-b, which repeated the old value
";

#[test]
fn a_change_is_told_by_what_it_loses_does_and_how_long_it_holds() {
    let (s, a) = small();
    let mut w = Work::by("someone");
    w.say(Reason {
        text: "Bows were stronger then.".into(),
        how: How::Remembered,
        links: Vec::new(),
    });
    let acts = [
        Act {
            title: "Every bow hits harder".into(),
            why: Reason {
                text: "A page says so".into(),
                how: How::Documented,
                links: vec!["https://example.org/bows".into()],
            },
            ..at(
                "2001-01-a",
                What::Rule(rule(
                    "of = \"int.skill = 2\"\ndo = [{ reckon = \"int.power\", plus = 1 }]",
                )),
            )
        },
        at(
            "2001-01-a",
            set("thing 4", &[("wares", Some("[{ class = 1 }]"))]),
        ),
        at(
            "2001-02-b",
            What::TakeOut {
                item: "thing 3".into(),
            },
        ),
    ];
    for act in acts {
        assert_eq!(w.act_on(&a, act), Ok(true));
    }
    let about = About {
        title: "Stronger bows".into(),
        credit: "Someone".into(),
        ..About::default()
    };
    let told = Told::of(&a, &w, &[], &[]);
    assert!(told.answered());
    let text = told.markdown(&about);
    assert_eq!(text, TOLD, "{text}");

    // The bow's power is another in the first patch by now.
    let change = Change::of(&a, &w, about);
    s.put(
        "patches/2001-01-a/packs/rows/more.toml",
        "[[thing]]\nid = 6\nname = \"A bow of old\"\nint.skill = 2\nint.power = 3\n",
    );
    let b = crate::world::drafts::open(&s);
    let over = change.over(&b).unwrap();
    let told = Told::of(&b, &over.work, &over.moved, &over.otherwise);
    assert!(!told.answered());
    let text = told.markdown(&change.about);
    let asks = "## Needs attention\n\n- thing 6 in 2001-01-a: the change affects it here, but didn't in the author's copy\n\n## Removed or unused";
    assert!(text.contains(asks), "{text}");
    assert_eq!(
        told.message(&change.about, None),
        "world: Stronger bows\n\nBows were stronger then. (remembered)\n\nCo-authored-by: Someone"
    );
}

#[test]
fn a_rule_tells_which_things_it_is_about() {
    let (_s, a) = small();
    let deed = "do = [{ reckon = \"int.power\", plus = 1 }]";
    let only = "only = [\"thing 1\", \"thing 2\"]";
    for (which, told) in [
        (
            "of = \"int.skill = 2\"".to_owned(),
            "All results of `int.skill = 2`:",
        ),
        (
            format!("of = \"int.skill = 2\"\n{only}"),
            "Results of `int.skill = 2` among 2 selected entries:",
        ),
        // Chosen by hand, they are asked for by nothing.
        (format!("of = \"\"\n{only}"), "2 selected entries:"),
    ] {
        let mut w = Work::by("someone");
        let act = at("2001-01-a", What::Rule(rule(&format!("{which}\n{deed}"))));
        assert_eq!(w.act_on(&a, act), Ok(true));
        let text = Told::of(&a, &w, &[], &[]).markdown(&About::default());
        assert!(text.contains(&format!("\n\n{told}\n\n")), "{text}");
    }
}

#[test]
fn several_things_done_as_one_are_called_by_what_they_come_to() {
    let (_s, a) = small();
    let out = |n: u32| What::TakeOut {
        item: format!("thing {n}"),
    };
    let back = |n: u32| What::PutBack {
        item: format!("thing {n}"),
    };
    let power = |n: u32| set(&format!("thing {n}"), &[("int.power", Some("5"))]);
    let called = |month: &str, all: Vec<What>| {
        let mut w = Work::by("someone");
        w.act_on(&a, at(month, What::Several(all))).unwrap();
        let view = w.over(&a);
        let words = a.words().with(&view);
        said(&view, &words, w.act(0).unwrap())
    };
    let all = vec![power(1), power(2)];
    assert_eq!(
        called("2001-01-a", all),
        "Short Bow, Long Bow: `Int: power`"
    );
    // The most of them first, whatever was done first.
    let all = vec![power(1), out(2), out(3), out(4)];
    assert_eq!(
        called("2001-01-a", all),
        "Long Bow, Broad Sword and 1 more removed, and 1 more change"
    );
    // One the month itself brought isn't as it was before: it isn't there.
    assert_eq!(
        called("2001-04-d", vec![back(6)]),
        "Crossbow (thing 6) removed"
    );
    assert_eq!(
        called("2001-03-c", vec![back(1)]),
        "Short Bow (thing 1) reverted to the previous month"
    );
}

#[test]
fn numbers_are_written_as_people_write_them() {
    let all = [0, 7, 999, 1000, 10_096, 1_000_000].map(number);
    assert_eq!(all, ["0", "7", "999", "1,000", "10,096", "1,000,000"]);
    assert_eq!([1, 2].map(|n| count(n, "thing")), ["1 thing", "2 things"]);
}

#[test]
fn many_of_a_thing_are_called_as_people_do() {
    for (one, all) in [
        ("Creature", "Creatures"),
        ("Clothing", "Clothing"),
        ("death treasure", "death treasure"),
        ("Ammunition", "Ammunition"),
        ("cook book entry", "cook book entries"),
        ("Key", "Keys"),
        ("loot mix", "loot mixes"),
        ("Glass", "Glass"),
    ] {
        assert_eq!(many(one), all);
    }
}
