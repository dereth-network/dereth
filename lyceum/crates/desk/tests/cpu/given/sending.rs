//! The changes are told as others will read them, agreed to and saved as the file that is sent; or
//! written into the world's own files.

use std::path::{Path, PathBuf};

use egui::{Key, Modifiers};
use lyceum_annals::Change;
use lyceum_desk::Page;
use lyceum_window::At;

use crate::small::{
    acts, at, damage, explain, open, press, put, rest, seven, take_in, write, Scratch, Window,
    FORGED, HARVESTED,
};

/// The world says where its changes are handed in, and what may be done with it.
const HOME: &str = r#"
form = "https://example.org/changes/new"
discord = "https://discord.gg/example"
license = { id = "MIT", name = "the MIT License" }
"#;

const WORD: &str = "I have the right to contribute these changes, and I license them under this \
                    world's license, the MIT License.";

const SAVE: &str = "Save Change File";

/// What the file at `path` holds.
fn sent(path: &Path) -> Change {
    Change::read(&std::fs::read(path).expect("the file")).expect("a change")
}

/// The files in the folder at `path` whose names end in `ending`.
fn files(path: &Path, ending: &str) -> Vec<String> {
    let all = std::fs::read_dir(path).into_iter().flatten().flatten();
    let mut out: Vec<String> = all
        .map(|f| f.file_name().to_string_lossy().into_owned())
        .filter(|f| f.ends_with(ending))
        .collect();
    out.sort();
    out
}

/// Where the files are that were made of the piece of work that is open.
fn folder(s: &Scratch, w: &Window) -> PathBuf {
    let room = w.app().room().expect("the world is open");
    s.path().join("own/sent").join(room.piece())
}

/// The short axe's damage changed, on the page it is sent from.
fn changed(s: &Scratch) -> Window {
    write(s);
    s.put("small/contributing.toml", HOME);
    let mut w = open(s);
    seven(&mut w);
    at(&mut w, FORGED, &Page::Send);
    w
}

/// Whoever keeps a world looks for how it is saved, whatever they call that.
#[test]
fn the_commands_lead_to_writing_into_the_world() {
    let says = |w: &Window, words: &str| w.names().iter().any(|n| n.starts_with(words));
    let s = Scratch::new();
    let mut w = changed(&s);
    for word in ["merge", "save", "write"] {
        at(&mut w, FORGED, &Page::Changes);
        w.click("Commands").type_text(word).key(Key::Enter);
        rest(&mut w);
        assert_eq!(w.app().room().unwrap().page(), Page::Send, "{word}");
        // What it writes is said, and it waits to be meant.
        assert!(says(&w, "This will change "), "{word}: {:?}", w.names());
        assert!(w.has("Merge") && w.has("Cancel"), "{word}: {:?}", w.names());
        press(&mut w, "Cancel");
    }
    w.click("Commands").type_text("merge").key(Key::Enter);
    rest(&mut w);
    press(&mut w, "Merge");
    assert!(says(&w, "Changed "), "{:?}", w.names());
    // With nothing to write there is nowhere to go.
    w.click("Commands").type_text("merge");
    rest(&mut w);
    assert!(w.has("No changes yet"), "{:?}", w.names());
}

#[test]
fn changes_are_named_explained_agreed_to_and_saved() {
    let s = Scratch::new();
    let mut w = changed(&s);
    let folder = folder(&s, &w);
    assert!(w.has("1 change to 1 entry in 1 month"), "{:?}", w.names());
    assert!(w.has("Needs a name") && w.has("1 change has no reason"));
    // As it is, it isn't one to send.
    press(&mut w, SAVE);
    assert_eq!(files(&folder, ""), [""; 0]);
    put(&mut w, "Name", "Sharper axes");
    explain(&mut w, "Ada says so");
    put(&mut w, "Credit", "Ada");
    assert!(w.has("Has a name") && w.has("Every change has a reason"));
    press(&mut w, SAVE);
    assert_eq!(files(&folder, ""), [""; 0]);
    press(&mut w, WORD);
    press(&mut w, SAVE);
    let first = "sharper-axes.world-change.zip";
    assert_eq!(files(&folder, ""), [first]);
    assert!(w.has(first) && w.has("Saved to your computer, ready to send."));
    let about = sent(&folder.join(first)).about;
    assert_eq!((&*about.title, &*about.credit), ("Sharper axes", "Ada"));
    assert_eq!(about.revision, 1);
    assert_eq!(about.terms.expect("agreed").text, WORD);
    press(&mut w, "Show in Folder");
    assert!(folder.join("sharper-axes.world-change.shown").is_file());
    press(&mut w, "Submit on example.org");
    assert_eq!(w.links(), ["https://example.org/changes/new"]);
    press(&mut w, "Post on Discord");
    assert_eq!(w.links()[1..], ["https://discord.gg/example"]);
    // Nothing has changed: it is the same file still, also when the world is opened again.
    press(&mut w, SAVE);
    drop(w);
    let mut w = open(&s);
    at(&mut w, FORGED, &Page::Send);
    assert!(
        w.has(first) && w.has("Saved to your computer, ready to send."),
        "{:?}",
        w.names()
    );
    // What is changed after it isn't in it, until the next one is made.
    explain(&mut w, "Ada and Ben say so");
    assert!(w.has("Out of date: you've made changes since. Save it again."));
    press(&mut w, SAVE);
    let next = "sharper-axes-2.world-change.zip";
    let made = sent(&folder.join(next));
    assert_eq!((made.about.revision, made.about.id), (2, about.id));
    assert!(w.has(next) && w.has("Saved to your computer, ready to send."));
}

