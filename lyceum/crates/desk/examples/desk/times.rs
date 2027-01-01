//! How long what a person waits for takes, in the real world.

use std::time::Instant;

use egui::{Key, Modifiers};
use lyceum_desk::{Desk, Page, Room};
use lyceum_window::{Gpu, Needs, Offscreen};

use crate::{scenes, Given};

/// How long one frame takes that shows what the last one did, the middle one of many.
pub fn frame(w: &mut Offscreen<Desk>, what: &str) {
    let mut all: Vec<f64> = (0..101)
        .map(|_| {
            let start = Instant::now();
            w.wake();
            w.settle();
            start.elapsed().as_secs_f64() * 1e3
        })
        .collect();
    all.sort_by(f64::total_cmp);
    println!(
        "{what:<44} {:>8.2} ms a frame, {:.2} at worst",
        all[50], all[100]
    );
}

/// Does `act` and waits until all of it is done and shown.
pub fn time(w: &mut Offscreen<Desk>, what: &str, act: impl FnOnce(&mut Offscreen<Desk>)) {
    let was = w.counts();
    let start = Instant::now();
    act(w);
    let first = start.elapsed();
    w.wake();
    w.wait_for("the work to be done", |d| {
        d.room().is_some_and(Room::is_done)
    });
    println!(
        "{what:<44} {:>8.1} ms, all of it after {:>8.1} ms in {} frames",
        first.as_secs_f64() * 1e3,
        start.elapsed().as_secs_f64() * 1e3,
        (w.counts() - was).run
    );
}

/// Opens the world in a window without a display.
pub fn open(gpu: &Gpu, given: &Given) -> Result<Offscreen<Desk>, String> {
    let start = Instant::now();
    let mut w = Offscreen::new(gpu, [1600, 950], 1.0, |setup| {
        Desk::new(setup, given.opening())
    })?;
    w.wait_for("the world to be read", |d| {
        d.room().is_some() || d.failed().is_some()
    });
    if let Some(why) = w.app().failed() {
        return Err(why.to_owned());
    }
    println!("opened after {:.2} s", start.elapsed().as_secs_f64());
    Ok(w)
}

/// What a reviewer waits for: the file `given` opens with, looked through and decided on.
pub fn review(given: &Given) -> Result<(), String> {
    let mut w = open(&Gpu::imaginary()?, given)?;
    time(&mut w, "the file read and its page", |_| {});
    frame(&mut w, "the review, shown again");
    w.key(Key::Home);
    for what in ["one line down", "and one more"] {
        time(&mut w, what, |w| {
            w.key(Key::ArrowDown);
        });
    }
    time(&mut w, "to the last line", |w| {
        w.key(Key::End);
    });
    w.key(Key::Home);
    for _ in 0..24 {
        w.key(Key::ArrowDown);
    }
    time(&mut w, "(a line of many things)", |_| {});
    frame(&mut w, "it, shown again");
    time(&mut w, "the world before, while a key is held", |w| {
        w.hold_key(Key::F6, true);
    });
    time(&mut w, "and let go", |w| {
        w.hold_key(Key::F6, false);
    });
    time(&mut w, "the line taken", |w| {
        w.key(Key::A);
    });
    time(&mut w, "the next one left", |w| {
        w.key(Key::R).key(Key::Enter);
    });
    time(&mut w, "and that undone", |w| {
        w.key_with(Modifiers::COMMAND, Key::Z);
    });
    for (what, to) in [("the end of it", Page::Send), ("its answer", Page::Answer)] {
        time(&mut w, what, |w| {
            if let Some(room) = w.app_mut().room_mut() {
                room.open(&to);
            }
            w.wake();
        });
        frame(&mut w, "  shown again");
    }
    Ok(())
}

