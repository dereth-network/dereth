//! A change that was taken in part comes again, and again: nothing is done twice, and what was
//! said of it is known however long ago that was.

use egui::Key;
use lyceum_annals::change::About;
use lyceum_annals::Say;
use lyceum_desk::{Desk, Page};

use super::reviewing::{about, came, go, made, room, says};
use crate::small::FORGED;
use crate::small::{at, damage, open_as, opening, press, reads, rest, write, Scratch, Window};

/// Someone who never sees what becomes of the world sends these one after the other, each the same
/// change again.
fn files<const N: usize>(s: &Scratch, texts: [&str; N]) -> Vec<Vec<u8>> {
    let all = (1..).zip(texts);
    all.map(|(revision, text)| file(s, text, revision))
        .collect()
}

fn file(s: &Scratch, text: &str, revision: u32) -> Vec<u8> {
    let of = About {
        revision,
        ..about("Blades")
    };
    made(s, text, of)
}

/// Whoever keeps the world opens the file that is the revision `n + 1`.
fn opened(s: &Scratch, files: &[Vec<u8>], n: usize) -> Window {
    let path = came(s, &format!("blades-{n}.world-change.zip"), &files[n]);
    let mut w = open_as(lyceum_desk::Opening {
        file: Some(path),
        ..opening(s)
    });
    w.resize([1600, 2000], 1.0);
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

/// What is said of the thing `item` of change `n`; without one, of all of it.
fn word(w: &Window, n: usize, item: Option<&str>) -> Option<Say> {
    let act = room(w).picture().work.act(n).unwrap();
    let of = match item {
        Some(item) => act.verdicts.of(item, None),
        None => act.verdicts.whole(),
    };
    of.map(|v| v.say)
}

const TEN: &str = "\
in January 2001
# Sharper blades
for kind:thing type = Blade
because the smiths say so
Damage * 10

# The short axe is weaker
for thing 1
because one was in the picture
Damage = 20
";

#[test]
fn what_was_taken_isnt_done_twice_when_what_came_after_it_is_left_again() {
    let s = Scratch::new();
    write(&s);
    let files = files(&s, [TEN; 2]);
    let leave = |w: &mut Window| {
        go(w, "The short axe is weaker");
        w.key(Key::R).type_text("It isn't.").key(Key::Enter);
        rest(w);
    };
    let mut w = opened(&s, &files, 0);
    leave(&mut w);
    press(&mut w, "Accept the Rest");
    write_in(&mut w);
    assert_eq!(damage(&w, "thing 1")[FORGED], Some(60));
    drop(w);
    let mut w = opened(&s, &files, 1);
    leave(&mut w);
    assert_eq!(damage(&w, "thing 1")[FORGED], Some(60));
    at(&mut w, FORGED, &Page::Send);
    assert!(says(&w, "1 change rejected, 1 already in the world"));
    assert!(!w.has("Merge into World…"));
}

const HAMMER: &str = "\
in January 2001
# A hammer
new thing 40 like thing 1
because one was in the picture
Name = Hammer
Damage = 3
";
const SHARPER: &str = "
# Sharper blades
for kind:thing type = Blade
Damage * 10
";

#[test]
fn a_rule_that_comes_with_a_thing_that_is_there_is_done_to_it_once() {
    let s = Scratch::new();
    write(&s);
    let hammer = |w: &Window| reads(w, "thing 40", "int.Damage", FORGED);
    let both = format!("{HAMMER}{SHARPER}");
    let files = files(&s, [HAMMER, &both, &both]);
    let mut w = opened(&s, &files, 0);
    press(&mut w, "Accept the Rest");
    write_in(&mut w);
    assert_eq!(hammer(&w), Some(3.into()));
    drop(w);
    let mut w = opened(&s, &files, 1);
    press(&mut w, "Accept the Rest");
    assert_eq!(hammer(&w), Some(30.into()));
    write_in(&mut w);
    drop(w);
    let w = opened(&s, &files, 2);
    assert_eq!(hammer(&w), Some(30.into()));
}

const THREE: &str = "\
in January 2001
# Sharper blades
for kind:thing type = Blade
because the smiths say so
Damage + 1

# The smith has no axes any more
for thing 3
Wares: remove { class = 1 }

# The smith is somebody
for thing 3
Name = Ada
";

#[test]
fn what_was_left_is_known_in_the_third_round_when_the_second_was_only_begun() {
    let s = Scratch::new();
    write(&s);
    // The last says it is an older one than it is.
    let files = [3, 4, 2].map(|n| file(&s, THREE, n));
    let mut w = opened(&s, &files, 0);
    go(&mut w, "The smith has no axes any more");
    w.key(Key::R).type_text("They sell well.").key(Key::Enter);
    rest(&mut w);
    drop(w);
    // The second comes before they are through with it, and they begin on that.
    let mut w = opened(&s, &files, 1);
    assert!(says(&w, "You rejected this in your last review"));
    go(&mut w, "Sharper blades");
    w.key(Key::A);
    rest(&mut w);
    drop(w);
    let mut w = opened(&s, &files, 2);
    go(&mut w, "The smith has no axes any more");
    assert!(says(&w, "They sell well"), "{}", w.names().join("\n"));
    press(&mut w, "Accept the Rest");
    assert_ne!(word(&w, 1, None), Some(Say::Take));
    assert_eq!(word(&w, 2, None), Some(Say::Take));
}

#[test]
fn a_thing_that_was_left_isnt_taken_with_its_line_until_that_is_said_again() {
    let s = Scratch::new();
    write(&s);
    let files = files(&s, [THREE; 2]);
    let mut w = opened(&s, &files, 0);
    go(&mut w, "Sharper blades");
    w.click("Name, row 1");
    rest(&mut w);
    w.key(Key::R).type_text("Not this one.").key(Key::Enter);
    rest(&mut w);
    let of = |w: &Window| ["thing 1", "thing 2"].map(|i| word(w, 0, Some(i)));
    let first = of(&w);
    let left = first.iter().position(|s| *s == Some(Say::Leave)).unwrap();
    drop(w);
    let mut w = opened(&s, &files, 1);
    go(&mut w, "Sharper blades");
    w.key(Key::A);
    rest(&mut w);
    let mut want = [Some(Say::Take); 2];
    want[left] = None;
    assert_eq!(of(&w), want);
    // It is still the line that is looked at, and says why it is.
    w.key(Key::A);
    rest(&mut w);
    assert_eq!(of(&w), [Some(Say::Take); 2]);
}
