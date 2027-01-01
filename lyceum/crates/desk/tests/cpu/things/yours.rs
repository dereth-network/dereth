//! A person's changes on their page: each is told, explained, done to others and taken back; and
//! what someone else has changed too waits for an answer.

use egui::accesskit::Role;
use egui::{Key, Modifiers};
use lyceum_desk::Page;
use lyceum_window::At;

use crate::small::{
    acts, at, damage, explain, open, press, put, reads, rest, seven, write, Scratch, Window,
    FORGED, HARVESTED,
};

#[test]
fn a_change_is_explained_and_moved_to_another_month() {
    let s = Scratch::new();
    write(&s);
    let mut w = open(&s);
    seven(&mut w);
    at(&mut w, FORGED, &Page::Changes);
    assert!(w.has("January 2001 (1)") && w.has("1 entry · applies in all later months"));
    explain(&mut w, "Ada says so");
    put(&mut w, "Name", "Ada's axe");
    assert!(w.has("Ada's axe") && !w.has("Short Axe (thing 1): Int: Damage"));
    let work = |w: &Window| {
        w.app()
            .room()
            .expect("the world is open")
            .picture()
            .work
            .clone()
    };
    let act = work(&w).act(0).cloned().expect("the change");
    assert_eq!((&*act.title, &*act.why.text), ("Ada's axe", "Ada says so"));
    // Another month typed is where it is done from then on.
    w.click(At::role(Role::TextInput, "Month"));
    w.key_with(Modifiers::COMMAND, Key::A).type_text("harvest");
    w.key(Key::Tab);
    rest(&mut w);
    assert_eq!(damage(&w, "thing 1"), [4, 6, 7, 7].map(Some));
    assert!(w.has("February 2001 (1)") && !w.has("January 2001 (1)"));
    // And it ends where the person says.
    put(&mut w, "Applies until", "march 2001");
    assert_eq!(damage(&w, "thing 1"), [4, 6, 7, 6].map(Some));
    // A month before it began is none it can end in.
    put(&mut w, "Applies until", "january 2001");
    assert_eq!(damage(&w, "thing 1"), [4, 6, 7, 6].map(Some));
    assert_eq!(work(&w).acts().len(), 1);
}

#[test]
fn a_double_click_takes_one_change_back() {
    let s = Scratch::new();
    write(&s);
    let mut w = open(&s);
    seven(&mut w);
    let axe = damage(&w, "thing 1");
    for (row, much) in [(1, "20"), (2, "30")] {
        let cell = format!("Damage, row {row}");
        w.click(cell.as_str()).type_text(much).key(Key::Enter);
        rest(&mut w);
    }
    assert_eq!(acts(&w), 3);
    at(&mut w, FORGED, &Page::Changes);
    w.click("Short Axe (thing 1): Int: Damage");
    rest(&mut w);
    // The next change comes up where this one was, and its button with it. The first of that name
    // is the window's own, which takes back the last step.
    w.double_click(At::nth("Undo", 1));
    rest(&mut w);
    assert_eq!(acts(&w), 2);
    assert_ne!(damage(&w, "thing 1"), axe);
    // What was undone twice in a row is meant twice.
    w.click(At::nth("Undo", 1));
    rest(&mut w);
    assert_eq!(acts(&w), 1);
    w.double_click("Undo");
    rest(&mut w);
    assert_eq!(acts(&w), 3);
}

#[test]
fn changes_that_belong_together_are_made_one() {
    let s = Scratch::new();
    write(&s);
    let mut w = open(&s);
    seven(&mut w);
    w.click("Damage, row 1").type_text("20").key(Key::Enter);
    rest(&mut w);
    assert_eq!(acts(&w), 2);
    at(&mut w, FORGED, &Page::Changes);
    let line = "Short Axe (thing 1): Int: Damage";
    w.click(line).key_with(Modifiers::COMMAND, Key::A);
    w.right_click(line);
    press(&mut w, "Combine into One Change");
    assert_eq!(acts(&w), 1);
    // The harvest takes one of the axes out.
    let holds = "2 entries · 1 affected until February 2001, when it's removed, 1 in all later \
                 months";
    assert!(w.has(holds), "{:?}", w.names());
    let both = |w: &Window| [damage(w, "thing 1")[1], damage(w, "thing 4")[1]];
    assert_eq!(both(&w), [Some(7), Some(20)]);
    w.key_with(Modifiers::COMMAND, Key::Z);
    rest(&mut w);
    assert_eq!((acts(&w), both(&w)), (2, [Some(7), Some(20)]));
}

