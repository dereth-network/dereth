//! Out-of-process plugins: the frames of the plugin contract's socket binding, their negotiation
//! and an in-frame entry's turns, with no socket, no process and no I/O in it.
//!
//! **Depends on** the interface (`dereth-plugin-api`) alone: its values, its engine boundary and
//! the API schema an operation's arguments are named by. **Used by** `dereth-plugin-process`,
//! which brings the socket, the process and the clock, and through it the products that run
//! plugins in processes of their own.
//!
//! **Must never** depend on another crate of this workspace, open a socket or start a process
//! (`cargo xtask seams`, `seam: plugin-remote deps`); it builds for `wasm32-unknown-unknown`.
//!
//! The contract is `contract/spec/contract.md` and the socket binding `contract/spec/remote.md`.
//! [`wire`] is a frame's bytes, [`frame`] the messages they carry, [`negotiate`] the hello and
//! the welcome, [`args`] an operation's arguments by name and in order, [`entry`] an in-frame
//! plugin's entries, [`fixture`] the conformance runner's requests and a host's answers,
//! [`token`] the token a connection proves itself with, and [`schema`] the frames' JSON Schema,
//! generated from the API's schema.

#![forbid(unsafe_code)]

pub mod args;
pub mod entry;
pub mod fixture;
pub mod frame;
pub mod negotiate;
pub mod schema;
pub mod token;
pub mod wire;

pub use entry::{InFrame, Step};
pub use frame::{Dir, FailKind, Failure, Frame, FrameError, Message, MirrorFrame};
pub use negotiate::{Budget, Hello, Mode, Pace, Welcome, PROTOCOL};
pub use wire::{Decoder, Raw, WireError};

/// A frame's bytes, ready to write.
///
/// # Errors
/// The frame breaks one of the wire's bounds.
pub fn encode(frame: &Frame) -> Result<Vec<u8>, WireError> {
    let raw = frame.to_raw();
    wire::encode(&raw.json, &raw.blobs)
}

#[cfg(test)]
mod tests;
