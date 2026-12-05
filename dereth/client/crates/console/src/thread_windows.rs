//! **The only unsafe code that touches the other windows of the game window's thread.** Five user32
//! calls.
//!
//! Scope: the top-level windows of the thread that made a given window, found with
//! `EnumThreadWindows`, and hidden or shown again with `SetWindowPos`, which neither moves, sizes,
//! reorders nor activates them. Only shown windows that can neither be activated nor clicked are
//! hidden, so nothing a player can use goes away. The handles are only passed through: the system
//! checks them, and nothing here owns or closes one.

use core::ffi::c_void;

const SWP_NOSIZE: u32 = 0x0001;
const SWP_NOMOVE: u32 = 0x0002;
const SWP_NOZORDER: u32 = 0x0004;
const SWP_NOACTIVATE: u32 = 0x0010;
const SWP_SHOWWINDOW: u32 = 0x0040;
const SWP_HIDEWINDOW: u32 = 0x0080;
const SWP_NOOWNERZORDER: u32 = 0x0200;
const GWL_EXSTYLE: i32 = -20;
/// The pointer passes through the window to whatever is under it.
const WS_EX_TRANSPARENT: isize = 0x0000_0020;
/// The window is never activated.
const WS_EX_NOACTIVATE: isize = 0x0800_0000;
/// Can neither be activated nor clicked.
const INERT: isize = WS_EX_NOACTIVATE | WS_EX_TRANSPARENT;
/// Neither moved, sized, reordered nor activated.
const IN_PLACE: u32 = SWP_NOSIZE | SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOOWNERZORDER;

type EnumProc = unsafe extern "system" fn(window: *mut c_void, data: isize) -> i32;

#[link(name = "user32")]
extern "system" {
    fn GetWindowThreadProcessId(window: *mut c_void, process: *mut u32) -> u32;
    fn EnumThreadWindows(thread: u32, each: EnumProc, data: isize) -> i32;
    fn IsWindowVisible(window: *mut c_void) -> i32;
    fn GetWindowLongPtrW(window: *mut c_void, index: i32) -> isize;
    fn SetWindowPos(
        window: *mut c_void,
        after: *mut c_void,
        x: i32,
        y: i32,
        cx: i32,
        cy: i32,
        flags: u32,
    ) -> i32;
}

/// Each window `EnumThreadWindows` hands over, onto the `Vec<isize>` that `data` points at.
///
/// # Safety
/// `data` is the address of a live `Vec<isize>` that nothing else uses for the length of the
/// enumeration, as [`thread_windows`] passes it.
unsafe extern "system" fn collect(window: *mut c_void, data: isize) -> i32 {
    // SAFETY: see the function's contract; the enumeration calls this on the thread that started
    // it, while that thread is inside `EnumThreadWindows` and touches the vector nowhere else.
    let found = unsafe { &mut *(data as *mut Vec<isize>) };
    found.push(window as isize);
    1
}

/// The top-level windows of the thread that made `window`, `window` among them.
fn thread_windows(window: isize) -> Vec<isize> {
    let mut found: Vec<isize> = Vec::new();
    // SAFETY: the system validates the handle; a null process pointer asks for the thread only.
    let thread = unsafe { GetWindowThreadProcessId(window as *mut c_void, core::ptr::null_mut()) };
    if thread == 0 {
        return found;
    }
    // SAFETY: `collect` is handed the address of `found`, which outlives the call, and the
    // enumeration finishes before this function goes on to use it.
    unsafe { EnumThreadWindows(thread, collect, core::ptr::from_mut(&mut found) as isize) };
    found
}

/// Whether `window` is shown but can neither be activated nor clicked.
fn shown_and_inert(window: isize) -> bool {
    let window = window as *mut c_void;
    // SAFETY: plain reads of a window's state.
    unsafe {
        IsWindowVisible(window) != 0 && GetWindowLongPtrW(window, GWL_EXSTYLE) & INERT == INERT
    }
}

