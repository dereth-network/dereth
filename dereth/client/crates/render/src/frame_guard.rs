//! Work handed to a device outside an open frame.
//!
//! A draw, a viewport or a depth clear is recorded into the frame's command buffer (Vulkan) or
//! command list (Direct3D 12), and those are only recording between `begin_frame` and
//! `end_frame`. Outside them a driver handed a command anyway does whatever it does: one has been
//! seen to crash. `wgpu` queues its draws into the frame instead, so there it is the same mistake
//! without the hazard, and it is refused the same way.

use std::cell::Cell;

/// The refusal of work handed to a device outside an open frame.
///
/// A debug build stops at the call. A release build skips it and logs one error for each stretch
/// between frames, so a loop that keeps drawing cannot flood the log.
#[derive(Debug, Default)]
pub(crate) struct OutsideFrame {
    /// The frame stamp of the stretch between frames that last logged.
    logged: Cell<Option<u64>>,
    /// How many calls were refused.
    refused: Cell<u64>,
}

impl OutsideFrame {
    /// Whether `what` may be recorded now: only inside an open frame. `frame_stamp` names the
    /// stretch a refusal happens in; it changes when a frame ends.
    ///
    /// The refusal names the code that drew. Every function between it and this one carries
    /// `#[track_caller]`, so the location this sees is the first caller outside the device.
    ///
    /// # Panics
    /// In a debug build, when no frame is open.
    #[track_caller]
    pub(crate) fn allows(&self, frame_open: bool, frame_stamp: u64, what: &str) -> bool {
        if frame_open {
            return true;
        }
        let at = std::panic::Location::caller();
        debug_assert!(
            frame_open,
            "{what} outside an open frame at {at}: nothing is recording until begin_frame"
        );
        self.refuse(frame_stamp, what, at);
        false
    }

    /// Count a refused call made at `at`, and log it when it is the first since the last frame
    /// ended. Returns whether it logged.
    fn refuse(&self, frame_stamp: u64, what: &str, at: &std::panic::Location<'_>) -> bool {
        self.refused.set(self.refused.get() + 1);
        if self.logged.replace(Some(frame_stamp)) == Some(frame_stamp) {
            return false;
        }
        tracing::error!(
            "{what} outside an open frame at {at} was skipped: nothing is recording until \
             begin_frame ({} refused so far)",
            self.refused.get()
        );
        true
    }

    /// How many calls were refused.
    #[cfg(test)]
    pub(crate) fn refused(&self) -> u64 {
        self.refused.get()
    }
}

/// Test builds: run `call`, which hands a device `what` outside an open frame, and check it was
/// refused the way this build refuses it: a debug build panics naming it, a release build returns.
/// The debug build's message is returned.
#[cfg(test)]
pub(crate) fn expect_refused<R>(what: &str, call: impl FnOnce() -> R) -> Option<String> {
    let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(call));
    if cfg!(debug_assertions) {
        let Err(panic) = r else {
            panic!("a debug build stops at {what} outside an open frame, and this one returned");
        };
        let message = panic
            .downcast_ref::<String>()
            .map(String::as_str)
            .or_else(|| panic.downcast_ref::<&str>().copied())
            .unwrap_or_default();
        assert!(
            message.contains(&format!("{what} outside an open frame")),
            "{message}"
        );
        Some(message.to_owned())
    } else {
        assert!(
            r.is_ok(),
            "a release build skips {what} outside an open frame"
        );
        None
    }
}

/// Draws the device would not make, skipped so the rest of the frame is still drawn.
///
/// A draw can fail on its own (its vertices are not whole vertices, a picture it names is not
/// held, a state the device cannot make): the device draws nothing for it and the frame goes on,
/// so one bad draw never takes the rest of the world with it. Only a lost device ends the frame.
/// One error is logged when failures start again after a frame without any, naming the draw and
/// what failed, so a draw failing every frame cannot flood the log.
#[derive(Debug, Default)]
pub(crate) struct FailedDraws {
    /// The frame stamp of the last failure.
    last: Cell<Option<u64>>,
    /// How many draws failed.
    failed: Cell<u64>,
}

