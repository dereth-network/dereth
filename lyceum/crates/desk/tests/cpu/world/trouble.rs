//! What a person did stays theirs whatever goes wrong: files that can't be written or read, another
//! window in the same world, a program that was stopped halfway.

use std::sync::Arc;

use egui::{Key, Modifiers};
use lyceum_annals::Read as _;
use lyceum_desk::{Opening, Page};
use lyceum_window::At;

use crate::small::{
    acts, at, damage, got, on_file, open, open_as, opening, press, read, read_some, reads, rest,
    take_in, type_seven, write, Scratch, Window, FORGED,
};

/// Which of the axe, the sword and the broad axe are there in the month of the forge.
fn there(w: &Window) -> [bool; 3] {
    ["thing 1", "thing 2", "thing 4"].map(|t| reads(w, t, "int.Damage", FORGED).is_some())
}

/// Takes the thing called `name` out of the month of the forge.
fn take_out(w: &mut Window, name: &str) {
    at(w, FORGED, &Page::list(format!("kind:thing {name}")));
    w.right_click("Name, row 1");
    let takes = |n: &String| n.starts_with("Remove from");
    let line = w.names().into_iter().find(takes);
    press(w, &line.expect("the menu's line"));
}

/// Presses the undo of the message about the thing called `name`.
fn undo_of(w: &mut Window, name: &str) {
    let says = |n: &String| n.starts_with(name) && n.ends_with(" removed");
    let message = w.names().into_iter().find(says).expect("a message");
    let lines = w.all(&message);
    let beside = |undo: &&egui::Rect| lines.iter().any(|l| l.contains(undo.center()));
    let undo = w.all("Undo").iter().find(beside).map(egui::Rect::center);
    w.click(At::Point(undo.expect("its undo")));
    rest(w);
}

fn says(w: &Window, what: &str) -> bool {
    w.names().iter().any(|n| n.contains(what))
}

#[test]
fn a_messages_undo_takes_back_what_the_message_says_and_nothing_else() {
    let s = Scratch::new();
    write(&s);
    let mut w = open(&s);
    for name in ["short axe", "long sword", "broad axe"] {
        take_out(&mut w, name);
    }
    assert_eq!((acts(&w), there(&w)), (3, [false; 3]));
    undo_of(&mut w, "Short Axe");
    assert_eq!((acts(&w), there(&w)), (2, [true, false, false]));
    undo_of(&mut w, "Long Sword");
    assert_eq!((acts(&w), there(&w)), (1, [true, true, false]));
}

#[test]
fn a_messages_undo_leaves_what_was_done_since_it_was_taken_back() {
    let s = Scratch::new();
    write(&s);
    let mut w = open(&s);
    take_out(&mut w, "short axe");
    w.key_with(Modifiers::COMMAND, Key::Z);
    rest(&mut w);
    take_out(&mut w, "long sword");
    let before = (acts(&w), there(&w));
    assert_eq!(before, (1, [true, false, true]));
    undo_of(&mut w, "Short Axe");
    assert_eq!((acts(&w), there(&w)), before);
    assert!(says(&w, "was edited or undone since"));
}

const DOUBLE: &str = r#"format = 1
id = "one"
title = "Twice the damage"
[work]
format = 1
[[work.act]]
month = "2001-01-forge"
[work.act.rule]
of = "weapon skill = sword"
do = [{ reckon = "damage", times = 2.0 }]
"#;

fn write_them(w: &mut Window) {
    at(w, FORGED, &Page::Send);
    press(w, "Merge into World…");
    press(w, "Merge");
}

#[test]
fn what_was_written_into_the_world_is_never_done_twice() {
    let s = Scratch::new();
    write(&s);
    s.put("own/work/double.toml", DOUBLE);
    // The piece of work can't be put away: where that is done there is a file and no folder.
    s.put("own/done", "");
    let mut w = open(&s);
    let sword = |w: &Window| damage(w, "thing 2")[FORGED];
    assert_eq!((acts(&w), sword(&w)), (1, Some(18)));
    write_them(&mut w);
    assert_eq!((acts(&w), sword(&w)), (0, Some(18)), "{:?}", w.names());
    assert!(says(
        &w,
        "“Twice the damage” has been merged. It couldn't be archived"
    ));
    drop(w);
    // Once it can be, it is, and the world is as it was written.
    std::fs::remove_file(s.path().join("own/done")).expect("the file");
    let w = open(&s);
    assert_eq!((acts(&w), sword(&w)), (0, Some(18)));
    assert!(says(&w, "“Twice the damage” has been merged."));
    assert!(!says(&w, "It couldn't be archived"), "{:?}", w.names());
    let done = std::fs::read_dir(s.path().join("own/done")).expect("the folder");
    let sets = done.filter(|e| {
        let path = e.as_ref().expect("an entry").path();
        path.extension().is_some_and(|e| e == "toml")
    });
    assert_eq!(sets.count(), 1);
    drop(w);
    let w = open(&s);
    assert!(!says(&w, "Twice the damage"));
}

