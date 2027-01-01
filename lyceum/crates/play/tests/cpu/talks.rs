//! What is asked of the programs when talks are tried, and what is seen of them.

use std::sync::atomic::Ordering;
use std::sync::mpsc::{channel, Receiver};
use std::sync::Arc;
use std::time::Duration;

use dereth_progression::conversation::Deed;
use lyceum_play::play::Stage as At;
use lyceum_play::{Ask, Question, Talk, Tried, Tries, Who};

use crate::common::{thanks, Fakes, Stage};
use crate::course::Folder;

struct Room {
    stage: Arc<Stage>,
    tries: Tries,
    told: Receiver<()>,
    _folder: Folder,
}

fn room() -> Room {
    let (folder, stage) = (Folder::new(), Arc::new(Stage::default()));
    let (tell, told) = channel();
    let programs = Arc::new(Fakes(Arc::clone(&stage)));
    let tell = move || {
        let _ = tell.send(());
    };
    Room {
        stage,
        tries: Tries::new(programs, folder.0.join("tries"), Arc::new(tell)),
        told,
        _folder: folder,
    }
}

/// A talk with the character `with`, in the month as `rows` have it.
fn question(rows: &'static str, mark: u64, with: u32) -> Question {
    Question {
        world: "world.toml".into(),
        month: "2012-02".into(),
        rows: Box::new(move |to| {
            std::fs::create_dir_all(to).map_err(|e| e.to_string())?;
            std::fs::write(to.join("rows.toml"), rows).map_err(|e| e.to_string())
        }),
        artwork: None,
        mark,
        asks: Ask::Talk(Talk {
            with,
            does: vec![Deed::Uses, Deed::Answers(true)],
            who: Who {
                level: 20,
                ..Who::default()
            },
            ..Talk::default()
        }),
        fetch: false,
    }
}

impl Room {
    /// What came of the talk `turn`.
    fn end(&self, turn: u64) -> Tried {
        loop {
            let tried = self.tries.tried();
            if tried.turn == turn && !tried.stage.busy() {
                return tried;
            }
            let told = self.told.recv_timeout(Duration::from_secs(60));
            told.unwrap_or_else(|_| panic!("nothing more was told than {tried:?}"));
        }
    }
}

#[test]
fn a_talk_is_tried_in_the_month_as_it_is_which_is_made_once_as_long_as_it_stays_so() {
    let r = room();
    let tried = r.end(r.tries.ask(question("one", 1, 7)));
    assert_eq!(tried.stage, At::Idle);
    assert_eq!(tried.talk().map(|a| &**a), Some(&thanks()));
    let made = ["host 2012-02 one", "serve", "talk with 7"];
    assert_eq!(r.stage.take(), made);
    let asked = r.stage.asked.lock().unwrap().pop().unwrap();
    assert_eq!(asked.player.level, 20);
    assert_eq!(asked.does, [Deed::Uses, Deed::Answers(true)]);
    // The next is asked of the same server.
    r.end(r.tries.ask(question("one", 1, 8)));
    assert_eq!(r.stage.take(), ["talk with 8"]);
    // One whose server ended is served again, and one that is another now is made anew.
    r.stage.server.store(false, Ordering::SeqCst);
    r.end(r.tries.ask(question("one", 1, 8)));
    assert_eq!(r.stage.take(), ["stop the server", "serve", "talk with 8"]);
    r.end(r.tries.ask(question("two", 2, 8)));
    let anew = [
        "stop the server",
        "host 2012-02 two",
        "serve",
        "talk with 8",
    ];
    assert_eq!(r.stage.take(), anew);
    // It ends with whoever asks.
    let stage = Arc::clone(&r.stage);
    drop(r);
    assert_eq!(stage.take(), ["stop the server"]);
}

#[test]
fn a_talk_that_cant_be_tried_says_why_and_the_next_can_be() {
    let r = room();
    let missing = vec!["The capture a is not here.".to_owned()];
    r.stage.missing.lock().unwrap().clone_from(&missing);
    let tried = r.end(r.tries.ask(question("one", 1, 7)));
    assert_eq!(tried.stage, At::Missing(missing));
    let may = Question {
        fetch: true,
        ..question("one", 1, 7)
    };
    let why = "there is nobody of the class 7";
    r.stage.answers.lock().unwrap().push(Err(why.into()));
    let tried = r.end(r.tries.ask(may));
    assert_eq!(tried.stage, At::Failed(why.into()));
    assert!(tried.answer.is_none());
    r.stage.take();
    let tried = r.end(r.tries.ask(question("one", 1, 7)));
    assert!(tried.answer.is_some());
    assert_eq!(r.stage.take(), ["talk with 7"]);
}

#[test]
fn of_the_talks_that_wait_only_the_last_is_tried() {
    let r = room();
    r.stage.slow.store(true, Ordering::SeqCst);
    r.tries.ask(question("one", 1, 1));
    while !matches!(r.tries.tried().stage, At::Making) {
        r.told.recv_timeout(Duration::from_secs(60)).unwrap();
    }
    r.tries.ask(question("two", 2, 2));
    let last = r.tries.ask(question("three", 3, 3));
    r.stage.slow.store(false, Ordering::SeqCst);
    r.end(last);
    let done = r.stage.take();
    let of = |what: &str| done.iter().filter(|d| d.starts_with(what)).count();
    assert_eq!(of("talk with"), 1, "{done:?}");
    assert_eq!(done.last().unwrap(), "talk with 3");
}