/// What a person waits for who says what their changes are: a few values typed in a list, and the
/// page they are sent from; or the page a review ends with, when `given` opens with one.
pub fn send(given: &Given) -> Result<(), String> {
    let mut w = open(&Gpu::imaginary()?, given)?;
    let page = |w: &mut Offscreen<Desk>, page: Page| {
        if let Some(room) = w.app_mut().room_mut() {
            room.open(&page);
        }
        w.wake();
    };
    if given.open.is_none() {
        time(&mut w, "a list of blades", |w| {
            page(w, Page::list("kind:weenie Weapon skill = Heavy Weapons"));
        });
        w.click("Name, row 4").key(Key::ArrowDown);
        time(&mut w, "a value typed", |w| {
            w.key(Key::Tab).key(Key::Tab).key(Key::Tab);
            w.type_text("4").key(Key::Enter);
        });
    }
    time(&mut w, "the page it is sent from", |w| page(w, Page::Send));
    let lines: &[&str] = match given.open {
        None => &["Name", "Reason", "Credit"],
        Some(_) => &["Message"],
    };
    for line in lines {
        w.click(scenes::field(line));
        for letter in ["a", "b"] {
            time(&mut w, &format!("{line}: a letter"), |w| {
                w.type_text(letter);
            });
        }
        time(&mut w, &format!("{line}: said"), |w| {
            w.key(Key::Tab);
        });
    }
    frame(&mut w, "the page, shown again");
    Ok(())
}

pub fn all(given: &Given) -> Result<(), String> {
    let mut w = open(&Gpu::imaginary()?, given)?;
    let page = |w: &mut Offscreen<Desk>, month: &str, page: Page| {
        if let Some(room) = w.app_mut().room_mut() {
            let at = room.picture().world.annals.layer_called(month);
            room.go_to(at.unwrap_or(0));
            room.open(&page);
        }
        w.wake();
    };
    time(&mut w, "the first page", |_| {});
    for (what, month, text) in [
        ("what February 2012 did", "2012-02", None),
        ("what May 2000 did", "2000-05", None),
        (
            "all weenies of February 2012",
            "2012-02",
            Some("kind:weenie"),
        ),
        (
            "all placements of February 2012",
            "2012-02",
            Some("kind:placement"),
        ),
        (
            "those of heavy weapons",
            "2012-02",
            Some("Weapon skill = Heavy Weapons"),
        ),
        ("drudges", "2012-02", Some("drudge")),
        ("what uses the door", "2012-02", Some("uses:\"weenie 412\"")),
        (
            "what says old friend",
            "2012-02",
            Some("says:\"old friend\""),
        ),
        ("who trades in a town", "2012-02", Some("in:A9B4 vendor")),
        ("nothing, and why", "2012-02", Some("in:A9B4 vendor drudge")),
        ("a misspelled word, and why", "2012-02", Some("recieve")),
    ] {
        let to = text.map_or(Page::Month, Page::list);
        time(&mut w, what, |w| page(w, month, to));
    }
    page(&mut w, "2012-02", Page::Month);
    time(&mut w, "(that month again)", |_| {});
    frame(&mut w, "the month's page, shown again");
    page(
        &mut w,
        "2012-02",
        Page::list("kind:weenie Weapon skill = Heavy Weapons"),
    );
    time(&mut w, "(those again)", |_| {});
    frame(&mut w, "a list, shown again");
    time(&mut w, "a press on a row", |w| {
        w.click("Name, row 4");
    });
    time(&mut w, "one row down", |w| {
        w.key(Key::ArrowDown);
    });
    frame(&mut w, "a list and a thing, shown again");
    time(&mut w, "a value typed", |w| {
        w.key(Key::Tab).key(Key::Tab).key(Key::Tab);
        w.type_text("4").key(Key::Enter);
    });
    time(&mut w, "a craft begun, with what it may be", |w| {
        w.click("Weapon Skill, row 4").type_text("w");
    });
    time(&mut w, "one letter more of it", |w| {
        w.type_text("e");
    });
    w.key(Key::Escape);
    page(&mut w, "2012-02", Page::Month);
    time(&mut w, "a question begun", |w| {
        w.key_with(Modifiers::COMMAND, Key::F).type_text("w");
    });
    for letter in ["e", "a", "p", "o", "n", " ", "s"] {
        time(&mut w, &format!("  and \"{letter}\""), |w| {
            w.type_text(letter);
        });
    }
    time(&mut w, "a field taken from the offers", |w| {
        w.key(Key::ArrowDown).key(Key::Enter);
    });
    time(&mut w, "a word of it begun", |w| {
        w.type_text("h");
    });
    page(&mut w, "2012-02", Page::Month);
    w.key_with(Modifiers::COMMAND, Key::F).type_text("uses:");
    for letter in ["d", "r", "u", "d", "g", "e"] {
        time(&mut w, &format!("what uses \"…{letter}\""), |w| {
            w.type_text(letter);
        });
    }
    w.key(Key::Escape);
    lists(&mut w);
    drop(w);
    pages(given)
}

