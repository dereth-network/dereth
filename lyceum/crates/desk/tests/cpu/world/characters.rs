//! A person's own test characters: made, chosen, changed, deleted and reset on the page a month is
//! played from. The programs only note what they are asked.

use std::sync::Arc;

use egui::accesskit::Role;
use egui::{vec2, Key};
use lyceum_desk::{Opening, Page};
use lyceum_play::cast::members;
use lyceum_play::{Recipe, Stage as At};
use lyceum_window::At as On;

use crate::common::plays;
use crate::played::Stage;
use crate::small::{at, open_as, opening, press, put, rest, write, Scratch, Window, FORGED};

fn with(s: &Scratch, stage: &Arc<Stage>) -> Opening {
    Opening {
        play: plays(s, stage),
        ..opening(s)
    }
}

/// The page the month of the forge is played from.
fn start(s: &Scratch) -> (Window, Arc<Stage>) {
    write(s);
    let stage = Arc::new(Stage::default());
    let mut w = open_as(with(s, &stage));
    at(&mut w, FORGED, &Page::Play);
    (w, stage)
}

/// The person's own characters, as their files have them.
fn kept(s: &Scratch) -> Vec<(String, Recipe)> {
    let all = members(&s.path().join("characters")).into_iter();
    all.map(|m| (m.name, m.recipe.expect("a recipe"))).collect()
}

fn until(w: &mut Window, is: impl Fn(&At) -> bool) {
    w.wait_for("the game", |d| {
        let room = d.room();
        room.is_some_and(|r| r.is_done() && r.played().is_some_and(|p| is(&p.stage)))
    });
}

fn plays_it(w: &mut Window, button: &str) {
    press(w, button);
    until(w, |s| *s == At::Playing);
}

/// What was done to characters since this was asked last.
fn done(stage: &Stage) -> Vec<String> {
    let all = stage.take().into_iter();
    all.filter(|l| l.starts_with("create") || l.starts_with("change"))
        .collect()
}

/// Scrolls the page to its end with the pointer over `name`.
fn down(w: &mut Window, name: &str) {
    w.move_to(name).wheel(vec2(0.0, -200.0));
    rest(w);
}

fn says(w: &Window, what: &str) -> bool {
    w.names().iter().any(|n| n.contains(what))
}

#[test]
fn who_makes_none_has_the_one_everybody_has() {
    let s = Scratch::new();
    let (mut w, stage) = start(&s);
    assert!(w.has("Builder") && !w.has("Reset…") && !w.has("More"));
    plays_it(&mut w, "Play January 2001");
    assert_eq!(done(&stage), ["create Builder []"]);
    assert!(!s.path().join("characters").exists());
}

#[test]
fn the_one_everybody_has_is_reset_too_and_gets_what_it_lost_again() {
    let s = Scratch::new();
    let (mut w, stage) = start(&s);
    // Nothing is said of changes of which there are none.
    assert!(!says(&w, "changed anything"), "{:?}", w.names());
    plays_it(&mut w, "Play January 2001");
    assert_eq!(done(&stage), ["create Builder []"]);
    press(&mut w, "Reset…");
    press(&mut w, "Cancel");
    assert!(done(&stage).is_empty() && !says(&w, "This can't be undone."));
    press(&mut w, "Reset…");
    assert!(says(&w, "Reset Builder in January 2001?"));
    press(&mut w, "Reset Builder");
    w.wait_for("another", |_| {
        let all = stage.done.lock().unwrap();
        all.iter().any(|l| l.starts_with("change"))
    });
    until(&mut w, |s| *s == At::Playing);
    assert_eq!(done(&stage), ["change Builder []"]);
    press(&mut w, "Stop");
    press(&mut w, "Reset…");
    press(&mut w, "Reset Builder");
    assert!(says(
        &w,
        "Builder starts over the next time you play January 2001."
    ));
    plays_it(&mut w, "Play January 2001");
    assert_eq!(done(&stage), ["change Builder []"]);
}

