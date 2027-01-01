//! What is seen of a world before all of it is there: how far it is, why it can't be opened, and
//! which of its months lack something.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::channel;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use egui::{Key, Modifiers};
use lyceum_desk::{Inside, Life, Making, Many, Opening, Page, Rules};
use lyceum_foundry::months::Step;

use crate::small::{
    acts, at, damage, got, on_file, open, open_as, opening, press, read, read_at, rest, spoilt,
    type_seven, window, write, Scratch, Window, FORGED,
};

#[test]
fn a_world_that_takes_long_to_open_says_how_far_it_is() {
    let s = Scratch::new();
    write(&s);
    let (from, (told, there), (go, may)) = (s.lent(), channel(), channel::<()>());
    let hold = Mutex::new((told, may));
    let mut w = window(Opening {
        open: Arc::new(move |far| {
            let a = read(&from, far)?;
            let hold = hold.lock().expect("one at a time");
            hold.0.send(far.files()).expect("the test goes on");
            hold.1.recv().expect("the test goes on");
            Ok(a)
        }),
        ..opening(&s)
    });
    let (read, all) = there.recv().expect("its files are read");
    assert!(read > 0 && read == all, "{read} of {all}");
    w.wake();
    assert!(w.has("Opening small…") && !w.has("Almost done…"));
    w.wait(1.0);
    assert!(w.has("Almost done…"), "{:?}", w.names());
    go.send(()).expect("it waits");
    w.wait_for("the world to be there", |d| d.room().is_some());
    assert!(!w.has("Opening small…"));
    assert_eq!(w.title(), "small – Lyceum");
}

#[test]
fn a_world_that_cant_be_opened_says_why() {
    let s = Scratch::new();
    let mut w = window(opening(&s));
    w.wait_for("the world to fail", |d| d.failed().is_some());
    assert!(w.has("Couldn't open the world"));
    let why = w.app().failed().expect("it says why").to_owned();
    assert!(why.contains("world.toml"), "{why}");
    // Once what kept it away is put right.
    write(&s);
    w.click("Try Again");
    w.wait_for("the world to be open", |d| d.room().is_some());
}

fn months(w: &Window) -> usize {
    let room = w.app().room().expect("the world is open");
    room.world().months.len()
}

#[test]
fn months_that_lack_their_database_say_so_and_get_it() {
    let s = Scratch::new();
    write(&s);
    on_file(&s);
    let (to, tried) = (s.lent(), AtomicBool::new(false));
    let mut w = open_as(Opening {
        gets: Some(Arc::new(move |_, _| {
            if !tried.swap(true, Ordering::Relaxed) {
                return Err("there is no connection".to_owned());
            }
            got(&to);
            Ok(())
        })),
        ..opening(&s)
    });
    let says = "The 2 months from February 2001 onward are missing: February 2001 needs a \
                database that isn't on this computer.";
    assert!(w.has(says), "{:?}", w.names());
    assert_eq!(months(&w), 2);
    type_seven(&mut w);
    // It doesn't work: everything is as it was.
    press(&mut w, "Download");
    assert!(w.has("There is no connection") && w.has(says));
    assert_eq!((months(&w), acts(&w)), (2, 1));
    press(&mut w, "Download");
    assert_eq!((months(&w), acts(&w)), (4, 1));
    assert!(!w.has(says));
    // The database says 6 of it, and holds from its month on as any later word does.
    assert_eq!(damage(&w, "thing 1"), [4, 7, 6, 6].map(Some));
}

/// A world of one's own, whose update comes after a month whose database isn't here.
fn started_late(s: &Scratch) -> Window {
    write(s);
    on_file(s);
    let small = "small/world.toml";
    let text = std::fs::read_to_string(s.path().join(small)).unwrap();
    s.put(small, &format!("key = \"small\"\n{text}"));
    s.put(
        "mine/world.toml",
        "format_version = 1\nkey = \"mine\"\nlineage = [\"2001-03-mine\"]\n[from]\n\
         world = \"../small/world.toml\"\nkey = \"small\"\ntitle = \"Small\"\n\
         release = \"v1.0.0\"\nmonth = \"2001-02-harvest\"\n",
    );
    s.put(
        "mine/patches/2001-03-mine/patch.toml",
        "id = \"2001-03-mine\"\ntitle = \"Mine\"\ndate = \"2001-03-01\"\n\
         after = \"2001-02-harvest\"\npacks = []\n",
    );
    let from = s.path().join("mine/world.toml");
    let to = s.lent();
    open_as(Opening {
        open: Arc::new(move |far| read_at(&from, far)),
        root: s.path().join("mine"),
        gets: Some(Arc::new(move |_, _| {
            got(&to);
            Ok(())
        })),
        ..opening(s)
    })
}

