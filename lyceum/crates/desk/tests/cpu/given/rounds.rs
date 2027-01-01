//! The same change comes a second time: what the world has of it by then, what was left of it
//! before, and what was asked.

use egui::{Key, Modifiers};
use lyceum_annals::Say;
use lyceum_desk::{Desk, Page};

use super::reviewing::{about, came, go, line, made, said, says};
use crate::small::FORGED;
use crate::small::{at, damage, open_as, opening, press, reads, rest, write, Scratch, Window};

/// What is sent at first, and what is sent again.
const FIRST: &str = "\
in January 2001
# Sharper blades
for kind:thing type = Blade
because the smiths say so
Damage * 10

# A hammer
new thing 40 like thing 1
because one was in the picture
Name = Hammer
Damage = 3

# The smith has no axes any more
for thing 3
Wares: remove { class = 1 }
";
const MORE: &str = "
# The smith is somebody
for thing 3
Name = Ada
";

/// Both files, made by someone who never sees what becomes of the world.
fn files(s: &Scratch) -> [Vec<u8>; 2] {
    let again = lyceum_annals::change::About {
        revision: 2,
        ..about("Blades")
    };
    [
        made(s, FIRST, about("Blades")),
        made(s, &format!("{FIRST}{MORE}"), again),
    ]
}

/// Whoever keeps the world opens `file`.
fn opened(s: &Scratch, name: &str, file: &[u8]) -> Window {
    let path = came(s, name, file);
    let mut w = open_as(lyceum_desk::Opening {
        file: Some(path),
        ..opening(s)
    });
    rest(&mut w);
    w
}

/// Writes what is taken into the world, and waits until that is read again.
fn write_in(w: &mut Window) {
    at(w, FORGED, &Page::Send);
    press(w, "Merge into World…");
    w.click("Merge");
    w.wait_for("the world to be read again", |d: &Desk| {
        !d.is_waiting() && d.room().is_some_and(|r| r.picture().work.acts().len() == 0)
    });
    rest(w);
}

/// The first round: the smith keeps the axes, and the rest goes into the world.
fn first_round(s: &Scratch, file: &[u8]) -> Window {
    let mut w = opened(s, "blades.world-change.zip", file);
    go(&mut w, "The smith has no axes any more");
    w.key(Key::R).type_text("They sell well.").key(Key::Enter);
    rest(&mut w);
    press(&mut w, "Accept the Rest");
    write_in(&mut w);
    w
}

#[test]
fn what_was_taken_in_the_last_round_is_there_already_and_asks_nothing() {
    let s = Scratch::new();
    write(&s);
    let [first, second] = files(&s);
    drop(first_round(&s, &first));
    let mut w = opened(&s, "blades-2.world-change.zip", &second);
    assert!(!says(&w, "Can't be applied"), "{:?}", w.names());
    // Ten times as much is done once.
    assert_eq!(damage(&w, "thing 1")[FORGED], Some(60));
    w.resize([1600, 2000], 1.0);
    rest(&mut w);
    let place = |begins: &str| w.all(&line(&w, begins))[0].min.y;
    let places = [
        "Changes",
        "Already in the world",
        "Sharper blades",
        "A hammer",
    ]
    .map(place);
    assert!(places.is_sorted(), "{places:?}");
    // Two changes are left to decide, and the other two are said to be there.
    let words = "2 changes to 1 entry in January 2001, plus 2 changes already in the world";
    assert!(says(&w, words), "{:?}", w.names());
    for begins in ["The smith is somebody", "The smith has no axes any more"] {
        go(&mut w, begins);
        w.key_with(Modifiers::SHIFT, Key::A);
        rest(&mut w);
    }
    assert!(w.has("All decided: 2 accepted"), "{:?}", w.names());
    assert_eq!(
        said(&w),
        [vec![], vec![], vec![(Say::Take, 0)], vec![(Say::Take, 0)]]
    );
    at(&mut w, FORGED, &Page::Send);
    assert!(w.has("Everything is decided"), "{:?}", w.names());
    assert!(
        says(&w, "2 changes accepted, 2 already in the world"),
        "{:?}",
        w.names()
    );
    write_in(&mut w);
    assert_eq!(damage(&w, "thing 1")[FORGED], Some(60));
    assert_eq!(
        reads(&w, "thing 3", "string.Name", FORGED),
        Some("Ada".into())
    );
}

