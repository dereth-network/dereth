//! What is said of a world whose months stop, as the next ones need what isn't on this computer, and
//! how far that is once somebody gets it.

use std::time::Duration;

use egui::Ui;
use lyceum_annals::tell::number;
use lyceum_annals::Stopped;
use lyceum_foundry::months::{Getting, Step};

use crate::draw;
use crate::files::size;

/// How often it is looked how far a download is.
const LOOK: Duration = Duration::from_millis(200);

/// Which months are missing, and why. Of a world that starts from a month of another one, its own
/// are what a person misses.
pub(crate) fn words(stopped: &Stopped) -> String {
    let (month, lacks) = (&stopped.month, &stopped.lacks);
    if let Some(own) = std::num::NonZero::new(stopped.own) {
        let (own, needs, is) = match own.get() {
            1 => ("Your update".to_owned(), "needs", "is"),
            n => (format!("Your {} updates", number(n)), "need", "are"),
        };
        return match lacks.missing {
            true => format!("{own} {needs} a database that isn't on this computer."),
            false => format!(
                "{own} {is} missing. The database for {month} couldn't be read: {}",
                lacks.why
            ),
        };
    }
    let words = match stopped.months {
        1 => format!("The last month, {month}, is missing"),
        n => format!("The {} months from {month} onward are missing", number(n)),
    };
    match lacks.missing {
        true => format!("{words}: {month} needs a database that isn't on this computer."),
        false => format!(
            "{words}. The database for {month} couldn't be read: {}",
            lacks.why
        ),
    }
}

/// How far what is got is, and what stops it.
pub(crate) fn far(ui: &mut Ui, getting: &Getting) {
    // Nobody wakes the window for each bit that comes.
    ui.ctx().request_repaint_after(LOOK);
    let (words, stops) = how_far(getting);
    draw::weak(ui, words);
    if stops && ui.button("Stop").clicked() {
        getting.stop();
        ui.ctx().request_repaint();
    }
}

/// How far what is got for the world is, and whether it can still be stopped.
fn how_far(getting: &Getting) -> (String, bool) {
    match getting.step() {
        Step::Here => ("Loading…".to_owned(), false),
        _ if getting.is_stopped() => ("Stopping…".to_owned(), false),
        Step::Asked => ("Downloading…".to_owned(), true),
        Step::Got { done, of: None } => (format!("Downloaded {}", size(done)), true),
        Step::Got { done, of: Some(of) } => {
            let words = format!("Downloading {} of {}", size(done), size(of));
            (words, true)
        }
    }
}
