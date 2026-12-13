//! A test's watch on its client's window (only with `--start-behind`): where the window in front
//! is and whose, and each message that makes the game's window active, gives it the keyboard or
//! shows it, with the client's own code that caused it, in the host's log. It reads, and never
//! touches any window: the messages are passed on as they came.

use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering};

use windows_sys::Win32::Foundation::{CloseHandle, HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::System::Threading::{
    GetCurrentThreadId, OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32,
    PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetActiveWindow, GetFocus};
use windows_sys::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};

use crate::image::{chain, chain_into};

/// Where the client's own handling of its window's messages goes on, past the watch.
static TRAMPOLINE: AtomicUsize = AtomicUsize::new(0);
/// The client's code, as its image says: where its return addresses lie.
static CODE_FROM: AtomicUsize = AtomicUsize::new(0);
static CODE_TO: AtomicUsize = AtomicUsize::new(0);
/// The lines the watch has written, at most [`MOST_LINES`].
static LINES: AtomicU32 = AtomicU32::new(0);
const MOST_LINES: u32 = 200;

/// The messages the watch notes, by number.
const WATCHED: &[(u32, &str)] = &[
    (0x0006, "WM_ACTIVATE"),
    (0x0007, "WM_SETFOCUS"),
    (0x0018, "WM_SHOWWINDOW"),
    (0x001C, "WM_ACTIVATEAPP"),
    (0x0086, "WM_NCACTIVATE"),
];

/// Watch from now on: the client's handling goes on at `trampoline`, and its image is the one at
/// `base`.
pub(super) fn arm(trampoline: usize, base: usize) {
    code_at(base);
    TRAMPOLINE.store(trampoline, Ordering::Release);
}

/// The client's code is that of the image at `base`, for the calls a stack walk names.
pub(super) fn code_at(base: usize) {
    // SAFETY: the program's own headers, mapped in its first page: the PE header's offset, then
    // its optional header's size and start of code.
    let (size, start) = unsafe {
        let pe = base + *((base + 0x3C) as *const u32) as usize;
        let opt = pe + 24;
        (
            *((opt + 4) as *const u32) as usize,
            *((opt + 20) as *const u32) as usize,
        )
    };
    CODE_FROM.store(base + start, Ordering::Relaxed);
    CODE_TO.store(base + start + size, Ordering::Relaxed);
}

/// The window in front, whose it is, and where this thread's active window and keyboard are, for
/// the log at `when`.
pub(super) fn foreground(when: &str) -> String {
    // SAFETY: each call only reads the system's state; the process is opened to read its name
    // alone, and closed.
    unsafe {
        let front = GetForegroundWindow();
        let mut pid = 0u32;
        let thread = GetWindowThreadProcessId(front, &raw mut pid);
        let mut name = String::from("?");
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if !h.is_null() {
            let mut buf = [0u16; 260];
            let mut len = u32::try_from(buf.len()).unwrap_or(0);
            if QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, buf.as_mut_ptr(), &raw mut len)
                != 0
            {
                let path = String::from_utf16_lossy(&buf[..len as usize]);
                name = path.rsplit('\\').next().unwrap_or(&path).to_owned();
            }
            CloseHandle(h);
        }
        format!(
            "window watch ({when}): in front {:#x} of {name} (pid {pid}{}), this thread's {}; active {:#x}, keyboard {:#x}",
            front as usize,
            if pid == std::process::id() {
                ", this process"
            } else {
                ""
            },
            if thread == GetCurrentThreadId() {
                "in front"
            } else {
                "not in front"
            },
            GetActiveWindow() as usize,
            GetFocus() as usize,
        )
    }
}

/// The client's own calls the message came through, nearest first, as return addresses into its
/// code. The stack holds stale values too, left by calls that have returned, so a value counts
/// only as part of a chain: the nearest is a call through a pointer or an import (the client's
/// call into the system, which sent the message), and each one further out a direct call of the
/// function holding the one before it. Calls through a pointer further out can't be checked and
/// are left out.
fn callers() -> String {
    named(chain(
        stack(),
        |a| {
            // SAFETY: the client's own code, mapped and readable, within six bytes of a place inside
            // it (each value is at least six past its start).
            unsafe { *(a as *const u8) }
        },
        4,
    ))
}

/// The client's own calls that reached its function at `into` (which a hook of ours stands in
/// for), nearest first: as [`callers`], the nearest a direct call of `into`.
pub(super) fn calls_into(into: usize) -> String {
    named(chain_into(
        stack(),
        |a| {
            // SAFETY: as in `callers`.
            unsafe { *(a as *const u8) }
        },
        4,
        into,
    ))
}

/// The values on this thread's stack, from this frame out, that point into the client's code.
fn stack() -> Vec<usize> {
    let (from, to) = (
        CODE_FROM.load(Ordering::Relaxed),
        CODE_TO.load(Ordering::Relaxed),
    );
    let mark = 0u32;
    let mut at = (&raw const mark) as usize & !3;
    let top: usize;
    // SAFETY: the thread's own stack base, from its thread block.
    unsafe {
        std::arch::asm!("mov {}, fs:[4]", out(reg) top, options(nostack, readonly, preserves_flags));
    }
    let top = top.min(at + 0x1_0000);
    let mut stack = Vec::new();
    while at + 4 <= top {
        // SAFETY: this thread's stack, between its frame and its base.
        let v = unsafe { *(at as *const usize) };
        if from != 0 && v >= from + 6 && v < to {
            stack.push(v);
        }
        at += 4;
    }
    stack
}

/// A chain of return addresses as the log gives it.
fn named(found: Vec<usize>) -> String {
    if found.is_empty() {
        "no call of the client's".to_owned()
    } else {
        found
            .iter()
            .map(|v| format!("{v:#010x}"))
            .collect::<Vec<_>>()
            .join(" < ")
    }
}

/// `game-window-messages`: a message of the game's window, noted when it is watched, then the
/// client's own handling of it.
pub(super) unsafe extern "system" fn window_message(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let named = WATCHED.iter().find(|&&(m, _)| m == msg).map(|&(_, n)| n);
    let say = |line: String| {
        if LINES.fetch_add(1, Ordering::Relaxed) < MOST_LINES {
            if let Some(path) = super::LOG.get() {
                super::log(path, &line);
            }
        }
    };
    if let Some(name) = named {
        say(format!(
            "window watch: {name} wparam {wparam:#x} lparam {lparam:#x}, through {}",
            callers()
        ));
        say(foreground(name));
    }
    let at = TRAMPOLINE.load(Ordering::Acquire);
    if at == 0 {
        return 0;
    }
    // SAFETY: the trampoline `start` wrote for this entry: the moved bytes, then the rest of the
    // client's window handling, called as the system called it.
    let answer = unsafe {
        let original: unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT =
            std::mem::transmute::<usize, _>(at);
        original(hwnd, msg, wparam, lparam)
    };
    if named == Some("WM_SHOWWINDOW") {
        say(foreground("WM_SHOWWINDOW, after the client's own handling"));
    }
    answer
}
