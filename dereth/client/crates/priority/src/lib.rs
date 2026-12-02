//! Lowers the calling thread's scheduling priority, for the client's background work.
//!
//! The threads that bake the landscape's blocks while it streams run lowered, so that the frame's
//! own thread keeps its share of the machine when they are busy. Kept in its own crate because it
//! needs unsafe code.
//!
//! **Depends on** no other crate. **Used by** the client (`dereth-client`), which hands
//! [`lower_this_thread`] to the scene's workers at start-up; the scene names no platform.
//!
//! **Must never** raise a priority, touch another thread than the caller, or hold unsafe code
//! outside its native modules. Windows sets the thread below normal; Linux gives the thread a
//! nice value five above the process's, which an unprivileged process may always do. Elsewhere
//! nothing is changed.

#![deny(unsafe_code)]

#[cfg(windows)]
#[allow(unsafe_code)]
mod windows;

#[cfg(target_os = "linux")]
#[allow(unsafe_code)]
mod linux;

/// How far below normal a background thread runs on Linux, in nice steps.
pub const NICE_STEPS: i32 = 5;

/// Lower the calling thread's scheduling priority below the process's normal one. Whether it was
/// lowered: `false` where the system refused, or offers no such thing to this crate.
#[must_use]
pub fn lower_this_thread() -> bool {
    #[cfg(windows)]
    {
        windows::below_normal()
    }
    #[cfg(target_os = "linux")]
    {
        linux::nicer(NICE_STEPS)
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    {
        false
    }
}

#[cfg(all(test, any(windows, target_os = "linux")))]
mod tests {
    //! Behaviour: none (the client's scheduling of its own background work, not a retail claim)
    use super::*;

    /// A thread lowered runs below the process's other threads, and the thread that asked for it
    /// is the only one lowered.
    #[test]
    fn a_lowered_thread_runs_below_its_neighbours_and_alone() {
        let before = current();
        let lowered = std::thread::spawn(|| (lower_this_thread(), current()))
            .join()
            .expect("the thread runs");
        assert!(lowered.0, "the system lowered it");
        assert!(lowered.1 < before, "{:?} below {before:?}", lowered.1);
        assert_eq!(current(), before, "this thread is as it was");
    }

    /// The calling thread's priority, higher above.
    fn current() -> i32 {
        #[cfg(windows)]
        {
            windows::priority()
        }
        #[cfg(target_os = "linux")]
        {
            -linux::nice()
        }
    }
}
