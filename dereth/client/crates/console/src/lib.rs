//! The desktop's native console attachment, error box, read-only display queries, window class
//! icon, the game window's thread's inert windows, what Quit does in a Mac's menu, and how the
//! program's heaps give memory back.
//!
//! **Depends on** no other crate. **Used by** the client
//! (`dereth-client`) and the desktop host (`dereth-desktop`).
//!
//! **Must never** own or close a native handle, retain a caller's buffer or reach the client
//! runtime. Unsafe calls are confined to console attachment, the modal error box, the
//! read-only caret/monitor queries, the executable's shared icon on a window's class, hiding
//! and showing again the inert windows of the game window's thread, one item of a Mac's menu, and
//! what the program's heaps hold unused.
//! Each call returns plain values and keeps its buffers local.
//!
//! Under the windows subsystem Windows creates no console, and this crate never makes one: a player
//! who starts the client from Explorer or from the launcher sees the game's window and nothing
//! else. [`attach`] only borrows a console that already exists:
//!
//! | how the client was started | what [`attach`] does | what the user sees |
//! |---|---|---|
//! | from a terminal | `AttachConsole(ATTACH_PARENT_PROCESS)` | output in that terminal |
//! | from Explorer, or from the launcher | `AttachConsole` fails; nothing else is called | no console |
//! | with `--no-console` | nothing is called | no console |
//!
//! So a developer who wants the client's stderr starts it from a terminal (or passes `--log-file`
//! for the same lines in a file); nobody else is shown a console window.

#![deny(unsafe_code)]

#[cfg(windows)]
#[allow(unsafe_code)]
mod windows;

#[cfg(windows)]
#[allow(unsafe_code)]
mod message_box;

#[cfg(windows)]
#[allow(unsafe_code)]
mod desktop_queries;

#[cfg(windows)]
#[allow(unsafe_code)]
mod front;

#[cfg(windows)]
#[allow(unsafe_code)]
mod window_class;

#[cfg(windows)]
#[allow(unsafe_code)]
mod thread_windows;

#[cfg(windows)]
#[allow(unsafe_code)]
mod memory;

#[cfg(all(target_os = "linux", target_env = "gnu"))]
#[allow(unsafe_code)]
mod glibc;

#[cfg(target_os = "macos")]
#[allow(unsafe_code)]
mod quit;

/// Have Quit in a Mac's application menu, and Command+Q with it, close the window in front as its
/// red button does. The menu's own ends the program on the spot: the character isn't logged off,
/// nothing is saved, and the program's other games go with it. Asked on the program's first
/// thread, once there is a menu.
#[cfg(target_os = "macos")]
pub fn quit_closes_window() {
    quit::quit_closes_window();
}

/// How much of the program's heaps is in use, and how much they hold, in bytes; nothing off
/// Windows.
#[must_use]
pub fn heap_use() -> (usize, usize) {
    #[cfg(windows)]
    {
        memory::heap_use()
    }
    #[cfg(not(windows))]
    {
        (0, 0)
    }
}

/// Have the program's heaps hand back to the system what they hold unused, on Windows and on
/// Linux with glibc.
pub fn give_back_unused_memory() {
    #[cfg(windows)]
    memory::give_back_unused_memory();
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    glibc::give_back_unused_memory();
}

/// Have the program's threads share four heaps on Linux. glibc makes up to eight for each
/// processor, each of which keeps what is freed in it, so a game whose window is opened and closed
/// again would hold more each time. Asked before the first thread is started.
pub fn share_heaps() {
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    glibc::share_heaps(4);
}

/// The system's caret interval in milliseconds; 530 on hosts without the native query.
#[must_use]
pub fn caret_blink_millis() -> u32 {
    #[cfg(windows)]
    {
        desktop_queries::caret_blink_millis()
    }
    #[cfg(not(windows))]
    {
        530
    }
}

/// Let the process `process` bring a window of its own to the front, which Windows allows only a
/// process the one in front has started or let; `false` when this one may not let it either.
pub fn allow_front(process: u32) -> bool {
    #[cfg(windows)]
    {
        front::allow_front(process)
    }
    #[cfg(not(windows))]
    {
        let _ = process;
        true
    }
}

/// The usable monitor rectangle, without owning the supplied opaque handle.
#[must_use]
pub fn monitor_work_area(handle: isize) -> Option<(i32, i32, i32, i32)> {
    #[cfg(windows)]
    {
        desktop_queries::monitor_work_area(handle)
    }
    #[cfg(not(windows))]
    {
        let _ = handle;
        None
    }
}

