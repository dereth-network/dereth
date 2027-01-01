//! What a person wrote into their own copy of an older release, taken along to the world that is
//! open.

use lyceum_annals::own::MADE_FROM;
use lyceum_desk::Page;
use lyceum_foundry::begin::Origins;

use crate::small::{acts, at, damage, open, press, put, reads, write, Scratch, Window, FORGED};

const BASE: &str = "small/base/rows.toml";

/// Has the world in `s` say `new` where its rows say `old`.
fn edit(s: &Scratch, old: &str, new: &str) {
    let path = s.path().join(BASE);
    let text = std::fs::read_to_string(&path).expect("its rows");
    assert_eq!(text.matches(old).count(), 1, "{old}");
    std::fs::write(&path, text.replace(old, new)).expect("they are written");
}

fn folder(s: &Scratch) -> String {
    s.path().join("small").display().to_string()
}

/// A release, and somebody's copy of it, in which the sword costs more and the smith has another
/// name.
fn copied() -> (Scratch, Scratch) {
    let (release, copy) = (Scratch::new(), Scratch::new());
    for s in [&release, &copy] {
        write(s);
    }
    edit(&copy, "int.Value = 30", "int.Value = 35");
    edit(&copy, "Ada the Smith", "Bea the Smith");
    (release, copy)
}

/// Has the copy say which release it was made from.
fn says_so(copy: &Scratch, release: &Scratch) {
    let from = toml::Value::from(folder(release));
    copy.put(
        &format!("small/{MADE_FROM}"),
        &format!("version = \"v0.3.0\"\nfolder = {from}\n"),
    );
}

/// Goes to the page, and says there that the copy is this one.
fn names(w: &mut Window, copy: &Scratch) {
    at(w, FORGED, &Page::Own);
    put(w, "Older copy", &folder(copy));
}

fn work(w: &Window) -> String {
    let room = w.app().room().expect("the world is open");
    room.piece().to_owned()
}

#[test]
fn what_you_changed_in_an_older_copy_is_done_again_in_the_new_release() {
    let ((release, copy), new) = (copied(), Scratch::new());
    says_so(&copy, &release);
    write(&new);
    edit(&new, "int.Damage = 9", "int.Damage = 11");
    let mut w = open(&new);
    names(&mut w, &copy);
    assert!(!w.has("Original release"), "{:?}", w.names());
    press(&mut w, "Import Changes");
    assert_eq!(acts(&w), 2, "{:?}", w.names());
    let value = |w: &Window| reads(w, "thing 2", "int.Value", FORGED);
    assert_eq!(value(&w), Some(35.into()));
    assert_eq!(
        reads(&w, "thing 3", "string.Name", FORGED),
        Some("Bea the Smith".into())
    );
    // What the new release changed itself is as it has it.
    assert_eq!(damage(&w, "thing 2")[FORGED], Some(11));
    // Asked for once more, they are the same piece of work.
    let first = work(&w);
    names(&mut w, &copy);
    press(&mut w, "Import Changes");
    assert_eq!((work(&w), acts(&w)), (first, 2));
}

#[test]
fn what_the_new_release_changed_too_is_asked_about() {
    let ((release, copy), new) = (copied(), Scratch::new());
    says_so(&copy, &release);
    write(&new);
    edit(&new, "int.Value = 30", "int.Value = 32");
    let mut w = open(&new);
    names(&mut w, &copy);
    press(&mut w, "Import Changes");
    at(&mut w, FORGED, &Page::Review);
    let all = w.names();
    let has = |part: &str| all.iter().any(|n| n.contains(part));
    assert!(has("35") && has("32"), "{all:?}");
    // They are nobody else's: there is no sender to doubt, to ask or to answer.
    assert!(
        has("From your older copy") && !has("Ask") && !has("names nobody"),
        "{all:?}"
    );
    at(&mut w, FORGED, &Page::Send);
    assert!(!w.has("Reply to the author"), "{:?}", w.names());
}

