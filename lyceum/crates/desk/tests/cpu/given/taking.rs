//! Files people share are taken into the month being worked in.

use std::path::PathBuf;
use std::sync::Arc;

use lyceum_annals::taken::{File, Remark, Taken};
use lyceum_annals::{View, Words};
use lyceum_desk::{Given, Page, Shared};

use crate::small::{
    acts, at, list, open as open_plain, open_as, opening, opening_characters, press, put, reads,
    rest, write, Scratch, Window, FORGED,
};

/// Reads files in which each line is a thing or a remark: `4: string.Name = "Sling"` is all of thing
/// 4, `: talk = []` a part of one it doesn't name, and anything else is told of.
fn read(_: &View<'_>, _: &Words, _: usize, paths: &[PathBuf]) -> Result<Vec<Given>, String> {
    let one = |path: &PathBuf| {
        let text = std::fs::read_to_string(path).map_err(|e| e.to_string());
        let read = text.map(|text| {
            let mut out = File::default();
            for (n, line) in text.lines().enumerate() {
                let Some((class, row)) = line.split_once(": ") else {
                    out.remarks
                        .push(Remark::left(n + 1, line, "nobody knows this"));
                    continue;
                };
                let class: Option<u32> = class.parse().ok();
                let of =
                    class.map_or_else(String::new, |c| format!("class = {c}\ntype = 'Blade'\n"));
                out.things.push(Taken {
                    kind: "thing".into(),
                    item: class.map(|c| format!("thing {c}")),
                    row: format!("{of}{row}").parse().expect("a row"),
                    whole: class.is_some(),
                    ..Taken::default()
                });
            }
            out
        });
        (path.clone(), read)
    };
    Ok(paths.iter().map(one).collect())
}

/// The small world, where such files can be read.
fn open(s: &Scratch) -> Window {
    write(s);
    let mut opening = opening(s);
    opening.shared = Some(Shared {
        sorts: "lines of things".into(),
        goes: "The wares go".into(),
        ends: vec!["things".into()],
        read: Arc::new(read),
    });
    open_as(opening)
}

fn shared(s: &Scratch, name: &str, text: &str) -> PathBuf {
    s.put(name, text);
    s.path().join(name)
}

/// Whether something that is shown has `what` in it.
fn told(w: &Window, what: &str) -> bool {
    w.names().iter().any(|n| n.contains(what))
}

const SLING: &str = "7: string.Name = 'Sling'\n";

#[test]
fn a_file_that_is_dropped_shows_what_it_does_and_does_it_when_told_to() {
    let s = Scratch::new();
    let mut w = open(&s);
    at(&mut w, FORGED, &Page::Month);
    w.drop_file(shared(
        &s,
        "bag/sling.things",
        &format!("{SLING}what is this\n"),
    ));
    rest(&mut w);
    assert!(told(&w, "what is this, line 2"), "{:?}", w.names());
    assert_eq!(acts(&w), 0);
    press(&mut w, "Import 1 entry into January 2001");
    assert_eq!(acts(&w), 1);
    let name = reads(&w, "thing 7", "string.Name", FORGED);
    assert_eq!(name, Some("Sling".into()));
    assert_eq!(reads(&w, "thing 7", "string.Name", 0), None);
    // It is so now, and there is nothing left to take in.
    assert!(told(&w, "Sling"), "{:?}", w.names());
    press(&mut w, "Import");
    assert_eq!(acts(&w), 1);
}

#[test]
fn a_file_that_gives_every_new_character_powers_says_so_before_it_is_taken_in() {
    let s = Scratch::new();
    write(&s);
    let file = shared(&s, "bag/a.things", "");
    let stuck = |item: &str| Taken {
        kind: "thing".into(),
        item: Some(item.to_owned()),
        row: "bool.Stuck = true".parse().expect("a row"),
        ..Taken::default()
    };
    let things = ["thing 1", "thing 3"].map(stuck).to_vec();
    let all = File {
        things,
        ..File::default()
    };
    let mut w = open_as(lyceum_desk::Opening {
        shared: Some(Shared {
            sorts: "lines of things".into(),
            goes: "The wares go".into(),
            ends: vec!["things".into()],
            read: Arc::new(move |_, _, _, paths| {
                let read = |p: &PathBuf| (p.clone(), Ok(all.clone()));
                Ok(paths.iter().map(read).collect())
            }),
        }),
        ..opening_characters(&s)
    });
    at(&mut w, FORGED, &Page::Take(vec![file]));
    let says = "Short Axe (thing 1): gives new player characters special powers";
    assert!(
        told(&w, says) && told(&w, "Turns on Bool: Stuck"),
        "{:?}",
        w.names()
    );
    assert!(!told(&w, "(thing 3): "), "{:?}", w.names());
    // It is said, and can be done.
    press(&mut w, "Import 2 entries into January 2001");
    assert_eq!(acts(&w), 1);
}

