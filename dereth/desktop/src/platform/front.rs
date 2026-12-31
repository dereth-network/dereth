//! Whether the client's window may take the front as it opens.
//!
//! On Windows a window comes forward when the program that started it is in front, and stays
//! behind when a background program started it. On macOS an app is made active as it finishes
//! launching, over whatever is in front, unless it asks not to be. So the client asks, and takes
//! the front only when the app in front is the one that started it: the launcher after Play, or a
//! terminal. An app opened in the background (`open -g`) stays behind, and one opened plainly is
//! brought forward by the system itself.

/// The app in front, as far as it can tell whether it started the client.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FrontApp {
    /// Its process id.
    pub pid: u32,
    /// Its bundle identifier, where it has one.
    pub bundle: Option<String>,
}

/// Whether `front` started the client: it is the client's parent process (`parent`), or the
/// bundle the client's environment says started its chain of processes (`started_from`, the
/// identifier macOS gives an app it opens, which every process the app starts inherits).
#[must_use]
pub fn started_by(front: &FrontApp, parent: u32, started_from: Option<&str>) -> bool {
    front.pid == parent
        || front
            .bundle
            .as_deref()
            .is_some_and(|b| !b.is_empty() && Some(b) == started_from)
}

/// Whether the app in front started the client (macOS).
#[cfg(target_os = "macos")]
#[must_use]
pub fn started_by_the_front_app() -> bool {
    use objc2_app_kit::NSWorkspace;
    let Some(app) = NSWorkspace::sharedWorkspace().frontmostApplication() else {
        return false;
    };
    let Ok(pid) = u32::try_from(app.processIdentifier()) else {
        return false;
    };
    let front = FrontApp {
        pid,
        bundle: app.bundleIdentifier().map(|b| b.to_string()),
    };
    let started_from = std::env::var("__CFBundleIdentifier").ok();
    started_by(
        &front,
        std::os::unix::process::parent_id(),
        started_from.as_deref(),
    )
}

/// Do one round of a client's loop, `what`, and let go of what the system's own calls in it left to
/// be let go of later (macOS), which nobody does for a program that runs its own loop: a closed
/// window would be kept for good, with its last picture. So would its layer by what a thread
/// without a loop of the system's changed on it, which is handed on here.
pub fn round<T>(what: impl FnOnce() -> T) -> T {
    #[cfg(target_os = "macos")]
    {
        objc2::rc::autoreleasepool(|_| {
            let done = what();
            objc2_quartz_core::CATransaction::flush();
            done
        })
    }
    #[cfg(not(target_os = "macos"))]
    what()
}

/// A window has opened (macOS): the client stands in the Dock, and Quit closes the window in front.
/// Asked on the program's first thread, and nothing on another.
#[cfg(target_os = "macos")]
pub fn window_opened() {
    stand_in_dock(true);
    dereth_console::quit_closes_window();
}

/// Have the client stand in the Dock and among the open apps, or not (macOS): it does while it has
/// a window. Asked on the program's first thread, and nothing on another.
#[cfg(target_os = "macos")]
pub fn stand_in_dock(stand: bool) {
    use objc2_app_kit::{NSApplication, NSApplicationActivationPolicy as Policy};
    let Some(first_thread) = objc2::MainThreadMarker::new() else {
        return;
    };
    let policy = if stand {
        Policy::Regular
    } else {
        Policy::Accessory
    };
    let app = NSApplication::sharedApplication(first_thread);
    if app.activationPolicy() != policy {
        app.setActivationPolicy(policy);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app(pid: u32, bundle: Option<&str>) -> FrontApp {
        FrontApp {
            pid,
            bundle: bundle.map(str::to_owned),
        }
    }

    /// Behaviour: frame.window.a-window-opened-from-behind-on-macos-stays-behind
    #[test]
    fn only_the_app_that_started_the_client_lets_it_take_the_front() {
        // The launcher, in front, started it directly.
        assert!(started_by(
            &app(500, Some("net.example.launcher")),
            500,
            None
        ));
        // A terminal in front: the shell started it, and the terminal's bundle is inherited.
        assert!(started_by(
            &app(400, Some("com.apple.Terminal")),
            700,
            Some("com.apple.Terminal")
        ));
        // Opened in the background: the system started it under its own bundle, and something
        // else is in front.
        assert!(!started_by(
            &app(300, Some("com.apple.finder")),
            1,
            Some("net.example.client")
        ));
        // Nothing to tell by.
        assert!(!started_by(&app(300, None), 1, None));
        assert!(!started_by(&app(300, Some("")), 1, Some("")));
    }
}
