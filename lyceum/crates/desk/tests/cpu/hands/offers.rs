//! What is offered for a name that isn't typed to its end, and what Enter makes of it.

use egui::{Key, Modifiers};
use lyceum_desk::Page;

use crate::small::{asks, at, inside, list, open, rest, write, Scratch, Window, FORGED};

/// The smith's wares in the month at `month`, of a world that has two more things called as the
/// sword, a smith and a blade that does less, and an old axe.
fn wares(s: &Scratch, month: usize) -> Window {
    write(s);
    let more = "[[thing]]\nclass = 5\ntype = \"Smith\"\nstring.Name = \"Long Sword\"\n\
                int.Damage = 9\n\
                [[thing]]\nclass = 6\ntype = \"Blade\"\nstring.Name = \"Long Sword\"\n\
                int.Damage = 3\n\
                [[thing]]\nclass = 7\ntype = \"Blade\"\nstring.Name = \"Old Broad Axe\"\n";
    let at = "small/base/rows.toml";
    let base = std::fs::read_to_string(s.path().join(at)).expect("the base");
    s.put(at, &format!("{base}{more}"));
    let mut w = open(s);
    inside(&mut w, month, "thing 3", "wares");
    w
}

#[test]
fn the_one_that_is_offered_is_taken_however_a_person_goes_on() {
    for leave in ["enter", "tab", "press"] {
        let s = Scratch::new();
        let mut w = wares(&s, FORGED);
        w.click("Class, row 1").type_text("old");
        match leave {
            "enter" => w.key(Key::Enter),
            "tab" => w.key(Key::Tab),
            _ => w.click("Many, row 2"),
        };
        rest(&mut w);
        assert_eq!(list(&w, "wares", FORGED), "[7,many=5,2,many=1]", "{leave}");
    }
}

#[test]
fn what_comes_later_is_offered_last_and_says_when() {
    let s = Scratch::new();
    let mut w = wares(&s, 0);
    // It is called so from its start, but only the other is there yet.
    w.click("Class, row 1").type_text("broad");
    let [old, new] = ["Old Broad Axe", "Broad Axe"].map(|n| w.find(n).expect(n).min.y);
    assert!(old < new, "{old} {new}");
    assert!(w.has("added Jan 2001"), "{:?}", w.names());
    w.key(Key::Enter);
    rest(&mut w);
    assert_eq!(list(&w, "wares", 0), "[7,many=5,2,many=1]");
    // From the forge on it is one like the others, and first.
    inside(&mut w, FORGED, "thing 3", "wares");
    w.click("Class, row 1").type_text("broad");
    assert!(!w.has("added Jan 2001"));
    w.key(Key::Enter);
    rest(&mut w);
    assert_eq!(list(&w, "wares", FORGED), "[4,many=5,2,many=1]");
}

#[test]
fn things_of_one_name_say_what_tells_them_apart() {
    let s = Scratch::new();
    let mut w = wares(&s, 0);
    w.click("Class, row 1").type_text("sword");
    for told in [
        "Blade, value 30 · 2",
        "Smith, no value · 5",
        "Blade, no value · 6",
    ] {
        assert!(w.has(told), "{told}: {:?}", w.names());
    }
    // One alone needs no more than its number.
    w.key_with(Modifiers::COMMAND, Key::A).type_text("smith");
    assert!(w.has("3") && !w.has("Smith · 3"), "{:?}", w.names());
    // Called just so are three: none of them is taken for the others.
    w.key_with(Modifiers::COMMAND, Key::A);
    w.type_text("long sword").key(Key::Enter);
    let why = "3 entries are called long sword. Enter an ID, such as 2 or 5.";
    assert!(w.has(why), "{:?}", w.names());
    w.key(Key::ArrowDown).key(Key::ArrowDown).key(Key::Enter);
    rest(&mut w);
    assert_eq!(list(&w, "wares", 0), "[5,many=5,2,many=1]");
    // In a question too.
    w.key_with(Modifiers::COMMAND, Key::F)
        .type_text("uses:sword");
    let told = "Smith, no value · thing 5";
    assert!(w.has(told), "{:?}", w.names());
}

#[test]
fn enter_asks_with_an_offer_that_is_all_there_is_to_say() {
    let s = Scratch::new();
    write(&s);
    let mut w = open(&s);
    let page = |w: &Window| w.app().room().expect("the world is open").page();
    for (typed, asked) in [
        ("weapon skill = sw", "weapon skill = Sword"),
        ("is:n", "is:added"),
    ] {
        at(&mut w, FORGED, &Page::list(""));
        asks(&mut w, typed);
        assert_eq!(page(&w), Page::list(asked));
        // The keys are the list's.
        w.key_with(Modifiers::SHIFT, Key::F10);
        assert!(w.has("Duplicate"), "{:?}", w.names());
        w.key(Key::Escape);
    }
    // With Tab more of it is typed.
    at(&mut w, FORGED, &Page::list(""));
    w.key_with(Modifiers::COMMAND, Key::F);
    w.type_text("weapon skill = sw").key(Key::Tab);
    w.type_text(" is:added").key(Key::Enter);
    rest(&mut w);
    assert_eq!(page(&w), Page::list("weapon skill = Sword is:added"));
}