#[test]
fn a_folder_and_more_files_are_taken_in_together() {
    let s = Scratch::new();
    let mut w = open(&s);
    let first = shared(&s, "bag/a.things", SLING);
    let second = shared(&s, "bag/b.things", "8: string.Name = 'Bolas'\n");
    at(&mut w, FORGED, &Page::Take(vec![first]));
    put(&mut w, "File or folder", &second.display().to_string());
    press(&mut w, "Import 2 entries into January 2001");
    assert_eq!(acts(&w), 1, "it is one change");
    let name = |n: &str| reads(&w, n, "string.Name", FORGED);
    assert_eq!(
        [name("thing 7"), name("thing 8")],
        ["Sling", "Bolas"].map(|n| Some(n.into()))
    );
}

#[test]
fn what_names_no_thing_goes_to_the_one_that_is_chosen() {
    let s = Scratch::new();
    let mut w = open(&s);
    let file = shared(
        &s,
        "bag/more.things",
        ": wares = [{ class = 2, many = 7 }]\n",
    );
    at(&mut w, FORGED, &Page::Take(vec![file]));
    press(&mut w, "Import");
    assert_eq!(acts(&w), 0, "nobody said which thing it is for");
    let room = w.app_mut().room_mut().expect("the world is open");
    let smith = room.picture().view().item("thing 3").expect("the smith");
    room.choose(smith);
    rest(&mut w);
    w.click("The wares go")
        .type_text("Add to")
        .key(egui::Key::Enter);
    rest(&mut w);
    press(&mut w, "Import 1 entry into January 2001");
    assert_eq!(list(&w, "wares", FORGED), "[1,many=5,2,many=1,2,many=7]");
}

#[test]
fn a_world_whose_files_cant_be_read_opens_what_is_dropped_as_before() {
    let s = Scratch::new();
    write(&s);
    let mut w = open_plain(&s);
    w.drop_file(shared(&s, "bag/sling.things", SLING));
    rest(&mut w);
    at(&mut w, FORGED, &Page::Take(Vec::new()));
    assert!(!w.has("File or folder"), "{:?}", w.names());
}

#[test]
fn a_part_of_a_thing_that_is_named_can_go_after_what_is_there_too() {
    let s = Scratch::new();
    let mut w = open(&s);
    let file = shared(
        &s,
        "bag/smith.things",
        ": wares = [{ class = 2, many = 7 }]\n",
    );
    at(&mut w, FORGED, &Page::Take(vec![file]));
    assert!(
        w.has("The wares go") && w.has("Emotes without a WCID"),
        "{:?}",
        w.names()
    );
    // All of a thing is that thing: there is no such choice.
    let file = shared(&s, "bag/sling.things", SLING);
    at(&mut w, FORGED, &Page::Take(vec![file]));
    assert!(
        !w.has("The wares go") && told(&w, "Sling"),
        "{:?}",
        w.names()
    );
}

#[test]
fn files_are_chosen_in_the_systems_dialog_beside_those_that_are_there() {
    let s = Scratch::new();
    let mut w = open(&s);
    let all = ["a", "b", "c"].map(|n| shared(&s, &format!("bag/{n}.things"), SLING));
    at(&mut w, FORGED, &Page::Take(vec![all[0].clone()]));
    w.choose(all.clone());
    press(&mut w, "Browse…");
    assert!(w.browsed()[0].many);
    let page = w.app().room().expect("the world is open").page();
    assert_eq!(page, Page::Take(all.to_vec()), "each once");
}
