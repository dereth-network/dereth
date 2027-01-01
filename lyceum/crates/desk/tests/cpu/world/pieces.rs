//! A person has several pieces of work on a world: one waits while the next is gone on with, and
//! no two windows have the same one open.

use egui::Key;
use lyceum_desk::Page;

use crate::small::{
    acts, at, damage, open, press, put, rest, seven, write, Scratch, Window, FORGED,
};

/// How many changes there are, and the damage the axe and the sword do in the forge's month.
fn state(w: &Window) -> (usize, [Option<i64>; 2]) {
    (
        acts(w),
        ["thing 1", "thing 2"].map(|t| damage(w, t)[FORGED]),
    )
}

#[test]
fn a_piece_of_work_waits_while_another_is_gone_on_with() {
    let s = Scratch::new();
    write(&s);
    let mut w = open(&s);
    seven(&mut w);
    at(&mut w, FORGED, &Page::Send);
    put(&mut w, "Name", "Sharper axes");
    // It was typed a moment ago, and is kept all the same.
    press(&mut w, "New Change Set");
    assert_eq!(state(&w), (0, [6, 9].map(Some)));
    assert!(w.has("Other change sets") && w.has("Sharper axes"));
    at(&mut w, FORGED, &Page::list("damage = 9"));
    w.click("Damage, row 1").type_text("20").key(Key::Enter);
    rest(&mut w);
    press(&mut w, "Sharper axes");
    assert_eq!(state(&w), (1, [7, 9].map(Some)));
    // One without a name is told by what is in it.
    press(&mut w, "1 change in January 2001");
    assert_eq!(state(&w), (1, [6, 20].map(Some)));
    // What was open last is open again.
    drop(w);
    let w = open(&s);
    assert_eq!(state(&w), (1, [6, 20].map(Some)));
}

#[test]
fn two_windows_never_have_the_same_piece_of_work_open() {
    let s = Scratch::new();
    write(&s);
    let mut one = open(&s);
    seven(&mut one);
    drop(one);
    let one = open(&s);
    let mut other = open(&s);
    assert_eq!((acts(&one), acts(&other)), (1, 0));
    press(&mut other, "1 change in January 2001");
    let why = "That change set is open in another window";
    assert!(other.has(why), "{:?}", other.names());
    assert_eq!(acts(&other), 0);
    drop(one);
    press(&mut other, "1 change in January 2001");
    assert_eq!(state(&other), (1, [7, 9].map(Some)));
}

#[test]
fn changes_that_cant_be_kept_arent_left_behind_unsaid() {
    let s = Scratch::new();
    write(&s);
    let mut w = open(&s);
    let piece = w
        .app()
        .room()
        .expect("the world is open")
        .piece()
        .to_owned();
    // Nothing can be written to where the changes are kept.
    let file = format!("own/work/{piece}.toml");
    std::fs::create_dir_all(s.path().join(&file)).expect("a folder in its place");
    seven(&mut w);
    press(&mut w, "New Change Set");
    let says = |w: &Window| {
        let names = w.names();
        let why = names
            .into_iter()
            .find(|n| n.starts_with("Couldn't save your changes: "));
        why.unwrap_or_default()
    };
    assert!(says(&w).contains(&piece), "{:?}", w.names());
    assert_eq!(state(&w), (1, [7, 9].map(Some)));
    // Closing asks once more.
    w.close();
    let asks = |n: &String| n.ends_with("Close again to discard your unsaved changes.");
    assert!(
        !w.is_closed() && w.names().iter().any(asks),
        "{:?}",
        w.names()
    );
    std::fs::remove_dir(s.path().join(&file)).expect("the folder");
    w.close();
    assert!(w.is_closed());
    drop(w);
    assert_eq!(state(&open(&s)), (1, [7, 9].map(Some)));
}
