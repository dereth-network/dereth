//! How far something is that is read beside the window, for the person who waits for it.

use std::sync::atomic::{AtomicUsize, Ordering};

/// Of so many steps the window shows each.
const STEPS: usize = 20;

/// How much there is to read, and how much of it was read.
#[derive(Debug, Default)]
pub(super) struct Far {
    all: usize,
    done: AtomicUsize,
}

impl Far {
    pub fn of(all: usize) -> Self {
        Self {
            all,
            done: AtomicUsize::new(0),
        }
    }

    /// So many more were read. Whether that is a step a person sees.
    pub fn go(&self, more: usize) -> bool {
        let was = self.done.fetch_add(more, Ordering::Relaxed);
        let step = |n: usize| n * STEPS / self.all.max(1);
        step(was) != step(was + more)
    }

    pub const fn all(&self) -> usize {
        self.all
    }

    /// How many were read.
    pub fn done(&self) -> usize {
        self.done.load(Ordering::Relaxed).min(self.all)
    }
}

#[cfg(test)]
mod tests {
    //! Behaviour: none (how far reading is)
    use super::*;

    #[test]
    fn it_tells_of_twenty_steps_however_much_there_is() {
        for (all, more) in [(1000, 1), (431_000, 1024), (7, 1), (7, 7)] {
            let far = Far::of(all);
            let steps = (0..all.div_ceil(more)).filter(|_| far.go(more)).count();
            assert_eq!(steps, STEPS.min(all.div_ceil(more)), "{more} of {all}");
            assert_eq!(far.done(), all);
        }
        // Of nothing all is read.
        assert_eq!(Far::of(0).done(), 0);
    }
}
