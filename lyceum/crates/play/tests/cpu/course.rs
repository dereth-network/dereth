//! What happens, and in which order, when a month is played, played again, stopped, and when it
//! can't be.

use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::{channel, Receiver};
use std::sync::Arc;
use std::time::Duration;

use lyceum_play::play::{Seen, Stage as At};
use lyceum_play::{cast, Own, Place, Play, Recipe, Wanted, Who};

use crate::common::{Fakes, Stage};

const MONTH: &str = "2012-02-master-of-arms";

/// A folder of its own for each test, gone with it.
pub struct Folder(pub PathBuf);

impl Folder {
    pub fn new() -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let at = std::env::temp_dir().join(format!("lyceum-play-{}-{n}", std::process::id()));
        let _ = std::fs::remove_dir_all(&at);
        Self(at)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

struct Room {
    stage: Arc<Stage>,
    play: Play,
    told: Receiver<()>,
    folder: Folder,
}

impl Room {
    fn new() -> Self {
        let (folder, stage) = (Folder::new(), Arc::new(Stage::default()));
        let (tell, told) = channel();
        let programs = Arc::new(Fakes(Arc::clone(&stage)));
        let tell = move || {
            let _ = tell.send(());
        };
        let play = Play::new(programs, folder.0.join("play"), Arc::new(tell));
        Self {
            stage,
            play,
            told,
            folder,
        }
    }

    fn wanted(rows: &'static str, who: Who, place: Option<Place>) -> Wanted {
        Wanted {
            world: "world.toml".into(),
            month: MONTH.into(),
            rows: Box::new(move |to| {
                std::fs::create_dir_all(to).map_err(|e| e.to_string())?;
                std::fs::write(to.join("rows.toml"), rows).map_err(|e| e.to_string())
            }),
            artwork: None,
            says: Box::new(move |class| format!("{class} in {}", rows.trim_end_matches('+'))),
            who,
            place,
            fetch: false,
        }
    }

