//! The month a person works in is played, as it is with their changes: what is asked of the
//! programs for it, what comes along, and what is seen of it meanwhile. The programs only note what
//! they are asked.

use std::sync::atomic::Ordering;
use std::sync::Arc;

use egui::accesskit::Role;
use egui::{Key, Modifiers};
use lyceum_desk::{Opening, Page};
use lyceum_play::Stage as At;
use lyceum_window::At as On;

use crate::common::plays;
use crate::played::Stage;
use crate::small::{
    at, open, open_as, opening, press, put, rest, seven, type_seven, write, Scratch, Window,
    FORGED, HARVESTED,
};

/// Two things a character can carry, but not both; one that stays where it is; and where people
/// and things stand: the smith at one place, the thief at three, two of them close to each other.
const MORE: &str = r#"
[[thing]]
class = 60
type = "Blade"
string.Name = "Heavy Anvil"
int.ItemType = 1
[[thing]]
class = 61
type = "Blade"
string.Name = "Heavier Anvil"
int.EncumbranceVal = 900
[[thing]]
class = 62
type = "Blade"
string.Name = "Old Well"
int.ItemType = 128
bool.Stuck = true
[[thing]]
class = 63
type = "Smith"
string.Name = "Sly Thief"
int.ItemType = 16
[[thing]]
class = 64
type = "Smith"
string.Name = "Nobody"
int.ItemType = 16
[[spot]]
guid = 2
cell = 0x7F7F0001
class = 3
at = [12.0, 24.5, 6.0]
[[spot]]
guid = 3
cell = 0x7F7F0009
class = 63
at = [30.0, 10.0, 6.0]
[[spot]]
guid = 4
cell = 0x7F7F0002
class = 63
at = [12.0, 34.0, 6.0]
[[spot]]
guid = 5
cell = 0x80800001
class = 63
at = [1.0, 2.0, 3.0]
"#;

/// The small world with more in it, whose blades can be carried and whose smith can't.
fn world(s: &Scratch) {
    write(s);
    s.put("small/base/more.toml", MORE);
    let rows = s.path().join("small/base/rows.toml");
    let text = std::fs::read_to_string(&rows).expect("the world's rows");
    let text = text
        .replace("int.WeaponSkill", "int.ItemType = 1\nint.WeaponSkill")
        .replace("bool.Attackable", "int.ItemType = 16\nbool.Attackable");
    s.put("small/base/rows.toml", &text);
}

/// How the world in `s` is opened, to be played with the programs of `stage`.
fn with(s: &Scratch, stage: &Arc<Stage>) -> Opening {
    Opening {
        play: plays(s, stage),
        ..opening(s)
    }
}

/// The workspace open on it, in the month of the forge.
fn start(s: &Scratch) -> (Window, Arc<Stage>) {
    world(s);
    let stage = Arc::new(Stage::default());
    let mut w = open_as(with(s, &stage));
    at(&mut w, FORGED, &Page::Month);
    (w, stage)
}

fn stage(w: &Window) -> At {
    let room = w.app().room().expect("the world is open");
    room.played().expect("months can be played").stage.clone()
}

/// Waits until it is so far.
fn until(w: &mut Window, is: impl Fn(&At) -> bool) {
    w.wait_for("the game", |d| {
        let room = d.room();
        room.is_some_and(|r| r.is_done() && r.played().is_some_and(|p| is(&p.stage)))
    });
}

/// Plays the month, and waits until it is.
fn play(w: &mut Window) {
    w.key_with(Modifiers::COMMAND, Key::P);
    until(w, |s| *s == At::Playing);
}

/// Shows `item` at the right.
fn choose(w: &mut Window, item: &str) {
    let room = w.app_mut().room_mut().expect("the world is open");
    let item = room.picture().view().item(item).expect("a thing");
    room.choose(item);
    rest(w);
}

/// Has the chosen thing seen in the game.
fn see(w: &mut Window) {
    w.key_with(Modifiers::COMMAND | Modifiers::SHIFT, Key::P);
    rest(w);
}

