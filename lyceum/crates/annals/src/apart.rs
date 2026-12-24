//! A value made when first asked for, on every core, by whoever asks first: also from work that
//! runs on every core itself. A thread of the pool that waits for its own parallel work takes up
//! other work meanwhile, and were that to ask for the same value, it would wait for itself. So the
//! value is made on a pool of its own, and who asks does nothing until it is there.

use std::sync::OnceLock;

/// The value, once it was asked for.
#[derive(Clone, Debug)]
pub struct Apart<T>(OnceLock<T>);

impl<T> Default for Apart<T> {
    fn default() -> Self {
        Self(OnceLock::new())
    }
}

impl<T: Send + Sync> Apart<T> {
    /// The value; `make` makes it the first time.
    pub fn get(&self, make: impl FnOnce() -> T + Send) -> &T {
        self.0.get_or_init(|| alone(make))
    }
}

/// What `make` makes, on a pool of its own.
fn alone<T: Send>(make: impl FnOnce() -> T + Send) -> T {
    let Ok(pool) = rayon::ThreadPoolBuilder::new().build() else {
        // Without threads there is nobody to wait for.
        return make();
    };
    // From a thread of no pool: one of another would take up other work while it waits.
    std::thread::scope(|s| match s.spawn(|| pool.install(make)).join() {
        Ok(made) => made,
        Err(why) => std::panic::resume_unwind(why),
    })
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use rayon::prelude::*;

    use super::Apart;

    /// Behaviour: none (a value many threads ask for at once is made once, and nobody waits for itself).
    #[test]
    fn who_asks_from_parallel_work_gets_it_and_it_is_made_once() {
        for _ in 0..50 {
            let (inner, outer) = (Apart::<usize>::default(), Apart::<usize>::default());
            let made = AtomicUsize::new(0);
            let ask = |n: usize| {
                let outer = outer.get(|| {
                    made.fetch_add(1, Ordering::Relaxed);
                    // Parallel work of its own, every part of which asks for another such value.
                    let part = |i: usize| i + inner.get(|| (0..1000).into_par_iter().sum());
                    (0..200_usize).into_par_iter().map(part).sum()
                });
                n + *outer
            };
            let all: usize = (0..500_usize).into_par_iter().map(ask).sum();
            let inner = 999 * 1000 / 2;
            let outer = 199 * 200 / 2 + 200 * inner;
            assert_eq!(all, 499 * 500 / 2 + 500 * outer);
            assert_eq!(made.load(Ordering::Relaxed), 1);
        }
    }
}
