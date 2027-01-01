//! What a person wrote into their own copy of a world, found again and taken along to a newer
//! release of it.

use std::collections::BTreeMap;
use std::path::PathBuf;

use lyceum_annals::change::About;
use lyceum_annals::own::beside;
use lyceum_annals::{Annals, Change, Own, View, What, Work};

use crate::changes::works::{all, at, reads, set, small, some_act, value};
use crate::scratch::Scratch;
use crate::toy::{self, Chance};
use crate::world::drafts::open;

/// `work` written into the files of the world in `s`, and that read again.
fn written(s: &Scratch, a: &Annals, work: &Work) -> Annals {
    let note = s.path().join(".note");
    work.over(a).write(&note).unwrap();
    open(s)
}

fn does(a: &Annals, acts: &[(&str, What)]) -> Work {
    let mut w = Work::by("somebody");
    for (month, what) in acts {
        assert_eq!(w.act_on(a, at(month, what.clone())), Ok(true), "{what:?}");
    }
    w
}

/// Every thing's fields at every layer, whichever layer says them.
fn plain(view: &View<'_>) -> Vec<BTreeMap<String, Option<BTreeMap<String, toml::Value>>>> {
    let fields = |all: BTreeMap<String, (String, u16)>| {
        let all = all.into_iter();
        all.map(|(f, (v, _))| (f, value(&v))).collect()
    };
    let things = |l: BTreeMap<String, _>| {
        let all = l.into_iter();
        all.map(|(n, s): (_, Option<_>)| (n, s.map(fields)))
            .collect()
    };
    all(view).into_iter().map(things).collect()
}

#[test]
fn the_release_with_the_changes_found_is_the_copy_in_every_month() {
    let (mut acts, mut left) = (0, 0);
    for seed in 0..400 {
        let (release, mine) = (Scratch::new("release"), Scratch::new("copy"));
        for s in [&release, &mine] {
            toy::world_of(seed, 7, s, false);
        }
        let was = open(&release);
        let mut c = Chance::new(seed ^ 0x0C0B);
        let mut now = open(&mine);
        // Written in one go or in several, as a person comes back to it.
        for _ in 0..=c.below(3) {
            let mut w = Work::by("somebody");
            for _ in 0..=c.below(4) {
                let _ = w.act_on(&now, some_act(&mut c, &now));
            }
            if w.over(&now).files().is_ok_and(|f| !f.is_empty()) {
                let note = mine.path().join(".note");
                if w.over(&now).write(&note).is_ok() {
                    now = open(&mine);
                }
            }
        }
        let own = Own::of(&was, &now).unwrap();
        let none = Work::default();
        let (found, copy) = (plain(&own.work.over(&was)), plain(&none.over(&now)));
        acts += own.work.acts().len();
        left += usize::from(!own.left.is_empty());
        if own.left.is_empty() {
            assert_eq!(found, copy, "seed {seed}");
        } else {
            assert_ne!(
                found, copy,
                "seed {seed}: {:?} is said to be left",
                own.left
            );
        }
    }
    assert!(acts > 400, "{acts}");
    // What a new thing takes from rows of a thing that never was is nobody's to change.
    assert!(left <= 2, "{left}");
}

#[test]
fn a_copy_without_changes_has_none() {
    let (_s, was) = small();
    let (_t, now) = small();
    let own = Own::of(&was, &now).unwrap();
    assert_eq!((own.work.acts().len(), own.left.len()), (0, 0));
    assert_eq!(beside(&was, &now), Ok(Vec::new()));
}

const FEBRUARY: &str = "2001-02-b";
const MARCH: &str = "2001-03-c";

/// Changes of the small world written into it: `acts` one by one.
fn changed(acts: &[(&str, What)]) -> (Scratch, Annals) {
    let (s, a) = small();
    let w = does(&a, acts);
    let b = written(&s, &a, &w);
    (s, b)
}

