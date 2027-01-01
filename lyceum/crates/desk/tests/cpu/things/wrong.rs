//! What may be wrong in a month, on a page of its own.

use lyceum_annals::Read;
use lyceum_desk::Page;

use crate::small::{at, got, on_file, open, press, write, Scratch, Window, FORGED, HARVESTED};

/// Two smiths sell what the world hasn't got: the one that comes with the forge, and one the first
/// month has on file already.
fn wanting(s: &Scratch) {
    write(s);
    let smith = |class: u32, name: &str, sells: u32| {
        format!(
            "[[thing]]\nclass = {class}\ntype = \"Smith\"\nstring.Name = \"{name}\"\n\
             wares = [{{ class = 1, many = 2 }}, {{ class = {sells}, many = 1 }}]\n"
        )
    };
    let second = smith(9, "Bo", 78);
    s.put("small/base/more.toml", &second);
    let forge = "small/patches/2001-01-forge/packs/own/more.toml";
    s.put(forge, &smith(8, "Cy", 77));
    on_file(s);
    got(s);
    s.put("known/more.toml", &second);
}

#[test]
fn a_month_lists_what_may_be_wrong_in_it_and_leads_to_it() {
    let s = Scratch::new();
    wanting(&s);
    let mut w = open(&s);
    at(&mut w, FORGED, &Page::Month);
    press(&mut w, "Possible Problems");
    let said = |w: &Window, what: &str| w.names().iter().any(|n| n.contains(what));
    assert!(
        said(&w, "Content with possible problems in January 2001"),
        "{:?}",
        w.names()
    );
    assert!(said(&w, "77"), "{:?}", w.names());
    // Pressed, it is at the right, where it can be mended.
    press(&mut w, "Cy (thing 8)");
    let room = w.app().room().expect("the world is open");
    let chosen = room
        .thing()
        .map(|i| room.picture().view().item_name(i).to_owned());
    assert_eq!(chosen.as_deref(), Some("thing 8"));
}

#[test]
fn what_a_world_on_file_has_too_is_shown_when_it_is_asked_for() {
    let s = Scratch::new();
    wanting(&s);
    let mut w = open(&s);
    at(&mut w, HARVESTED, &Page::Wrong);
    let said = |w: &Window, what: &str| w.names().iter().any(|n| n.contains(what));
    assert!(!said(&w, "78"), "{:?}", w.names());
    press(
        &mut w,
        "Show 1 more already present in our reference worlds",
    );
    assert!(said(&w, "78"), "{:?}", w.names());
}
