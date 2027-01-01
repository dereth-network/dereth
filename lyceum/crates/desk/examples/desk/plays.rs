//! A month that is played, as pictures and timed: with programs that only do as if, so that no game
//! is started for one; and once with the real ones ([`really`]).

use std::path::Path;
use std::sync::atomic::Ordering;
use std::sync::{Arc, LazyLock};
use std::time::{Duration, Instant};

use egui::accesskit::Role;
use egui::{vec2, Key, Modifiers};
use lyceum_desk::{Page, Playing, Room};
use lyceum_play::{Programs, Stage as At, Ways};
use lyceum_window::{At as On, Gpu, Needs};

use crate::scenes::{chosen, map, middle, rest, to, Scene, Window};
use crate::times::{frame, open, time};
use crate::Given;

#[path = "../../../play/tests/cpu/common.rs"]
mod played;

use played::{Fakes, Stage};

const MONTH: &str = "2012-02";
const THIEF: &str = "kind:weenie Drudge Prowler";
/// One that stands in many places.
const STONE: &str = "weenie 509";
const WEAPONS: &str = "kind:weenie Weapon skill = Heavy Weapons";

/// How the programs behave.
static STAGE: LazyLock<Arc<Stage>> = LazyLock::new(|| {
    let stage = Stage::default();
    stage.strong.store(true, Ordering::SeqCst);
    Arc::new(stage)
});

/// What the months of the world are played with.
pub fn playing(given: &Given) -> Playing {
    let programs: Arc<dyn Programs> = match &given.game {
        Some(game) => Arc::new(ways(given, game)),
        // No game is started for these.
        None if given.talks => Arc::new(ways(given, Path::new(""))),
        None => Arc::new(Fakes(Arc::clone(&STAGE))),
    };
    Playing {
        programs,
        world: given.world.clone(),
        folder: given.kept.join("played"),
        characters: Some(given.kept.join("characters")),
    }
}

/// The picture of itself that the game writes before it closes.
const SEEN: &str = "game.png";

/// The server's programs beside its import tool, and `game`, which stays without a window.
fn ways(given: &Given, game: &Path) -> Ways {
    let seen = given.pictures.join(SEEN);
    let seen = std::path::absolute(&seen).unwrap_or(seen);
    let mut switches = ["--game", "--headless", "--linger", "8", "--capture"].map(String::from);
    let server = Path::new("empyrean-server").with_extension(std::env::consts::EXE_EXTENSION);
    let switches = switches.iter_mut().map(std::mem::take);
    Ways {
        import: given.import.clone(),
        server: given.import.with_file_name(server),
        game: (
            game.to_owned(),
            switches.chain([seen.display().to_string()]).collect(),
        ),
        files: given.land.clone(),
        keep: None,
    }
}

/// Makes a knight a giant and sees him in the real game, and once more as one light falls through.
pub fn really(given: &Given) -> Result<(), String> {
    let gpu = Gpu::alone(&Needs::default())?;
    let mut w = open(&gpu, given)?;
    for (n, (field, reads)) in [("Default Scale", "2.5"), ("Translucency", "0.6")]
        .into_iter()
        .enumerate()
    {
        let start = Instant::now();
        to(&mut w, "2002-01", &Page::list("weenie 14413"));
        w.click("Name, row 1");
        rest(&mut w);
        let was = revision(&w);
        // Nothing says it of him yet; what it reads is typed at once.
        w.click("Add Field").type_text(field).key(Key::Enter);
        w.type_text(reads).key(Key::Enter);
        rest(&mut w);
        let now = revision(&w);
        if now == was {
            return Err(format!("{field} wasn't changed"));
        }
        w.click("View in Game");
        let begun = Instant::now();
        println!("changed and asked for after {:.2?}", begun - start);
        until(&mut w, |s| {
            matches!(s, At::Playing | At::Missing(_) | At::Failed(_))
        });
        println!("in the world {:.2?} after the press", begun.elapsed());
        to(&mut w, "2002-01", &Page::Play);
        let window = given.pictures.join(format!("window-{n}.png"));
        w.picture()?.save(window)?;
        let seen = w.app().room().and_then(Room::played).cloned();
        if let Some(s) = &seen {
            println!("turn {}, {:?}: {:.2?}", s.turn, s.stage, s.took);
        }
        if !seen.is_some_and(|s| s.stage == At::Playing) {
            break;
        }
        until(&mut w, |s| *s == At::Left);
        let game = given.pictures.join(format!("game-{n}.png"));
        std::fs::rename(given.pictures.join(SEEN), game).map_err(|e| e.to_string())?;
    }
    w.close();
    Ok(())
}

