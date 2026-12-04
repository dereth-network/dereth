//! The one thread a test process does its device work on.
//!
//! A test harness runs each test on a thread of its own and ends that thread when the test is
//! done. A thread that has used the graphics driver runs the driver's own clean-up as it ends,
//! inside the system's loader lock, and a driver may wait there for threads of its own while
//! another thread opens a device and loads a library, which needs that same lock: the process
//! stops for good. So a test that makes a device does all its work through [`run`], on one
//! thread kept for the whole process. No thread that touched the driver ends while another opens
//! a device, and the test threads never touch it.
//!
//! One job runs at a time. A job that holds the thread for longer than [`HANG`] ends the process
//! with the test's name, so a hang fails the run with a name rather than stopping it.
//!
//! A job that panics fails its own test, and says why in that test's output. The thread would
//! write a panic into the output of the test that started it, which the harness has long since
//! shown, and the test whose job panicked would fail with nothing said; so the thread keeps what
//! a panic says and [`run`] writes it as its caller's.

use std::any::Any;
use std::cell::{Cell, RefCell};
use std::sync::mpsc::{channel, Sender};
use std::sync::{Mutex, OnceLock, PoisonError};
use std::time::{Duration, Instant};

/// How long one test may hold the device thread before the process is ended, naming it: far
/// longer than any device test takes, even on a loaded machine with a software adapter.
pub const HANG: Duration = Duration::from_secs(600);

/// [`HANG`], or the seconds `DERETH_TEST_DEVICE_HANG` names: the guard's own test sets it short.
fn hang() -> Duration {
    std::env::var("DERETH_TEST_DEVICE_HANG")
        .ok()
        .and_then(|s| s.parse().ok())
        .map_or(HANG, Duration::from_secs)
}

type Job = Box<dyn FnOnce() + Send>;

/// A job's panic, and what was said of it on the device thread when there is a record.
type Panicked = (Box<dyn Any + Send>, Option<String>);

/// The test whose job is on the device thread, and since when.
static RUNNING: Mutex<Option<(String, Instant)>> = Mutex::new(None);

std::thread_local! {
    /// Whether this thread is the device thread: a job that asks for it again runs in place.
    static ON_IT: Cell<bool> = const { Cell::new(false) };
    /// What the device thread's latest panic said, and where.
    static SAID: RefCell<Option<String>> = const { RefCell::new(None) };
}

/// Keep what a panic on the device thread says instead of writing it; panics on every other
/// thread are written as before.
fn keep_what_device_panics_say() {
    let earlier = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        if !ON_IT.with(Cell::get) {
            earlier(info);
            return;
        }
        let trace = std::backtrace::Backtrace::capture();
        let said = if trace.status() == std::backtrace::BacktraceStatus::Captured {
            format!("the device thread {info}\nstack backtrace:\n{trace}")
        } else {
            format!("the device thread {info}")
        };
        SAID.with(|s| *s.borrow_mut() = Some(said));
    }));
}

/// The message a panic carried, where it carried one.
fn message(payload: &(dyn Any + Send)) -> &str {
    payload
        .downcast_ref::<&str>()
        .copied()
        .or_else(|| payload.downcast_ref::<String>().map(String::as_str))
        .unwrap_or("a panic with no message")
}

/// The device thread, started on first use with the watchdog that ends a hung process.
fn jobs() -> &'static Mutex<Sender<Job>> {
    static JOBS: OnceLock<Mutex<Sender<Job>>> = OnceLock::new();
    JOBS.get_or_init(|| {
        keep_what_device_panics_say();
        let (tx, rx) = channel::<Job>();
        std::thread::Builder::new()
            .name("device tests".to_owned())
            .spawn(move || {
                ON_IT.with(|c| c.set(true));
                for job in rx {
                    job();
                }
            })
            .expect("the device thread starts");
        std::thread::Builder::new()
            .name("device tests' watchdog".to_owned())
            .spawn(|| {
                let hang = hang();
                loop {
                    std::thread::sleep(Duration::from_secs(1));
                    let held = RUNNING
                        .lock()
                        .unwrap_or_else(PoisonError::into_inner)
                        .as_ref()
                        .filter(|(_, since)| since.elapsed() > hang)
                        .map(|(name, since)| (name.clone(), since.elapsed()));
                    if let Some((name, for_how_long)) = held {
                        eprintln!(
                            "{name} has held the device thread for {:.0} s: the process is ended, \
                         as a hang in the driver would never end it",
                            for_how_long.as_secs_f64()
                        );
                        // Not an ordinary exit, which takes the loader lock a hang may be holding.
                        std::process::abort();
                    }
                }
            })
            .expect("the watchdog starts");
        Mutex::new(tx)
    })
}