#[test]
fn where_a_copys_release_is_is_known_from_outside_the_copy() {
    let ((release, copy), new) = (copied(), Scratch::new());
    let says = "version = \"v0.3.0\"\nworld = \"official\"\n";
    copy.put(&format!("small/{MADE_FROM}"), says);
    write(&new);
    let mut w = open(&new);
    names(&mut w, &copy);
    assert!(w.has("Based on release v0.3.0."), "{:?}", w.names());
    assert!(w.has("Original release"), "nothing says where it is");

    let origins = std::env::temp_dir().join(format!("desk-origins-{}", std::process::id()));
    let file = |s: &Scratch| std::path::Path::new(&folder(s)).join("world.toml");
    let origins = Origins::stand_in(origins);
    let key = lyceum_annals::repository::key(&file(&copy)).unwrap_or_default();
    origins
        .keep(&file(&copy), &key, "official", &file(&release))
        .unwrap();
    let mut w = open(&new);
    names(&mut w, &copy);
    assert!(!w.has("Original release"), "{:?}", w.names());
    press(&mut w, "Import Changes");
    assert_eq!(acts(&w), 2, "{:?}", w.names());
}

#[test]
fn a_copy_that_doesnt_say_its_release_is_asked_for_it() {
    let ((release, copy), new) = (copied(), Scratch::new());
    write(&new);
    let mut w = open(&new);
    names(&mut w, &copy);
    press(&mut w, "Import Changes");
    assert_eq!(acts(&w), 0);
    put(&mut w, "Original release", &folder(&release));
    press(&mut w, "Import Changes");
    assert_eq!(acts(&w), 2, "{:?}", w.names());
}

#[test]
fn a_copy_whose_release_isnt_there_any_more_says_which_it_was() {
    let ((release, copy), new) = (copied(), Scratch::new());
    copy.put(
        &format!("small/{MADE_FROM}"),
        "version = \"v0.3.0\"\nfolder = \"gone\"\n",
    );
    write(&new);
    let mut w = open(&new);
    names(&mut w, &copy);
    let says = "Based on release v0.3.0, which is no longer in gone.";
    assert!(w.has(says), "{:?}", w.names());
    put(&mut w, "Original release", &folder(&release));
    press(&mut w, "Import Changes");
    assert_eq!(acts(&w), 2, "{:?}", w.names());
}

#[test]
fn a_copy_that_is_as_its_release_says_so_and_nothing_is_opened() {
    let (release, copy, new) = (Scratch::new(), Scratch::new(), Scratch::new());
    for s in [&release, &copy, &new] {
        write(s);
    }
    says_so(&copy, &release);
    copy.put("small/notes.md", "mine");
    let mut w = open(&new);
    names(&mut w, &copy);
    press(&mut w, "Import Changes");
    assert_eq!(acts(&w), 0);
    let all = w.names().join("\n");
    assert!(
        all.contains("no changes that can be imported") && all.contains("notes.md"),
        "{all}"
    );
}

#[test]
fn neither_the_open_world_nor_a_folder_without_one_is_an_older_copy() {
    let s = Scratch::new();
    write(&s);
    let mut w = open(&s);
    names(&mut w, &s);
    assert!(
        w.names().join("\n").contains("the world you have open"),
        "{:?}",
        w.names()
    );
    put(&mut w, "Older copy", &s.path().display().to_string());
    assert!(
        w.names().join("\n").contains("no world in that folder"),
        "{:?}",
        w.names()
    );
}

#[test]
fn an_older_copy_is_chosen_by_its_folder_and_one_without_a_world_is_said() {
    let ((release, copy), new) = (copied(), Scratch::new());
    says_so(&copy, &release);
    write(&new);
    let mut w = open(&new);
    at(&mut w, FORGED, &Page::Own);
    w.choose([new.path().to_owned()]);
    press(&mut w, "Browse…");
    assert!(w.has("There's no world in that folder"), "{:?}", w.names());
    w.choose([folder(&copy).into()]);
    press(&mut w, "Browse…");
    assert!(w.browsed().iter().all(|b| b.folder));
    press(&mut w, "Import Changes");
    assert_eq!(acts(&w), 2, "{:?}", w.names());
}
