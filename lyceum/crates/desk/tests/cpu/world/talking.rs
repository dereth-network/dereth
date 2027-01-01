//! A talk with a character is tried without the game: what is asked of the month's server, and what
//! is read of its answer. The programs only note what they are asked.

use std::sync::Arc;

use dereth_progression::conversation::{
    Answered, Deed, Ended, Heard, How, Line, QuestChange, Step, Undone, Why,
};
use dereth_progression::order::Item;
use lyceum_desk::{Opening, Page};
use lyceum_play::Stage as At;

use crate::common::plays;
use crate::played::{thanks, Stage};
use crate::small::{
    asking, at, inside, open, open_as, opening, press, put, write, Scratch, Window, FORGED,
    HARVESTED,
};

const GUARD: &str = "thing 5";

/// The workspace open on the world with the guard, in the month of the forge.
fn start(s: &Scratch) -> (Window, Arc<Stage>) {
    write(s);
    asking(s);
    let stage = Arc::new(Stage::default());
    let w = open_as(Opening {
        play: plays(s, &stage),
        ..opening(s)
    });
    (w, stage)
}

/// Shows the page of a talk with the guard.
fn guard(w: &mut Window, month: usize) {
    let room = w.app().room().expect("the world is open");
    let guard = room.picture().view().item(GUARD).expect("the guard");
    at(w, month, &Page::Talk(guard));
}

/// Waits until the last talk was answered, or can't be.
fn over(w: &mut Window) {
    w.wait_for("the answer", |d| {
        let room = d.room();
        room.is_some_and(|r| r.is_done() && r.tried().is_some_and(|t| !t.stage.busy()))
    });
}

/// What the player did in each talk since the last time this was asked.
fn did(stage: &Stage) -> Vec<Vec<Deed>> {
    let all = std::mem::take(&mut *stage.asked.lock().unwrap());
    all.into_iter().map(|a| a.does).collect()
}

fn answers(stage: &Stage, answer: Answered) {
    stage.answers.lock().unwrap().insert(0, Ok(answer));
}

/// The guard's line `action` of the set `set`, by which this is heard.
fn step(deed: usize, set: usize, action: usize, how: How, text: &str) -> Step {
    Step {
        at: 0.0,
        deed,
        line: Some(Line {
            class: 5,
            name: "Guard".into(),
            set: Some(set),
            action,
            category: 1,
            sort: 1,
        }),
        heard: vec![Heard {
            how,
            who: "Guard".into(),
            text: text.into(),
        }],
    }
}

fn answer(steps: Vec<Step>, ended: Ended) -> Answered {
    Answered {
        name: "Guard".into(),
        steps,
        ended,
        ..thanks()
    }
}

fn says(w: &Window, what: &str) -> bool {
    w.names().iter().any(|n| n.contains(what))
}

#[test]
fn a_talk_goes_on_from_the_question_the_character_asks() {
    let s = Scratch::new();
    let (mut w, stage) = start(&s);
    guard(&mut w, FORGED);
    // Nothing is made ready before it is asked for.
    assert!(stage.take().is_empty());
    let asks = || step(0, 0, 0, How::Asks, "Have you a pass?");
    answers(&stage, answer(vec![asks()], Ended::Asked));
    press(&mut w, "Run Test");
    over(&mut w);
    let made = ["host 2001-01-forge ", "serve", "talk with 5"];
    assert_eq!(stage.take(), made);
    assert_eq!(did(&stage), [[Deed::Uses]]);
    assert!(w.has("You: Use Guard") && says(&w, "Yes/No question: Have you a pass?"));
    // The answer is tried at once, on the server that runs.
    let mut yes = answer(
        vec![asks(), step(1, 1, 0, How::Says, "Go on.")],
        Ended::Done,
    );
    yes.quests.push(QuestChange {
        name: "Pass".into(),
        before: None,
        after: Some(1),
    });
    answers(&stage, yes);
    press(&mut w, "Answer Yes");
    over(&mut w);
    assert_eq!(stage.take(), ["talk with 5"]);
    assert_eq!(did(&stage), [[Deed::Uses, Deed::Answers(true)]]);
    assert!(says(&w, "Guard says, “Go on.”") && w.has("Quest Pass completed once"));
    // The set that answered leads to where it is written.
    press(&mut w, "Yes, Pass");
    let page = w.app().room().expect("the world is open").page();
    assert!(matches!(page, Page::Inside(i) if i.field == "talk"));
}