/// What the character was given when it was made or changed last.
fn given(stage: &Stage) -> Vec<u32> {
    let people = stage.people.lock().unwrap();
    people.first().map(|p| p.1.clone()).unwrap_or_default()
}

/// Only what was done to the character and the game, not how the month was made ready.
fn done(stage: &Stage) -> Vec<String> {
    let all = stage.take().into_iter();
    all.filter(|l| !l.starts_with("host") && l != "serve" && !l.contains(" is "))
        .collect()
}

fn says(w: &Window, what: &str) -> bool {
    w.names().iter().any(|n| n.contains(what))
}

/// Whether the window says that something isn't in the month as it is played.
fn is_behind(w: &Window) -> bool {
    let says = |n: &String| n.starts_with("Playing") && n.ends_with("not included");
    w.names().iter().any(says)
}

#[test]
fn one_press_plays_the_month_with_what_was_changed_in_it() {
    let s = Scratch::new();
    let (mut w, stage) = start(&s);
    type_seven(&mut w);
    stage.take();
    w.click(On::role(Role::Button, "Play"));
    until(&mut w, |s| *s == At::Playing);
    let took = stage.take();
    assert_eq!(took[..2], ["host 2001-01-forge ", "serve"]);
    assert_eq!(took[3], "create Builder [1]");
    assert!(took[4].starts_with("game: "), "{took:?}");
    // All of the month was written down, the change in it and what the month did itself.
    let rows = stage.rows.lock().unwrap().clone();
    for part in ["Damage = 7", "Damage = 14", "Ada the Smith"] {
        assert!(rows.contains(part), "{part}");
    }
    assert!(!rows.contains("Damage = 6"));
    // It is seen on its page, and in the window's first line from anywhere.
    assert!(w.has("Play January 2001") && says(&w, "Your character: Builder, Melee"));
    assert_eq!(w.all("Playing January 2001").len(), 2);
    at(&mut w, HARVESTED, &Page::Month);
    press(&mut w, "Playing January 2001");
    assert!(w.has("Play February 2001 Instead"));
}

#[test]
fn what_was_made_or_changed_comes_along_when_it_can_be_carried() {
    let s = Scratch::new();
    let (mut w, stage) = start(&s);
    type_seven(&mut w);
    // A copy of the sword is made, and the smith changed, whom nobody can carry.
    choose(&mut w, "thing 2");
    w.key_with(Modifiers::COMMAND | Modifiers::SHIFT, Key::D);
    rest(&mut w);
    choose(&mut w, "thing 3");
    put(&mut w, "String: Name", "Ida the Smith");
    choose(&mut w, "thing 4");
    at(&mut w, FORGED, &Page::Play);
    assert!(says(&w, "It includes the 3 changes you made."));
    assert!(w.has("2 items") && !w.has("Ida the Smith"));
    // What was made comes first.
    let line = |w: &Window, name: &str| w.find(name).expect("a line for it").min.y;
    assert!(line(&w, "Long Sword") < line(&w, "Short Axe"));
    play(&mut w);
    assert_eq!(given(&stage), [1]);
    assert!(says(&w, "Couldn't add to your inventory: Long Sword"));
    // One of them is left here.
    press(&mut w, "Short Axe");
    assert!(w.has("1 item"));
    press(&mut w, "Restart with New Settings");
    until(&mut w, |s| *s == At::Playing);
    assert!(given(&stage).is_empty());
    // In the month after, neither was made nor changed.
    at(&mut w, HARVESTED, &Page::Play);
    assert!(says(&w, "are included automatically"));
}