#[test]
fn unfinished_changes_are_saved_to_be_shown_to_someone() {
    let s = Scratch::new();
    let mut w = changed(&s);
    press(&mut w, "Save Draft");
    let folder = folder(&s, &w);
    let all = files(&folder, "");
    let [name] = &all[..] else {
        panic!("one file, not {all:?}");
    };
    assert!(w.has(name) && w.has("Saved as a draft."));
    assert!(!w.has("Submit on example.org") && !w.has("Post on Discord"));
    assert_eq!(sent(&folder.join(name)).about.terms, None);
}

#[test]
fn what_others_read_is_what_is_copied() {
    let s = Scratch::new();
    let mut w = changed(&s);
    put(&mut w, "Name", "Sharper axes");
    press(&mut w, "Copy");
    let text = w.copied().to_owned();
    assert!(text.starts_with("# Sharper axes\n"), "{text}");
    for says in ["Short Axe", "Damage", "6", "7", "No reason given."] {
        assert!(text.contains(says), "{says} in {text}");
    }
}

#[test]
fn what_is_written_into_the_world_is_the_worlds() {
    let s = Scratch::new();
    let mut w = changed(&s);
    put(&mut w, "Name", "Sharper axes");
    explain(&mut w, "Ada says so");
    put(&mut w, "Credit", "Ada");
    press(&mut w, "Merge into World…");
    // It was only asked whether it is meant.
    press(&mut w, "Cancel");
    let rows = s
        .path()
        .join("small/patches/2001-01-forge/packs/own/rows.toml");
    let before = std::fs::read_to_string(&rows).expect("the month's rows");
    assert!(before.contains("int.Damage = 6"), "{before}");
    press(&mut w, "Merge into World…");
    press(&mut w, "Merge");
    let after = std::fs::read_to_string(&rows).expect("the month's rows");
    assert!(after.contains("int.Damage = 7"), "{after}");
    assert!(after.contains("by = \"Ada\""), "{after}");
    // It is read again, and there is nothing of the person's left to do.
    assert_eq!(
        (acts(&w), damage(&w, "thing 1")),
        (0, [4, 7, 7, 7].map(Some))
    );
    assert!(
        w.has("Sharper axes") && w.has("Changed 1 file:"),
        "{:?}",
        w.names()
    );
    press(&mut w, "Copy");
    assert!(
        w.copied() == "January 2001: Sharper axes\n\nAda says so",
        "{}",
        w.copied()
    );
    assert_eq!(files(&s.path().join("own/work"), ".toml"), [""; 0]);
    assert_eq!(files(&s.path().join("own/done"), ".toml").len(), 1);
    // The next change begins a new list.
    at(&mut w, HARVESTED, &Page::list("damage = 9"));
    w.click("Damage, row 1").type_text("20").key(Key::Enter);
    rest(&mut w);
    assert_eq!(
        (acts(&w), damage(&w, "thing 2")),
        (1, [9, 9, 20, 20].map(Some))
    );
    w.key_with(Modifiers::COMMAND, Key::Z);
    rest(&mut w);
    assert_eq!(damage(&w, "thing 2"), [9, 9, 9, 9].map(Some));
}

