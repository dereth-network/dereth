//! What is read away from the drawing: jobs on threads of their own, the most wanted first, and
//! what came of them.

use std::collections::VecDeque;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};

/// How many threads read. More of them are no quicker: they wait for the same files and the same
/// memory, and the drawing waits with them.
const THREADS: usize = 4;

/// How soon something is wanted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Want {
    /// The land, and what is looked at.
    Now,
    /// The models of what stands there.
    Next,
    /// The rest of the world.
    Later,
}

/// Something to do, and the round it was asked in.
type Job<T> = (u32, Box<dyn FnOnce() -> T + Send>);
type Waiting<T> = Arc<Mutex<[VecDeque<Job<T>>; 3]>>;

/// Threads that read, and their answers of type `T`.
pub(crate) struct Reader<T> {
    pool: rayon::ThreadPool,
    waiting: Waiting<T>,
    /// Each answer with the round it was asked in; nothing when its job failed.
    answers: Receiver<(u32, Option<T>)>,
    answer: Sender<(u32, Option<T>)>,
    /// What is called when an answer has come, on the thread it came from.
    call: Arc<OnceLock<Box<dyn Fn() + Send + Sync>>>,
    /// Counts up whenever everything asked before no longer matters.
    round: u32,
    /// How many of this round's jobs haven't answered.
    out: usize,
}

impl<T: Send + 'static> Reader<T> {
    /// Threads enough to read quickly, with at least half of the machine left to draw on.
    pub fn new() -> Self {
        let all = std::thread::available_parallelism().map_or(THREADS, usize::from);
        let pool = rayon::ThreadPoolBuilder::new()
            .num_threads((all / 2).clamp(1, THREADS))
            .thread_name(|i| format!("stage reader {i}"))
            .build()
            .expect("the system gives a program threads");
        let (answer, answers) = channel();
        Self {
            pool,
            waiting: Arc::default(),
            answers,
            answer,
            call: Arc::default(),
            round: 0,
            out: 0,
        }
    }

    /// Call `call` whenever an answer has come. The first that is given stays.
    pub fn call(&self, call: impl Fn() + Send + Sync + 'static) {
        let _ = self.call.set(Box::new(call));
    }

    /// Do `job` on a thread, before everything less wanted that hasn't begun.
    pub fn ask(&mut self, want: Want, job: impl FnOnce() -> T + Send + 'static) {
        lock(&self.waiting)[want as usize].push_back((self.round, Box::new(job)));
        self.out += 1;
        let (waiting, answer) = (Arc::clone(&self.waiting), self.answer.clone());
        let call = Arc::clone(&self.call);
        self.pool.spawn(move || {
            let next = lock(&waiting).iter_mut().find_map(VecDeque::pop_front);
            if let Some((round, job)) = next {
                // A record that can't be read must not take the program with it.
                let came = catch_unwind(AssertUnwindSafe(job)).ok();
                // Nobody listens when the view is gone.
                if answer.send((round, came)).is_ok() {
                    if let Some(call) = call.get() {
                        call();
                    }
                }
            }
        });
    }

    /// Lets go of `old` on a thread: what was read of a whole world takes a while to be freed.
    pub fn let_go(&self, old: impl Send + 'static) {
        self.pool.spawn(move || drop(old));
    }

    /// Forget everything asked so far.
    pub fn restart(&mut self) {
        for waiting in lock(&self.waiting).iter_mut() {
            waiting.clear();
        }
        self.round += 1;
        self.out = 0;
    }

    /// The next answer, if one has come.
    pub fn next(&mut self) -> Option<T> {
        while let Ok((round, came)) = self.answers.try_recv() {
            if let Some(came) = self.take(round, came) {
                return Some(came);
            }
        }
        None
    }

    /// The next answer, waited for; nothing when none is to come.
    pub fn wait(&mut self) -> Option<T> {
        while self.busy() {
            let (round, came) = self.answers.recv().ok()?;
            if let Some(came) = self.take(round, came) {
                return Some(came);
            }
        }
        None
    }

    fn take(&mut self, round: u32, came: Option<T>) -> Option<T> {
        if round != self.round {
            return None;
        }
        self.out -= 1;
        came
    }

    /// Whether an answer is still to come.
    pub const fn busy(&self) -> bool {
        self.out > 0
    }
}

impl<T> Drop for Reader<T> {
    fn drop(&mut self) {
        for waiting in lock(&self.waiting).iter_mut() {
            waiting.clear();
        }
    }
}

fn lock<T>(waiting: &Waiting<T>) -> MutexGuard<'_, [VecDeque<Job<T>>; 3]> {
    waiting.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
mod tests {
    //! Behaviour: none (tooling: the world editor's view)
    use super::*;

    #[test]
    fn every_job_is_answered_once() {
        let mut reader = Reader::new();
        assert!(!reader.busy());
        for i in 0..200 {
            let want = [Want::Now, Want::Next, Want::Later][i % 3];
            reader.ask(want, move || i);
        }
        let mut came: Vec<usize> = std::iter::from_fn(|| reader.wait()).collect();
        came.sort_unstable();
        assert_eq!(came, (0..200).collect::<Vec<_>>());
        assert!(!reader.busy());
        assert_eq!(reader.next(), None);
    }

    #[test]
    fn every_answer_calls_and_is_there_by_then() {
        let mut reader = Reader::new();
        let (called, calls) = channel();
        reader.call(move || {
            let _ = called.send(());
        });
        for i in 0..20 {
            reader.ask(Want::Next, move || i);
        }
        for came in 1..=20 {
            calls.recv().expect("a call");
            assert!(reader.next().is_some(), "answer {came}");
        }
        assert!(!reader.busy());
    }

    #[test]
    fn what_was_asked_before_a_restart_is_never_answered() {
        let mut reader = Reader::new();
        for _ in 0..200 {
            reader.ask(Want::Now, || "old");
        }
        reader.restart();
        assert!(!reader.busy());
        reader.ask(Want::Later, || "new");
        assert_eq!(reader.wait(), Some("new"));
        assert_eq!(reader.wait(), None);
    }

    #[test]
    fn a_job_that_fails_stops_no_other() {
        let mut reader = Reader::new();
        // As a panic does, without its message.
        reader.ask(Want::Now, || {
            std::panic::resume_unwind(Box::new("a bad record"))
        });
        reader.ask(Want::Now, || 7);
        assert_eq!(reader.wait(), Some(7));
        assert_eq!(reader.wait(), None);
        assert!(!reader.busy());
    }
}
