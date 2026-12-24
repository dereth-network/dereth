//! A change told in words: what a person reads of it before it goes in.

use lyceum_annals::change::About;
use lyceum_annals::draft::How;
use lyceum_annals::tell::{count, number, Told};
use lyceum_annals::{Act, Change, Reason, What, Work};

use crate::changes::works::{at, rule, set, small};

const TOLD: &str = "\
# Stronger bows

by Someone

4 things by 3 changes.
Bows were stronger then. (remembered)

## What is lost

- Broad Sword (thing 3) is taken out, in 2001-02-b
- Smith (thing 4) loses from `Wares`, in 2001-01-a: { class = 3 }

## 1. Every bow hits harder

2001-01-a: 2 things.
A page says so (documented) <https://example.org/bows>

Every thing found by `int.skill = 2`:

    int.power + 1

- 2 things: `Int: power`: 10 becomes 11, 25 becomes 26
  Short Bow (thing 1), Long Bow (thing 2)

## 2. Smith (thing 4): `Wares`

2001-01-a: 1 thing.

- Smith (thing 4): `Wares` loses { class = 3 }

## 3. Broad Sword (thing 3), taken out

2001-02-b: 1 thing.

- Broad Sword (thing 3): taken out

## How long it holds

- 3 things to the last month
- 1 thing until 2001-03-c, which says something else
- 1 thing carried into 2001-02-b, whose files say the old again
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
    let asks = "## Needs an answer\n\n- thing 6 in 2001-01-a: the change reaches it here, and didn't where it was made\n\n## What is lost";
    assert!(text.contains(asks), "{text}");
    assert_eq!(
        told.message(&change.about, None),
        "world: Stronger bows\n\nBows were stronger then. (remembered)\n\nCo-authored-by: Someone"
    );
}

#[test]
fn numbers_are_written_as_people_write_them() {
    let all = [0, 7, 999, 1000, 10_096, 1_000_000].map(number);
    assert_eq!(all, ["0", "7", "999", "1,000", "10,096", "1,000,000"]);
    assert_eq!([1, 2].map(|n| count(n, "thing")), ["1 thing", "2 things"]);
}
