//! Work done beside the window. A [`Slot`] holds the answer to a question that changes, such as
//! which things a list shows: the newest question wins, and the last answer is there until the new
//! one is.

use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use lyceum_window::Waker;
use rayon::ThreadPoolBuilder;

/// Has the parts of all work done on half as many threads as the machine runs at once: were it all
/// of them, they would take the window's processor from it whenever they are woken together, and it
/// would stand still for two frames. They are no less urgent than what other programs do: threads
/// that give way get nothing done while something else keeps the machine full. To be called before
/// anything is worked out; later it does nothing.
pub(crate) fn spare_the_window() {
    let all = std::thread::available_parallelism().map_or(1, usize::from);
    let _ = ThreadPoolBuilder::new()
        .num_threads((all / 2).max(1))
        .thread_name(|i| format!("lyceum part {i}"))
        .build_global();
}

/// Says of the jobs beside the window when they are done. Each has a thread of its own, and the
/// parts of all of them are done by others, which never take up a whole job: so one job may wait
/// for what another makes. A part may not.
#[derive(Clone, Debug)]
pub struct Jobs {
    waker: Waker,
    running: Arc<AtomicUsize>,
    behind: Arc<AtomicBool>,
}

impl Jobs {
    #[must_use]
    pub fn new(waker: &Waker) -> Self {
        Self {
            waker: waker.clone(),
            running: Arc::default(),
            behind: Arc::default(),
        }
    }

    /// What wakes the window, for a thread that has something to show.
    #[must_use]
    pub fn waker(&self) -> &Waker {
        &self.waker
    }

    /// Whether any is running.
    #[must_use]
    pub fn busy(&self) -> bool {
        self.running.load(Ordering::Acquire) > 0
    }

    /// Whether the answer to a question isn't there yet that was asked since this was asked last:
    /// what is shown is about to be otherwise.
    pub fn take_behind(&self) -> bool {
        self.behind.swap(false, Ordering::AcqRel)
    }
}

type Job<T> = Box<dyn FnOnce() -> T + Send>;

/// The answer to a question that changes, which a job works out.
pub struct Slot<K, T> {
    answer: Option<(K, T)>,
    /// The question whose job broke down.
    broken: Option<K>,
    place: Arc<Mutex<Place<K, T>>>,
}

struct Place<K, T> {
    running: Option<K>,
    /// The question to work out next: the last that was asked.
    waiting: Option<(K, Job<T>)>,
    /// What the last job came to; nothing, when it broke down.
    done: Option<(K, Option<T>)>,
}

impl<K, T> Default for Slot<K, T> {
    fn default() -> Self {
        let place = Place {
            running: None,
            waiting: None,
            done: None,
        };
        Self {
            answer: None,
            broken: None,
            place: Arc::new(Mutex::new(place)),
        }
    }
}

impl<K: std::fmt::Debug, T> std::fmt::Debug for Slot<K, T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Slot")
            .field("answer", &self.key())
            .field("broken", &self.broken)
            .finish_non_exhaustive()
    }
}

fn hold<K, T>(place: &Mutex<Place<K, T>>) -> MutexGuard<'_, Place<K, T>> {
    place.lock().unwrap_or_else(PoisonError::into_inner)
}

impl<K, T> Slot<K, T> {
    /// The last answer there is.
    pub fn get(&self) -> Option<&T> {
        self.answer.as_ref().map(|a| &a.1)
    }

    /// The last answer, to change something of it by hand.
    pub fn get_mut(&mut self) -> Option<&mut T> {
        self.answer.as_mut().map(|a| &mut a.1)
    }

    /// What the last answer is to.
    pub fn key(&self) -> Option<&K> {
        self.answer.as_ref().map(|a| &a.0)
    }
}