#[test]
fn something_else_is_taken_along_and_seen_in_the_game() {
    let s = Scratch::new();
    let (mut w, stage) = start(&s);
    at(&mut w, FORGED, &Page::list("damage = 9"));
    w.right_click("Name, row 1");
    press(&mut w, "Add to Starting Inventory");
    choose(&mut w, "thing 2");
    assert!(says(&w, "Long Sword added to the starting inventory."));
    play(&mut w);
    assert_eq!(given(&stage), [2]);
    // It is along already: nothing is made again for it.
    stage.take();
    see(&mut w);
    assert!(stage.take().is_empty());
    choose(&mut w, "thing 1");
    see(&mut w);
    until(&mut w, |s| *s == At::Playing);
    assert_eq!(given(&stage), [1, 2]);
    // What isn't left behind is along in the next window too.
    at(&mut w, FORGED, &Page::Play);
    press(&mut w, "Long Sword");
    w.close();
    drop(w);
    let mut w = open_as(with(&s, &stage));
    at(&mut w, FORGED, &Page::Play);
    assert!(w.has("Short Axe") && !w.has("Long Sword"));
}

#[test]
fn what_stands_somewhere_is_seen_there() {
    let s = Scratch::new();
    let (mut w, stage) = start(&s);
    choose(&mut w, "spot 0x0002");
    press(&mut w, "View in Game");
    until(&mut w, |s| *s == At::Playing);
    let at_the_smith = "put +Builder 0x7F7F0001 12.000 24.500 6.000";
    assert_eq!(done(&stage).last().unwrap(), at_the_smith);
    // Made again it goes on there.
    type_seven(&mut w);
    at(&mut w, FORGED, &Page::Play);
    stage.take();
    press(&mut w, "Restart with 1 New Change");
    until(&mut w, |s| *s == At::Playing);
    assert_eq!(done(&stage).last().unwrap(), at_the_smith);
    stage.take();
    choose(&mut w, "spot 0x0002");
    // It is played already: the character only goes there.
    stage.note("then");
    see(&mut w);
    w.wait_for("the way", |_| stage.done.lock().unwrap().len() > 1);
    assert_eq!(stage.take(), ["then", at_the_smith]);
    // Of a class that stands in several places one is chosen; two that are close are one place.
    choose(&mut w, "thing 63");
    see(&mut w);
    let one = w
        .names()
        .into_iter()
        .find(|n| n.ends_with("· 2 placements"));
    let one = one.expect("a place of two");
    w.click(one.as_str());
    rest(&mut w);
    w.wait_for("the way", |_| !stage.done.lock().unwrap().is_empty());
    assert_eq!(
        stage.take(),
        ["put +Builder 0x7F7F0009 30.000 10.000 6.000"]
    );
    choose(&mut w, "thing 64");
    see(&mut w);
    assert!(says(&w, "Nobody isn't placed anywhere in January 2001."));
    assert!(stage.take().is_empty());
    // That is no longer said when it is something else that is to be seen.
    choose(&mut w, "spot 0x0002");
    see(&mut w);
    w.wait_for("the way", |_| !stage.done.lock().unwrap().is_empty());
    assert!(!says(&w, "isn't placed anywhere"));
    // Nor when something changed: it may be placed now.
    choose(&mut w, "thing 64");
    see(&mut w);
    assert!(says(&w, "Nobody isn't placed anywhere in January 2001."));
    put(&mut w, "String: Name", "Somebody");
    assert!(!says(&w, "isn't placed anywhere"), "{:?}", w.names());
}

#[test]
fn what_changed_since_is_counted_and_made_again() {
    let s = Scratch::new();
    let (mut w, stage) = start(&s);
    play(&mut w);
    assert!(!says(&w, "Restart"));
    type_seven(&mut w);
    assert!(w.has("Playing January 2001, 1 change not included"));
    choose(&mut w, "thing 3");
    put(&mut w, "String: Name", "Ida the Smith");
    // A change in a later month is nothing to this one.
    at(&mut w, HARVESTED, &Page::list("damage = 9"));
    w.click("Damage, row 1").type_text("20").key(Key::Enter);
    rest(&mut w);
    at(&mut w, FORGED, &Page::Play);
    assert!(says(&w, "1 change in later months is not included."));
    stage.take();
    press(&mut w, "Restart with 2 New Changes");
    until(&mut w, |s| *s == At::Playing);
    let took = stage.take();
    assert_eq!(took[..2], ["stop the server", "close the game"]);
    assert!(stage.rows.lock().unwrap().contains("Ida the Smith"));
    assert!(!is_behind(&w));
    // Taken back it is another month again.
    w.key_with(Modifiers::COMMAND, Key::Z);
    rest(&mut w);
    w.key_with(Modifiers::COMMAND, Key::Z);
    rest(&mut w);
    assert!(says(&w, "Restart with 1 New Change"));
}

