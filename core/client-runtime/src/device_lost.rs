//! What the player is told when the graphics device is lost, and what happens next.
//!
//! A lost device can't draw again: the driver removed or reset it, or the card stopped responding.
//! The client doesn't make a new one. It shows one modal error box saying the device was lost,
//! with what the device said of why under it, and when the player closes the box the frame loop
//! ends and the process exits with an error, so its crash report keeps the reason.

use crate::connect_failure::{ErrorPopup, ERROR_BOX_STYLE};
use crate::corestrings::{DisplayStringMode, CAPTION_ERROR};

/// The sentence the player reads.
pub const DEVICE_LOST: &str = "The graphics device was lost, and the game has to close.";

/// The box shown for a device lost as `reason` says: the sentence, then the reason.
#[must_use]
pub fn popup(reason: &str) -> ErrorPopup {
    ErrorPopup {
        mode: DisplayStringMode::Error,
        caption: CAPTION_ERROR.to_owned(),
        text: format!("{DEVICE_LOST}\n\n{reason}"),
        style: ERROR_BOX_STYLE,
    }
}

/// The error the run ends with, for the error stream and the crash report.
#[must_use]
pub fn exit_message(reason: &str) -> String {
    format!("the graphics device was lost: {reason}")
}
