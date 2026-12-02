//! [`RoomLight`]: the light a converted world's rooms were made to be lit by, a record its overlay
//! may carry beside the region (`docs/formats/15-region.md`, "A world's room light").
//!
//! The game burns into a room's walls the nearest few of the lights about the player, each falling
//! off sharply and cut off at its reach. Asheron's Call 2 bakes into a room every light its record
//! lists for each of the room's vertices, each falling off softly with no cut-off. A world built
//! from Asheron's Call 2 carries this record: for each of its rooms, the color of each of the
//! room's vertices, as that bake leaves it. A room the record names takes those colors in place of
//! the game's burn; every other room, and every room of a world without the record, as every retail
//! world is, is lit as the game lights it.
//!
//! Each room's colors are kept packed (deflated) until the room is built, and a room no light
//! reaches is kept as its count alone, so a world of tens of thousands of rooms carries a fraction
//! of their bytes, every color as the bake left it.

use dereth_dat::Cursor;
use dereth_primitives::DataId;

use crate::error::AssetError;

/// The room light's record id ([`super::RECORDS`]).
pub const ROOM_LIGHT: DataId = super::ROOM_LIGHT;

/// The record layout this crate reads and writes.
pub const VERSION: u32 = 1;

/// One room's light: the color of each of its vertices, red, green and blue bytes, in the order of
/// the room's own vertices.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RoomCell {
    /// The room, a whole cell id.
    pub cell: u32,
    pub colors: Vec<[u8; 3]>,
}

/// Where one room's light lies in the record: its cell, its count of vertices, and its packed
/// colors' place (empty for a room whose every vertex is black).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Entry {
    cell: u32,
    vertices: u32,
    start: usize,
    len: usize,
}

/// A world's rooms' own light, as its record holds it: each room's colors packed until asked for.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct RoomLight {
    bytes: Vec<u8>,
    /// In ascending order of cell.
    entries: Vec<Entry>,
}

impl RoomLight {
    /// The record's bytes for `cells`: its id, its layout's version, the count of rooms, then each
    /// room's cell, its count of vertices, the length of its packed colors and the packed colors
    /// (each vertex's red, green and blue, deflated; none for a room all black), in ascending order
    /// of cell. A room listed twice is kept once.
    #[must_use]
    pub fn encode(cells: &[RoomCell]) -> Vec<u8> {
        let mut cells: Vec<&RoomCell> = cells.iter().collect();
        cells.sort_by_key(|c| c.cell);
        cells.dedup_by_key(|c| c.cell);
        let mut out = Vec::new();
        let u32 = |out: &mut Vec<u8>, v: usize| {
            out.extend_from_slice(&u32::try_from(v).unwrap_or(u32::MAX).to_le_bytes());
        };
        out.extend_from_slice(&ROOM_LIGHT.raw().to_le_bytes());
        out.extend_from_slice(&VERSION.to_le_bytes());
        u32(&mut out, cells.len());
        for c in cells {
            out.extend_from_slice(&c.cell.to_le_bytes());
            u32(&mut out, c.colors.len());
            if c.colors.iter().all(|v| *v == [0, 0, 0]) {
                u32(&mut out, 0);
                continue;
            }
            let raw: Vec<u8> = c.colors.iter().flatten().copied().collect();
            let packed = miniz_oxide::deflate::compress_to_vec(&raw, 9);
            u32(&mut out, packed.len());
            out.extend_from_slice(&packed);
        }
        out
    }