#[test]
fn what_is_carried_already_says_how_to_have_it_again_when_it_was_lost() {
    let s = Scratch::new();
    let (mut w, _stage) = start(&s);
    choose(&mut w, "thing 60");
    see(&mut w);
    until(&mut w, |s| *s == At::Playing);
    see(&mut w);
    let why = "already in your inventory. If you lost it, reset your character on the Play page.";
    assert!(says(&w, why), "{:?}", w.names());
}

#[test]
fn what_the_character_cant_have_is_told_by_its_name() {
    let s = Scratch::new();
    let (mut w, stage) = start(&s);
    for item in ["thing 61", "thing 60"] {
        choose(&mut w, item);
        see(&mut w);
    }
    until(&mut w, |s| *s == At::Playing);
    press(&mut w, "Playing January 2001");
    assert_eq!(given(&stage), [60]);
    assert!(says(&w, "Couldn't add to your inventory: Heavier Anvil"));
}

#[test]
fn files_that_are_missing_are_named_and_downloaded_only_when_that_is_asked_for() {
    let s = Scratch::new();
    let (mut w, stage) = start(&s);
    *stage.missing.lock().unwrap() = vec!["The capture of January isn't here.".into()];
    choose(&mut w, "spot 0x0002");
    see(&mut w);
    until(&mut w, |s| matches!(s, At::Missing(_)));
    press(&mut w, "Missing files");
    assert!(w.has("The capture of January isn't here."));
    assert!(says(&w, "They can be downloaded") && !w.has("Play January 2001 Again"));
    // One may have put them there oneself.
    stage.take();
    press(&mut w, "Check Again");
    until(&mut w, |s| matches!(s, At::Missing(_)));
    assert_eq!(stage.take(), ["host 2001-01-forge "]);
    press(&mut w, "Download and Play");
    until(&mut w, |s| *s == At::Playing);
    // Where they were to be is still known.
    assert_eq!(
        done(&stage).last().unwrap(),
        "put +Builder 0x7F7F0001 12.000 24.500 6.000"
    );
}

#[test]
fn a_month_that_cant_be_played_says_why_and_where_more_is_said() {
    let s = Scratch::new();
    let (mut w, stage) = start(&s);
    play(&mut w);
    stage.server.store(false, Ordering::SeqCst);
    until(&mut w, |s| matches!(s, At::Failed(_)));
    assert_eq!(w.all("Couldn't play January 2001").len(), 2);
    assert!(w.has("Details are in server.log."));
    press(&mut w, "Show in Folder");
    assert!(s.path().join("played/2001-01-forge/server.shown").is_file());
    press(&mut w, "Play January 2001 Again");
    until(&mut w, |s| *s == At::Playing);
}

#[test]
fn it_is_stopped_at_any_time_and_the_game_opened_again_when_it_was_closed() {
    let s = Scratch::new();
    let (mut w, stage) = start(&s);
    stage.slow.store(true, Ordering::SeqCst);
    w.key_with(Modifiers::COMMAND, Key::P);
    until(&mut w, |s| *s == At::Making);
    assert!(w.has("Preparing January 2001") && w.has("Preparing game files"));
    press(&mut w, "Stop");
    assert_eq!(super::playing::stage(&w), At::Idle);
    assert!(!w.has("Preparing January 2001"));
    stage.slow.store(false, Ordering::SeqCst);
    play(&mut w);
    stage.take();
    stage.game.store(false, Ordering::SeqCst);
    until(&mut w, |s| *s == At::Left);
    assert_eq!(w.all("Game closed").len(), 2);
    press(&mut w, "Reopen Game");
    until(&mut w, |s| *s == At::Playing);
    let took = stage.take();
    assert!(took.len() == 1 && took[0].starts_with("game: "), "{took:?}");
    press(&mut w, "Stop");
    w.wait_for("the end", |_| stage.done.lock().unwrap().len() == 2);
    assert_eq!(stage.take(), ["stop the server", "close the game"]);
}

