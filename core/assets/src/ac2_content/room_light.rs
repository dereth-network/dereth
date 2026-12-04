//! [`RoomLight`]: the light a converted world's rooms were made to be lit by, records its overlay
//! may carry beside the region (`docs/formats/15-region.md`, "A world's room light").
//!
//! The game burns into a room's walls the nearest few of the lights about the player, each falling
//! off sharply and cut off at its reach. Asheron's Call 2 bakes into a room every light its record
//! lists for each of the room's vertices, each falling off softly with no cut-off. A world built
//! from Asheron's Call 2 carries these records: for each of its rooms, the color of each of the
//! room's vertices, as that bake leaves it. A room the records name takes those colors in place of
//! the game's burn; every other room, and every room of a world without them, as every retail
//! world is, is lit as the game lights it.
//!
//! A world carries one record per landblock ([`block_light_id`]), its rooms' colors packed
//! (deflated) together, so a block's light is read with the block and only the blocks about the
//! player are held ([`RoomLights`]). A world made before then carries one record for all of its
//! rooms ([`ROOM_LIGHT`]), each room's colors packed on their own, and is read as it always was.
//! Either way a room no light reaches is kept as its count alone.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex, PoisonError};

use dereth_dat::Cursor;
use dereth_primitives::DataId;

use crate::error::AssetError;

/// The id of the one record of all of a world's rooms, as worlds made before the records by block
/// carry it ([`super::RECORDS`]).
pub const ROOM_LIGHT: DataId = super::ROOM_LIGHT;

/// The layout this crate reads and writes, of either record.
pub const VERSION: u32 = 1;

/// The first id of the records by block: block `XXYY`'s rooms' light is `0x1901XXYY`, in the
/// render-mesh range past the skinned bodies' `0x1900XXXX` ([`crate::skinned_body_id`]).
pub const BLOCK_LIGHT_BASE: u32 = 0x1901_0000;

/// The id of the record of landblock `block`'s rooms' light (`XXYY`, a cell id's top half).
#[must_use]
pub fn block_light_id(block: u16) -> DataId {
    DataId(BLOCK_LIGHT_BASE | u32::from(block))
}

/// The landblock whose rooms' light record `id` is, when it is one.
#[must_use]
pub fn light_block(id: DataId) -> Option<u16> {
    (id.raw() & 0xFFFF_0000 == BLOCK_LIGHT_BASE).then_some((id.raw() & 0xFFFF) as u16)
}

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

/// Rooms' own light, as a record holds it: a block's rooms' colors unpacked, or, from the one
/// record of a whole world, each room's colors packed until asked for.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct RoomLight {
    bytes: Vec<u8>,
    /// In ascending order of cell.
    entries: Vec<Entry>,
    /// Whether each room's colors in `bytes` are packed on their own (the whole world's record).
    packed: bool,
}

impl RoomLight {
    /// The one record of all of `cells`, as a world made before the records by block carries it:
    /// its id, its layout's version, the count of rooms, then each room's cell, its count of
    /// vertices, the length of its packed colors and the packed colors (each vertex's red, green
    /// and blue, deflated; none for a room all black), in ascending order of cell. A room listed
    /// twice is kept once.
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

    /// The records by block of `cells`, one for each landblock any of them lies in, in ascending
    /// order of block ([`block_light_id`]). Each is its id, its layout's version, the count of
    /// rooms, then each room's cell, its count of vertices and whether its colors follow (1, or 0
    /// for a room all black), in ascending order of cell; then the length of the packed colors and
    /// the packed colors: each vertex's red, green and blue of every room whose colors follow, in
    /// that order, deflated together. A room listed twice is kept once.
    #[must_use]
    pub fn encode_blocks(cells: &[RoomCell]) -> Vec<(DataId, Vec<u8>)> {
        let mut cells: Vec<&RoomCell> = cells.iter().collect();
        cells.sort_by_key(|c| c.cell);
        cells.dedup_by_key(|c| c.cell);
        let u32 = |out: &mut Vec<u8>, v: usize| {
            out.extend_from_slice(&u32::try_from(v).unwrap_or(u32::MAX).to_le_bytes());
        };
        let mut out = Vec::new();
        for block in cells.chunk_by(|a, b| a.cell >> 16 == b.cell >> 16) {
            let id = block_light_id((block[0].cell >> 16) as u16);
            let mut b = Vec::new();
            b.extend_from_slice(&id.raw().to_le_bytes());
            b.extend_from_slice(&VERSION.to_le_bytes());
            u32(&mut b, block.len());
            let mut raw = Vec::new();
            for c in block {
                let lit = !c.colors.iter().all(|v| *v == [0, 0, 0]);
                b.extend_from_slice(&c.cell.to_le_bytes());
                u32(&mut b, c.colors.len());
                u32(&mut b, usize::from(lit));
                if lit {
                    raw.extend(c.colors.iter().flatten());
                }
            }
            let packed = miniz_oxide::deflate::compress_to_vec(&raw, 9);
            u32(&mut b, packed.len());
            b.extend_from_slice(&packed);
            out.push((id, b));
        }
        out
    }

