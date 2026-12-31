//! The host: what a desktop window or a browser page gives the shell, as one type the shell is
//! generic over.
//!
//! Every item is an associated function or type, so a host is a choice made at compile time and
//! costs nothing at run time: the desktop client names its host once (`dereth_client::Desktop`),
//! the browser client names its own, and a headless run or a test names [`NullHost`].

use dereth_client_runtime::app::{Platform, StartupError};
use dereth_client_runtime::config::Config;
use dereth_render::device::WindowHandles;

use super::window::WindowEvents;
use crate::clipboard::HostClipboard;
use crate::cursor::{CursorImages, PortableCursors};

/// The classic interface's fonts, as a host hands them over ([`Host::classic_fonts`]).
pub use dereth_classic_dat::fonts::FontSource;

/// What the shell needs from the platform under it.
pub trait Host: 'static {
    /// The program's name and version, as `@version` prints them after "Client version" (for
    /// example `dereth-client 0.1.3`).
    const BUILD_ID: &'static str;

    /// The commit the program was built from, as `@report` names it; `unknown` when the build
    /// did not say.
    const BUILD_COMMIT: &'static str = "unknown";

    /// The host clipboard the shell mirrors each frame.
    type Clipboard: HostClipboard;

    /// The windowed platform: the window and its event loop, the clock, the pacer and the error
    /// box, with the window's raw handles for the device. `events` is the queue the window fills
    /// and the shell routes.
    ///
    /// # Errors
    /// [`StartupError::Device`] when the window cannot be made.
    fn open_platform(cfg: &Config, events: WindowEvents) -> Result<OpenedPlatform, StartupError>;

    /// Close a window of [`Self::open_platform`]'s in a run that goes on, so that it can open
    /// another later.
    fn close_window(window: Box<dyn super::window::WindowHost>) {
        drop(window);
    }

    /// The shift from UTC the host's `localtime` would apply to `unix_secs`, in seconds, for
    /// every local date the client draws.
    fn local_utc_offset_secs(unix_secs: i64) -> i32;

    /// Hand `url` to the host to open: `33` when it was handed on, as the desktop launch answers,
    /// `0` when it was not.
    fn launch_uri(url: &str) -> i32;

    /// Install the host's sound output as the mixer's default endpoint. Idempotent.
    fn install_default_output();

    /// The clipboard, for one front end's life.
    fn clipboard() -> Self::Clipboard;

    /// The cursor images, put on `window` (the native handle, `None` without one).
    fn cursor_images(window: Option<isize>) -> Box<dyn CursorImages>;

    /// The fonts the classic interface's text is drawn with; `None` on a host that has none,
    /// where the classic interface is not offered.
    fn classic_fonts() -> Option<std::sync::Arc<dyn dereth_classic_dat::fonts::FontSource>> {
        None
    }

    /// The Horizon interface's own art (its pieces and fonts) as the host has it now. By default
    /// the art the client carries built in, which every build but the browser's module does.
    fn horizon_art() -> HorizonArt {
        dereth_horizon::pieces::Pieces::built_in().map_or_else(
            || {
                HorizonArt::Unavailable(
                    dereth_client_contract::options::interface::REQUIRES_HORIZON_ART.to_owned(),
                )
            },
            |pieces| HorizonArt::Ready(std::sync::Arc::new(pieces)),
        )
    }

    /// The host's current text caret blink interval, in seconds.
    fn caret_blink_secs() -> f64 {
        dereth_client_contract::window_proc::caret_blink_time_seconds_from_millis(530)
    }

    /// An optional externally supplied help book, before portable decoding.
    ///
    /// # Errors
    /// A configured, existing book cannot be read.
    fn classic_help_book() -> Result<Option<Vec<u8>>, String> {
        Ok(None)
    }

    /// Welcome text used when the server supplies none.
    fn classic_welcome() -> String {
        String::new()
    }

    /// The host's hold on the pointer during a camera drag, over `window` (the native handle,
    /// `None` without one), for one front end's life. A host with none never holds the pointer:
    /// every drag keeps it shown.
    fn pointer(_window: Option<isize>) -> Box<dyn crate::pointer::HostPointer> {
        Box::new(crate::pointer::NoPointerHold)
    }

    /// The host's pad, for one front end's life, asked for only when the front end has a window;
    /// a host with none reads nothing.
    fn gamepad() -> Box<dyn crate::gamepad::HostGamepad> {
        Box::new(crate::gamepad::NoGamepad)
    }

    /// Read an install movie lazily. Missing or unreadable resources are skipped silently.
    fn movie_bytes(_path: &std::path::Path) -> Option<Vec<u8>> {
        None
    }
}

/// A platform as a host opens it: the runtime's platform, and the raw handles of its window that
/// the device makes its surface from.
///
/// The handles travel beside the platform rather than in it: the runtime takes the window through
/// its own window seam, which has no handles, and only the device needs them.
#[derive(Debug)]
pub struct OpenedPlatform {
    /// The window, the clock, the pacer and the error box, which the runtime takes.
    pub platform: Platform,
    /// The window's two raw handles; `None` where the window gives none, and the device is made
    /// without them (offscreen, or on a page's canvas).
    pub render_handles: Option<WindowHandles>,
}

impl From<Platform> for OpenedPlatform {
    /// A platform whose window gives the device no handles.
    fn from(platform: Platform) -> Self {
        Self {
            platform,
            render_handles: None,
        }
    }
}

/// The Horizon interface's art as a host has it.
#[derive(Debug, Clone)]
pub enum HorizonArt {
    /// The art: the interface can be shown.
    Ready(std::sync::Arc<dereth_horizon::pieces::Pieces>),
    /// On its way: a choice of the interface waits, and is followed once the art is in.
    Loading,
    /// Not to be had, and why: a choice of the interface is refused with that reason.
    Unavailable(String),
}

/// The host with nothing under it: no window, UTC, nothing launched, no sound, an empty
/// clipboard and cursors that are resolved and never installed. What a headless run and the
/// shell's own tests stand on.
#[derive(Debug, Clone, Copy, Default)]
pub struct NullHost;

impl Host for NullHost {
    const BUILD_ID: &'static str = concat!("dereth-client ", env!("CARGO_PKG_VERSION"));

    type Clipboard = crate::clipboard::NoClipboard;

    fn open_platform(_cfg: &Config, _events: WindowEvents) -> Result<OpenedPlatform, StartupError> {
        Err(StartupError::Device {
            cause: "this host has no window".to_string(),
        })
    }

    fn local_utc_offset_secs(_unix_secs: i64) -> i32 {
        0
    }

    fn launch_uri(_url: &str) -> i32 {
        0
    }

    fn install_default_output() {}

    fn clipboard() -> Self::Clipboard {
        crate::clipboard::NoClipboard
    }

    fn cursor_images(_window: Option<isize>) -> Box<dyn CursorImages> {
        Box::new(PortableCursors)
    }
}
