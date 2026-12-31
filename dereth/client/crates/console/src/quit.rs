//! **The only unsafe code that touches a Mac's menu.** Calls into the Objective-C runtime.
//!
//! Scope: one item of the application's own menu, found by what it does, is told to do another
//! thing. Nothing is made, kept or let go of here.

use core::ffi::{c_char, c_void, CStr};

type Id = *mut c_void;

#[link(name = "objc")]
extern "C" {
    fn objc_getClass(name: *const c_char) -> Id;
    fn sel_registerName(name: *const c_char) -> Id;
    fn objc_msgSend();
}

extern "C" {
    fn pthread_main_np() -> i32;
}

fn sel(name: &CStr) -> Id {
    // SAFETY: a name that ends in a zero, which the runtime copies.
    unsafe { sel_registerName(name.as_ptr()) }
}

/// See [`super::quit_closes_window`].
pub fn quit_closes_window() {
    // SAFETY: it asks about the calling thread and takes nothing.
    if unsafe { pthread_main_np() } == 0 {
        return;
    }
    // SAFETY: each is `objc_msgSend` as a method of these arguments and this result is called.
    let (get, item_at, find, set) = unsafe {
        let send = objc_msgSend as unsafe extern "C" fn();
        (
            core::mem::transmute::<unsafe extern "C" fn(), unsafe extern "C" fn(Id, Id) -> Id>(
                send,
            ),
            core::mem::transmute::<unsafe extern "C" fn(), unsafe extern "C" fn(Id, Id, isize) -> Id>(
                send,
            ),
            core::mem::transmute::<
                unsafe extern "C" fn(),
                unsafe extern "C" fn(Id, Id, Id, Id) -> isize,
            >(send),
            core::mem::transmute::<unsafe extern "C" fn(), unsafe extern "C" fn(Id, Id, Id)>(send),
        )
    };
    let nothing = core::ptr::null_mut();
    // SAFETY: on the first thread, each method is one its receiver has, with the arguments it
    // takes; a message to nothing answers nothing or zero; an index is asked for only where the
    // menu has it; and what comes back is used here, while the application holds it.
    unsafe {
        let app = get(
            objc_getClass(c"NSApplication".as_ptr()),
            sel(c"sharedApplication"),
        );
        let bar = get(app, sel(c"mainMenu"));
        if bar.is_null() || get(bar, sel(c"numberOfItems")).is_null() {
            return;
        }
        let menu = get(item_at(bar, sel(c"itemAtIndex:"), 0), sel(c"submenu"));
        if menu.is_null() {
            return;
        }
        let at = find(
            menu,
            sel(c"indexOfItemWithTarget:andAction:"),
            nothing,
            sel(c"terminate:"),
        );
        if at >= 0 {
            let quit = item_at(menu, sel(c"itemAtIndex:"), at);
            set(quit, sel(c"setAction:"), sel(c"performClose:"));
        }
    }
}
