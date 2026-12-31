//! **The only unsafe code that sets how glibc keeps the program's memory.** Two calls.
//!
//! Scope: how many heaps the threads share, and the request that every heap hands what it holds
//! unused back to the system. No block in use is touched.

use core::ffi::c_int;

/// `M_ARENA_MAX`.
const ARENA_MAX: c_int = -8;

extern "C" {
    fn mallopt(what: c_int, value: c_int) -> c_int;
    fn malloc_trim(keep: usize) -> c_int;
}

/// See [`super::share_heaps`]; `false` when glibc refuses.
pub fn share_heaps(at_most: c_int) -> bool {
    // SAFETY: two plain numbers; the setting is glibc's own and takes its own lock.
    unsafe { mallopt(ARENA_MAX, at_most) != 0 }
}

/// See [`super::give_back_unused_memory`]; whether anything was handed back.
pub fn give_back_unused_memory() -> bool {
    // SAFETY: a plain number; only free pages are handed back.
    unsafe { malloc_trim(0) != 0 }
}

#[cfg(test)]
mod tests {
    //! Behaviour: none (two calls into the system's C library).

    /// glibc takes the number of heaps, and hands back what was freed between blocks in use.
    #[test]
    fn glibc_shares_its_heaps_and_hands_back_what_was_freed() {
        assert!(super::share_heaps(4));
        let mut blocks: Vec<Vec<u8>> = (0..4096).map(|_| vec![1; 16 << 10]).collect();
        let kept: Vec<_> = blocks.drain(..).step_by(64).collect();
        drop(blocks);
        assert!(super::give_back_unused_memory());
        assert!(kept.iter().all(|b| b.iter().all(|n| *n == 1)));
    }
}
