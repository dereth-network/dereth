//! How long a hand on the map waits in the real world, on the graphics card: from what it does to
//! the picture that shows it, drawn and done.

use std::f32::consts::TAU;
use std::time::Instant;

use egui::{vec2, Key, Modifiers, PointerButton, Pos2, Vec2};
use lyceum_desk::{Desk, Room};
use lyceum_window::{Gpu, Needs, Offscreen};

use crate::scenes::{map, middle, rest, show, there, to};
use crate::times::{open, time};
use crate::Given;

const MONTH: &str = "2014-05";

/// A window, and the card it is drawn on.
struct Hands {
    w: Offscreen<Desk>,
    gpu: Gpu,
}

impl Hands {
    /// Does `act` many times, and says how long the middle one took until the window was at rest
    /// again, and what one of twenty took longer than.
    fn steps(&mut self, what: &str, mut act: impl FnMut(&mut Offscreen<Desk>, usize)) {
        const TIMES: usize = 101;
        let was = self.w.counts();
        let mut all: Vec<f64> = (0..TIMES)
            .map(|i| {
                let start = Instant::now();
                act(&mut self.w, i);
                let _ = self.gpu.device.poll(wgpu::PollType::wait_indefinitely());
                start.elapsed().as_secs_f64() * 1e3
            })
            .collect();
        all.sort_by(f64::total_cmp);
        #[allow(clippy::cast_precision_loss)] // a few hundred frames
        let pictures = (self.w.counts() - was).painted as f64 / TIMES as f64;
        println!(
            "{what:<44} {:>8.2} ms ({:.2}), in {pictures:.1} pictures",
            all[TIMES / 2],
            all[TIMES * 19 / 20]
        );
    }

    /// Looks around in the part of the world that is shown.
    fn look(&mut self, name: &str) {
        let at = middle(&self.w);
        self.w.move_to(at);
        self.steps(&format!("{name}: nothing new"), |w, _| {
            w.wake();
        });
        self.steps(&format!("{name}: the pointer goes on"), |w, i| {
            w.move_to(at + around(i, 120.0));
        });
        self.w.move_to(at);
        self.steps(&format!("{name}: the wheel turns"), |w, i| {
            w.wheel(vec2(0.0, [1.0, -1.0][i % 2]));
        });
        self.w.move_to(at).press(PointerButton::Primary);
        self.steps(&format!("{name}: the map is dragged"), |w, i| {
            w.move_to(at + around(i, 120.0));
        });
        self.w.release(PointerButton::Primary);
        self.steps(&format!("{name}: another month"), |w, i| {
            w.key_with(Modifiers::COMMAND, [Key::PageUp, Key::PageDown][i % 2]);
        });
        self.w.key_with(Modifiers::COMMAND, Key::PageDown);
        rest(&mut self.w);
    }

    /// Chooses, moves and makes things, with one in the middle of the map.
    fn change(&mut self) -> Result<(), String> {
        let at = middle(&self.w);
        let thing = |w: &Offscreen<Desk>| w.app().room().and_then(Room::thing);
        let one = thing(&self.w);
        // The next thing is looked for in rings around it.
        let other = (0..480).map(|i| at + around(i, 20.0 + (i / 24 * 10) as f32));
        let other: Vec<Pos2> = other.collect();
        let other = other.into_iter().find(|p| {
            self.w.click(*p);
            thing(&self.w) != one
        });
        let other = other.ok_or("nothing stands beside it")?;
        self.steps("a press on another thing", |w, i| {
            w.click([at, other][i % 2]);
        });
        self.w.click(at);
        rest(&mut self.w);
        self.w.move_to(at).press(PointerButton::Primary);
        self.steps("a thing is dragged", |w, i| {
            w.move_to(at + around(i, 60.0));
        });
        time(&mut self.w, "it is let go of", |w| {
            w.release(PointerButton::Primary);
        });
        self.steps("a thing is moved by a key", |w, i| {
            w.key([Key::ArrowLeft, Key::ArrowRight][i % 2]);
        });
        self.steps("that is undone", |w, _| {
            w.key_with(Modifiers::COMMAND, Key::Z);
        });
        time(&mut self.w, "another is made beside it", |w| {
            w.key_with(Modifiers::COMMAND, Key::D);
        });
        time(&mut self.w, "it is taken out", |w| {
            w.key(Key::Delete);
        });
        Ok(())
    }
}

/// How far aside step `i` around a place is.
fn around(i: usize, far: f32) -> Vec2 {
    Vec2::angled((i % 24) as f32 / 24.0 * TAU) * far
}

pub fn all(given: &Given) -> Result<(), String> {
    let gpu = Gpu::alone(&Needs::default())?;
    let card = gpu.adapter.get_info();
    println!("{} ({})", card.name, card.backend);
    println!("In brackets: what one of twenty takes longer than.");
    let mut w = open(&gpu, given)?;
    time(&mut w, "the first page", |_| {});
    time(&mut w, "the map, for the first time", |w| {
        to(w, MONTH, &map(""));
    });
    let mut hands = Hands { w, gpu };
    hands.look("island");
    there(&mut hands.w, MONTH, "in:A9B4");
    hands.look("town");
    hands.w.click("Free");
    hands.look("town, free");
    hands.w.click("Top");
    there(&mut hands.w, MONTH, "in:01E1");
    hands.look("dungeon");
    show(&mut hands.w, MONTH, "in:A9B4 Life Stone");
    hands.change()?;
    let w = &mut hands.w;
    to(w, MONTH, &map(""));
    w.key_with(Modifiers::COMMAND, Key::F);
    for letter in ["d", "r", "u", "d", "g", "e"] {
        time(w, &format!("what \"…{letter}\" finds"), |w| {
            w.type_text(letter);
        });
    }
    w.key(Key::Escape).key(Key::Escape);
    lands(w);
    Ok(())
}

/// Goes from the land of one month to that of others, and to the month before by the key that
/// shows it.
fn lands(w: &mut Offscreen<Desk>) {
    for (place, where_to) in [("island", ""), ("town", "in:A9B4")] {
        for month in [
            "2003-06", "2003-07", "2003-06", "2005-02", "2005-07", "2005-08",
        ] {
            time(w, &format!("{place}: {month}"), |w| {
                to(w, month, &map(""));
            });
            if !where_to.is_empty() {
                there(w, month, where_to);
            }
        }
        // Nothing is typed any more.
        let at = middle(w);
        w.key(Key::Escape).key(Key::Escape).move_to(at);
        for _ in 0..2 {
            for down in [true, false] {
                let words = if down {
                    "as the month before"
                } else {
                    "and back"
                };
                time(w, &format!("{place}: {words}"), |w| {
                    w.hold_key(Key::L, down);
                });
            }
        }
    }
}
