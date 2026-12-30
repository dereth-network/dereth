//! The pace a session's long messages go at: a world's list of records, say, which can be fifteen
//! megabytes and thirty-five thousand packets.
//!
//! Sent all at once, such a message overruns the line and most of it is lost. A client asks for
//! lost packets again 114 at a time, once every 0.6 s, while a sent packet is kept for resending
//! 120 s; and it refuses a packet more than 32,767 ahead of the newest it has. Past either, the
//! message never completes, and the login waits for good. So a message longer than [`LONG`]
//! leaves its queue's bundle and goes from here a part at a time:
//!
//! - **the rate:** [`BYTES_PER_SECOND`], at most [`BURST`] at once;
//! - **the window:** never with [`WINDOW`] packets out that the client has not acknowledged (by an
//!   acknowledgement, or by asking for a later packet first), so that a whole window lost is
//!   asked for again well before any of it is let go.
//!
//! A message on a queue with a long one waiting waits behind it, whatever its length, so each
//! queue keeps its order. The other queues are not held.

use std::collections::VecDeque;

use dereth_transport::session::{MAX_NAK_IDS, SEQ_JUMP_CAP};
use empyrean_common::dotnet::datetime::TICKS_PER_SECOND;
use empyrean_common::dotnet::DotNetDateTime;

use crate::game_message_group::GameMessageGroup;
use crate::message_fragment::MessageFragment;
use crate::network_session::CACHED_PACKET_RETENTION_TIME;
use crate::server_packet::{ServerPacket, MAX_PACKET_SIZE};

/// The longest message that goes out at once, as ACE sends every one: some 4,700 packets, which
/// a client that lost them all asks for again within 25 s. The start of a patch of 300,000
/// records is shorter, and no player waits for it longer than the line takes.
pub const LONG: usize = 2 << 20;

/// What a session is sent of its long messages in a second: what a data patch's records go at
/// unless the server's settings say otherwise.
pub const BYTES_PER_SECOND: i64 = 1 << 20;

/// The most sent at once after a pause, a tenth of a second's worth: it fits the 128 KiB a retail
/// client's socket holds between two frames.
pub const BURST: i64 = BYTES_PER_SECOND / 10;

/// The most packets out unacknowledged before long messages wait. A client that loses nothing
/// acknowledges every two seconds, when some 4,500 are out at [`BYTES_PER_SECOND`] and 900 more
/// for a round trip of 0.4 s, so it never waits for this. One that lost them all asks for them
/// again within 30 s; a larger window would only make that longer.
pub const WINDOW: u32 = 5_500;

const _: () = assert!(WINDOW < SEQ_JUMP_CAP);
// In tenths of a second: a request each 0.6 s.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
const _: () = assert!(
    WINDOW.div_ceil(MAX_NAK_IDS as u32) * 6 * 2 < CACHED_PACKET_RETENTION_TIME as u32 * 10,
    "a window lost twice over is still kept"
);

/// One session's long messages, and what waits behind them.
#[derive(Debug, Default)]
pub struct LongMessages {
    waiting: VecDeque<(GameMessageGroup, MessageFragment)>,
    /// The bytes that may go now; below nothing after a packet that went past it.
    allowance: i64,
    /// When the allowance was last added to.
    counted: Option<DotNetDateTime>,
}

impl LongMessages {
    /// Whether a message of `length` bytes on `group` goes by the pace: a long one, or any behind
    /// one on its queue.
    #[must_use]
    pub fn takes(&self, group: GameMessageGroup, length: usize) -> bool {
        length > LONG || self.waiting.iter().any(|(g, _)| *g == group)
    }

    pub fn push(&mut self, group: GameMessageGroup, message: MessageFragment) {
        self.waiting.push_back((group, message));
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.waiting.is_empty()
    }

    pub fn clear(&mut self) {
        self.waiting.clear();
    }

    /// The packets that may go at `now`, with `out` already out unacknowledged.
    pub fn due(&mut self, out: u32, now: DotNetDateTime) -> Vec<ServerPacket> {
        let mut packets = Vec::new();
        if self.waiting.is_empty() {
            return packets;
        }
        let since = self
            .counted
            .map_or(TICKS_PER_SECOND, |at| (now - at).ticks());
        self.counted = Some(now);
        self.allowance = BURST.min(
            self.allowance + since.clamp(0, TICKS_PER_SECOND) * BYTES_PER_SECOND / TICKS_PER_SECOND,
        );
        let room = WINDOW.saturating_sub(out) as usize;
        while packets.len() < room && self.allowance > 0 {
            let Some(packet) = self.next_packet() else {
                break;
            };
            let bytes: i32 = packet
                .fragments
                .iter()
                .map(crate::server_packet::ServerPacketFragment::length)
                .sum();
            self.allowance -= i64::from(bytes);
            packets.push(packet);
        }
        packets
    }

    /// The next fragments in order, as many as one packet holds.
    fn next_packet(&mut self) -> Option<ServerPacket> {
        let mut packet = ServerPacket::new();
        let mut space = MAX_PACKET_SIZE;
        while let Some((_, message)) = self.waiting.front_mut() {
            if message.next_size() > space {
                break;
            }
            if let Some(fragment) = message.get_next_fragment() {
                space -= fragment.length();
                packet.fragments.push(fragment);
            } else {
                log::error!("a long message's fragment is out of range: the message is abandoned");
                message.data_remaining = 0;
            }
            if message.data_remaining <= 0 {
                self.waiting.pop_front();
            }
        }
        (!packet.fragments.is_empty()).then_some(packet)
    }
}
