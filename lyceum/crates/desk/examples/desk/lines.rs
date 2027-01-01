//! What a page says, as text.

use lyceum_desk::{Desk, Page, Room};
use lyceum_window::{Gpu, Offscreen};

use crate::Given;

/// Prints the names of everything a tall window shows of `month` (its own page, or a question's).
pub fn all(given: &Given, wanted: &[String]) -> Result<(), String> {
    let gpu = Gpu::imaginary()?;
    let mut w = Offscreen::new(&gpu, [1600, 8000], 1.0, |setup| {
        Desk::new(setup, given.opening())
    })?;
    w.wait_for("the world to be read", |d| {
        d.room().is_some() || d.failed().is_some()
    });
    let month = wanted.first().map_or("2012-02", String::as_str);
    if let Some(room) = w.app_mut().room_mut() {
        let at = room.picture().world.annals.layer_called(month);
        room.go_to(at.unwrap_or(0));
        room.open(&wanted.get(1).map_or(Page::Month, Page::list));
    }
    w.wake();
    w.wait_for("the work to be done", |d| {
        d.room().is_some_and(Room::is_done)
    });
    for n in w.names() {
        println!("{n}");
    }
    Ok(())
}
