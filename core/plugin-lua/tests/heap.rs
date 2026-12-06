//! Behaviour: none (the engine's memory: a VM runs on a heap that hands out blocks only 8-byte aligned, as 32-bit Windows' does)
//!
//! Every block this test binary allocates with an alignment under 16 is placed 8 bytes past a
//! 16-byte boundary, as the 32-bit Windows heap may place any of them. A Luau VM's state holds a
//! member declared 16-byte aligned, which its compiled code may store to with aligned vector
//! instructions, so a VM given such a block can fault as it is made: its allocations must ask for
//! 16-byte alignment.

#![allow(unsafe_code)]

use std::alloc::{GlobalAlloc, Layout, System};

use dereth_plugin_api::{CallError, HostCalls, Limits, ScriptEngine, Value};
use dereth_plugin_lua::LuauEngine;

/// Blocks of an alignment under 16 placed 8 bytes past a 16-byte boundary.
struct EightPastSixteen;

/// The room taken before each such block.
const SHIFT: usize = 8;

impl EightPastSixteen {
    /// The block holding one of `layout`'s, whose alignment is under 16.
    fn outer(layout: Layout) -> Option<Layout> {
        Layout::from_size_align(layout.size().checked_add(16)?, 16).ok()
    }
}

// SAFETY: blocks of 16-byte alignment or more are the system's. Each other block is an outer block
// of 16-byte alignment, `SHIFT` bytes in, which is aligned to any alignment under 16 and has
// `layout.size()` bytes after it; it is freed through the same outer layout, `SHIFT` bytes back.
unsafe impl GlobalAlloc for EightPastSixteen {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        if layout.align() >= 16 {
            // SAFETY: the caller's layout, as `GlobalAlloc::alloc` requires.
            return unsafe { System.alloc(layout) };
        }
        let Some(outer) = Self::outer(layout) else {
            return std::ptr::null_mut();
        };
        // SAFETY: `outer` has a non-zero size.
        let p = unsafe { System.alloc(outer) };
        if p.is_null() {
            return p;
        }
        // SAFETY: `outer` has 16 more bytes than the caller asked for.
        unsafe { p.add(SHIFT) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        if layout.align() >= 16 {
            // SAFETY: a block the system gave for this layout.
            return unsafe { System.dealloc(ptr, layout) };
        }
        if let Some(outer) = Self::outer(layout) {
            // SAFETY: `ptr` is `SHIFT` bytes into a block the system gave for `outer`.
            unsafe { System.dealloc(ptr.sub(SHIFT), outer) };
        }
    }
}

#[global_allocator]
static HEAP: EightPastSixteen = EightPastSixteen;

/// A host that answers every operation with nothing.
struct Quiet;

impl HostCalls for Quiet {
    fn call(&mut self, _op: &str, _args: &[Value]) -> Result<Value, CallError> {
        Ok(Value::Nil)
    }
    fn console(&mut self, _line: &str) {}
    fn module_source(&mut self, _name: &str) -> Option<String> {
        None
    }
}

#[test]
fn a_vms_state_is_sixteen_byte_aligned_on_a_heap_whose_small_blocks_are_not() {
    for _ in 0..8 {
        let lua = mlua::Lua::new();
        let mut main = 0usize;
        // SAFETY: the function only reads the VM's main state pointer and leaves the stack as it
        // found it.
        unsafe {
            lua.exec_raw::<()>((), |state| {
                main = mlua::ffi::lua_mainthread(state) as usize;
            })
        }
        .expect("the VM answers");
        assert_ne!(main, 0);
        assert_eq!(
            main % 16,
            0,
            "the VM's state at {main:#x} is not 16-byte aligned"
        );
    }
}

#[test]
fn a_vm_runs_on_a_heap_whose_small_blocks_are_only_eight_byte_aligned() {
    let engine = LuauEngine::dereth();
    for _ in 0..8 {
        let mut vm = engine.instantiate(Limits::default()).expect("a VM is made");
        vm.load(
            &mut Quiet,
            "main",
            "local t = {} for i = 1, 1000 do t[i] = tostring(i) end",
        )
        .expect("a chunk runs");
        let e = vm
            .load(&mut Quiet, "main", "error('stops here')")
            .expect_err("an error is an error");
        assert!(e.to_string().contains("stops here"), "{e}");
    }
}
