//! A frame is run for something, and a window with nothing to do does nothing.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use lyceum_window::Waker;

use crate::program::open;

#[test]
fn a_window_at_rest_runs_nothing() {
    let mut window = open((), |(), ui, _| {
        ui.label("Nothing happens here");
    });
    let before = window.counts();
    window.wait(3600.0).settle();
    assert_eq!(window.counts(), before);
}

#[test]
fn what_changes_nothing_is_neither_painted_nor_sent() {
    let mut window = open((), |(), ui, _| {
        ui.label("Nothing happens here");
    });
    window.move_to((400.0, 300.0));
    let before = window.counts();
    window.move_to((420.0, 310.0));
    let cost = window.counts() - before;
    assert!((1..=3).contains(&cost.run), "{cost:?}");
    assert_eq!((cost.painted, cost.bytes, cost.pictures), (0, 0, 0));
}

#[test]
fn a_thousand_calls_are_one_frame() {
    let mut window = open(None::<Waker>, |waker, _, frame| {
        *waker = Some(frame.waker.clone());
    });
    let waker = window.app().it.clone().expect("a frame was run");
    let before = window.counts();
    for _ in 0..1000 {
        waker.wake();
    }
    window.settle();
    assert_eq!((window.counts() - before).run, 1);
}

#[test]
fn a_job_on_another_thread_wakes_the_window_when_it_is_done() {
    #[derive(Default)]
    struct Job {
        done: Arc<AtomicBool>,
        seen: bool,
    }
    let mut window = open(Job::default(), |job, ui, frame| {
        if ui.button("Read the world").clicked() {
            let (done, waker) = (job.done.clone(), frame.waker.clone());
            std::thread::spawn(move || {
                done.store(true, Ordering::Release);
                waker.wake();
            });
        }
        job.seen = job.done.load(Ordering::Acquire);
        if job.seen {
            ui.label("The world is read");
        }
    });
    window
        .click("Read the world")
        .wait_for("reading", |p| p.it.seen);
    assert!(window.has("The world is read"));
}

/// Not even after frames that had nothing new to show, when the next one is a little off.
#[test]
fn what_comes_while_it_is_asked_for_is_seen_before_a_script_goes_on() {
    #[derive(Default)]
    struct News {
        waker: Option<Waker>,
        came: AtomicBool,
    }
    let mut window = open(News::default(), |news, ui, frame| {
        news.waker = Some(frame.waker.clone());
        if news.came.load(Ordering::Acquire) {
            ui.label("The news came");
        }
    });
    for _ in 0..5 {
        window.wake();
    }
    window.wait_for("the news", |p| {
        if !p.it.came.swap(true, Ordering::AcqRel) {
            p.it.waker.as_ref().expect("a frame was run").wake();
        }
        true
    });
    assert!(window.has("The news came"));
}

/// Frames that show nothing new aren't held back by the display.
#[test]
fn a_program_that_asks_for_frames_without_an_end_gets_them_at_the_pace_of_a_display() {
    let mut window = open(false, |restless, ui, _| {
        if *restless {
            ui.ctx().request_repaint();
        }
    });
    window.app_mut().it = true;
    window.ctx().request_repaint();
    let before = window.counts();
    window.wait(1.0);
    let cost = window.counts() - before;
    assert!((55..=65).contains(&cost.run), "{cost:?}");
    assert_eq!(cost.painted, 0);
    window.app_mut().it = false;
    window.settle();
}

#[test]
fn a_window_that_is_put_away_runs_nothing_and_shows_the_news_when_it_is_back() {
    let mut window = open(1, |month, ui, _| {
        ui.label(format!("Month {month}"));
    });
    window.resize([0, 0], 1.0);
    window.app_mut().it = 2;
    let before = window.counts();
    window.wake().wait(60.0);
    assert_eq!(window.counts(), before);
    window.resize([800, 600], 1.0);
    assert!(window.has("Month 2"));
    assert_eq!((window.counts() - before).painted, 1);
}

#[test]
fn what_is_to_come_later_comes_later() {
    let mut window = open((), |(), ui, _| {
        ui.button("Send")
            .on_hover_text("Your changes go to a person");
    });
    window.move_to("Send");
    let before = window.counts();
    window.wait(5.0);
    assert!(window.has("Your changes go to a person"));
    let cost = window.counts() - before;
    assert!(cost.run < 20, "it waits asleep: {cost:?}");
}
