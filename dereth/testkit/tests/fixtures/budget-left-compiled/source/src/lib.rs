//! The conformance case `core/budget-left` as a compiled plugin: every entry reads how many
//! milliseconds of its time budget are left, and a long loop stops before it runs out and carries
//! on in the entry of a timer due at once.

use std::cell::Cell;

wit_bindgen::generate!({
    path: "../../../../../../docs/plugins/wit",
    world: "plugin",
});

use dereth::plugin::host;

/// The loop's length.
const STEPS: u32 = 10_000;

thread_local! {
    /// The loop's steps done so far.
    static DONE: Cell<u32> = const { Cell::new(0) };
    /// The timer the loop carries on in, and the one-shot timer.
    static CARRY_ON: Cell<i64> = const { Cell::new(-1) };
    static LATER: Cell<i64> = const { Cell::new(-1) };
}

fn some_left() -> bool {
    host::task_budget_left().is_ok_and(|ms| ms > 0.0)
}

/// Carry the loop on until it is done, or until the entry has less than a millisecond left, when
/// it waits for a timer due at once.
fn work() -> Result<(), String> {
    let mut done = DONE.get();
    while done < STEPS {
        if host::task_budget_left()? < 1.0 {
            DONE.set(done);
            CARRY_ON.set(host::task_soon()?);
            return Ok(());
        }
        done += 1;
    }
    DONE.set(done);
    host::console_print(&format!("task\t{}\t{done}", some_left()))
}

/// A timer event's id, from its data (`{"id":12}`).
fn timer_id(data: &str) -> Option<i64> {
    let digits: String = data
        .split("\"id\"")
        .nth(1)?
        .chars()
        .skip_while(|c| !c.is_ascii_digit())
        .take_while(char::is_ascii_digit)
        .collect();
    digits.parse().ok()
}

struct Case;

impl Guest for Case {
    fn init() -> Result<(), String> {
        host::console_print(&format!("load\t{}", some_left()))?;
        work()?;
        LATER.set(host::task_timer(100.0, false)?);
        Ok(())
    }

    fn deliver(event: String, data: String) -> Result<String, String> {
        if event == "task.timer" {
            let id = timer_id(&data);
            if id == Some(CARRY_ON.get()) {
                work()?;
            } else if id == Some(LATER.get()) {
                host::console_print(&format!("timer\t{}", some_left()))?;
            }
        }
        Ok("null".to_owned())
    }
}

export!(Case);