    /// The room light a record's bytes hold: the one record of a whole world ([`ROOM_LIGHT`]),
    /// its rooms' colors still packed, or a block's ([`block_light_id`]), its rooms' colors
    /// unpacked.
    ///
    /// # Errors
    /// When the record is not one: another id, another version, too short, rooms out of order or
    /// outside its block, colors that do not unpack to their counts, or bytes left over.
    pub fn decode(bytes: &[u8]) -> Result<Self, AssetError> {
        let mut c = Cursor::new(bytes);
        let id = c.data_id()?;
        if let Some(block) = light_block(id) {
            return Self::decode_block(block, c);
        }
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
            packed: true,
        })
    }

    /// A block's record past its id: its rooms, then their colors unpacked together.
    fn decode_block(block: u16, mut c: Cursor<'_>) -> Result<Self, AssetError> {
        let version = c.u32()?;
        if version != VERSION {
            return Err(AssetError::Unsupported {
                what: "room light version",
                value: version,
            });
        }
        let count = c.u32()?;
        // A room takes its cell, its count of vertices and whether its colors follow.
        if count as usize > c.remaining() / 12 {
            return Err(AssetError::Unsupported {
                what: "room light count",
                value: count,
            });
        }
        let mut entries: Vec<Entry> = Vec::with_capacity(count as usize);
        let mut start = 0usize;
        for _ in 0..count {
            let cell = c.u32()?;
            let vertices = c.u32()?;
            let lit = c.u32()?;
            if cell >> 16 != u32::from(block) {
                return Err(AssetError::Unsupported {
                    what: "room light block",
                    value: cell,
                });
            }
            if entries.last().is_some_and(|l| l.cell >= cell) {
                return Err(AssetError::Unsupported {
                    what: "room light order",
                    value: cell,
                });
            }
            let len = match lit {
                0 => 0,
                1 => (vertices as usize)
                    .checked_mul(3)
                    .ok_or(AssetError::Unsupported {
                        what: "room light vertices",
                        value: vertices,
                    })?,
                other => {
                    return Err(AssetError::Unsupported {
                        what: "room light colors",
                        value: other,
                    })
                }
            };
            entries.push(Entry {
                cell,
                vertices,
                start,
                len,
            });
            start = start.checked_add(len).ok_or(AssetError::Unsupported {
                what: "room light vertices",
                value: vertices,
            })?;
        }
        let packed = c.u32()? as usize;
        let bytes = c.bytes(packed)?;
        c.expect_end()?;
        let raw = miniz_oxide::inflate::decompress_to_vec_with_limit(bytes, start)
            .ok()
            .filter(|r| r.len() == start)
            .ok_or(AssetError::Unsupported {
                what: "room light colors",
                value: u32::try_from(packed).unwrap_or(u32::MAX),
            })?;
        Ok(Self {
            bytes: raw,
            entries,
            packed: false,
        })
    }

    /// The bytes the record is held in.
    #[must_use]
    pub fn held_bytes(&self) -> usize {
        self.bytes.len() + self.entries.len() * std::mem::size_of::<Entry>()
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
        if !self.packed {
            return Some(
                self.bytes
                    .get(e.start..e.start + e.len)?
                    .as_chunks::<3>()
                    .0
                    .to_vec(),
            );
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

/// Reads a record of the world's files by id; `None` when they hold none.
pub type ReadRecord = dyn Fn(DataId) -> Option<Vec<u8>> + Send + Sync;

/// How many blocks' lights [`RoomLights`] keeps read: more than the blocks built at once.
pub const HELD_BLOCKS: usize = 16;

/// A world's rooms' own light, wherever its records keep it: the one record of all of its rooms,
/// held whole as it always was, or its records by block, each read when a room of its block is
/// asked for and kept for the [`HELD_BLOCKS`] blocks asked for last.
pub struct RoomLights {
    whole: Option<Arc<RoomLight>>,
    read: Option<Box<ReadRecord>>,
    /// The blocks read last, the latest at the back; `None` for a block with no record.
    held: Mutex<VecDeque<(u16, Option<Arc<RoomLight>>)>>,
}

impl std::fmt::Debug for RoomLights {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RoomLights")
            .field("whole", &self.whole.as_ref().map(|w| w.len()))
            .field("by_block", &self.read.is_some())
            .finish_non_exhaustive()
    }
}

impl RoomLights {
    /// A world's one record of all of its rooms.
    #[must_use]
    pub fn whole(record: RoomLight) -> Self {
        Self {
            whole: Some(Arc::new(record)),
            read: None,
            held: Mutex::new(VecDeque::new()),
        }
    }

    /// A world's records by block, each read through `read` when first asked for.
    #[must_use]
    pub fn by_block(read: Box<ReadRecord>) -> Self {
        Self {
            whole: None,
            read: Some(read),
            held: Mutex::new(VecDeque::new()),
        }
    }

    /// The light of landblock `block`'s rooms (`XXYY`), if any is recorded: the whole world's
    /// record, or the block's own, read now unless it is held. A block's record that does not
    /// read is taken as none.
    #[must_use]
    pub fn block(&self, block: u16) -> Option<Arc<RoomLight>> {
        if let Some(w) = &self.whole {
            return Some(Arc::clone(w));
        }
        let read = self.read.as_ref()?;
        {
            let held = self.held.lock().unwrap_or_else(PoisonError::into_inner);
            if let Some((_, r)) = held.iter().find(|(b, _)| *b == block) {
                return r.clone();
            }
        }
        let record = read(block_light_id(block))
            .and_then(|bytes| RoomLight::decode(&bytes).ok())
            .filter(|r| r.entries.iter().all(|e| e.cell >> 16 == u32::from(block)))
            .map(Arc::new);
        let mut held = self.held.lock().unwrap_or_else(PoisonError::into_inner);
        if !held.iter().any(|(b, _)| *b == block) {
            if held.len() == HELD_BLOCKS {
                held.pop_front();
            }
            held.push_back((block, record.clone()));
        }
        record
    }

    /// The colors of room `cell`'s vertices, unpacked, if a record names it.
    #[must_use]
    pub fn of(&self, cell: u32) -> Option<Vec<[u8; 3]>> {
        self.block((cell >> 16) as u16)?.of(cell)
    }

    /// Whether a record names room `cell`.
    #[must_use]
    pub fn names(&self, cell: u32) -> bool {
        self.block((cell >> 16) as u16)
            .is_some_and(|r| r.names(cell))
    }

    /// The bytes the lights read are held in: the whole world's record, or the blocks' held.
    #[must_use]
    pub fn held_bytes(&self) -> usize {
        if let Some(w) = &self.whole {
            return w.held_bytes();
        }
        let held = self.held.lock().unwrap_or_else(PoisonError::into_inner);
        held.iter()
            .filter_map(|(_, r)| r.as_ref())
            .map(|r| r.held_bytes())
            .sum()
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

    /// Rooms in two blocks, one of them all black.
    fn two_blocks() -> Vec<RoomCell> {
        let mut c = cells();
        c.push(RoomCell {
            cell: 0x019E_0105,
            colors: (0..30u8).map(|i| [i, 255 - i, 9]).collect(),
        });
        c.push(RoomCell {
            cell: 0x019E_0100,
            colors: vec![[0, 0, 0]; 3],
        });
        c
    }

    /// Behaviour: rendering.lighting.a-worlds-room-light-is-read-with-each-block
    #[test]
    fn a_worlds_room_light_by_block_names_each_room_in_its_blocks_record() {
        let blocks = RoomLight::encode_blocks(&two_blocks());
        let ids: Vec<u32> = blocks.iter().map(|(id, _)| id.raw()).collect();
        assert_eq!(ids, [0x1901_019E, 0x1901_FEF1]);
        for (id, b) in &blocks {
            assert_eq!(&b[..4], &id.raw().to_le_bytes());
            assert_eq!(light_block(*id), Some((id.raw() & 0xFFFF) as u16));
        }
        let low = RoomLight::decode(&blocks[0].1).unwrap();
        let high = RoomLight::decode(&blocks[1].1).unwrap();
        assert_eq!((low.len(), high.len()), (2, 3));
        for c in two_blocks() {
            let r = if c.cell >> 16 == 0x019E { &low } else { &high };
            assert_eq!(r.of(c.cell), Some(c.colors), "{:#010X}", c.cell);
        }
        assert!(!low.names(0xFEF1_0270));
        // A block's colors are packed together, smaller than they are.
        assert!(
            blocks[1].1.len() < 12 + 3 * 12 + 4 + 3 * (40 + 2),
            "{} bytes",
            blocks[1].1.len()
        );
        // Anything shorter, longer, of another layout, or naming a room of another block is no
        // record.
        let b = &blocks[1].1;
        assert!(RoomLight::decode(&b[..b.len() - 1]).is_err());
        let mut longer = b.clone();
        longer.push(0);
        assert!(RoomLight::decode(&longer).is_err());
        let mut other = b.clone();
        other[4] = 2;
        assert!(RoomLight::decode(&other).is_err());
        let mut elsewhere = b.clone();
        elsewhere[..4].copy_from_slice(&block_light_id(0xFEF2).raw().to_le_bytes());
        assert!(RoomLight::decode(&elsewhere).is_err());
        let mut flag = b.clone();
        // The first room's flag: neither 0 nor 1.
        flag[20] = 2;
        assert!(RoomLight::decode(&flag).is_err());
    }

    /// The records by block of `cells`, read as a world's files would read them, counting reads.
    fn by_block(cells: &[RoomCell], reads: &Arc<std::sync::atomic::AtomicUsize>) -> RoomLights {
        let records: std::collections::BTreeMap<u32, Vec<u8>> = RoomLight::encode_blocks(cells)
            .into_iter()
            .map(|(id, b)| (id.raw(), b))
            .collect();
        let reads = Arc::clone(reads);
        RoomLights::by_block(Box::new(move |id| {
            reads.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            records.get(&id.raw()).cloned()
        }))
    }

    /// Behaviour: rendering.lighting.a-worlds-room-light-is-read-with-each-block
    /// A world's rooms take the same colors from its records by block as from the one record a
    /// world made before them carries.
    #[test]
    fn a_worlds_rooms_take_the_same_light_by_block_as_from_its_one_record() {
        let whole =
            RoomLights::whole(RoomLight::decode(&RoomLight::encode(&two_blocks())).unwrap());
        let reads = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let blocks = by_block(&two_blocks(), &reads);
        for cell in [
            0xFEF1_0269,
            0xFEF1_0270,
            0xFEF1_0271,
            0xFEF1_0272,
            0x019E_0100,
            0x019E_0105,
            0x019E_0106,
            0x0123_0100,
        ] {
            assert_eq!(whole.of(cell), blocks.of(cell), "{cell:#010X}");
            assert_eq!(whole.names(cell), blocks.names(cell), "{cell:#010X}");
        }
        assert!(blocks.of(0x019E_0105).is_some());
    }

    /// Behaviour: rendering.lighting.a-worlds-room-light-is-read-with-each-block
    /// A block's light is read when a room of the block is first asked for, once while it is
    /// held, and only the blocks asked for last are held.
    #[test]
    fn a_blocks_room_light_is_read_with_the_block_and_let_go_after_it() {
        use std::sync::atomic::Ordering;
        let cells: Vec<RoomCell> = (0..40u32)
            .map(|b| RoomCell {
                cell: ((0x4000 + b) << 16) | 0x0100,
                colors: vec![[200, 100, 50]; 64],
            })
            .collect();
        let reads = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let lights = by_block(&cells, &reads);
        assert_eq!(
            reads.load(Ordering::Relaxed),
            0,
            "nothing is read before it is asked for"
        );
        assert_eq!(lights.held_bytes(), 0);
        assert!(lights.names(0x4000_0100));
        assert!(lights.of(0x4000_0100).is_some());
        assert!(!lights.names(0x4000_0101));
        assert_eq!(
            reads.load(Ordering::Relaxed),
            1,
            "a held block is read once"
        );
        let one = lights.held_bytes();
        assert!(one >= 64 * 3, "{one}");
        for c in &cells {
            assert!(lights.of(c.cell).is_some());
        }
        assert_eq!(reads.load(Ordering::Relaxed), 40);
        assert_eq!(
            lights.held_bytes(),
            one * HELD_BLOCKS,
            "only the blocks asked for last"
        );
        // The first block was let go, and is read again.
        assert!(lights.names(0x4000_0100));
        assert_eq!(reads.load(Ordering::Relaxed), 41);
        // A block with no record is read once too, and names nothing.
        assert!(!lights.names(0x7777_0100));
        assert!(!lights.names(0x7777_0101));
        assert_eq!(reads.load(Ordering::Relaxed), 42);
    }
}
