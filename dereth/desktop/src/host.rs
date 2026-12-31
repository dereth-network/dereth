//! The desktop host: what the client shell is given on a desktop -- the `winit` window and the
//! system clock, the operating system's time zone and URL launch, the `cpal` sound output, the
//! system clipboard, the system cursors and the window's hold on the pointer -- for the product
//! `P`.

use std::marker::PhantomData;

use dereth_client_runtime::app::StartupError;
use dereth_client_runtime::config::Config;
use dereth_client_shell::cursor::CursorImages;
use dereth_client_shell::platform::host::{Host, OpenedPlatform};

use crate::Product;

/// The developer switch that draws the classic interface's text with the carried fonts on
/// Windows: set to `carried`, in a client built with the `carried-fonts` feature.
#[cfg(all(windows, feature = "carried-fonts"))]
pub const CLASSIC_FONTS: &str = "DERETH_CLASSIC_FONTS";

/// The desktop, as the client shell's host, for product `P`.
#[derive(Debug, Clone, Copy, Default)]
pub struct Desktop<P: Product>(PhantomData<P>);

impl<P: Product> Host for Desktop<P> {
    const BUILD_ID: &'static str = P::BUILD_ID;
    const BUILD_COMMIT: &'static str = P::BUILD_COMMIT;

    type Clipboard = crate::clipboard::SystemClipboard;

    fn open_platform(
        cfg: &Config,
        events: dereth_client_shell::platform::window::WindowEvents,
    ) -> Result<OpenedPlatform, StartupError> {
        crate::launch::open_platform::<P>(cfg, events)
    }

    fn close_window(window: Box<dyn dereth_client_shell::platform::window::WindowHost>) {
        crate::platform::window::close_window(window);
    }

    fn local_utc_offset_secs(unix_secs: i64) -> i32 {
        crate::platform::local_utc_offset_secs(unix_secs)
    }

    fn launch_uri(url: &str) -> i32 {
        crate::launch::launch_uri(url)
    }

    fn install_default_output() {
        crate::audio::install_default_output();
    }

    fn clipboard() -> Self::Clipboard {
        crate::clipboard::SystemClipboard
    }

    fn cursor_images(window: Option<isize>) -> Box<dyn CursorImages> {
        P::cursor_images(window)
    }

    /// The Windows font system on Windows; elsewhere the fonts the client carries, drawn as the
    /// Windows font system draws them. In a Windows client built with `carried-fonts`,
    /// `DERETH_CLASSIC_FONTS=carried` draws with the carried fonts too, to compare the two.
    fn classic_fonts() -> Option<std::sync::Arc<dyn dereth_classic_dat::fonts::FontSource>> {
        #[cfg(windows)]
        {
            #[cfg(feature = "carried-fonts")]
            if std::env::var_os(CLASSIC_FONTS).is_some_and(|v| v == "carried") {
                return Some(std::sync::Arc::new(dereth_classic_fonts::ShippedFonts));
            }
            Some(std::sync::Arc::new(dereth_classic_gdi::fonts::SystemFonts))
        }
        #[cfg(not(windows))]
        {
            Some(std::sync::Arc::new(dereth_classic_fonts::ShippedFonts))
        }
    }

    fn caret_blink_secs() -> f64 {
        crate::platform::window::caret_blink_time_seconds()
    }

    fn classic_help_book() -> Result<Option<Vec<u8>>, String> {
        let Some(path) = std::env::var_os("DERETH_CLASSIC_HELP_BOOK") else {
            return Ok(None);
        };
        read_help_book(std::path::Path::new(&path))
    }

    fn classic_welcome() -> String {
        std::env::var("DERETH_CLASSIC_WELCOME").unwrap_or_default()
    }

    fn pointer(window: Option<isize>) -> Box<dyn dereth_client_shell::pointer::HostPointer> {
        crate::cursor::desktop_pointer(window)
    }

    fn gamepad() -> Box<dyn dereth_client_shell::gamepad::HostGamepad> {
        Box::new(crate::gamepad::DesktopGamepad)
    }

    fn movie_bytes(path: &std::path::Path) -> Option<Vec<u8>> {
        std::fs::read(path).ok()
    }
}

fn read_help_book(path: &std::path::Path) -> Result<Option<Vec<u8>>, String> {
    if !path.exists() {
        return Ok(None);
    }
    std::fs::read(path)
        .map(Some)
        .map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests {
    //! Behaviour: none (the desktop supplies bytes and distinguishes absent from unreadable help).
    use super::*;

    #[test]
    fn help_loading_distinguishes_missing_unreadable_and_readable_resources() {
        let dir = std::env::temp_dir().join(format!("dereth-host-help-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("help.json");
        assert_eq!(read_help_book(&path).unwrap(), None);
        assert!(read_help_book(&dir).is_err());
        std::fs::write(&path, b"host supplied bytes").unwrap();
        assert_eq!(
            read_help_book(&path).unwrap(),
            Some(b"host supplied bytes".to_vec())
        );
        std::fs::remove_file(path).unwrap();
        std::fs::remove_dir(dir).unwrap();
    }
}
