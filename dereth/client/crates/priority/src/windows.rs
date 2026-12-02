//! **The only unsafe code in the client's thread priorities on Windows.** Two kernel32 calls.
//!
//! Scope: `GetCurrentThread`, a pseudo-handle for the calling thread that needs no closing, and
//! `SetThreadPriority`/`GetThreadPriority` on it. No memory is allocated and no handle is stored.

/// `THREAD_PRIORITY_BELOW_NORMAL`.
const THREAD_PRIORITY_BELOW_NORMAL: i32 = -1;

#[link(name = "kernel32")]
extern "system" {
    fn GetCurrentThread() -> *mut core::ffi::c_void;
    fn SetThreadPriority(thread: *mut core::ffi::c_void, priority: i32) -> i32;
    #[cfg(test)]
    fn GetThreadPriority(thread: *mut core::ffi::c_void) -> i32;
}

/// Set the calling thread below normal. Whether the system took it.
pub(crate) fn below_normal() -> bool {
    // SAFETY: the pseudo-handle names the calling thread, is valid for its life and is never
    // closed; the priority is a plain integer.
    unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL) != 0 }
}

/// The calling thread's priority, for the test.
#[cfg(test)]
pub(crate) fn priority() -> i32 {
    // SAFETY: as for `below_normal`; the answer is a plain integer.
    unsafe { GetThreadPriority(GetCurrentThread()) }
}