/// `f`'s result, run on the device thread once the jobs before it are done. A panic in `f`
/// is the caller's panic, with what it said and where written in the caller's output.
///
/// # Panics
/// When `f` does.
pub fn run<R: Send + 'static>(f: impl FnOnce() -> R + Send + 'static) -> R {
    if ON_IT.with(Cell::get) {
        return f();
    }
    let name = std::thread::current()
        .name()
        .unwrap_or("a device test")
        .to_owned();
    let (done, answer) = channel::<Result<R, Panicked>>();
    let job: Job = Box::new(move || {
        *RUNNING.lock().unwrap_or_else(PoisonError::into_inner) = Some((name, Instant::now()));
        SAID.with(|s| s.borrow_mut().take());
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(f))
            .map_err(|panic| (panic, SAID.with(|s| s.borrow_mut().take())));
        *RUNNING.lock().unwrap_or_else(PoisonError::into_inner) = None;
        let _ = done.send(r);
    });
    jobs()
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .send(job)
        .expect("the device thread takes jobs");
    match answer.recv().expect("the device thread answers") {
        Ok(r) => r,
        Err((panic, said)) => {
            let said =
                said.unwrap_or_else(|| format!("the device thread panicked: {}", message(&*panic)));
            eprintln!("{said}");
            std::panic::resume_unwind(panic)
        }
    }
}

#[cfg(test)]
mod tests {
    //! Behaviour: none (how this crate's own device tests are run).

    use super::*;

    #[test]
    fn every_job_runs_on_one_thread_and_its_answer_comes_back() {
        let a = run(|| std::thread::current().id());
        let b = std::thread::spawn(|| run(|| std::thread::current().id()))
            .join()
            .expect("a second test");
        assert_eq!(a, b, "two tests' jobs ran on one thread");
        assert_ne!(a, std::thread::current().id(), "not the test's own");
        assert_eq!(run(|| 2 + 2), 4);
    }

    #[test]
    fn a_job_that_asks_for_the_thread_again_runs_in_place() {
        let (outer, inner) = run(|| {
            (
                std::thread::current().id(),
                run(|| std::thread::current().id()),
            )
        });
        assert_eq!(outer, inner);
    }

    /// A job that never ends ends its process, which says which test held the thread; the run
    /// fails then, rather than waiting for it. (The child process is this test binary, running
    /// this one test with the guard set to a second.)
    #[test]
    fn a_job_that_never_ends_ends_the_process_naming_its_test() {
        const NAME: &str =
            "device_thread::tests::a_job_that_never_ends_ends_the_process_naming_its_test";
        if std::env::var_os("DERETH_TEST_DEVICE_HANG").is_some() {
            run(|| loop {
                std::thread::sleep(Duration::from_secs(1));
            });
        }
        let mut child = std::process::Command::new(std::env::current_exe().expect("this binary"))
            .args(["--exact", NAME, "--nocapture"])
            .env("DERETH_TEST_DEVICE_HANG", "1")
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .expect("the child starts");
        // Only a guard against this test hanging: the child ends a second or two in.
        let started = Instant::now();
        while child.try_wait().expect("the child is there").is_none() {
            assert!(
                started.elapsed() < Duration::from_secs(120),
                "the guard never ended the child"
            );
            std::thread::sleep(Duration::from_millis(100));
        }
        let out = child.wait_with_output().expect("the child's output");
        assert!(!out.status.success(), "a hung run fails");
        let said = String::from_utf8_lossy(&out.stderr);
        assert!(
            said.contains(&format!("{NAME} has held the device thread")),
            "{said}"
        );
    }

    #[test]
    fn a_panic_in_the_job_is_the_callers() {
        let caught = std::panic::catch_unwind(|| run(|| panic!("the job's own")));
        let message = caught
            .expect_err("the caller panics")
            .downcast::<&str>()
            .map(|s| *s)
            .unwrap_or_default();
        assert_eq!(message, "the job's own");
        assert_eq!(run(|| 1), 1, "and the thread goes on");
    }

    /// A job that panics says why, and where, in its own test's output, though an earlier test
    /// started the device thread and the harness has shown that test's output already. (The child
    /// process is this test binary, running a test that starts the thread and then this one with
    /// its job set to panic.)
    #[test]
    fn why_a_job_panicked_is_in_its_own_tests_output() {
        const NAME: &str = "device_thread::tests::why_a_job_panicked_is_in_its_own_tests_output";
        const STARTER: &str =
            "device_thread::tests::every_job_runs_on_one_thread_and_its_answer_comes_back";
        const REASON: &str = "the reason this job gave up";
        if std::env::var_os("DERETH_TEST_DEVICE_JOB_PANICS").is_some() {
            run(|| panic!("{REASON}"));
        }
        // One test at a time, in name order: the starter first.
        let out = std::process::Command::new(std::env::current_exe().expect("this binary"))
            .args(["--exact", STARTER, NAME, "--test-threads=1"])
            .env("DERETH_TEST_DEVICE_JOB_PANICS", "1")
            .output()
            .expect("the child runs");
        let said = String::from_utf8_lossy(&out.stdout);
        assert!(
            !out.status.success(),
            "the job's panic fails its test:\n{said}"
        );
        let own = said
            .split(&format!("---- {NAME} stdout ----"))
            .nth(1)
            .unwrap_or_else(|| panic!("the failing test's output is empty:\n{said}"));
        assert!(
            own.contains(REASON) && own.contains("device_thread.rs"),
            "the failing test's output doesn't say why and where:\n{said}"
        );
    }
}