    /// What there is to see once `done` is so; every step until then was told.
    fn until(&self, done: impl Fn(&Seen) -> bool) -> Seen {
        loop {
            let seen = self.play.seen();
            if done(&seen) {
                return seen;
            }
            let told = self.told.recv_timeout(Duration::from_secs(60));
            told.unwrap_or_else(|_| panic!("nothing more was told than {seen:?}"));
        }
    }
}

fn with(things: &[u32]) -> Who {
    Who {
        things: things.to_vec(),
        ..Who::default()
    }
}

#[test]
fn artwork_that_is_not_saved_is_given_to_the_host_and_then_removed() {
    let room = Room::new();
    let mut wanted = Room::wanted("one", with(&[]), None);
    wanted.artwork = Some(Box::new(|to| {
        std::fs::write(to.join("world.lock"), "numbers").map_err(|e| e.to_string())
    }));
    room.play.play(wanted);
    room.until(|s| s.stage == At::Playing);
    let took = room.stage.take();
    assert_eq!(took[0], format!("host {MONTH} one, artwork numbers"));
    let play = std::fs::read_dir(room.folder.0.join("play")).unwrap();
    let there: Vec<_> = play.map(|f| f.unwrap().file_name()).collect();
    assert_eq!(there, [MONTH]);
}

#[test]
fn a_fault_in_artwork_that_is_not_saved_is_told_by_its_update_and_line() {
    let room = Room::new();
    let mut wanted = Room::wanted("one", with(&[]), None);
    wanted.artwork = Some(Box::new(|to| {
        std::fs::write(to.join("world.lock"), "torn").map_err(|e| e.to_string())
    }));
    room.play.play(wanted);
    let seen = room.until(|s| matches!(s.stage, At::Failed(_)));
    let file = PathBuf::from("2012-02").join("records.toml");
    let why = format!("{}:3: it's torn", file.display());
    assert_eq!(seen.stage, At::Failed(why));
}

#[test]
fn a_full_disk_is_said_by_the_folder_of_the_game_and_what_to_do() {
    let room = Room::new();
    let mut wanted = Room::wanted("one", with(&[]), None);
    wanted.rows = Box::new(|to| {
        let no_room = std::io::Error::from_raw_os_error(if cfg!(windows) { 112 } else { 28 });
        Err(format!("{}: {no_room}", to.join("rows.toml").display()))
    });
    room.play.play(wanted);
    let seen = room.until(|s| matches!(s.stage, At::Failed(_)));
    let why = dereth_datfetch::disk::full(&room.folder.0.join("play"));
    assert_eq!(seen.stage, At::Failed(why));
}

/// Behaviour: edit-content.play.one-press-serves-the-month-and-joins-it
#[test]
fn a_month_is_made_ready_served_and_joined_and_the_character_put_where_it_is_wanted() {
    let room = Room::new();
    let place = Place {
        cell: 0xA9B4_0021,
        at: [12.0, 24.5, 94.0],
    };
    // It isn't in the world at once.
    room.stage.away.store(3, Ordering::SeqCst);
    let wanted = Room::wanted("one", with(&[30, 40]), Some(place));
    let turn = room.play.play(wanted);
    let seen = room.until(|s| s.stage == At::Playing);
    assert_eq!(seen.turn, turn);
    assert_eq!((seen.month.as_str(), seen.refused), (MONTH, None));
    let took: Vec<At> = seen.took.into_iter().map(|t| t.0).collect();
    let through = [
        At::Writing,
        At::Making,
        At::Serving,
        At::Meeting,
        At::Joining,
    ];
    assert_eq!(took, through);
    assert_eq!(seen.made.unwrap().name, "Builder");
    assert!(seen.left.is_empty());
    assert_eq!(
        room.stage.take(),
        [
            &format!("host {MONTH} one"),
            "serve",
            "builder is Player",
            "create Builder [30, 40]",
            "game: -a builder -v builder --playtest -u Builder --era eor --overlay-dat-dir own \
             --nav-cache navigation --world-address 2012-02-master-of-arms --log-file",
            "put +Builder 0xA9B40021 12.000 24.500 94.000",
        ]
    );
    // The rows were only for making it ready.
    let play = std::fs::read_dir(room.folder.0.join("play")).unwrap();
    let there: Vec<_> = play.map(|f| f.unwrap().file_name()).collect();
    assert_eq!(there, [MONTH]);

    let place = Place { cell: 1, ..place };
    room.play.go(place);
    room.play.stop();
    room.until(|s| s.stage == At::Idle);
    assert_eq!(
        room.stage.take(),
        [
            "put +Builder 0x00000001 12.000 24.500 94.000",
            "stop the server",
            "close the game"
        ]
    );
}

#[test]
fn a_character_that_is_as_it_is_wanted_is_left_as_it_was_and_another_is_made_over_it() {
    let room = Room::new();
    let play = |rows, who| {
        let before = room.play.seen().since;
        room.play.play(Room::wanted(rows, who, None));
        room.until(|s| s.stage == At::Playing && s.since != before);
        let done = room.stage.take();
        done.into_iter()
            .filter(|d| !d.starts_with("game") && !d.starts_with("builder"))
            .collect::<Vec<_>>()
    };
    let host = |rows: &str| format!("host {MONTH} {rows}");
    let first = play("one", with(&[30]));
    assert_eq!(first, [&host("one"), "serve", "create Builder [30]"]);
    // The server first, which keeps the character as it is.
    let ends = ["stop the server", "close the game"];
    let again = play("one+", with(&[30]));
    assert_eq!(again, [ends[0], ends[1], &host("one+"), "serve"]);
    // The same things, of which the month says something else by now.
    let again = play("two", with(&[30]));
    let change = "change Builder [30]";
    assert_eq!(again, [ends[0], ends[1], &host("two"), "serve", change]);
    let other = play("two", with(&[50]));
    let change = "change Builder [50]";
    assert_eq!(other, [ends[0], ends[1], &host("two"), "serve", change]);
    // One whose notes were lost.
    let notes = room.folder.0.join("play").join(MONTH).join("who/made.json");
    std::fs::remove_file(notes).unwrap();
    let lost = play("two", with(&[50]));
    assert_eq!(lost, [ends[0], ends[1], &host("two"), "serve", change]);
}

/// The person's own character Dara of the level `level`, given `things`.
fn dara(level: u32, things: &[u32]) -> Who {
    let recipe = Recipe {
        level,
        ..Recipe::default()
    };
    Who {
        level,
        things: things.to_vec(),
        own: Some(Arc::new(Own {
            name: "Dara".into(),
            mark: recipe.hash(),
            recipe,
            heritage: 1,
            goes_on: false,
        })),
        ..Who::default()
    }
}

#[test]
fn an_own_character_goes_on_as_it_was_left_until_it_is_reset() {
    let room = Room::new();
    let month = room.folder.0.join("play").join(MONTH);
    let play = |rows, who, place| {
        let before = room.play.seen().since;
        room.play.play(Room::wanted(rows, who, place));
        let seen = room.until(|s| s.stage == At::Playing && s.since != before);
        let done = room.stage.take().into_iter();
        let done = done.filter(|d| d.contains("Dara") || d.contains("Builder"));
        (seen, done.collect::<Vec<_>>())
    };
    let place = Some(Place {
        cell: 1,
        at: [1.0, 2.0, 3.0],
    });
    let (seen, done) = play("one", dara(30, &[30]), place);
    assert_eq!(done[0], "create Dara [30]");
    assert!(done[1].contains(" -u Dara "), "{done:?}");
    assert_eq!(done[2], "put +Dara 0x00000001 1.000 2.000 3.000");
    assert_eq!(seen.made.unwrap().name, "Dara");
    // Neither what the month says of its things by now nor what its file says makes another of it;
    // what it hasn't got is said.
    let (seen, done) = play("two", dara(31, &[30, 40]), None);
    assert_eq!(done.len(), 1, "{done:?}");
    assert_eq!((seen.left, seen.made.unwrap().level), (vec![40], 30));
    // The one everybody has is another, and neither is in the other's way.
    let (_, done) = play("two", with(&[]), None);
    assert_eq!(done[0], "create Builder []");
    let (_, done) = play("two", dara(31, &[30, 40]), None);
    assert_eq!(done.len(), 1, "{done:?}");
    cast::reset(&month, "Dara").unwrap();
    assert!(cast::made(&month, "Dara").is_none());
    let (seen, done) = play("two", dara(31, &[30, 40]), None);
    assert_eq!(done[0], "change Dara [30, 40]");
    assert_eq!((seen.left, seen.made.unwrap().level), (vec![], 31));
}

#[test]
fn what_a_character_cant_carry_is_left_and_said() {
    let room = Room::new();
    room.play
        .play(Room::wanted("", with(&[60, 30, 50, 5]), None));
    let seen = room.until(|s| s.stage == At::Playing);
    assert_eq!(seen.left, [50]);
    let people = room.stage.people.lock().unwrap();
    assert_eq!(*people, [("Builder".to_owned(), vec![60, 30, 5])]);
}

#[test]
fn the_game_is_opened_again_on_the_server_that_still_runs() {
    let room = Room::new();
    room.play.play(Room::wanted("", Who::default(), None));
    room.until(|s| s.stage == At::Playing);
    room.stage.take();
    room.stage.game.store(false, Ordering::SeqCst);
    room.until(|s| s.stage == At::Left);
    room.play.again();
    room.until(|s| s.stage == At::Playing);
    let done = room.stage.take();
    assert!(done.len() == 1 && done[0].starts_with("game: "), "{done:?}");
    // It is opened again for whoever wants to be somewhere, too.
    room.stage.game.store(false, Ordering::SeqCst);
    room.until(|s| s.stage == At::Left);
    room.play.go(Place {
        cell: 7,
        at: [1.0, 2.0, 3.0],
    });
    let seen = room.until(|s| s.stage == At::Playing);
    assert_eq!(seen.took.len(), 5);
    let done = room.stage.take();
    assert!(done.len() == 2 && done[0].starts_with("game: "), "{done:?}");
    assert_eq!(done[1], "put +Builder 0x00000007 1.000 2.000 3.000");
    // One that ended by itself says what it said last.
    room.stage.server.store(false, Ordering::SeqCst);
    let seen = room.until(|s| matches!(s.stage, At::Failed(_)));
    assert!(matches!(&seen.stage, At::Failed(why) if why.contains("moved")));
    room.play.again();
    let seen = room.until(|s| matches!(&s.stage, At::Failed(why) if !why.contains("moved")));
    assert!(matches!(&seen.stage, At::Failed(why) if why.contains("no game is running")));
}

#[test]
fn a_game_that_broke_off_is_opened_again_once_the_server_has_let_go_of_it() {
    let room = Room::new();
    room.play.play(Room::wanted("", Who::default(), None));
    room.until(|s| s.stage == At::Playing);
    room.stage.take();
    // The server still has the character in the world.
    room.stage.stays.store(u32::MAX, Ordering::SeqCst);
    room.stage.game.store(false, Ordering::SeqCst);
    room.until(|s| s.stage == At::Left);
    room.play.again();
    let seen = room.until(|s| s.stage != At::Left);
    assert_eq!(seen.stage, At::Leaving);
    assert!(room.stage.take().is_empty());
    room.stage.stays.store(0, Ordering::SeqCst);
    room.until(|s| s.stage == At::Playing);
    let done = room.stage.take();
    assert!(done.len() == 1 && done[0].starts_with("game: "), "{done:?}");
    // It can be stopped while that is waited for.
    room.stage.stays.store(u32::MAX, Ordering::SeqCst);
    room.stage.game.store(false, Ordering::SeqCst);
    room.until(|s| s.stage == At::Left);
    room.play.again();
    room.until(|s| s.stage == At::Leaving);
    room.play.stop();
    room.until(|s| s.stage == At::Idle);
    assert_eq!(room.stage.take(), ["stop the server"]);
}

#[test]
fn a_game_that_cant_start_is_told_apart_from_one_that_was_closed() {
    let room = Room::new();
    room.stage.broken.store(true, Ordering::SeqCst);
    room.play.play(Room::wanted("", Who::default(), None));
    let seen = room.until(|s| !s.stage.busy() && s.stage != At::Idle);
    assert_eq!(seen.stage, At::Failed("the game couldn't start".into()));
}

#[test]
fn what_is_missing_is_said_and_nothing_is_started() {
    let room = Room::new();
    let missing = vec!["The capture a is not here.".to_owned()];
    room.stage.missing.lock().unwrap().clone_from(&missing);
    room.play.play(Room::wanted("", Who::default(), None));
    let seen = room.until(|s| !s.stage.busy() && s.stage != At::Idle);
    assert_eq!(seen.stage, At::Missing(missing));
    // What came to nothing isn't through.
    assert_eq!(seen.took.len(), 1);
    assert_eq!(room.stage.take(), [format!("host {MONTH} ")]);
    // Rows that can't be written are said too.
    let mut wanted = Room::wanted("", Who::default(), None);
    wanted.rows = Box::new(|_| Err("the disk is full".into()));
    room.play.play(wanted);
    let seen = room.until(|s| matches!(s.stage, At::Failed(_)));
    assert_eq!(seen.stage, At::Failed("the disk is full".into()));
    assert!(room.stage.take().is_empty());
}

#[test]
fn a_month_is_neither_written_nor_downloaded_without_the_files_of_the_games_interface() {
    let room = Room::new();
    room.stage.no_end_of_retail.store(true, Ordering::SeqCst);
    *room.stage.missing.lock().unwrap() = vec!["The capture a is not here.".to_owned()];
    let mut wanted = Room::wanted("one", Who::default(), None);
    wanted.fetch = true;
    wanted.rows = Box::new(|_| panic!("the month is written"));
    room.play.play(wanted);
    let seen = room.until(|s| !s.stage.busy() && s.stage != At::Idle);
    let why = "The game needs the end-of-retail DAT files for its interface. Download them in the \
               launcher's Library, then play again.";
    assert_eq!((seen.stage, seen.got), (At::Failed(why.into()), 0));
    assert!(room.stage.take().is_empty());
    assert!(!room.folder.0.join("play").exists());
    // Once they are there it is played.
    room.stage.no_end_of_retail.store(false, Ordering::SeqCst);
    let mut wanted = Room::wanted("one", Who::default(), None);
    wanted.fetch = true;
    room.play.play(wanted);
    room.until(|s| s.stage == At::Playing);
}

#[test]
fn what_is_missing_is_downloaded_when_it_may_be_and_how_much_is_told() {
    let room = Room::new();
    let missing = vec!["The capture a is not here.".to_owned()];
    room.stage.missing.lock().unwrap().clone_from(&missing);
    let mut wanted = Room::wanted("", Who::default(), None);
    wanted.fetch = true;
    room.play.play(wanted);
    let seen = room.until(|s| s.stage == At::Playing);
    assert_eq!(seen.got, 5_000_000);
}

#[test]
fn a_month_nobody_waits_for_any_more_is_given_up() {
    let room = Room::new();
    room.stage.slow.store(true, Ordering::SeqCst);
    room.play.play(Room::wanted("one", Who::default(), None));
    room.until(|s| s.stage == At::Making);
    room.play.stop();
    room.until(|s| s.stage == At::Idle);
    assert_eq!(
        room.stage.take(),
        [&format!("host {MONTH} one"), "given up"]
    );
    // Another month takes the place of the one that is being made.
    room.play.play(Room::wanted("two", Who::default(), None));
    room.until(|s| s.stage == At::Making);
    room.play.play(Room::wanted("three", Who::default(), None));
    room.stage.slow.store(false, Ordering::SeqCst);
    room.until(|s| s.stage == At::Playing);
    let done = room.stage.take();
    assert!(done.contains(&format!("host {MONTH} three")), "{done:?}");
    // The editor is closed: the character is logged off first, then the server ends.
    drop(room.play);
    assert_eq!(room.stage.take(), ["leave the game", "stop the server"]);
}

#[test]
fn the_server_ends_at_once_with_the_editor_when_nobody_is_in_the_game() {
    let room = Room::new();
    room.play.play(Room::wanted("one", Who::default(), None));
    room.until(|s| s.stage == At::Playing);
    room.stage.game.store(false, Ordering::SeqCst);
    room.until(|s| s.stage == At::Left);
    room.stage.take();
    drop(room.play);
    assert_eq!(room.stage.take(), ["stop the server"]);
}