impl<K, T> Slot<K, T>
where
    K: Clone + PartialEq + Send + 'static,
    T: Send + 'static,
{
    /// Asks for the answer to `key`, which `job` works out on a thread of its own unless it is
    /// there or on its way, and takes in what has been worked out since. Whether the answer is a
    /// new one.
    pub fn want(&mut self, jobs: &Jobs, key: &K, job: impl FnOnce() -> T + Send + 'static) -> bool {
        let mut place = hold(&self.place);
        let mut new = false;
        match place.done.take() {
            Some((k, Some(answer))) => {
                self.answer = Some((k, answer));
                self.broken = None;
                new = true;
            }
            Some((k, None)) => self.broken = Some(k),
            None => {}
        }
        let is = |k: Option<&K>| k == Some(key);
        if is(self.answer.as_ref().map(|a| &a.0)) || is(self.broken.as_ref()) {
            // It is here again: what was asked in between isn't wanted any more.
            place.waiting = None;
            return new;
        }
        jobs.behind.store(true, Ordering::Release);
        if is(place.waiting.as_ref().map(|w| &w.0)) {
            return new;
        }
        if is(place.running.as_ref()) {
            place.waiting = None;
            return new;
        }
        place.waiting = Some((key.clone(), Box::new(job)));
        if place.running.is_none() {
            place.running = Some(key.clone());
            drop(place);
            self.start(jobs);
        }
        new
    }

    /// Whether the answer to `key` is the one there is.
    pub fn has(&self, key: &K) -> bool {
        self.key() == Some(key)
    }

    /// Whether the job for `key` broke down: a fault of the program's, which there is no use in
    /// doing again.
    pub fn is_broken(&self, key: &K) -> bool {
        self.broken.as_ref() == Some(key)
    }

    fn start(&self, jobs: &Jobs) {
        let (place, jobs) = (Arc::clone(&self.place), jobs.clone());
        jobs.running.fetch_add(1, Ordering::AcqRel);
        let thread = std::thread::Builder::new().name("lyceum job".to_owned());
        let (shared, counted) = (Arc::clone(&place), jobs.clone());
        let started = thread.spawn(move || {
            while let Some((key, job)) = next(&place) {
                let answer = catch_unwind(AssertUnwindSafe(job)).ok();
                hold(&place).done = Some((key, answer));
                jobs.waker.wake();
            }
            jobs.running.fetch_sub(1, Ordering::AcqRel);
            jobs.waker.wake();
        });
        if started.is_err() {
            // No thread to be had: the next frame tries again.
            let mut p = hold(&shared);
            (p.running, p.waiting) = (None, None);
            counted.running.fetch_sub(1, Ordering::AcqRel);
        }
    }
}

/// The question to work out now; with none, the thread is done.
fn next<K: Clone, T>(place: &Mutex<Place<K, T>>) -> Option<(K, Job<T>)> {
    let mut p = hold(place);
    let next = p.waiting.take();
    p.running = next.as_ref().map(|n| n.0.clone());
    next
}

#[cfg(test)]
mod tests {
    //! Behaviour: none (where jobs run)
    use super::*;
    use lyceum_window::{App, Frame, Gpu, Offscreen};

    /// Asks where its job runs.
    struct Asks {
        jobs: Jobs,
        among_the_parts: Slot<(), bool>,
    }

    impl App for Asks {
        fn ui(&mut self, _: &mut egui::Ui, _: &mut Frame<'_>) {
            let job = || rayon::current_thread_index().is_some();
            self.among_the_parts.want(&self.jobs, &(), job);
        }
    }

    #[test]
    fn no_job_is_done_where_the_parts_of_others_are() {
        let gpu = Gpu::imaginary().unwrap();
        let mut w = Offscreen::new(&gpu, [100, 100], 1.0, |setup| {
            Ok(Asks {
                jobs: Jobs::new(setup.waker),
                among_the_parts: Slot::default(),
            })
        })
        .unwrap();
        w.wait_for("the job", |a| a.among_the_parts.get().is_some());
        assert_eq!(w.app().among_the_parts.get(), Some(&false));
    }
}
