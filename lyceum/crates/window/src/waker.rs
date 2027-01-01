//! When the next frame is wanted: by a thread of the program, by egui, or by nobody.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

/// Wakes the window from any thread: a job is done, and there is something new to show.
///
/// A window that nobody wakes sleeps. A thousand calls before the next frame are one frame.
#[derive(Clone)]
pub struct Waker(Arc<Bell>);

struct Bell {
    clock: Clock,
    /// When the next frame is wanted, by the clock.
    due: Mutex<Option<f64>>,
    ring: Box<dyn Fn() + Send + Sync>,
}

/// Where the time comes from, in seconds.
pub(crate) enum Clock {
    /// The machine's, counted from this moment.
    Real(Instant),
    /// One that stands still until it is set: the bits of a double.
    Set(AtomicU64),
}

impl std::fmt::Debug for Waker {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Waker").field("due", &self.due()).finish()
    }
}

impl Waker {
    /// `ring` is called when a frame is wanted earlier than was known, from any thread.
    pub(crate) fn new(clock: Clock, ring: impl Fn() + Send + Sync + 'static) -> Self {
        Self(Arc::new(Bell {
            clock,
            due: Mutex::new(None),
            ring: Box::new(ring),
        }))
    }

    /// Asks for a frame as soon as there can be one.
    pub fn wake(&self) {
        self.wake_after(Duration::ZERO);
    }

    /// Asks for a frame when this time has passed, or before.
    pub(crate) fn wake_after(&self, delay: Duration) {
        let at = self.now() + delay.as_secs_f64();
        {
            let mut due = self.0.due.lock().unwrap_or_else(PoisonError::into_inner);
            if due.is_some_and(|d| d <= at) {
                return;
            }
            *due = Some(at);
        }
        (self.0.ring)();
    }

    /// The time, in seconds from the clock's start.
    pub(crate) fn now(&self) -> f64 {
        match &self.0.clock {
            Clock::Real(start) => start.elapsed().as_secs_f64(),
            Clock::Set(bits) => f64::from_bits(bits.load(Ordering::Relaxed)),
        }
    }

    /// A time by the machine's clock, for a wait that ends then.
    pub(crate) fn moment(&self, at: f64) -> Option<Instant> {
        match &self.0.clock {
            Clock::Real(start) => start.checked_add(Duration::try_from_secs_f64(at).ok()?),
            Clock::Set(_) => None,
        }
    }

    /// Sets a clock that stands still.
    pub(crate) fn set_now(&self, now: f64) {
        if let Clock::Set(bits) = &self.0.clock {
            bits.store(now.to_bits(), Ordering::Relaxed);
        }
    }

    /// When the next frame is wanted.
    pub(crate) fn due(&self) -> Option<f64> {
        *self.0.due.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The frame that was wanted begins: what is asked for from here on is for the one after.
    pub(crate) fn answer(&self) {
        *self.0.due.lock().unwrap_or_else(PoisonError::into_inner) = None;
    }
}