#[test]
fn what_was_written_into_a_copy_is_done_again_over_the_next_release() {
    let wares = |all: &[u8]| {
        let all = all.iter().map(|c| format!("{{ class = {c} }}"));
        format!("[{}]", all.collect::<Vec<_>>().join(", "))
    };
    let (_s, was) = small();
    let (_t, now) = changed(&[
        (
            FEBRUARY,
            set(
                "thing 1",
                &[("price", Some("99.0")), ("name", Some("'My Bow'"))],
            ),
        ),
        (
            FEBRUARY,
            set("thing 4", &[("wares", Some(&wares(&[1, 3, 2, 5])))]),
        ),
        (
            MARCH,
            What::TakeOut {
                item: "thing 3".into(),
            },
        ),
        (MARCH, set("thing 2", &[("int.power", Some("26"))])),
    ]);
    // The next release has another price for the bow, one more thing with the smith, and the long
    // bow's power as the copy has it.
    let (_u, next) = changed(&[
        (FEBRUARY, set("thing 1", &[("price", Some("50.0"))])),
        (
            FEBRUARY,
            set("thing 4", &[("wares", Some(&wares(&[6, 1, 3, 2])))]),
        ),
        (MARCH, set("thing 2", &[("int.power", Some("26"))])),
    ]);
    let own = Own::of(&was, &now).unwrap();
    assert!(own.left.is_empty());
    let change = Change::of(&was, &own.work, About::default());
    let change = Change::read(&change.file().unwrap()).unwrap();
    let over = change.over(&next).unwrap();
    let view = over.work.over(&next);
    let read = |item: &str, field: &str, at| reads(&view, item, field, at).unwrap();
    assert_eq!(read("thing 1", "name", 4), "\"My Bow\"");
    assert_eq!(
        value(&read("thing 4", "wares", 4)),
        value(&wares(&[6, 1, 3, 2, 5]))
    );
    assert_eq!(read("thing 2", "int.power", 4), "26");
    assert_eq!(reads(&view, "thing 3", "name", 4), None);
    // Only of the price has somebody to say which it is.
    let moved: Vec<(&str, &str, bool)> = (over.moved.iter())
        .map(|m| (m.item.as_str(), m.turn.field.as_str(), m.both))
        .collect();
    assert_eq!(
        moved,
        [("thing 1", "price", false), ("thing 4", "wares", true)]
    );
}

#[test]
fn a_copy_of_another_release_is_refused() {
    let (_s, was) = small();
    let (t, _) = small();
    t.put("world.toml", "format_version = 1\nname = \"small\"\npacks = [\"base\"]\nlineage = [\"2001-01-a\", \"2001-02-b\", \"2001-03-c\"]\n");
    let now = open(&t);
    let why = Own::of(&was, &now).map(|_| ()).unwrap_err();
    assert!(why.contains("2001-04-d"), "{why}");
    let why = Own::of(&now, &was).map(|_| ()).unwrap_err();
    assert!(why.contains("2001-04-d"), "{why}");
}

#[test]
fn files_that_are_no_rows_are_told() {
    let (_s, was) = small();
    let (t, now) = changed(&[(FEBRUARY, set("thing 1", &[("price", Some("99.0"))]))]);
    assert_eq!(beside(&was, &now), Ok(Vec::new()));
    // A pack more, and what it wins over, comes with the rows.
    let file = format!("patches/{FEBRUARY}/patch.toml");
    let patch = std::fs::read_to_string(t.path().join(&file)).unwrap();
    let more = patch.replace("[\"rows\"]", "[\"rows\", \"b-edits\"]");
    let wins = "[[override]]\npack = \"b-edits\"\nover = \"rows\"\nitems = [\"thing 1\"]\n";
    t.put(&file, &format!("{more}{wins}"));
    t.put(
        &format!("patches/{FEBRUARY}/packs/b-edits/pack.toml"),
        "name = \"b-edits\"\n",
    );
    assert_eq!(beside(&was, &open(&t)), Ok(Vec::new()));
    t.put("art/sword.png", "a picture");
    let title = format!("title = \"{FEBRUARY}\"");
    let patch = format!("{more}{wins}").replace(&title, "title = \"Mine\"");
    t.put(&file, &patch);
    let files = ["art/sword.png".to_owned(), file];
    let now = open(&t);
    assert_eq!(beside(&was, &now), Ok(files.map(PathBuf::from).to_vec()));
}

#[test]
fn what_was_done_alike_is_one_change_and_one_thing_less_is_no_loss_for_the_others() {
    let (_s, was) = small();
    let price = |item: &str| (FEBRUARY, set(item, &[("price", Some("99.0"))]));
    let (_t, now) = changed(&[price("thing 1"), price("thing 2"), price("thing 3")]);
    let own = Own::of(&was, &now).unwrap();
    assert_eq!(own.work.acts().len(), 1);
    let change = Change::of(&was, &own.work, About::default());
    let out = What::TakeOut {
        item: "thing 2".into(),
    };
    let (_u, next) = changed(&[("2001-01-a", out)]);
    let over = change.over(&next).unwrap();
    assert_eq!(over.work.refused(0), None);
    let view = over.work.over(&next);
    for item in ["thing 1", "thing 3"] {
        assert_eq!(reads(&view, item, "price", 4).as_deref(), Some("99.0"));
    }
    // The one that is gone is told.
    let told: Vec<&str> = over.otherwise.iter().map(|o| o.item.as_str()).collect();
    assert_eq!(told, ["thing 2"]);
}