/// How often the changes have been others so far.
fn revision(w: &Window) -> Option<u64> {
    w.app().room().map(|r| r.picture().revision)
}

pub const SCENES: [Scene; 20] = [
    ("play", |w| {
        work(w);
        to(w, MONTH, &Page::Play);
    }),
    ("play-character", |w| {
        to(w, MONTH, &Page::Play);
        for name in ["Test Archer", "Dara"] {
            w.click("New character").type_text(name).key(Key::Enter);
            rest(w);
        }
        w.click("Level").key_with(Modifiers::COMMAND, Key::A);
        w.type_text("80").key(Key::Enter);
        rest(w);
    }),
    ("play-character-more", |w| {
        w.click("More");
        rest(w);
    }),
    ("play-character-all", |w| {
        w.move_to("Level").wheel(vec2(0.0, -200.0));
        rest(w);
        w.click("Add an Augmentation…");
        w.key(Key::Enter);
        rest(w);
        w.move_to("Skills").wheel(vec2(0.0, -200.0));
        rest(w);
        w.click("Add a Quest…");
        w.key(Key::Enter);
        rest(w);
        w.move_to("Add an Augmentation…").wheel(vec2(0.0, -200.0));
        rest(w);
    }),
    ("play-character-reset", |w| {
        begin(w, |s| *s == At::Playing);
        to(w, MONTH, &Page::Play);
        w.click("Reset…");
        rest(w);
    }),
    ("play-character-builder", |w| {
        w.click("Cancel");
        w.click(On::role(Role::Button, "Builder"));
        rest(w);
    }),
    ("play-form", |w| {
        work(w);
        chosen(w, THIEF);
    }),
    ("play-form-along", |w| {
        work(w);
        chosen(w, WEAPONS);
    }),
    ("play-menu", |w| {
        work(w);
        chosen(w, THIEF);
        w.right_click("Name, row 1");
    }),
    ("play-places", |w| {
        work(w);
        chosen(w, STONE);
        w.click("View in Game");
    }),
    ("play-somewhere", |w| {
        w.key(Key::Escape);
        to(w, MONTH, &Page::Play);
        w.click("Start at a Location…").type_text("holt");
    }),
    ("play-map", |w| {
        w.key(Key::Escape);
        to(w, MONTH, &map("in:A9B4"));
        let at = middle(w);
        w.right_click(at + vec2(40.0, 30.0));
    }),
    ("play-making", |w| {
        w.key(Key::Escape);
        work(w);
        STAGE.slow.store(true, Ordering::SeqCst);
        begin(w, |s| *s == At::Making);
        std::thread::sleep(Duration::from_secs(4));
        to(w, MONTH, &Page::Play);
    }),
    ("play-mark", |w| to(w, MONTH, &Page::Month)),
    ("play-on", |w| {
        STAGE.slow.store(false, Ordering::SeqCst);
        work(w);
        begin(w, |s| *s == At::Playing);
        to(w, MONTH, &Page::Play);
    }),
    ("play-since", |w| {
        work(w);
        begin(w, |s| *s == At::Playing);
        chosen(w, WEAPONS);
        w.click("Damage, row 1").type_text("40").key(Key::Enter);
        rest(w);
        chosen(w, THIEF);
        to(w, MONTH, &Page::Play);
    }),
    ("play-other", |w| to(w, "2012-01", &Page::Play)),
    ("play-closed", |w| {
        work(w);
        begin(w, |s| *s == At::Playing);
        STAGE.game.store(false, Ordering::SeqCst);
        until(w, |s| *s == At::Left);
        to(w, MONTH, &Page::Play);
    }),
    ("play-missing", |w| {
        *STAGE.missing.lock().unwrap() = vec![
            "The capture that February 2012 is made of isn't on this computer (312 MB).".into(),
            "Nor are the data files of the end of retail that it is laid over (1.4 GB).".into(),
        ];
        stop(w);
        begin(w, |s| matches!(s, At::Missing(_)));
        to(w, MONTH, &Page::Play);
        STAGE.missing.lock().unwrap().clear();
    }),
    ("play-failed", |w| {
        stop(w);
        begin(w, |s| *s == At::Playing);
        STAGE.server.store(false, Ordering::SeqCst);
        until(w, |s| matches!(s, At::Failed(_)));
        to(w, MONTH, &Page::Play);
    }),
];

