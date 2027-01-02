//! Looks whether another program saved land of the world: the person works in both windows side by
//! side, and what they do in one is to be seen in the other while neither is left.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::sync::Arc;
use std::time::Duration;

use lyceum_window::Waker;

use crate::world::World;

/// How often the files are looked at.
pub const WATCHES: Duration = Duration::from_millis(500);

/// Looks as long as it is held.
#[derive(Debug)]
pub(crate) struct Watch {
    _held: Sender<()>,
    /// What tells the world's own packs and their rows from those that were read ([`Annals::outgrown`]); nought is
    /// as they were.
    ///
    /// [`Annals::outgrown`]: lyceum_annals::Annals::outgrown
    grown: Arc<AtomicU64>,
}

impl Watch {
    /// Begins to look every `every`; `None` for a world whose land isn't made from what its updates
    /// say of it. When the land is another by now, `world` is told, and `waker` wakes the window.
    pub fn of(world: &Arc<World>, every: Duration, waker: &Waker) -> Option<Self> {
        world.annals.begun.as_ref()?;
        let (held, ends) = channel::<()>();
        let grown = Arc::new(AtomicU64::new(0));
        let (world, told, waker) = (Arc::clone(world), Arc::clone(&grown), waker.clone());
        let thread = std::thread::Builder::new().name("lyceum watch".to_owned());
        let begun = thread.spawn(move || {
            let mut before = None;
            while ends.recv_timeout(every) == Err(RecvTimeoutError::Timeout) {
                let annals = &world.annals;
                let now = (annals.land(), annals.outgrown().map_or(0, |g| g.max(1)));
                let known = (world.land(), told.load(Ordering::Acquire));
                // What is still being written is another the next time.
                if now != known && before == Some(now) {
                    world.saw_land(now.0);
                    told.store(now.1, Ordering::Release);
                    waker.wake();
                }
                before = Some(now);
            }
        });
        begun.ok()?;
        Some(Self { _held: held, grown })
    }

    /// What tells the world's own packs as they are now, when they aren't those that were read.
    pub fn grown(&self) -> Option<u64> {
        Some(self.grown.load(Ordering::Acquire)).filter(|g| *g != 0)
    }
}