#[test]
fn what_the_world_has_otherwise_since_the_last_round_is_asked_with_both_sides() {
    let s = Scratch::new();
    write(&s);
    let [first, second] = files(&s);
    let mut w = first_round(&s, &first);
    // Whoever keeps the world finds the hammer too weak.
    at(&mut w, FORGED, &Page::list("damage = 3"));
    w.click("Damage, row 1").type_text("5").key(Key::Enter);
    rest(&mut w);
    at(&mut w, FORGED, &Page::Send);
    press(&mut w, "Merge into World…");
    w.click("Merge");
    w.wait_for("the world to be read again", |d: &Desk| {
        !d.is_waiting() && d.room().is_some_and(|r| r.picture().work.acts().len() == 0)
    });
    drop(w);
    let mut w = opened(&s, "blades-2.world-change.zip", &second);
    let ask = line(
        &w,
        "Hammer (thing 40): Int: Damage also changed in the world",
    );
    assert!(
        says(&w, "This change makes it 3, but the world now has 5"),
        "{:?}",
        w.names()
    );
    go(&mut w, &ask);
    w.key(Key::R).key(Key::Enter);
    rest(&mut w);
    assert_eq!(reads(&w, "thing 40", "int.Damage", FORGED), Some(5.into()));
}

#[test]
fn what_was_left_in_the_last_round_is_told_and_waits() {
    let s = Scratch::new();
    write(&s);
    let [first, second] = files(&s);
    drop(first_round(&s, &first));
    let mut w = opened(&s, "blades-2.world-change.zip", &second);
    let before = "You rejected this in your last review: “They sell well”";
    assert!(w.has("From your last review"), "{:?}", w.names());
    assert!(w.has(before), "{:?}", w.names());
    // The rest is taken without it.
    press(&mut w, "Accept the Rest");
    let axes = |w: &Window| said(w)[2].clone();
    assert_eq!(
        (said(&w)[3].clone(), axes(&w)),
        (vec![(Say::Take, 0)], vec![])
    );
    assert!(w.has("1 of 2 changes decided"), "{:?}", w.names());
    assert!(says(&w, "From your last review"), "{:?}", w.names());
    // It is left again for the same, without typing it again.
    go(&mut w, "The smith has no axes any more");
    assert!(w.has(before), "{:?}", w.names());
    w.key(Key::R).key(Key::Enter);
    rest(&mut w);
    let why = |w: &Window| {
        let act = super::reviewing::room(w).picture().work.act(2).cloned();
        let act = act.expect("the change");
        act.verdicts.whole().map(|v| (v.say, v.why.clone()))
    };
    assert_eq!(why(&w), Some((Say::Leave, "They sell well.".to_owned())));
    assert!(
        w.has("All decided: 1 accepted, 1 rejected"),
        "{:?}",
        w.names()
    );
}

#[test]
fn what_was_left_is_left_again_with_two_keys_and_the_next_is_there() {
    let s = Scratch::new();
    write(&s);
    let [first, second] = files(&s);
    drop(first_round(&s, &first));
    let mut w = opened(&s, "blades-2.world-change.zip", &second);
    go(&mut w, "The smith has no axes any more");
    w.key(Key::R);
    rest(&mut w);
    // The reason of then is there to be taken as it is.
    w.key(Key::Enter);
    rest(&mut w);
    w.key(Key::A);
    rest(&mut w);
    assert_eq!(said(&w)[2..], [vec![(Say::Leave, 0)], vec![(Say::Take, 0)]]);
}

