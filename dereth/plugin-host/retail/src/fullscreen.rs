//! The full-screen fallback (the client fix `full-screen-fallback`): where the system refuses the
//! client the screen to itself, its graphics device is made or reset the same size in a window
//! instead.
//!
//! - **Where:** the client's two calls that ask the graphics device for a presentation, when it
//!   makes the device and when it resets it, are sent to the host ([`crate::table::Kind::Redirect`]).
//!   The host passes each on to the device as the client asked.
//! - **The fallback:** when a request for the screen to itself (exclusive full screen) is refused
//!   as an invalid call, the same request is made again windowed, at the same size, and its answer
//!   is the client's. Every later request for the screen to itself in that run goes windowed at
//!   once. The client goes on as if it had the full screen, and places its window, which has no
//!   frame, over the whole screen. The client's own copy of its request is never changed.
//! - **Anything else** (a windowed request, a device lost for now, any other failure) is the
//!   device's answer, untouched: the client's own retries and messages follow from it as ever.
//! - **A test's refusal** (`--refuse-exclusive`, only with `--test`): every request for the screen
//!   to itself is refused as an invalid call without asking the device, as a system that refuses it
//!   would, so a test sees both sides without the screen ever being taken. With the fix off, the
//!   client's own error follows.

/// The device's answer that a call is invalid, as the system gives to a refused request for the
/// screen to itself.
pub const INVALID_CALL: i32 = 0x8876_086C_u32 as i32;

/// The words of a presentation request.
pub const WORDS: usize = 14;

/// A presentation request, as the device takes it: fourteen 4-byte words.
pub type Request = [u32; WORDS];

/// The request's width and height.
const WIDTH: usize = 0;
const HEIGHT: usize = 1;
/// Whether it is windowed (nonzero) or the screen to itself (zero).
const WINDOWED: usize = 8;
/// The screen's refresh rate it asks for, which only the screen to itself may.
const REFRESH: usize = 12;
/// How it waits for the screen's refresh.
const INTERVAL: usize = 13;

/// The ways of waiting for the screen's refresh a windowed request may ask for: the default,
/// once a refresh, and not at all.
const WINDOWED_INTERVALS: [u32; 3] = [0, 1, 0x8000_0000];

/// `asked`, windowed: no refresh rate of its own, and a way of waiting a window may have (once a
/// refresh, where it asked for another). Its size and the rest are as asked.
#[must_use]
pub fn windowed(asked: &Request) -> Request {
    let mut w = *asked;
    w[WINDOWED] = 1;
    w[REFRESH] = 0;
    if !WINDOWED_INTERVALS.contains(&w[INTERVAL]) {
        w[INTERVAL] = 1;
    }
    w
}

/// The fallback's state for one run.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Fallback {
    /// The fix is on.
    on: bool,
    /// A test's refusal of every request for the screen to itself.
    refuse: bool,
    /// A request for the screen to itself has been refused in this run.
    refused: bool,
    /// The last size the fallback said it went windowed at.
    said: Option<(u32, u32)>,
}

impl Fallback {
    /// The fallback with the fix `on` or off, and a test's refusal (`refuse`) or not.
    #[must_use]
    pub fn new(on: bool, refuse: bool) -> Self {
        Self {
            on,
            refuse,
            ..Self::default()
        }
    }

    /// The answer to the client's request `asked`, `device` making the request of the device and
    /// giving its answer; and a line for the host's log, when there is something to say.
    pub fn present(
        &mut self,
        asked: &Request,
        mut device: impl FnMut(&Request) -> i32,
    ) -> (i32, Option<String>) {
        if asked[WINDOWED] != 0 {
            return (device(asked), None);
        }
        let size = format!("{}x{}", asked[WIDTH], asked[HEIGHT]);
        let refused_now = !self.refused;
        if !self.refused {
            let hr = if self.refuse {
                INVALID_CALL
            } else {
                device(asked)
            };
            if hr != INVALID_CALL {
                return (hr, None);
            }
            self.refused = true;
            if !self.on {
                return (
                    hr,
                    Some(format!(
                        "full-screen fallback: exclusive full screen at {size} was refused, and the fix is off"
                    )),
                );
            }
        }
        if !self.on {
            return (
                if self.refuse {
                    INVALID_CALL
                } else {
                    device(asked)
                },
                None,
            );
        }
        let hr = device(&windowed(asked));
        let at = Some((asked[WIDTH], asked[HEIGHT]));
        let line = if hr >= 0 && self.said != at {
            self.said = at;
            Some(if refused_now {
                format!(
                    "full-screen fallback: exclusive full screen at {size} was refused, so windowed at {size}"
                )
            } else {
                format!(
                    "full-screen fallback: windowed at {size} in place of exclusive full screen"
                )
            })
        } else if hr < 0 {
            Some(format!(
                "full-screen fallback: windowed at {size} was refused too ({:#010x})",
                hr.cast_unsigned()
            ))
        } else {
            None
        };
        (hr, line)
    }
}
