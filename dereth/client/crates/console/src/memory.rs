//! **The only unsafe code that asks about the program's heaps.** Five kernel32 calls.
//!
//! Scope: how much of each heap of this process is in use and how much the heap holds, and the
//! request that every heap hands what it holds unused back to the system. No heap is made, locked,
//! walked or destroyed, and no block in use is touched.

use core::ffi::c_void;

/// `HeapOptimizeResources`.
const OPTIMIZE_RESOURCES: i32 = 3;

#[repr(C)]
struct Summary {
    size: u32,
    allocated: usize,
    committed: usize,
    reserved: usize,
    max_reserve: usize,
}

#[repr(C)]
struct OptimizeResources {
    version: u32,
    flags: u32,
}

#[link(name = "kernel32")]
extern "system" {
    fn GetProcessHeaps(room: u32, heaps: *mut *mut c_void) -> u32;
    fn HeapSummary(heap: *mut c_void, flags: u32, summary: *mut Summary) -> i32;
    fn HeapCompact(heap: *mut c_void, flags: u32) -> usize;
    fn HeapSetInformation(heap: *mut c_void, class: i32, info: *const c_void, size: usize) -> i32;
}

fn heaps() -> Vec<*mut c_void> {
    let mut heaps = vec![core::ptr::null_mut(); 256];
    // SAFETY: the buffer has the room it is said to have, and is only written up to that.
    let found = unsafe { GetProcessHeaps(256, heaps.as_mut_ptr()) };
    heaps.truncate(usize::try_from(found).unwrap_or(0).min(256));
    heaps
}

/// See [`super::heap_use`].
pub fn heap_use() -> (usize, usize) {
    let mut both = (0, 0);
    for heap in heaps() {
        let mut summary = Summary {
            size: u32::try_from(size_of::<Summary>()).unwrap_or(0),
            allocated: 0,
            committed: 0,
            reserved: 0,
            max_reserve: 0,
        };
        // SAFETY: a heap of this process, and a buffer of the size it says.
        if unsafe { HeapSummary(heap, 0, &mut summary) } != 0 {
            both.0 += summary.allocated;
            both.1 += summary.committed;
        }
    }
    both
}

/// See [`super::give_back_unused_memory`].
pub fn give_back_unused_memory() {
    let ask = OptimizeResources {
        version: 1,
        flags: 0,
    };
    // SAFETY: no heap named means every heap; the structure is the one this class takes.
    unsafe {
        HeapSetInformation(
            core::ptr::null_mut(),
            OPTIMIZE_RESOURCES,
            (&raw const ask).cast(),
            size_of::<OptimizeResources>(),
        );
    }
    for heap in heaps() {
        // SAFETY: a heap of this process; only free blocks are joined and handed back.
        unsafe { HeapCompact(heap, 0) };
    }
}