#[test]
fn what_was_left_is_left_again_with_one_press_for_what_was_said_then() {
    let s = Scratch::new();
    write(&s);
    let [first, second] = files(&s);
    drop(first_round(&s, &first));
    let mut w = opened(&s, "blades-2.world-change.zip", &second);
    press(&mut w, "Accept the Rest");
    press(&mut w, "Repeat Rejections");
    let act = super::reviewing::room(&w).picture().work.act(2).cloned();
    let verdicts = act.expect("the change").verdicts;
    let whole = verdicts.whole().map(|v| (v.say, v.why.as_str()));
    assert_eq!(whole, Some((Say::Leave, "They sell well.")));
    assert!(
        w.has("All decided: 1 accepted, 1 rejected"),
        "{:?}",
        w.names()
    );
    // There is nothing more to leave.
    assert!(!w.has("Repeat Rejections"), "{:?}", w.names());
}

#[test]
fn a_file_cant_say_what_was_said_in_the_last_round() {
    let s = Scratch::new();
    write(&s);
    let annals = crate::small::read(&s, &lyceum_annals::Far::default()).expect("the world");
    let mut work = lyceum_annals::Work::by("Ada");
    lyceum_annals::script::add(&annals, &mut work, None, FIRST).expect("the changes");
    let whole = |say, why: &str| lyceum_annals::Verdict {
        say,
        why: why.to_owned(),
        ..lyceum_annals::Verdict::default()
    };
    work.judge(
        &annals,
        &[
            (1, whole(Say::Take, "")),
            (2, whole(Say::Leave, "I was told so")),
        ],
    );
    let mut own = about("Blades");
    own.revision = 2;
    let asked = whole(Say::Ask, "Is it a gift?");
    own.reply(
        &lyceum_annals::Reply::to(1, 1, &asked),
        "You said that it is fine.",
    );
    let mut change = lyceum_annals::Change::of(&annals, &work, own);
    change.work = work.table();
    let file = change.file().expect("a file");
    let mut w = opened(&s, "blades.world-change.zip", &file);
    assert!(
        !says(&w, "You rejected this in your last review"),
        "{:?}",
        w.names()
    );
    assert!(!says(&w, "I was told so"));
    // What it answers is shown as what it says, no more.
    assert!(
        w.has("The author answered: “You said that it is fine”"),
        "{:?}",
        w.names()
    );
    assert!(w.has("Your question, according to the file: “Is it a gift?”"));
    press(&mut w, "Accept the Rest");
    assert!(w.has("All decided: 3 accepted"), "{:?}", w.names());
}

