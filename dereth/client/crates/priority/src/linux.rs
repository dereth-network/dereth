//! **The only unsafe code in the client's thread priorities on Linux.** Two libc calls.
//!
//! Scope: `gettid`, `getpriority` and `setpriority` with `PRIO_PROCESS` and the caller's own thread
//! id, which on Linux sets that thread's nice value alone. No memory, handle or pointer crosses
//! the boundary.

/// `PRIO_PROCESS`: with a thread id, the one thread.
const PRIO_PROCESS: i32 = 0;

extern "C" {
    fn gettid() -> i32;
    fn getpriority(which: i32, who: u32) -> i32;
    fn setpriority(which: i32, who: u32, prio: i32) -> i32;
}

/// The calling thread's id.
fn this_thread() -> u32 {
    // SAFETY: `gettid` takes nothing and cannot fail.
    let tid = unsafe { gettid() };
    tid.unsigned_abs()
}

/// The calling thread's nice value.
pub(crate) fn nice() -> i32 {
    // SAFETY: plain integers in and out; the caller's own thread. A nice value of -1 is also the
    // error value, which with the caller's own thread id cannot happen here.
    unsafe { getpriority(PRIO_PROCESS, this_thread()) }
}

/// Make the calling thread `steps` nicer than it is. Whether the system took it.
pub(crate) fn nicer(steps: i32) -> bool {
    let to = (nice() + steps).min(19);
    // SAFETY: plain integers in and out; the caller's own thread, its nice value raised, which an
    // unprivileged thread may always do.
    unsafe { setpriority(PRIO_PROCESS, this_thread(), to) == 0 }
}