/// Put the executable's own icon `resource` on the class of `window` (a native window handle this
/// process made) as the class's big and small icons, at the system's standard sizes. Returns
/// whether both loaded; one that did not is left off, and the class keeps what it had there.
///
/// A window's own icons are what its title bar and taskbar button show. The class's are what the
/// taskbar shows when it asks the window for its icon and the window's thread does not answer in
/// time, which it reads without the thread. A class with none leaves the button the system's
/// generic icon, and the taskbar keeps that until the window's icon next changes.
///
/// The icons are shared ones, which the system owns: nothing here is ever freed, and calling this
/// again loads nothing new. Off Windows nothing is done, and nothing loads.
pub fn set_class_icon(window: isize, resource: u16) -> bool {
    #[cfg(windows)]
    {
        window_class::set_class_icon(window, resource)
    }
    #[cfg(not(windows))]
    {
        let _ = (window, resource);
        false
    }
}

/// Hide the other top-level windows of the thread that made `window` (a native window handle this
/// process made) that are shown but can neither be activated nor clicked, and answer which were
/// hidden, for [`show_windows`] to show again. Nothing is moved, reordered or activated.
///
/// Windows brings a window minimized from the front back in front of the others when its window
/// menu's Restore restores it, but only while no other window of its thread is shown, even one
/// that draws nothing and that nothing can reach: with one, the window is restored behind whatever
/// is in front. The event loop keeps such a window on the game window's thread, so the game hides
/// it while its window is minimized. Off Windows nothing is done.
#[must_use]
pub fn hide_inert_thread_windows(window: isize) -> Vec<isize> {
    #[cfg(windows)]
    {
        thread_windows::hide_inert_thread_windows(window)
    }
    #[cfg(not(windows))]
    {
        let _ = window;
        Vec::new()
    }
}

/// Show again the windows [`hide_inert_thread_windows`] hid, where they were. One that has gone
/// since is skipped. Off Windows nothing is done.
pub fn show_windows(windows: &[isize]) {
    #[cfg(windows)]
    {
        thread_windows::show_windows(windows);
    }
    #[cfg(not(windows))]
    {
        let _ = windows;
    }
}

/// Show the operating system's modal error box and return when the player has closed it.
///
/// This is the other thing the client says outside its own window: the box it shows when its
/// first connection fails, before it has a screen to say it on. `style` is the box's style bits
/// (the buttons, the icon, top-most); the box has no owner window.
///
/// Off Windows nothing is shown: the caller has already logged the same text (on stderr), which
/// is the only surface such a build has.
pub fn error_box(caption: &str, text: &str, style: u32) {
    #[cfg(windows)]
    {
        message_box::error_box(caption, text, style);
    }
    #[cfg(not(windows))]
    {
        let _ = (caption, text, style);
    }
}

/// What [`attach`] found, or made.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Console {
    /// `AttachConsole(ATTACH_PARENT_PROCESS)` succeeded: the client is writing to the terminal it
    /// was started from. Note that the shell does **not** wait for a windows-subsystem process, so
    /// output arrives after the prompt has come back. That is the shell's behaviour and not
    /// something the client can change from this side; a launcher that waits on the process
    /// (`Start-Process -PassThru` + `WaitForExit`) rather than on a pipe sees all of it.
    Parent,
    /// The process already had a console, so neither call was needed. Unreachable while the binary
    /// is linked for the windows subsystem, and correct if it ever is not.
    Existing,
    /// There was no console to borrow -- the Explorer and launcher case -- or this is not
    /// Windows. Output goes nowhere; the run is otherwise unaffected, which is why this is a value
    /// and not an error. No console is created in its place.
    None,
}

impl Console {
    /// Whether anything can be written. For a caller that wants to say so in a log.
    #[must_use]
    pub fn is_open(self) -> bool {
        self != Self::None
    }
}

/// Borrow the console of whatever started us, if it has one. A console is never created.
///
/// Call this **first thing in `main`**, before anything writes to stdout or stderr: `std` resolves
/// the standard handles when it writes, and a write that happens first goes nowhere.
///
/// Never called when `--no-console` was given -- that switch is precisely "do not call this".
#[must_use]
pub fn attach() -> Console {
    #[cfg(windows)]
    {
        windows::attach()
    }
    #[cfg(not(windows))]
    {
        // The non-Windows build of the client exists to keep `cargo check` honest on a non-Windows
        // host; it cannot open a device or a window either. The process keeps whatever streams it
        // was started with, which on a Unix shell is the terminal, so there is nothing to do and
        // nothing is lost.
        Console::None
    }
}