#[test]
fn a_question_is_answered_and_both_are_read_together() {
    let s = Scratch::new();
    write(&s);
    s.put(
        "small/contributing.toml",
        "form = \"https://example.org/new\"\n",
    );
    // One person changes the axe and sends that.
    let mut w = crate::small::open(&s);
    crate::small::seven(&mut w);
    at(&mut w, FORGED, &Page::Send);
    assert!(!says(&w, "question"), "{:?}", w.names());
    crate::small::put(&mut w, "Name", "Sharper axes");
    crate::small::explain(&mut w, "Ada says so");
    press(
        &mut w,
        "I have the right to contribute these changes to this world.",
    );
    press(&mut w, "Save Change File");
    let own = super::reviewing::room(&w).piece().to_owned();
    let sent = s.path().join("own/sent").join(own);
    let file = |name: &str| std::fs::read(sent.join(name)).expect("the file");
    let first = file("sharper-axes.world-change.zip");
    drop(w);
    // Another keeps the world, and asks.
    let keeper = |name: &str, bytes: &[u8]| {
        let path = came(&s, name, bytes);
        let mut w = open_as(lyceum_desk::Opening {
            folder: Some(s.path().join("keeper")),
            file: Some(path),
            ..opening(&s)
        });
        rest(&mut w);
        w
    };
    let mut k = keeper("sharper-axes.world-change.zip", &first);
    go(&mut k, "Everything: Sharper axes");
    k.key(Key::Q).type_text("Seven? Where?").key(Key::Enter);
    rest(&mut k);
    at(&mut k, FORGED, &Page::Send);
    press(&mut k, "Save Review");
    let got = s.path().join("keeper/got");
    let got = got.join(super::reviewing::room(&k).piece());
    let answer = std::fs::read(got.join("sharper-axes.world-answer.zip")).expect("the answer");
    drop(k);
    // The first is told that there is a question, and answers it where it stands.
    let path = came(&s, "sharper-axes.world-answer.zip", &answer);
    let mut w = crate::small::open(&s);
    w.drop_file(path);
    rest(&mut w);
    assert!(says(&w, "1 question needs your answer"), "{:?}", w.names());
    at(&mut w, FORGED, &Page::Send);
    assert!(w.has("1 question needs your answer"), "{:?}", w.names());
    assert!(!w.has("Every question is answered"));
    at(&mut w, FORGED, &Page::Answer);
    crate::small::put(&mut w, "Your answer", "In the picture of the forge.");
    press(&mut w, "Send for Review");
    assert!(w.has("Every question is answered"), "{:?}", w.names());
    press(&mut w, "Save Change File");
    let second = file("sharper-axes-2.world-change.zip");
    drop(w);
    // Whoever asked reads both.
    let mut k = keeper("sharper-axes-2.world-change.zip", &second);
    let both = "You asked in your last review: “Seven? Where?”. The author answered: “In the \
                picture of the forge”";
    assert!(
        k.has("From your last review") && k.has(both),
        "{:?}",
        k.names()
    );
    // It is a question of theirs, so it isn't taken unseen.
    press(&mut k, "Accept the Rest");
    assert_eq!(said(&k), [vec![]]);
    k.key_with(Modifiers::SHIFT, Key::A);
    rest(&mut k);
    assert_eq!(said(&k), [vec![(Say::Take, 0)]]);
}

#[test]
fn what_was_taken_in_part_isnt_told_as_taken_as_it_was_sent() {
    let s = Scratch::new();
    write(&s);
    let [first, _] = files(&s);
    let path = came(&s, "blades.world-change.zip", &first);
    let mut k = open_as(lyceum_desk::Opening {
        folder: Some(s.path().join("keeper")),
        file: Some(path),
        ..opening(&s)
    });
    rest(&mut k);
    // Of the blades one thing is left, and the damage of another is asked about.
    go(&mut k, "Sharper blades");
    k.click("Name, row 1");
    rest(&mut k);
    k.key(Key::R).type_text("Not this one.").key(Key::Enter);
    rest(&mut k);
    k.click("Int: Damage, row 2")
        .key(Key::Q)
        .type_text("So much?")
        .key(Key::Enter);
    rest(&mut k);
    press(&mut k, "Accept the Rest");
    at(&mut k, FORGED, &Page::Send);
    press(&mut k, "Save Review");
    let got = s.path().join("keeper/got");
    let got = got.join(super::reviewing::room(&k).piece());
    let answer = std::fs::read(got.join("blades.world-answer.zip")).expect("the answer");
    drop(k);
    // Whoever sent it has the change as their own work.
    let change = lyceum_annals::Change::read(&first).expect("the change");
    s.put("own/work/wc-1.toml", &change.text());
    let path = came(&s, "blades.world-answer.zip", &answer);
    let mut w = crate::small::open(&s);
    w.drop_file(path);
    rest(&mut w);
    w.resize([1600, 2000], 1.0);
    rest(&mut w);
    for heads in [
        "Questions for you (1)",
        "Rejected (1)",
        "Partly accepted (1)",
        "Accepted (2)",
    ] {
        assert!(w.has(heads), "{heads}: {:?}", w.names());
    }
    // A question about one value of a thing is answered as any other.
    crate::small::put(&mut w, "Your answer", "It is a long one");
    let about = &super::reviewing::room(&w).picture().about;
    let replies: Vec<_> = about
        .replies
        .iter()
        .map(|r| (r.act, r.field.as_deref(), r.text.as_str()))
        .collect();
    assert_eq!(replies, [(0, Some("int.Damage"), "It is a long one")]);
}