#[test]
fn what_the_world_has_taken_in_is_told_and_put_away() {
    const TAKEN: &str = "All of these changes are now in the world.";
    let s = Scratch::new();
    let mut w = changed(&s);
    put(&mut w, "Name", "Sharper axes");
    explain(&mut w, "Ada says so");
    press(&mut w, WORD);
    press(&mut w, SAVE);
    drop(w);
    // Not yet.
    let mut w = open(&s);
    assert!(!w.has(TAKEN));
    // It waits while something else is gone on with, and then the world has it.
    press(&mut w, "New Change Set");
    let sword = |w: &Window| damage(w, "thing 2");
    at(&mut w, HARVESTED, &Page::list("damage = 9"));
    w.click("Damage, row 1").type_text("20").key(Key::Enter);
    rest(&mut w);
    assert_eq!(damage(&w, "thing 1"), [4, 6, 6, 6].map(Some));
    drop(w);
    take_in(&s);
    let mut w = open(&s);
    assert_eq!(sword(&w), [9, 9, 20, 20].map(Some));
    assert_eq!(
        (acts(&w), damage(&w, "thing 1")),
        (1, [4, 7, 7, 7].map(Some))
    );
    assert!(
        w.has("Other change sets") && w.has("Sharper axes"),
        "{:?}",
        w.names()
    );
    press(&mut w, "Sharper axes");
    assert!(w.has(TAKEN), "{:?}", w.names());
    at(&mut w, FORGED, &Page::Send);
    assert!(
        w.has("All of these changes are now in the world."),
        "{:?}",
        w.names()
    );
    press(&mut w, "Archive");
    // What waited is gone on with.
    assert!(!w.has(TAKEN) && !w.has("Other change sets"));
    assert_eq!(sword(&w), [9, 9, 20, 20].map(Some));
    assert_eq!(
        (acts(&w), damage(&w, "thing 1")),
        (1, [4, 7, 7, 7].map(Some))
    );
    assert_eq!(files(&s.path().join("own/work"), ".toml").len(), 1);
    let done = files(&s.path().join("own/done"), ".toml");
    assert!(
        done.len() == 1 && done[0].starts_with("sharper-axes-"),
        "{done:?}"
    );
}

#[test]
fn what_was_done_since_it_was_sent_isnt_taken_for_taken_in() {
    let s = Scratch::new();
    let mut w = changed(&s);
    press(&mut w, "Save Draft");
    at(&mut w, HARVESTED, &Page::list("damage = 9"));
    w.click("Damage, row 1").type_text("20").key(Key::Enter);
    rest(&mut w);
    drop(w);
    take_in(&s);
    let w = open(&s);
    assert!(!w.has("Archive"));
    assert_eq!(damage(&w, "thing 2"), [9, 9, 20, 20].map(Some));
}

#[test]
fn look_at_them_leads_to_what_it_stands_beside() {
    let s = Scratch::new();
    let mut w = changed(&s);
    let why = |w: &Window| -> Vec<String> {
        let work = &w.app().room().expect("the world is open").picture().work;
        work.acts().map(|a| a.why.text.clone()).collect()
    };
    at(&mut w, FORGED, &Page::Changes);
    explain(&mut w, "Ada says so");
    at(&mut w, FORGED, &Page::list("kind:thing long sword"));
    w.right_click("Name, row 1");
    let out = |n: &String| n.starts_with("Remove from");
    let out = w.names().into_iter().find(out).expect("the menu's line");
    press(&mut w, &out);
    assert_eq!(why(&w), ["Ada says so", ""]);
    // Beside what gives no reason is the way to that, and beside what is wrong the way to this.
    at(&mut w, FORGED, &Page::Send);
    assert!(w.has("1 change has no reason"), "{:?}", w.names());
    w.click(At::nth("Show", 1));
    rest(&mut w);
    assert!(w.has("These changes cause this problem"), "{:?}", w.names());
    at(&mut w, FORGED, &Page::Send);
    w.click(At::nth("Show", 0));
    rest(&mut w);
    explain(&mut w, "It was never there");
    assert_eq!(why(&w), ["Ada says so", "It was never there"]);
}

#[test]
fn what_is_only_said_of_the_changes_has_nothing_worked_out_again() {
    let s = Scratch::new();
    let mut w = changed(&s);
    let picture = |w: &Window| {
        let room = w.app().room().expect("the world is open");
        std::sync::Arc::clone(room.picture())
    };
    let same = |a: &lyceum_desk::Picture, b: &lyceum_desk::Picture| {
        let (refs, sum) = (
            std::ptr::eq(a.refs(), b.refs()),
            std::ptr::eq(a.sum(), b.sum()),
        );
        assert_eq!(refs, sum);
        sum
    };
    let first = picture(&w);
    for (line, text) in [
        ("Name", "Sharper axes"),
        ("Reason", "Ada says so"),
        ("Credit", "Ada"),
    ] {
        let before = picture(&w);
        match line {
            "Reason" => explain(&mut w, text),
            _ => put(&mut w, line, text),
        }
        let after = picture(&w);
        assert!(after.revision > before.revision, "{line} is said");
        assert!(same(&before, &after), "{line}");
    }
    // It is told with what was said, all the same.
    press(&mut w, "Copy");
    let text = w.copied().to_owned();
    assert!(
        text.starts_with("# Sharper axes\n") && text.contains("Ada says so"),
        "{text}"
    );
    // Another change is another matter.
    at(&mut w, HARVESTED, &Page::list("damage = 9"));
    w.click("Damage, row 1").type_text("20").key(Key::Enter);
    rest(&mut w);
    let now = picture(&w);
    assert!(!same(&first, &now) && now.sum().did.len() == 2);
}