/// How long it takes until a thing is seen as it looks: the first, another, one that was seen before,
/// and one that is changed; and the pictures to choose from.
pub fn looks(given: &Given) -> Result<(), String> {
    let mut w = open(&Gpu::alone(&Needs::default())?, given)?;
    // A month's page shows no thing; a list shows its first.
    scenes::to(&mut w, "2012-02", &Page::Month);
    time(&mut w, "a list, and the first look at a thing", |w| {
        let what = "kind:weenie creature type = Drudge";
        scenes::to(w, "2012-02", &Page::list(what));
    });
    w.click("Name, row 1");
    for what in ["the next", "and one more", "and another"] {
        time(&mut w, what, |w| {
            w.key(Key::ArrowDown);
        });
    }
    time(&mut w, "the one before again", |w| {
        w.key(Key::ArrowUp);
    });
    frame(&mut w, "it, shown again");
    w.click("Hide Picture");
    frame(&mut w, "it without its picture");
    w.click("Show Picture");
    let by_command = |w: &mut Offscreen<Desk>, name: &str| {
        w.key_with(Modifiers::COMMAND, Key::K);
        w.type_text(name).key(Key::Enter);
    };
    for (what, name) in [
        ("the models to choose from", "change model"),
        ("the same again", "change model"),
        ("its colors to choose from", "change color"),
    ] {
        time(&mut w, what, |w| by_command(w, name));
        w.key(Key::Escape);
    }
    by_command(&mut w, "change color");
    scenes::rest(&mut w);
    time(&mut w, "another color chosen, and seen", |w| {
        w.key(Key::ArrowRight).key(Key::Enter);
    });
    time(&mut w, "and that undone", |w| {
        w.key_with(Modifiers::COMMAND, Key::Z);
    });
    Ok(())
}

/// How long a page of the longest list there is takes, with the game's icons and without.
pub fn pages(given: &Given) -> Result<(), String> {
    let bare = Given {
        land: Vec::new(),
        ..given.clone()
    };
    for (given, icons) in [(given, "with icons"), (&bare, "without")] {
        scrolled(&mut open(&Gpu::imaginary()?, given)?, icons);
    }
    Ok(())
}

/// How long a frame takes in which all weenies go by, a page of them in each.
fn scrolled(w: &mut Offscreen<Desk>, icons: &str) {
    scenes::to(w, "2012-02", &Page::list("kind:weenie"));
    w.click("Name, row 1");
    scenes::rest(w);
    frame(w, &format!("all weenies {icons}, shown again"));
    let mut all: Vec<f64> = (0..400)
        .map(|_| {
            let start = Instant::now();
            w.key(Key::PageDown);
            start.elapsed().as_secs_f64() * 1e3
        })
        .collect();
    all.sort_by(f64::total_cmp);
    println!(
        "{:<44} {:>8.2} ms a page, {:.2} at worst",
        format!("all weenies {icons}, gone through"),
        all[200],
        all[399]
    );
}

/// What is inside of things: the longest lists there are.
fn lists(w: &mut Offscreen<Desk>) {
    let month = "2012-02";
    scenes::chosen(w, "weenie 654");
    frame(w, "a merchant's form, shown again");
    w.click("Add: type a name");
    time(w, "a ware begun", |w| {
        w.type_text("dirty fighting mas");
    });
    time(w, "and added", |w| {
        w.key(Key::Enter);
    });
    w.key(Key::Escape);
    let list = |item: &'static str, field: &'static str| {
        move |w: &mut Offscreen<Desk>| scenes::inside(w, month, item, field, 0)
    };
    time(
        w,
        "223 wares as a sheet",
        list("weenie 6826", "create_list"),
    );
    frame(w, "that sheet, shown again");
    time(w, "a value typed in it", |w| {
        w.key(Key::Tab).key(Key::Tab).type_text("3");
        w.key(Key::Enter);
    });
    time(w, "all of its rows doubled", |w| {
        w.key_with(Modifiers::COMMAND, Key::A);
        w.key_with(Modifiers::COMMAND, Key::D);
    });
    time(w, "1,192 lines of a talk", list("weenie 43398", "emote"));
    frame(w, "that talk, shown again");
    time(w, "a line of it begun", |w| {
        w.key(Key::Insert).type_text("tell Good evening.");
    });
    time(w, "and added", |w| {
        w.key(Key::Enter);
    });
    frame(w, "that talk with a line added, shown again");
}