#[test]
fn a_world_someone_else_wrote_in_meanwhile_is_read_again_first() {
    let s = Scratch::new();
    write(&s);
    s.put("own/work/double.toml", DOUBLE);
    let mut w = open(&s);
    take_in(&s);
    write_them(&mut w);
    // Nothing was written, and both changes are seen.
    assert!(
        says(&w, "they were reloaded and nothing was merged"),
        "{:?}",
        w.names()
    );
    assert_eq!(acts(&w), 1);
    let now = |w: &Window| ["thing 1", "thing 2"].map(|t| damage(w, t)[FORGED]);
    assert_eq!(now(&w), [Some(7), Some(18)]);
    let on_disk = |s: &Scratch| {
        let a = read(s, &lyceum_annals::Far::default()).expect("it opens");
        let of = |t: &str| {
            let state = a.state(a.item(t)?, FORGED);
            a.value(state.get(a.name_id("int.Damage")?)?.value)
                .to_toml()
                .as_integer()
        };
        ["thing 1", "thing 2"].map(of)
    };
    assert_eq!(on_disk(&s), [Some(7), Some(9)]);
    write_them(&mut w);
    assert_eq!((acts(&w), now(&w)), (0, [Some(7), Some(18)]));
    assert_eq!(on_disk(&s), [Some(7), Some(18)]);
}

#[test]
fn changes_that_cant_be_kept_arent_dropped_when_the_world_is_read_again() {
    let s = Scratch::new();
    write(&s);
    on_file(&s);
    let to = s.lent();
    let mut w = open_as(Opening {
        gets: Some(Arc::new(move |_, _| {
            got(&to);
            Ok(())
        })),
        ..opening(&s)
    });
    let piece = w
        .app()
        .room()
        .expect("the world is open")
        .piece()
        .to_owned();
    let part = s.path().join(format!("own/work/{piece}.toml.part"));
    std::fs::create_dir_all(&part).expect("a folder in the way");
    type_seven(&mut w);
    assert_eq!(acts(&w), 1);
    press(&mut w, "Download");
    assert_eq!(acts(&w), 1);
    assert!(says(&w, "Couldn't save your changes"), "{:?}", w.names());
    // With nothing in the way any more the months come, and the change is there.
    std::fs::remove_dir(&part).expect("the folder");
    press(&mut w, "Download");
    assert_eq!(acts(&w), 1);
    assert!(!w.has("Download"));
}

#[test]
fn a_damaged_piece_of_work_keeps_nothing_else_shut() {
    let s = Scratch::new();
    write(&s);
    s.put("own/work/fine.toml", DOUBLE);
    // What a power cut leaves, and what no change can be.
    for (broken, last) in [
        ("\0\0\0\0\0\0", "fine"),
        ("\0\0\0\0\0\0", "broken"),
        ("format = 1\nact = [{ months = 3 }]\n", "broken"),
    ] {
        s.put("own/work/broken.toml", broken);
        s.put("own/desk.json", &format!("{{ \"piece\": \"{last}\" }}"));
        let w = open(&s);
        assert_eq!(acts(&w), 1, "{last}");
        let told = says(&w, "A change set couldn't be opened and was left as it is");
        assert_eq!(told, last == "broken");
        drop(w);
        let kept = std::fs::read_to_string(s.path().join("own/work/broken.toml"));
        assert_eq!(kept.ok().as_deref(), Some(broken));
    }
}

#[test]
fn a_file_of_the_world_that_cant_be_read_is_told_of_and_read_again() {
    let s = Scratch::new();
    write(&s);
    let more = "small/patches/2001-01-forge/packs/own/more.toml";
    s.put(more, "[[thing]\nclass = 9\n");
    let from = s.lent();
    let mut w = open_as(Opening {
        open: Arc::new(move |far| read_some(&from, far)),
        ..opening(&s)
    });
    type_seven(&mut w);
    for page in [Page::Month, Page::Changes, Page::Send] {
        at(&mut w, FORGED, &page);
        assert!(says(&w, "more.toml"), "{:?}", w.names());
    }
    s.put(more, "[[thing]]\nclass = 9\nstring.Name = \"Late Pike\"\n");
    press(&mut w, "Reload");
    assert!(!says(&w, "more.toml"));
    assert!(reads(&w, "thing 9", "string.Name", FORGED).is_some());
    assert_eq!(acts(&w), 1);
}
