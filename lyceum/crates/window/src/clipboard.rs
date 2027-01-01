//! The clipboard: the system's for a window, one of its own for a run without one, so that a test
//! never touches what the person copied.

use std::time::Duration;

/// Where texts are copied to and pasted from.
#[derive(Debug)]
pub(crate) enum Clipboard {
    /// The system's.
    System,
    /// One that nothing else sees.
    Own(String),
}

impl Clipboard {
    /// The text to paste, its lines ended the way egui ends them.
    pub fn get(&self) -> Option<String> {
        let text = match self {
            Clipboard::System => match patiently(dereth_clipboard::get_text) {
                Ok(text) => text?,
                Err(e) => {
                    tracing::warn!(?e, "the clipboard couldn't be read");
                    return None;
                }
            },
            Clipboard::Own(text) => text.clone(),
        };
        let text = text.replace("\r\n", "\n");
        (!text.is_empty()).then_some(text)
    }

    /// Copies a text.
    pub fn set(&mut self, text: String) {
        match self {
            Clipboard::System => {
                if let Err(e) = patiently(|| dereth_clipboard::set_text(&text)) {
                    tracing::warn!(?e, "the clipboard couldn't be written");
                }
            }
            Clipboard::Own(held) => *held = text,
        }
    }
}

/// Another program has the clipboard open for a moment now and then: asks again a few times.
fn patiently<T>(
    mut ask: impl FnMut() -> Result<T, dereth_clipboard::Error>,
) -> Result<T, dereth_clipboard::Error> {
    for _ in 0..8 {
        match ask() {
            Err(dereth_clipboard::Error::OpenFailed(_)) => {
                std::thread::sleep(Duration::from_millis(4));
            }
            other => return other,
        }
    }
    ask()
}