/// The month that is viewed is the last there is: a way back to it leads nowhere. Once the rest is
/// here, it is the person's own update that is shown.
#[test]
fn a_world_whose_own_update_lacks_its_database_says_so_and_goes_to_it_when_it_is_here() {
    let s = Scratch::new();
    let mut w = started_late(&s);
    let says = |w: &Window, what: &str| w.names().iter().any(|n| n.contains(what));
    let why = "Your update needs a database that isn't on this computer.";
    assert!(w.has("Viewing") && w.has(why), "{:?}", w.names());
    assert!(!says(&w, "Back to"), "{:?}", w.names());
    press(&mut w, "Download");
    assert!(w.has("Editing") && !w.has(why), "{:?}", w.names());
    assert!(w.has("March 2001"), "{:?}", w.names());
}

/// Who went to another month meanwhile stays there.
#[test]
fn a_month_a_person_went_to_is_still_shown_when_the_rest_is_here() {
    let s = Scratch::new();
    let mut w = started_late(&s);
    w.app_mut().room_mut().expect("it is open").go_to(0);
    rest(&mut w);
    press(&mut w, "Download");
    assert!(w.has("Viewing"), "{:?}", w.names());
    assert!(w.has("Back to March 2001"), "{:?}", w.names());
}

#[test]
fn a_database_that_is_downloaded_says_how_much_of_it_is_here_and_can_be_stopped() {
    let s = Scratch::new();
    write(&s);
    on_file(&s);
    // The download goes on when the test says so, and tells it that it is so far.
    let (to, (told, there), (go, may)) = (s.lent(), channel(), channel());
    let hold = Mutex::new((told, may));
    let mut w = open_as(Opening {
        gets: Some(Arc::new(move |_, getting| {
            let hold = hold.lock().expect("one at a time");
            loop {
                hold.0.send(()).expect("the test goes on");
                match hold.1.recv().expect("the test goes on") {
                    _ if getting.is_stopped() => return Err("it was ended".to_owned()),
                    Some(step) => getting.tell(step),
                    None => break,
                }
            }
            got(&to);
            Ok(())
        })),
        ..opening(&s)
    });
    w.click("Download");
    there.recv().expect("it is asked for");
    w.wake();
    assert!(w.has("Downloading…") && w.has("Stop"), "{:?}", w.names());
    let so_far = |w: &mut Window, done, of| {
        go.send(Some(Step::Got { done, of })).expect("it waits");
        there.recv().expect("it goes on");
        w.wait(1.0);
    };
    so_far(&mut w, 11_400_000, None);
    assert!(w.has("Downloaded 12 MB"), "{:?}", w.names());
    so_far(&mut w, 12_000_000, Some(340_000_000));
    assert!(w.has("Downloading 12 MB of 340 MB"), "{:?}", w.names());
    w.click("Stop");
    assert!(w.has("Stopping…") && !w.has("Stop"), "{:?}", w.names());
    go.send(None).expect("it waits");
    rest(&mut w);
    // It is as it was, and nothing went wrong.
    assert!(
        w.has("Download") && !w.has("It was ended"),
        "{:?}",
        w.names()
    );
    assert_eq!(months(&w), 2);

    w.click("Download");
    there.recv().expect("it is asked for again");
    go.send(None).expect("it waits");
    rest(&mut w);
    assert!(!w.has("Download"));
    assert_eq!(months(&w), 4);
}

#[test]
fn a_database_that_cant_be_read_is_said_to_be_here_and_not_offered_again() {
    let s = Scratch::new();
    write(&s);
    on_file(&s);
    got(&s);
    let long = "in a folder of its own, ".repeat(12);
    let why = format!("known.sql: {long}access is denied");
    spoilt(&s, &why);
    let mut w = open_as(Opening {
        gets: Some(Arc::new(|_, _| Ok(()))),
        ..opening(&s)
    });
    let says = format!(
        "The 2 months from February 2001 onward are missing. The database for February 2001 \
         couldn't be read: {why}"
    );
    assert!(w.has(&says), "{:?}", w.names());
    assert!(
        !w.has("Download")
            && !w
                .names()
                .iter()
                .any(|n| n.contains("isn't on this computer"))
    );
    // However much there is to say, the line can be put away.
    let (line, away) = (w.all(&says)[0], w.all("Dismiss")[0]);
    assert!(line.max.x <= away.min.x && away.max.x <= w.ctx().content_rect().max.x);
    press(&mut w, "Dismiss");
    assert!(!w.has(&says));
}

#[test]
fn months_that_lack_something_can_be_done_without() {
    let s = Scratch::new();
    write(&s);
    on_file(&s);
    let mut w = open_as(opening(&s));
    // There is nothing to get it with.
    assert!(!w.has("Download"));
    press(&mut w, "Dismiss");
    assert!(!w.has("Dismiss"));
}