#[test]
fn a_small_window_has_all_of_the_page() {
    let s = Scratch::new();
    let (mut w, _stage) = start(&s);
    w.resize([1100, 900], 1.0);
    play(&mut w);
    let (stop, beside) = (w.all("Stop")[0], w.all("Find Content")[0]);
    assert!(stop.max.x < beside.min.x, "{stop:?} {beside:?}");
}

#[test]
fn a_game_that_broke_off_is_waited_for_before_it_is_opened_again() {
    let s = Scratch::new();
    let (mut w, stage) = start(&s);
    play(&mut w);
    stage.take();
    stage.stays.store(u32::MAX, Ordering::SeqCst);
    stage.game.store(false, Ordering::SeqCst);
    until(&mut w, |s| *s == At::Left);
    press(&mut w, "Reopen Game");
    until(&mut w, |s| *s == At::Leaving);
    let waits = |n: &String| n.starts_with("Waiting for the last game to close");
    let said = w.names().into_iter().filter(waits).count();
    assert_eq!(said, 2, "{:?}", w.names());
    assert!(stage.take().is_empty());
    stage.stays.store(0, Ordering::SeqCst);
    until(&mut w, |s| *s == At::Playing);
    let took = stage.take();
    assert!(took.len() == 1 && took[0].starts_with("game: "), "{took:?}");
}

#[test]
fn what_is_played_goes_on_while_another_piece_of_work_is_open() {
    let s = Scratch::new();
    let (mut w, stage) = start(&s);
    seven(&mut w);
    play(&mut w);
    stage.take();
    press(&mut w, "New Change Set");
    at(&mut w, FORGED, &Page::Play);
    assert!(w.has("Playing January 2001") && w.has("Play January 2001 Instead"));
    assert!(stage.take().is_empty());
    // Back at the one it is of, nothing has changed since.
    press(&mut w, "1 change in January 2001");
    at(&mut w, FORGED, &Page::Play);
    assert!(!says(&w, "Instead") && !is_behind(&w));
    // Closed, the game ends and then the month's world.
    w.close();
    assert!(w.is_closed());
    assert!(stage.take().is_empty());
    drop(w);
    assert_eq!(stage.take(), ["leave the game", "stop the server"]);
}

#[test]
fn who_plays_is_kept_between_starts() {
    let s = Scratch::new();
    let (mut w, stage) = start(&s);
    at(&mut w, FORGED, &Page::Play);
    put(&mut w, "Level", "80");
    press(&mut w, "Ignored by monsters");
    w.click("Profession").type_text("War Mage").key(Key::Enter);
    rest(&mut w);
    w.close();
    drop(w);
    let mut w = open_as(with(&s, &stage));
    assert_eq!(w.app().room().unwrap().page(), Page::Play);
    play(&mut w);
    assert!(
        says(&w, "Your character: Builder, War Mage"),
        "{:?}",
        w.names()
    );
    assert!(says(&w, "level 80, no aggro."));
}

#[test]
fn a_window_without_programs_says_nothing_of_playing() {
    let s = Scratch::new();
    world(&s);
    let mut w = open(&s);
    w.key_with(Modifiers::COMMAND, Key::P);
    at(&mut w, FORGED, &Page::list("damage = 9"));
    w.right_click("Name, row 1");
    rest(&mut w);
    let of = ["Play", "View in Game", "Add to Starting Inventory"];
    assert!(of.iter().all(|n| !w.has(n)), "{:?}", w.names());
    assert!(w.app().room().unwrap().played().is_none());
}

#[test]
fn nothing_is_drawn_while_the_game_goes_on() {
    let s = Scratch::new();
    let (mut w, _stage) = start(&s);
    play(&mut w);
    w.wait(20.0);
    let before = w.counts().run;
    w.wait(20.0);
    assert_eq!(w.counts().run, before);
}