    /// The room light a record's bytes hold, its rooms' colors still packed.
    ///
    /// # Errors
    /// When the record is not one: another id, another version, too short, rooms out of order, or
    /// bytes left over.
    pub fn decode(bytes: &[u8]) -> Result<Self, AssetError> {
        let mut c = Cursor::new(bytes);
        let id = c.data_id()?;
        if id != ROOM_LIGHT {
            return Err(AssetError::IdEchoMismatch {
                expected: ROOM_LIGHT,
                found: id,
            });
        }
        let version = c.u32()?;
        if version != VERSION {
            return Err(AssetError::Unsupported {
                what: "room light version",
                value: version,
            });
        }
        let count = c.u32()?;
        // A room takes at least its cell and its two counts.
        if count as usize > c.remaining() / 12 {
            return Err(AssetError::Unsupported {
                what: "room light count",
                value: count,
            });
        }
        let mut entries: Vec<Entry> = Vec::with_capacity(count as usize);
        for _ in 0..count {
            let cell = c.u32()?;
            let vertices = c.u32()?;
            let len = c.u32()? as usize;
            if len > c.remaining() {
                return Err(AssetError::Unsupported {
                    what: "room light colors",
                    value: u32::try_from(len).unwrap_or(u32::MAX),
                });
            }
            if entries.last().is_some_and(|l| l.cell >= cell) {
                return Err(AssetError::Unsupported {
                    what: "room light order",
                    value: cell,
                });
            }
            let start = bytes.len() - c.remaining();
            c.skip(len)?;
            entries.push(Entry {
                cell,
                vertices,
                start,
                len,
            });
        }
        c.expect_end()?;
        Ok(Self {
            bytes: bytes.to_vec(),
            entries,
        })
    }

    /// How many rooms the record names.
    #[must_use]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Whether the record names no room.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Whether the record names room `cell`.
    #[must_use]
    pub fn names(&self, cell: u32) -> bool {
        self.entries.binary_search_by_key(&cell, |e| e.cell).is_ok()
    }

    /// The colors of room `cell`'s vertices, unpacked, if the record names it; `None` too for
    /// colors that will not unpack to their count.
    #[must_use]
    pub fn of(&self, cell: u32) -> Option<Vec<[u8; 3]>> {
        let e = self.entries[self.entries.binary_search_by_key(&cell, |e| e.cell).ok()?];
        let n = e.vertices as usize;
        if e.len == 0 {
            return Some(vec![[0, 0, 0]; n]);
        }
        let raw = miniz_oxide::inflate::decompress_to_vec_with_limit(
            self.bytes.get(e.start..e.start + e.len)?,
            n * 3,
        )
        .ok()?;
        if raw.len() != n * 3 {
            return None;
        }
        Some(raw.as_chunks::<3>().0.to_vec())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cells() -> Vec<RoomCell> {
        vec![
            RoomCell {
                cell: 0xFEF1_0270,
                colors: vec![[255, 128, 1]; 40],
            },
            RoomCell {
                cell: 0xFEF1_0269,
                colors: vec![[0, 0, 0], [12, 40, 7]],
            },
            RoomCell {
                cell: 0xFEF1_0271,
                colors: vec![[0, 0, 0]; 7],
            },
        ]
    }

    /// Behaviour: rendering.lighting.a-worlds-room-light-lights-its-own-rooms
    #[test]
    fn a_worlds_room_light_reads_back_as_written_and_finds_each_room() {
        let b = RoomLight::encode(&cells());
        assert_eq!(&b[..4], &ROOM_LIGHT.raw().to_le_bytes());
        let back = RoomLight::decode(&b).unwrap();
        assert_eq!(back.len(), 3);
        for c in cells() {
            assert!(back.names(c.cell), "{:#010X}", c.cell);
            assert_eq!(back.of(c.cell), Some(c.colors), "{:#010X}", c.cell);
        }
        assert!(back.of(0xFEF1_0272).is_none());
        assert!(!back.names(0xFEF1_0272));
        // A room all black is kept as its count alone, and a lit one packed smaller than its colors.
        let unpacked = 3 * (40 + 2 + 7);
        assert!(b.len() < 12 + 3 * 12 + unpacked, "{} bytes", b.len());
        // Anything shorter, longer, of another layout or order is no record.
        assert!(RoomLight::decode(&b[..b.len() - 1]).is_err());
        let mut longer = b.clone();
        longer.push(0);
        assert!(RoomLight::decode(&longer).is_err());
        let mut other = b.clone();
        other[4] = 2;
        assert!(RoomLight::decode(&other).is_err());
        let mut order = b;
        // The first room's cell, past the second's.
        order[12..16].copy_from_slice(&0xFEF1_0300u32.to_le_bytes());
        assert!(RoomLight::decode(&order).is_err());
    }
}
