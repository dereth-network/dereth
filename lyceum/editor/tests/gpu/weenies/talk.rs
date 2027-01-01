//! Behaviour: none (tooling: Lyceum's weenie editor over the retail dats)
//! A talk with a weenie is tried over its emotes: without the editor's world it says what it needs;
//! with it, the server says what the weenie answers as the pack has it by now, a question is
//! answered by its buttons, and each set that ran is a link to it.
//! Fixture: the sample world's guide, whose greeting is changed; a 1600 by 1000 window.

use lyceum_editor::app::{EditorApp, Tab};
use lyceum_foundry::edit::Weenie;

use crate::world::dungeon::keep;
use crate::{click, editor_with, gpu_lock, sample};

/// A click on the fold's button `what`, and a frame for what it did.
fn press(ed: &mut EditorApp, what: &str) {
    let r = ed.trying.button(what);
    let r = r.unwrap_or_else(|| panic!("{what} drawn: {:?}", ed.trying.buttons));
    click(ed, (r.center().x, r.center().y));
    ed.frame();
}

/// Frames until `done`: the count only guards against a hang.
fn until(ed: &mut EditorApp, done: impl Fn(&EditorApp) -> bool) {
    let mut frames = 0;
    while !done(ed) {
        ed.frame();
        frames += 1;
        assert!(frames < 100_000, "it never came");
    }
}

/// `w`'s emotes in the weenie editor, with the fold a talk is tried in open.
fn open(ed: &mut EditorApp, w: &Weenie) {
    ed.show_tab(Tab::Editor);
    ed.edit_weenie(w, Some("emote:0".into()));
    // Its rows are read, and the page is where it was asked to be.
    until(ed, |ed| ed.trying.is_with(w));
    for _ in 0..4 {
        ed.frame();
    }
    if ed.trying.button("try").is_none() {
        press(ed, "title");
        // It slides open.
        until(ed, |ed| ed.trying.button("try").is_some());
    }
}

#[test]
fn without_the_editors_world_a_talk_says_what_it_needs() {
    let _g = gpu_lock();
    let (_dir, world) = sample("talk-needs-live");
    let mut ed = editor_with(&world, &["--size", "1600x1000"]);
    let guide = Weenie::Symbol("holtburg:guide".into());
    open(&mut ed, &guide);
    press(&mut ed, "try");
    assert!(ed.trying.answer.is_none());
    assert_eq!(ed.try_talk(&guide).unwrap_err(), "Turn on Live to try it.");
    keep(&mut ed, "talk", "01-needs-live.png");
}

/// The guide says what it says by now, and a server's own weenie, a ley line, asks before it takes
/// the inert mucor a player carries.
#[cfg(feature = "live-server-tests")]
#[test]
fn the_editors_world_answers_a_talk_as_the_weenie_is_by_now() {
    use dereth_progression::conversation::{Answered, Deed, Ended, How};
    use dereth_progression::order::Item;
    use lyceum_editor::app::FormEdit;
    use std::path::PathBuf;

    const LEY_LINE: Weenie = Weenie::Class(34952);
    const INERT: u32 = 34967;
    const ENHANCED: u32 = 34968;

    let told = |a: &Answered| -> Vec<String> {
        let heard = a.steps.iter().flat_map(|s| &s.heard);
        let heard = heard.filter(|h| h.how == How::Tells);
        heard.map(|h| h.text.clone()).collect()
    };
    /// Frames until what is chosen has been asked and answered.
    fn settle(ed: &mut EditorApp) -> Answered {
        for _ in 0..3 {
            ed.frame();
        }
        let answer = ed.wait_talk().unwrap();
        for _ in 0..3 {
            ed.frame();
        }
        answer
    }

    let _g = gpu_lock();
    let (_dir, world) = sample("live-talk");
    let server = std::env::var_os("EMPYREAN_SERVER_BIN").expect("EMPYREAN_SERVER_BIN");
    let sql = std::env::var_os("EMPYREAN_WORLD_SQL").expect("EMPYREAN_WORLD_SQL");
    let programs = PathBuf::from(server);
    let programs = programs.parent().unwrap().to_str().unwrap();
    let args = ["--empyrean", programs, "--weenies", sql.to_str().unwrap()];
    let mut ed = editor_with(&world, &[&args[..], &["--size", "1600x1000"]].concat());
    ed.wait_for_names().unwrap();
    ed.set_live(true).unwrap();
    ed.wait_live().unwrap();

    let guide = Weenie::Symbol("holtburg:guide".into());
    open(&mut ed, &guide);
    press(&mut ed, "try");
    let first = told(&settle(&mut ed));
    assert!(first[0].starts_with("Welcome!"), "{first:?}");
    ed.form_edit(
        &guide,
        &FormEdit::Action {
            set: 0,
            action: 0,
            column: "message".into(),
            value: "Good day.".into(),
        },
    )
    .unwrap();
    ed.frame();
    assert!(ed.trying.button("set:0").is_none(), "the set has changed");
    press(&mut ed, "try");
    assert_eq!(told(&settle(&mut ed)), ["Good day."]);
    assert!(ed.trying.button("set:0").is_some());
    keep(&mut ed, "talk", "02-guide.png");

    open(&mut ed, &LEY_LINE);
    ed.trying.carries = vec![Item {
        class: INERT,
        count: 1,
    }];
    press(&mut ed, "try");
    let a = settle(&mut ed);
    keep(&mut ed, "talk", "03-asked.png");
    assert_eq!(a.ended, Ended::Asked, "{a:?}");
    // The answer is tried at once.
    press(&mut ed, "answer:true");
    let a = settle(&mut ed);
    assert_eq!(ed.trying.does, [Deed::Uses, Deed::Answers(true)]);
    let changes: Vec<_> = a.items.iter().map(|i| (i.class, i.change)).collect();
    assert_eq!(changes, [(INERT, -1), (ENHANCED, 1)]);
    keep(&mut ed, "talk", "04-answered.png");
    ed.set_live(false).unwrap();
}