#[test]
fn what_a_month_was_about_stands_at_the_right_while_nothing_is_chosen() {
    let s = Scratch::new();
    write(&s);
    let notes =
        "# The Forge\n\nIt brought the broad axe.\n\n- [Its page](https://a.example/forge)\n";
    s.put("small/patches/2001-01-forge/NOTES.md", notes);
    let mut w = open(&s);
    at(&mut w, FORGED, &Page::Month);
    assert!(
        w.has("It brought the broad axe.") && w.has("Its page"),
        "{:?}",
        w.names()
    );
    // A list shows the first it finds.
    at(&mut w, FORGED, &Page::list("Broad Axe"));
    assert!(
        w.has("since January 2001,") && w.has("never changed") && !w.has("Its page"),
        "{:?}",
        w.names()
    );
    // What the month did, and what it was about.
    press(&mut w, "Overview");
    assert!(w.has("Its page"));
    // A month without notes says what comes there.
    at(&mut w, FORGED + 1, &Page::Month);
    assert!(w.has("Select a placement / weenie to see details here."));
    // What a person may have come for is a press away.
    w.click("Find Content").type_text("Long Sword");
    rest(&mut w);
    assert!(w.has("Name, row 1"), "{:?}", w.names());
    at(&mut w, FORGED + 1, &Page::Month);
    press(&mut w, "Create Content");
    assert!(w.has("Create Content"), "{:?}", w.names());
}

#[test]
fn every_tab_is_there_again_with_what_was_typed_in_it() {
    let s = Scratch::new();
    write(&s);
    let mut w = open(&s);
    let smith = (w.app().room().expect("the world is open").picture())
        .view()
        .item("thing 3")
        .expect("a smith");
    let wares = Inside {
        item: smith,
        field: "wares".to_owned(),
        entry: None,
    };
    let life = Life {
        item: smith,
        field: Some("wares".to_owned()),
    };
    let blades = Many {
        of: "type = blade".to_owned(),
        only: Some(Arc::new((
            "2 blades".to_owned(),
            ["thing 2".to_owned()].into(),
        ))),
        ..Many::default()
    };
    let new = Making {
        kind: Some(0),
        like: Some(smith),
    };
    let pages = [
        Page::Month,
        Page::list("weapon skill = axe"),
        Page::Game(Rules::Changed),
        Page::Inside(wares),
        Page::Life(life),
        Page::Make(new),
        Page::Changes,
        Page::Rule(blades),
    ];
    for (n, page) in pages.iter().enumerate() {
        if n > 0 {
            w.key_with(Modifiers::COMMAND, Key::T);
        }
        at(&mut w, FORGED, page);
    }
    // Half a line, which isn't a rule yet.
    w.type_text("Dama");
    rest(&mut w);
    let mut last = pages[pages.len() - 1].clone();
    if let Page::Rule(many) = &mut last {
        many.lines = "Dama".to_owned();
    }
    // It is kept without the window being closed: a computer may stop.
    let kept = || std::fs::read_to_string(s.path().join("own/desk.json")).expect("it is kept");
    assert!(!kept().contains("Dama"));
    w.wait(3.0);
    let late = Instant::now() + Duration::from_secs(30);
    while !kept().contains("Dama") {
        assert!(Instant::now() < late, "{}", kept());
        std::thread::sleep(Duration::from_millis(5));
    }
    drop(w);
    let mut w = open(&s);
    let page = |w: &Window| w.app().room().expect("the world is open").page();
    // The one that was shown is shown, and the next after the last is the first.
    assert_eq!(page(&w), last);
    for want in &pages[..pages.len() - 1] {
        w.key_with(Modifiers::COMMAND, Key::Tab);
        rest(&mut w);
        assert_eq!(page(&w), *want);
    }
}

#[test]
fn a_rule_that_was_done_is_still_the_change_it_was_unless_other_work_is_open() {
    let s = Scratch::new();
    write(&s);
    let mut w = open(&s);
    let blades = Many {
        of: "type = blade".to_owned(),
        ..Many::default()
    };
    at(&mut w, FORGED, &Page::Rule(blades));
    w.type_text("Damage = 7");
    rest(&mut w);
    w.key_with(Modifiers::COMMAND, Key::Enter);
    rest(&mut w);
    assert_eq!(damage(&w, "thing 1"), [4, 7, 7, 7].map(Some));
    w.close();
    drop(w);
    let mut w = open(&s);
    // What is typed now changes the change that is there, and makes no second one.
    w.key_with(Modifiers::COMMAND, Key::End).key(Key::Backspace);
    w.type_text("8");
    rest(&mut w);
    w.key_with(Modifiers::COMMAND, Key::Enter);
    rest(&mut w);
    assert_eq!(damage(&w, "thing 1"), [4, 8, 8, 8].map(Some));
    assert_eq!(acts(&w), 1);
    // In a window of its own there is other work, with no such change in it.
    let mut other = open(&s);
    rest(&mut other);
    assert_eq!(acts(&other), 0);
    let Page::Rule(many) = other.app().room().expect("it is open").page() else {
        panic!("{:?}", other.names());
    };
    assert_eq!((many.lines.as_str(), many.act), ("Damage = 7", None));
}