impl FailedDraws {
    /// `result`, the outcome of `what` drawn at `at` in frame `frame_stamp`: a lost device as it
    /// is, any other failure counted, logged when it starts a stretch, and skipped.
    ///
    /// # Errors
    /// [`RenderError::DeviceLost`](crate::RenderError::DeviceLost), unchanged.
    pub(crate) fn skip(
        &self,
        result: Result<(), crate::RenderError>,
        frame_stamp: u64,
        what: &str,
        at: &std::panic::Location<'_>,
    ) -> Result<(), crate::RenderError> {
        match result {
            Ok(()) => Ok(()),
            Err(e @ crate::RenderError::DeviceLost { .. }) => Err(e),
            Err(e) => {
                self.note(frame_stamp, what, &e, at);
                Ok(())
            }
        }
    }

    /// Count a failure of `what` at `at` in frame `frame_stamp`, and log it when the frame before
    /// had none. Returns whether it logged.
    fn note(
        &self,
        frame_stamp: u64,
        what: &str,
        e: &crate::RenderError,
        at: &std::panic::Location<'_>,
    ) -> bool {
        self.failed.set(self.failed.get() + 1);
        let last = self.last.replace(Some(frame_stamp));
        if last.is_some_and(|l| l == frame_stamp || l + 1 == frame_stamp) {
            return false;
        }
        tracing::error!(
            "{what} at {at} failed and was skipped, and the rest of the frame drawn: {e} \
             ({} failed so far)",
            self.failed.get()
        );
        true
    }

    /// How many draws failed.
    pub(crate) fn failed(&self) -> u64 {
        self.failed.get()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Inside an open frame everything is allowed and nothing is counted.
    #[test]
    fn inside_an_open_frame_every_call_is_allowed() {
        let guard = OutsideFrame::default();
        assert!(guard.allows(true, 0, "a draw"));
        assert!(guard.allows(true, 7, "a draw"));
        assert_eq!(guard.refused(), 0);
    }

    /// A debug build stops at a call made outside a frame, naming it.
    #[cfg(debug_assertions)]
    #[test]
    #[should_panic(expected = "a draw outside an open frame")]
    fn a_debug_build_stops_at_a_call_outside_a_frame() {
        let _ = OutsideFrame::default().allows(false, 0, "a draw");
    }

    /// A release build skips a call made outside a frame and counts it.
    #[cfg(not(debug_assertions))]
    #[test]
    fn a_release_build_skips_a_call_outside_a_frame() {
        let guard = OutsideFrame::default();
        assert!(!guard.allows(false, 0, "a draw"));
        assert_eq!(guard.refused(), 1);
    }

    /// Every refusal is counted, but only the first of each stretch between frames is logged.
    #[test]
    fn one_error_is_logged_for_each_stretch_between_frames() {
        let guard = OutsideFrame::default();
        let here = std::panic::Location::caller();
        assert!(guard.refuse(3, "a draw", here), "the first refusal logs");
        assert!(
            !guard.refuse(3, "a draw", here),
            "a second one in the same stretch does not"
        );
        assert!(!guard.refuse(3, "a viewport", here));
        assert!(
            guard.refuse(4, "a draw", here),
            "after the next frame it logs again"
        );
        assert_eq!(guard.refused(), 4);
    }

    /// A failed draw is skipped and counted, a lost device is not, and one error is logged for
    /// each run of frames with failures.
    #[test]
    fn a_failed_draw_is_skipped_and_logged_once_for_each_run_of_frames() {
        let failed = FailedDraws::default();
        let here = std::panic::Location::caller();
        let bad = || Err(crate::RenderError::Unsupported("a test failure"));
        assert!(failed.skip(bad(), 3, "a draw", here).is_ok());
        assert_eq!(failed.failed(), 1);
        let lost = failed.skip(
            Err(crate::RenderError::DeviceLost {
                reason: "gone".into(),
            }),
            3,
            "a draw",
            here,
        );
        assert!(
            matches!(lost, Err(crate::RenderError::DeviceLost { .. })),
            "a lost device still ends the frame"
        );
        assert_eq!(failed.failed(), 1, "and is not counted as a skipped draw");
        let e = crate::RenderError::Unsupported("a test failure");
        assert!(
            !failed.note(3, "a draw", &e, here),
            "the same frame: not again"
        );
        assert!(
            !failed.note(4, "a draw", &e, here),
            "the next frame: still the same run"
        );
        assert!(
            failed.note(6, "a draw", &e, here),
            "after a frame without: logged again"
        );
        assert_eq!(failed.failed(), 4);
    }
}
