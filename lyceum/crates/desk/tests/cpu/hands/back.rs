//! Another program wrote into the world while the person was in its window: they are told as they
//! come back, and the world is read again when they say so.

use crate::small::{
    acts, damage, opened, opening, press, rest, seven, window, write, Scratch, Window,
};

const ROWS: &str = "small/patches/2001-01-forge/packs/own/rows.toml";
const WORDS: &str = "Another program changed this world.";

/// Writes a thing of class `class` into the world, as another program does.
fn written(s: &Scratch, class: u32) {
    let rows = std::fs::read_to_string(s.path().join(ROWS)).unwrap();
    s.put(
        ROWS,
        &format!(
            "{rows}[[thing]]\nclass = {class}\ntype = \"Blade\"\nstring.Name = \"Late {class}\"\n"
        ),
    );
}

fn come_back(w: &mut Window) {
    w.come_back();
    rest(w);
}

fn has(w: &Window, thing: &str) -> bool {
    let room = w.app().room().expect("the world is open");
    room.picture().view().item(thing).is_some()
}

#[test]
fn a_person_who_comes_back_is_told_that_another_program_wrote_into_the_world() {
    let s = Scratch::new();
    write(&s);
    let mut w = opened(window(opening(&s)));
    come_back(&mut w);
    assert!(!w.has(WORDS), "nobody wrote");
    written(&s, 77);
    rest(&mut w);
    assert!(!w.has(WORDS), "it is looked at as they come back");
    come_back(&mut w);
    assert!(w.has(WORDS), "{:?}", w.names());
    // Later is until it is changed once more.
    press(&mut w, "Later");
    come_back(&mut w);
    assert!(!w.has(WORDS));
    written(&s, 78);
    come_back(&mut w);
    assert!(w.has(WORDS));
    press(&mut w, "Reload");
    assert!(has(&w, "thing 77") && has(&w, "thing 78"));
    come_back(&mut w);
    assert!(!w.has(WORDS), "it is as it was read");
}

#[test]
fn what_the_person_changed_stays_when_the_world_is_read_again_and_is_saved_beside_the_other() {
    let s = Scratch::new();
    write(&s);
    let mut w = opened(window(opening(&s)));
    seven(&mut w);
    written(&s, 77);
    come_back(&mut w);
    press(&mut w, "Reload");
    assert!(has(&w, "thing 77"));
    assert_eq!(acts(&w), 1);
    assert_eq!(damage(&w, "thing 1"), [4, 7, 7, 7].map(Some));
}