#[test]
fn several_changes_are_given_one_reason() {
    let s = Scratch::new();
    write(&s);
    let mut w = open(&s);
    seven(&mut w);
    w.click("Damage, row 1").type_text("20").key(Key::Enter);
    rest(&mut w);
    let whys = |w: &Window| {
        let room = w.app().room().expect("the world is open");
        let work = &room.picture().work;
        let all = work.acts().map(|a| (a.title.clone(), a.why.clone()));
        all.collect::<Vec<_>>()
    };
    at(&mut w, FORGED, &Page::Changes);
    put(&mut w, "Name", "Mine");
    put(&mut w, "Links", "https://a.example/axes");
    let before = whys(&w);
    let line = "Broad Axe (thing 4): Int: Damage";
    w.click(line).key_with(Modifiers::COMMAND, Key::A);
    rest(&mut w);
    // Not what one of them is called, which is its own.
    assert!(w.has("2 changes") && !w.has("Name"), "{:?}", w.names());
    // The page's own field: the one beside it is about what the change was made to.
    explain(&mut w, "Ada says so");
    let after = whys(&w);
    for (b, a) in before.iter().zip(&after) {
        assert_eq!((&a.0, &a.1.links), (&b.0, &b.1.links));
        assert_eq!(a.1.text, "Ada says so");
    }
    // One step takes it back from all of them.
    w.key_with(Modifiers::COMMAND, Key::Z);
    rest(&mut w);
    assert_eq!(whys(&w), before);
}

#[test]
fn what_was_done_to_one_thing_is_done_to_all_that_were_as_it_was() {
    let s = Scratch::new();
    write(&s);
    let mut w = open(&s);
    at(&mut w, FORGED, &Page::list("weapon skill = axe"));
    w.click("Weapon Skill, row 2")
        .type_text("heavy weapons")
        .key(Key::Enter);
    rest(&mut w);
    let craft = |w: &Window, item: &str| {
        [FORGED, HARVESTED].map(|at| reads(w, item, "int.WeaponSkill", at))
    };
    let is = |n: i64| Some(toml::Value::Integer(n));
    assert_eq!(craft(&w, "thing 1"), [is(3), is(3)]);
    assert_eq!(craft(&w, "thing 4"), [is(1), None]);
    press(&mut w, "Apply change to more…");
    // The other axe, and not the sword.
    press(&mut w, "Change 1 entry");
    assert_eq!(craft(&w, "thing 4"), [is(3), None]);
    assert_eq!(craft(&w, "thing 2"), [is(2), is(2)]);
}

#[test]
fn a_change_taken_back_leaves_the_others() {
    let s = Scratch::new();
    write(&s);
    let mut w = open(&s);
    seven(&mut w);
    at(&mut w, HARVESTED, &Page::list("damage = 9"));
    w.click("Damage, row 1").type_text("20").key(Key::Enter);
    rest(&mut w);
    at(&mut w, HARVESTED, &Page::Changes);
    w.click("Short Axe (thing 1): Int: Damage").key(Key::Delete);
    rest(&mut w);
    assert_eq!(damage(&w, "thing 1"), [4, 6, 6, 6].map(Some));
    assert_eq!(damage(&w, "thing 2"), [9, 9, 20, 20].map(Some));
    w.key_with(Modifiers::COMMAND, Key::Z);
    rest(&mut w);
    assert_eq!(damage(&w, "thing 1"), [4, 7, 7, 7].map(Some));
}

/// What was kept of a change made when the short axe did 3 damage in the month of the forge.
const KEPT: &str = r#"
format = 1
by = "ada"
[[act]]
month = "2001-01-forge"
[act.set]
item = "thing 1"
fields = [{ field = "int.Damage", was = 3, now = 8 }]
"#;

#[test]
fn what_someone_else_has_changed_too_waits_for_an_answer() {
    for (answer, then) in [("Keep Mine", 8), ("Use Theirs", 6)] {
        let s = Scratch::new();
        write(&s);
        s.put("own/work/yours.toml", KEPT);
        let mut w = open(&s);
        assert_eq!(damage(&w, "thing 1"), [4, 8, 8, 8].map(Some));
        at(&mut w, FORGED, &Page::Changes);
        assert!(w.has("Needs attention (1)"), "{:?}", w.names());
        press(&mut w, answer);
        assert!(!w.has("Needs attention (1)"));
        assert_eq!(damage(&w, "thing 1"), [4, then, then, then].map(Some));
        // Taken back, the question is open again.
        w.key_with(Modifiers::COMMAND, Key::Z);
        rest(&mut w);
        assert!(w.has("Needs attention (1)"));
        assert_eq!(damage(&w, "thing 1"), [4, 8, 8, 8].map(Some));
        // Of two lines that say so, the first asks and the second is the change.
        w.click(At::nth("Short Axe (thing 1): Int: Damage", 0));
        press(&mut w, answer);
        drop(w);
        // It was kept answered.
        let mut w = open(&s);
        at(&mut w, FORGED, &Page::Changes);
        assert!(!w.has("Needs attention (1)"));
        assert_eq!(damage(&w, "thing 1"), [4, then, then, then].map(Some));
    }
}