/// How long what a person waits for on the way to the game takes, but for the programs' own part.
pub fn times(given: &Given) -> Result<(), String> {
    let gpu = Gpu::alone(&Needs::default())?;
    let mut w = open(&gpu, given)?;
    work(&mut w);
    to(&mut w, MONTH, &Page::Month);
    time(&mut w, "the page", |w| to(w, MONTH, &Page::Play));
    frame(&mut w, "the page, shown again");
    chosen(&mut w, STONE);
    time(&mut w, "where 240 of a class stand", |w| {
        w.click("View in Game");
    });
    w.key(Key::Escape);
    STAGE.slow.store(true, Ordering::SeqCst);
    to(&mut w, MONTH, &Page::Play);
    time(&mut w, "a press on Play", |w| {
        w.click("Play February 2012");
    });
    until(&mut w, |s| *s == At::Making);
    frame(&mut w, "the page while it is made ready");
    STAGE.slow.store(false, Ordering::SeqCst);
    until(&mut w, |s| *s == At::Playing);
    let took = w.app().room().and_then(Room::played).map(|p| &p.took);
    println!("the steps, all but the first done by nobody: {took:.1?}");
    frame(&mut w, "the page while it is played");
    chosen(&mut w, WEAPONS);
    time(&mut w, "a value typed while it is played", |w| {
        w.click("Damage, row 1").type_text("40").key(Key::Enter);
    });
    time(&mut w, "the page after it", |w| to(w, MONTH, &Page::Play));
    chosen(&mut w, WEAPONS);
    w.click("Damage, row 1");
    time(&mut w, "630 values changed while it is played", |w| {
        w.key_with(Modifiers::COMMAND, Key::A)
            .key_with(Modifiers::COMMAND, Key::D);
    });
    time(&mut w, "the page after them", |w| {
        to(w, MONTH, &Page::Play);
    });
    frame(&mut w, "that page, shown again");
    let was = w.counts();
    std::thread::sleep(Duration::from_secs(5));
    w.settle();
    let runs = (w.counts() - was).run;
    println!("five seconds of the game with nothing done: {runs} frames");
    Ok(())
}

/// Changes a few things of the month as a person would, unless some are changed already.
fn work(w: &mut Window) {
    // What the picture before left open.
    w.key(Key::Escape);
    let is_new = |r: &Room| r.picture().work.acts().len() == 0;
    if !w.app().room().is_some_and(is_new) {
        return;
    }
    chosen(w, WEAPONS);
    for (row, damage) in [(3, "38"), (5, "41")] {
        w.click(format!("Damage, row {row}").as_str())
            .type_text(damage)
            .key(Key::Enter);
        rest(w);
    }
    w.click("Name, row 1");
    rest(w);
    w.key_with(Modifiers::COMMAND | Modifiers::SHIFT, Key::D);
    rest(w);
    chosen(w, THIEF);
    w.click("Name, row 1")
        .type_text("Drudge Cutpurse")
        .key(Key::Enter);
    rest(w);
    to(w, "2012-06", &Page::list(WEAPONS));
    w.click("Damage, row 2").type_text("44").key(Key::Enter);
    rest(w);
}

/// Waits until what is played is so far.
fn until(w: &mut Window, is: impl Fn(&At) -> bool) {
    w.wait_for("the game", |d| {
        let played = d.room().and_then(Room::played);
        played.is_some_and(|p| is(&p.stage))
    });
}

/// Has the month played until it is so far.
fn begin(w: &mut Window, is: impl Fn(&At) -> bool) {
    to(w, MONTH, &Page::Month);
    w.key_with(Modifiers::COMMAND, Key::P);
    // What was played before may be so far as well, until this is taken up.
    rest(w);
    until(w, is);
}

fn stop(w: &mut Window) {
    to(w, MONTH, &Page::Month);
    w.key_with(Modifiers::COMMAND, Key::K)
        .type_text("Stop Playing")
        .key(Key::Enter);
    rest(w);
}