#[test]
fn a_character_is_made_played_and_goes_on_until_it_is_reset() {
    let s = Scratch::new();
    let (mut w, stage) = start(&s);
    put(&mut w, "New character", "Dara");
    put(&mut w, "Level", "80");
    assert_eq!(kept(&s)[0].0, "Dara");
    assert_eq!(kept(&s)[0].1.level, 80);
    assert!(says(
        &w,
        "Dara is created when you first play January 2001."
    ));
    plays_it(&mut w, "Play January 2001");
    assert_eq!(done(&stage), ["create Dara []"]);
    assert!(says(&w, "Your character: Dara, Melee"));
    assert!(says(
        &w,
        "Dara continues where you left off in January 2001."
    ));
    // Changed, it still goes on as it is: there is nothing to start again for.
    put(&mut w, "Level", "90");
    assert!(says(&w, "Reset Dara to use what you changed here."));
    assert!(!says(&w, "Restart"));
    press(&mut w, "Stop");
    plays_it(&mut w, "Play January 2001");
    assert!(done(&stage).is_empty());
    // A press alone resets nothing.
    press(&mut w, "Reset…");
    assert!(says(&w, "This can't be undone."));
    press(&mut w, "Cancel");
    assert!(done(&stage).is_empty() && !says(&w, "This can't be undone."));
    press(&mut w, "Reset…");
    press(&mut w, "Reset Dara");
    w.wait_for("another", |_| {
        let all = stage.done.lock().unwrap();
        all.iter().any(|l| l.starts_with("change"))
    });
    until(&mut w, |s| *s == At::Playing);
    assert_eq!(done(&stage), ["change Dara []"]);
    // While it isn't played it is made anew the next time.
    press(&mut w, "Stop");
    press(&mut w, "Reset…");
    press(&mut w, "Reset Dara");
    assert!(says(
        &w,
        "Dara starts over the next time you play January 2001."
    ));
    assert!(done(&stage).is_empty());
    plays_it(&mut w, "Play January 2001");
    assert_eq!(done(&stage), ["change Dara []"]);
}

#[test]
fn the_one_that_is_chosen_is_played_and_is_still_chosen_in_the_next_window() {
    let s = Scratch::new();
    let (mut w, stage) = start(&s);
    put(&mut w, "New character", "Dara");
    put(&mut w, "New character", "Test Archer");
    assert_eq!(kept(&s).len(), 2);
    w.click(On::role(Role::Button, "Dara"));
    rest(&mut w);
    assert!(says(&w, "Dara is created when"));
    w.close();
    drop(w);
    let mut w = open_as(with(&s, &stage));
    at(&mut w, FORGED, &Page::Play);
    assert!(says(&w, "Dara is created when"));
    w.click(On::role(Role::Button, "Builder"));
    rest(&mut w);
    plays_it(&mut w, "Play January 2001");
    assert_eq!(done(&stage), ["create Builder []"]);
    w.click(On::role(Role::Button, "Dara"));
    rest(&mut w);
    plays_it(&mut w, "Restart with New Settings");
    assert_eq!(done(&stage), ["create Dara []"]);
}

#[test]
fn one_that_is_deleted_can_be_put_back_and_names_that_cant_be_are_said() {
    let s = Scratch::new();
    let (mut w, _) = start(&s);
    put(&mut w, "New character", "Dara");
    put(&mut w, "Level", "80");
    press(&mut w, "Delete");
    assert!(kept(&s).is_empty() && says(&w, "Dara was deleted.") && !w.has("More"));
    press(&mut w, "Restore");
    assert_eq!(kept(&s)[0].1.level, 80);
    assert!(says(&w, "Dara is created when") && !says(&w, "was deleted"));
    for name in ["builder", "dara", "X1"] {
        put(&mut w, "New character", name);
        assert_eq!(kept(&s).len(), 1, "{name}");
        w.key(Key::Escape);
        rest(&mut w);
    }
    // One whose file can't be read is said, and the other is played.
    s.put("characters/Dara.toml", "level = \"high\"\n");
    at(&mut w, FORGED, &Page::Month);
    at(&mut w, FORGED, &Page::Play);
    assert!(says(&w, "Dara can't be opened") && says(&w, "Builder is played instead."));
}

#[test]
fn the_rest_of_a_character_is_under_more() {
    let s = Scratch::new();
    let (mut w, _) = start(&s);
    put(&mut w, "New character", "Dara");
    assert!(!w.has("Skills") && !w.has("Finished quests"));
    press(&mut w, "More");
    assert!(w.has("Skills") && w.has("Finished quests"));
    down(&mut w, "Skills");
    press(&mut w, "Add a Skill…");
    w.type_text("Magic Def").key(Key::Enter);
    rest(&mut w);
    let recipe = |s: &Scratch| kept(s)[0].1.clone();
    let trained = recipe(&s).trained.expect("skills of its own");
    assert_eq!(trained.last().unwrap(), "MagicDefense");
    assert!(w.has("Magic Defense"));
    press(&mut w, "Use the Profession's");
    assert!(recipe(&s).plan_is_archetypes());
    // This world has none of the things augmentations are bought with.
    assert!(!w.has("Augmentations") && !w.has("Titles"));
    press(&mut w, "Less");
    assert!(!w.has("Skills"));
}