/// See [`super::hide_inert_thread_windows`].
pub fn hide_inert_thread_windows(window: isize) -> Vec<isize> {
    let mut hidden = Vec::new();
    for other in thread_windows(window) {
        if other != window && shown_and_inert(other) {
            // SAFETY: a window of this thread, hidden where it is; no pointer is passed.
            let done = unsafe {
                SetWindowPos(
                    other as *mut c_void,
                    core::ptr::null_mut(),
                    0,
                    0,
                    0,
                    0,
                    IN_PLACE | SWP_HIDEWINDOW,
                )
            };
            if done != 0 {
                hidden.push(other);
            }
        }
    }
    hidden
}

/// See [`super::show_windows`].
pub fn show_windows(windows: &[isize]) {
    for &window in windows {
        // SAFETY: the system validates the handle and refuses one that has gone; nothing else is
        // passed.
        unsafe {
            SetWindowPos(
                window as *mut c_void,
                core::ptr::null_mut(),
                0,
                0,
                0,
                0,
                IN_PLACE | SWP_SHOWWINDOW,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WS_POPUP: u32 = 0x8000_0000;
    const WS_VISIBLE: u32 = 0x1000_0000;
    const WS_EX_TOOLWINDOW: u32 = 0x0000_0080;
    const WS_EX_LAYERED: u32 = 0x0008_0000;
    /// Can neither be activated nor clicked, as the event loop's own window.
    const INERT_EX: u32 = 0x0800_0000 | 0x0000_0020;

    #[link(name = "user32")]
    extern "system" {
        fn CreateWindowExW(
            ex_style: u32,
            class: *const u16,
            title: *const u16,
            style: u32,
            x: i32,
            y: i32,
            cx: i32,
            cy: i32,
            parent: *mut c_void,
            menu: *mut c_void,
            instance: *mut c_void,
            param: *mut c_void,
        ) -> *mut c_void;
        fn DestroyWindow(window: *mut c_void) -> i32;
    }

    /// A top-level window of the system's own static class on this thread, which draws nothing:
    /// a layered window that was never given its picture is not drawn at all.
    fn window(ex_style: u32, style: u32) -> isize {
        let class: Vec<u16> = "STATIC\0".encode_utf16().collect();
        // SAFETY: `class` is NUL-terminated and outlives the call; no parent, menu or parameter.
        let made = unsafe {
            CreateWindowExW(
                ex_style | WS_EX_LAYERED | WS_EX_TOOLWINDOW,
                class.as_ptr(),
                core::ptr::null(),
                style | WS_POPUP,
                0,
                0,
                16,
                16,
                core::ptr::null_mut(),
                core::ptr::null_mut(),
                core::ptr::null_mut(),
                core::ptr::null_mut(),
            )
        };
        assert!(!made.is_null(), "the window is made");
        made as isize
    }

    fn shown(window: isize) -> bool {
        // SAFETY: a plain read.
        unsafe { IsWindowVisible(window as *mut c_void) != 0 }
    }

    /// A window's thread's other shown windows that can neither be activated nor clicked are
    /// hidden, and shown again; one that can be clicked, one already hidden, and the window itself
    /// are left as they are.
    #[test]
    fn only_the_threads_other_shown_inert_windows_are_hidden_and_they_are_shown_again() {
        let game = window(INERT_EX, WS_VISIBLE);
        let inert = window(INERT_EX, WS_VISIBLE);
        let clickable = window(0, WS_VISIBLE);
        let hidden_already = window(INERT_EX, 0);

        let hidden = hide_inert_thread_windows(game);
        assert_eq!(hidden, [inert]);
        assert!(!shown(inert));
        assert!(shown(game) && shown(clickable) && !shown(hidden_already));

        show_windows(&hidden);
        assert!(shown(inert));
        assert!(shown(game) && shown(clickable) && !shown(hidden_already));

        for w in [game, inert, clickable, hidden_already] {
            // SAFETY: windows this thread made above.
            unsafe { DestroyWindow(w as *mut c_void) };
        }
    }
}
