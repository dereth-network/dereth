//! Talks tried with the real server: how long they take, whether each line that ran is the one the
//! page says it is, and pictures of what is read.

use std::time::Instant;

use dereth_progression::conversation::{Answered, How};
use lyceum_annals::Read;
use lyceum_desk::{Page, Room};
use lyceum_window::{Gpu, Needs};

use crate::scenes::{rest, to, Window};
use crate::times::open;
use crate::Given;

const MONTH: &str = "2012-02";
/// The script of a class, the lines of its sets, and what one of them says.
const SCRIPT: [&str; 3] = ["emote", "action", "message"];

/// Has a talk with each of the classes `who`, answers yes where one asks, and has it once more.
pub fn all(given: &Given, who: &[String]) -> Result<(), String> {
    let gpu = Gpu::alone(&Needs::default())?;
    let mut w = open(&gpu, given)?;
    for class in who {
        let item = w.app().room().and_then(|r| {
            let picture = r.picture();
            picture.view().item(&format!("weenie {class}"))
        });
        let Some(item) = item else {
            println!("{class}: no such class");
            continue;
        };
        to(&mut w, MONTH, &Page::Talk(item));
        for (n, press) in ["Run Test", "Answer Yes"].into_iter().enumerate() {
            if !w.has(press) {
                break;
            }
            let start = Instant::now();
            w.click(press);
            rest(&mut w);
            w.wait_for("the answer", |d| {
                let tried = d.room().and_then(Room::tried);
                tried.is_some_and(|t| !t.stage.busy())
            });
            let took = start.elapsed();
            let tried = w.app().room().and_then(Room::tried).cloned();
            let Some(tried) = tried else { break };
            let Some(answer) = tried.talk() else {
                println!("{class}: {:?}", tried.stage);
                break;
            };
            let (right, wrong) = compared(&w, class, answer);
            println!(
                "{class} {}: {press} took {took:.2?}, {} steps, {right} lines are those that ran{}",
                answer.name,
                answer.steps.len(),
                wrong.map_or_else(String::new, |w| format!(", but {w}"))
            );
            w.picture()?
                .save(given.pictures.join(format!("talk-{class}-{n}.png")))?;
        }
    }
    w.close();
    Ok(())
}

/// How many lines that said something say just that in the script, and one that doesn't.
fn compared(w: &Window, class: &str, answer: &Answered) -> (usize, Option<String>) {
    let Some(room) = w.app().room() else {
        return (0, None);
    };
    let picture = room.picture();
    let view = picture.view();
    let item = view.item(&format!("weenie {class}"));
    let state = item.map(|i| view.state(i, room.at()));
    let field = view.name_id(SCRIPT[0]);
    let list = state.zip(field).and_then(|(s, f)| Some(s.get(f)?.value));
    let list = list.map(|v| view.value(v));
    let mut right = 0;
    for step in &answer.steps {
        let Some(line) = step.line.as_ref().filter(|l| l.class.to_string() == class) else {
            continue;
        };
        let said = step
            .heard
            .iter()
            .find(|h| matches!(h.how, How::Tells | How::Says));
        let Some(said) = said else { continue };
        let written = (|| {
            let set = list?.list()?.get(line.set?)?.table()?;
            let own = set.get(SCRIPT[1])?.list()?.get(line.action)?.table()?;
            own.get(SCRIPT[2])?.str().map(str::to_owned)
        })();
        // The server puts names in for these.
        let same = |w: &String| w == &said.text || w.contains('%');
        if written.as_ref().is_some_and(same) {
            right += 1;
        } else {
            return (right, Some(format!("“{}” isn't {written:?}", said.text)));
        }
    }
    (right, None)
}