#[test]
fn what_the_player_has_and_has_done_is_offered_as_the_script_asks_for_it() {
    let s = Scratch::new();
    let (mut w, stage) = start(&s);
    guard(&mut w, FORGED);
    put(&mut w, "pass", "2");
    put(&mut w, "Level", "30");
    put(&mut w, "Give", "short axe");
    press(&mut w, "Run Test");
    over(&mut w);
    let asked = stage.asked.lock().unwrap().pop().unwrap();
    assert_eq!(asked.with, 5);
    assert_eq!(asked.player.level, 30);
    assert_eq!(asked.quests.len(), 1, "one that wasn't done isn't said");
    assert_eq!(asked.quests["pass"].times, 2);
    let axe = Item { class: 1, count: 1 };
    assert_eq!(asked.does, [Deed::Uses, Deed::Gives(axe)]);
    // Whatever is chosen from now on is tried at once.
    put(&mut w, "toll", "1");
    over(&mut w);
    let asked = stage.asked.lock().unwrap().pop().unwrap();
    assert_eq!(asked.quests.len(), 2);
}

#[test]
fn a_month_that_was_changed_since_is_made_anew_only_when_that_is_asked_for() {
    let s = Scratch::new();
    let (mut w, stage) = start(&s);
    guard(&mut w, FORGED);
    press(&mut w, "Run Test");
    over(&mut w);
    stage.take();
    crate::small::type_seven(&mut w);
    guard(&mut w, FORGED);
    press(&mut w, "Wait 10 s");
    assert!(stage.take().is_empty());
    press(&mut w, "Run Again with 1 New Change");
    over(&mut w);
    let made = [
        "stop the server",
        "host 2001-01-forge ",
        "serve",
        "talk with 5",
    ];
    assert_eq!(stage.take(), made);
    assert!(stage.rows.lock().unwrap().contains("Damage = 7"));
    // Of another month nothing is said yet.
    guard(&mut w, HARVESTED);
    assert!(w.has("Run Test") && !says(&w, "Thank you."));
}

#[test]
fn what_cant_be_done_or_tried_says_why() {
    let s = Scratch::new();
    let (mut w, stage) = start(&s);
    guard(&mut w, FORGED);
    let mut no = answer(Vec::new(), Ended::Done);
    no.undone.push(Undone {
        deed: 0,
        why: Why::Gone,
    });
    answers(&stage, no);
    press(&mut w, "Run Test");
    over(&mut w);
    assert!(w.has("It's no longer there."));
    let why = "nobody is of the class 5";
    stage.answers.lock().unwrap().push(Err(why.into()));
    press(&mut w, "Kill");
    over(&mut w);
    assert!(w.has("Nobody is of the class 5"));
    press(&mut w, "Try Again");
    over(&mut w);
    let tried = w.app().room().and_then(|r| r.tried().cloned());
    assert_eq!(tried.map(|t| t.stage), Some(At::Idle));
    assert!(says(&w, "Thank you."));
}

#[test]
fn a_script_leads_to_a_talk_where_months_can_be_played() {
    let s = Scratch::new();
    let (mut w, _) = start(&s);
    inside(&mut w, FORGED, GUARD, "talk");
    press(&mut w, "Test Conversation");
    assert!(w.has("Talk to") && w.has("Your actions"));
    inside(&mut w, FORGED, "thing 3", "wares");
    assert!(!w.has("Test Conversation"));
    w.close();
    drop(w);
    let mut w = open(&s);
    inside(&mut w, FORGED, GUARD, "talk");
    assert!(!w.has("Test Conversation"));
}
