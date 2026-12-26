//! Not ACE (V-world-lists): the lists the world publishes, its portals and its places, sent over
//! the game connection to a Dereth client that asks (`0xF7F4`, `0xF7F5`).
//!
//! The host makes the two texts from the world it runs and hands them over packed
//! ([`PublishedLists`]); they are the texts its status endpoint serves. A client asks for one part
//! at a time, naming the copy it kept, so a list that has not changed is one short answer, and a
//! list on its way never has more than one part on the line with the game's own messages.

use std::sync::{Arc, OnceLock};

use dereth_protocol::admin::{WorldList, WorldListAnswer, WorldListQuery, WorldListStatus};

/// The bytes of a list's packed text one answer carries at most.
pub const PART_BYTES: usize = 8 * 1024;

/// The parts one session is sent in a second at most; past them it is told to ask again later.
/// The client asks for half as many.
pub const PARTS_PER_SECOND: u32 = 40;

/// The lists a world publishes, once its host has made them; empty until then.
pub type Lists = Arc<OnceLock<PublishedLists>>;

/// Both lists, packed to be sent.
#[derive(Debug, Clone)]
pub struct PublishedLists {
    portals: PackedList,
    places: PackedList,
}

#[derive(Debug, Clone)]
struct PackedList {
    sha256: [u8; 32],
    size: u32,
    packed: Vec<u8>,
}

impl PackedList {
    fn of(text: &str) -> Self {
        Self {
            sha256: dereth_dat::overlay::record_hash(text.as_bytes()),
            size: u32::try_from(text.len()).unwrap_or(u32::MAX),
            packed: super::ddd_manager::compress(text.as_bytes()),
        }
    }
}

impl PublishedLists {
    /// The portal table `portals` and the places `places`, as the status endpoint serves them.
    #[must_use]
    pub fn of(portals: &str, places: &str) -> Self {
        Self {
            portals: PackedList::of(portals),
            places: PackedList::of(places),
        }
    }

    /// The answer to `query`.
    #[must_use]
    pub fn answer(&self, query: &WorldListQuery) -> WorldListAnswer {
        let list = match query.list {
            WorldList::Portals => &self.portals,
            WorldList::Places => &self.places,
        };
        let same = query.sha256 == list.sha256;
        if query.index == 0 && same {
            return WorldListAnswer::without_part(query, WorldListStatus::Unchanged);
        }
        let part = usize::try_from(query.index)
            .ok()
            .and_then(|i| list.packed.chunks(PART_BYTES).nth(i))
            .filter(|_| query.index == 0 || same);
        let Some(bytes) = part else {
            return WorldListAnswer::without_part(query, WorldListStatus::Changed);
        };
        WorldListAnswer {
            list: query.list,
            index: query.index,
            status: WorldListStatus::Part,
            count: u32::try_from(list.packed.len().div_ceil(PART_BYTES)).unwrap_or(u32::MAX),
            size: list.size,
            sha256: list.sha256,
            bytes: bytes.to_vec(),
        }
    }
}
