//! What a file people share says, done as a change in a month of the world.

use lyceum_annals::taken::{all, does as becomes, Becomes, File, Taken};
use lyceum_annals::{Act, What, Work};

use crate::changes::works::{reads, small};

/// The second month, by its place after the base.
const FEBRUARY: usize = 2;

fn taken(item: Option<&str>, row: &str, whole: bool) -> Taken {
    Taken {
        kind: "thing".into(),
        item: item.map(str::to_owned),
        row: row.parse().expect("a row"),
        whole,
        ..Taken::default()
    }
}

fn file(t: Taken) -> File {
    File {
        things: vec![t],
        remarks: Vec::new(),
    }
}

/// What `t` does in February, done; and what the thing's `field` then is.
fn after(t: Taken, into: Option<&str>, after: bool, field: &str) -> (Becomes, Option<String>) {
    let (_s, a) = small();
    let mut w = Work::by("somebody");
    let item = t.item.clone().or(into.map(str::to_owned));
    let (what, ones) = all(&w.over(&a), FEBRUARY, &[&file(t)], into, after);
    assert_eq!(ones.len(), 1);
    if let Some(what) = what {
        let act = Act {
            month: "2001-02-b".into(),
            what,
            ..Act::default()
        };
        assert_eq!(w.act_on(&a, act), Ok(true));
    }
    let now = item.and_then(|i| reads(&w.over(&a), &i, field, FEBRUARY));
    (ones[0].becomes.clone(), now)
}

#[test]
fn a_whole_thing_that_is_new_is_made_with_what_its_form_cant_say() {
    let mut t = taken(Some("thing 9"), "id = 9\nname = 'Sling'", true);
    t.unsaid
        .insert("price".into(), Some(toml::Value::Float(2.5)));
    let (becomes, price) = after(t, None, false, "price");
    assert_eq!((becomes, price.as_deref()), (Becomes::New, Some("2.5")));
}

#[test]
fn a_whole_thing_that_is_there_loses_what_isnt_said_and_keeps_what_cant_be() {
    // The sling has no power any more; that a form has no place for a price takes none away.
    let row = "id = 1\nname = 'Short Bow'\nint.skill = 2";
    let mut t = taken(Some("thing 1"), row, true);
    t.unsaid.insert("price".into(), None);
    let (becomes, power) = after(t.clone(), None, false, "int.power");
    assert_eq!((becomes, power), (Becomes::Changes(1), None));
    assert_eq!(after(t, None, false, "price").1.as_deref(), Some("12.5"));
}

#[test]
fn a_part_of_a_thing_leaves_the_rest_of_it_alone() {
    let t = taken(None, "wares = [{ class = 5 }]", false);
    let wares = |after_: bool| after(t.clone(), Some("thing 4"), after_, "wares").1;
    assert_eq!(wares(false).as_deref(), Some("[{ class = 5 }]"));
    let more = "[{ class = 1 }, { class = 3 }, { class = 5 }]";
    // February itself writes the list with one more on it.
    let more = more.replace("{ class = 5 }", "{ class = 2 }, { class = 5 }");
    assert_eq!(wares(true).as_deref(), Some(&*more));
    assert_eq!(
        after(t, Some("thing 4"), false, "name").1.as_deref(),
        Some("\"Smith\"")
    );
}

#[test]
fn a_whole_thing_never_has_its_lists_twice() {
    let row = "id = 4\nname = 'Smith'\nwares = [{ class = 1 }, { class = 3 }, { class = 2 }]";
    let t = taken(Some("thing 4"), row, true);
    assert_eq!(after(t, None, true, "name").0, Becomes::Same);
}

#[test]
fn what_cant_be_taken_says_why() {
    let part = |item| taken(item, "wares = []", false);
    let not = |t: Taken, into: Option<&str>| match after(t, into, false, "name").0 {
        Becomes::Not(why) => why,
        other => panic!("{other:?}"),
    };
    assert_eq!(
        not(part(None), None),
        "nothing is selected to import it into"
    );
    // It never was, and only a part of it is said.
    assert!(not(part(Some("thing 9")), None).contains("doesn't exist"));
    assert!(not(part(None), Some("spot 0x0001")).contains("doesn't exist"));
    let mut other = part(Some("thing 1"));
    other.kind = "potion".into();
    assert!(not(other, None).contains("potion"));
}

#[test]
fn two_files_about_one_thing_dont_both_have_their_way() {
    let (_s, a) = small();
    let one = |name: &str| {
        file(taken(
            Some("thing 9"),
            &format!("id = 9\nname = '{name}'"),
            true,
        ))
    };
    let (first, second) = (one("Sling"), one("Bolas"));
    let w = Work::by("somebody");
    let (what, ones) = all(&w.over(&a), FEBRUARY, &[&first, &second], None, false);
    assert!(matches!(what, Some(What::Make { .. })), "{what:?}");
    assert_eq!(ones[0].becomes, Becomes::New);
    assert!(matches!(ones[1].becomes, Becomes::Not(_)));
}

#[test]
fn names_a_reader_gave_dont_meet_those_that_are_there() {
    let (_s, a) = small();
    let mut w = Work::by("somebody");
    let mut t = taken(
        None,
        "wares = [{ asked = 'Rich' }, { said = 'Rich' }]",
        false,
    );
    t.named = vec!["Rich".into()];
    for n in 0..2 {
        let what = becomes(&w.over(&a), FEBRUARY, &t, Some("thing 4"), n > 0);
        let what = what.expect("it is taken").expect("it is new");
        let act = Act {
            month: "2001-02-b".into(),
            what,
            ..Act::default()
        };
        assert_eq!(w.act_on(&a, act), Ok(true));
    }
    let wares = reads(&w.over(&a), "thing 4", "wares", FEBRUARY).expect("wares");
    let many = |s: &str| wares.matches(s).count();
    assert_eq!((many("\"Rich\""), many("\"Rich~2\"")), (2, 2), "{wares}");
}
