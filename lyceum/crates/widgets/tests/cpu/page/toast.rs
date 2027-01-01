//! The messages at the window's lower edge.

use egui::Ui;
use lyceum_widgets::toast::Toasts;

use crate::common::Person;

#[derive(Default)]
struct Window {
    toasts: Toasts,
    undone: Vec<u64>,
}

impl Window {
    fn draw(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        self.undone.extend(self.toasts.show(&ctx));
    }
}

fn someone() -> Person<Window> {
    Person::new([600.0, 400.0], Window::default(), Window::draw)
}

/// Shows what was just said.
fn look(p: &mut Person<Window>) {
    p.move_to(egui::pos2(5.0, 5.0)).wait(0.1);
}

#[test]
fn a_message_goes_after_a_while_and_a_warning_stays() {
    let mut p = someone();
    p.it.toasts.say("Kept");
    p.it.toasts.warn("The disk is full");
    look(&mut p);
    // Who doesn't see them is told what they say.
    assert!(p.sees("Kept") && p.sees("The disk is full"));
    let before = p.frames;
    p.wait(5.0);
    assert!(
        p.frames - before <= 2,
        "{} frames for nothing",
        p.frames - before
    );
    p.wait(60.0);
    assert!(!p.sees("Kept") && p.sees("The disk is full"));
    let before = p.frames;
    p.wait(600.0);
    assert_eq!(p.frames, before, "a warning costs nothing");
    p.click("Close message").wait(1.0);
    assert!(!p.sees("Close message"));
}

#[test]
fn undo_answers_with_the_number_of_what_was_done() {
    let mut p = someone();
    let first = p.it.toasts.undoable("3 values filled down");
    let second = p.it.toasts.undoable("4 values pasted");
    assert_ne!(first, second);
    look(&mut p);
    assert_eq!(p.all("Undo").len(), 2);
    p.click("Undo");
    assert_eq!(p.it.undone, [first]);
    assert_eq!(p.all("Undo").len(), 1, "the message is gone with it");
}

#[test]
fn a_double_click_undoes_one_thing() {
    let mut p = someone();
    p.it.toasts.undoable("3 values filled down");
    let last = p.it.toasts.undoable("3 values filled down");
    look(&mut p);
    // The one above comes down to where the last was.
    let at = p.all("Undo")[1].center();
    p.double_click_at(at).wait(0.1);
    assert_eq!(p.it.undone, [last]);
    let left = p.all("Undo");
    assert!(left.len() == 1 && left[0].contains(at), "{left:?}");
}

#[test]
fn a_new_message_is_shown_also_beside_many_warnings() {
    let mut p = someone();
    for n in 0..6 {
        p.it.toasts.warn(format!("File {n} can't be read"));
    }
    p.it.toasts.undoable("3 values filled down");
    look(&mut p);
    assert!(p.sees("Undo"));
    assert!(p.reads("File 5 can't be read") && !p.reads("File 0 can't be read"));
}

#[test]
fn a_message_stays_while_the_pointer_rests_on_it() {
    let mut p = someone();
    p.it.toasts.undoable("3 values filled down");
    look(&mut p);
    p.move_to(p.at("Undo")).wait(60.0);
    assert!(p.sees("Undo"));
    p.move_to(egui::pos2(5.0, 5.0)).wait(9.0);
    assert!(!p.sees("Undo"));
}

#[test]
fn what_is_said_again_is_there_once() {
    let mut p = someone();
    for _ in 0..3 {
        p.it.toasts.warn("The disk is full");
        p.it.toasts.undoable("3 values filled down");
    }
    look(&mut p);
    assert_eq!(p.all("The disk is full").len(), 1);
    // Each of these can be undone for itself.
    assert_eq!(p.all("Undo").len(), 3);
}
