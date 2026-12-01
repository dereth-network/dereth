//! [`DungeonLight`]: the light of a world's own dungeons, a record its overlay may carry beside
//! the region (`docs/formats/15-region.md`, "A world's dungeon light").
//!
//! The game lights every dungeon alike: the same dim white ambient, no fog, and the viewer's own
//! light about the player. A world whose dungeons were made to be seen otherwise, such as those
//! built from Asheron's Call 2, carries this record: for each of its dungeons, the cells it
//! spans, the dungeon's own ambient color, and its fog if it has one. A world without it, as
//! every retail world is, lights its dungeons as the game does.
//!
//! The record is not one of the game's: no retail file holds it. Its id ([`DUNGEON_LIGHT`]) is in
//! the regions' own range beside the sky tints, so a world's overlay carries it, a server patches
//! it into clients and a client keeps it as it does the region; a client that does not read it
//! keeps it unread.

use dereth_dat::Cursor;
use dereth_primitives::DataId;

use crate::error::AssetError;

/// The dungeon light's record id, after the sky tints' (`0x13000001`) in the portal file.
pub const DUNGEON_LIGHT: DataId = super::DUNGEON_LIGHT;

/// The record layout this crate reads and writes.
pub const VERSION: u32 = 1;

/// How a world's own dungeon's lights are made bright: each light's intensity is its own strength
/// times this times the square of its reach, so a client can read back the strength. The rooms are
/// lit by the intensity as the game lights any room; what stands in them is lit by the strength
/// over `1 + 10 (d / reach)^2`, as the dungeon's own light falls off.
pub const LIGHT_STRENGTH: f32 = 0.14;

/// A world's dungeons' own light, one entry for each dungeon.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct DungeonLight {
    pub dungeons: Vec<DungeonLook>,
}

/// One dungeon's light.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DungeonLook {
    /// The dungeon's first and last cell, whole cell ids of one block: every cell from the one to
    /// the other is the dungeon's.
    pub first: u32,
    pub last: u32,
    /// Its ambient light, red, green and blue, 0 to 1 as the dungeon names it.
    pub ambient: [f32; 3],
    /// Its fog, when it has one.
    pub fog: Option<DungeonFog>,
}

/// A dungeon's fog: its color, red, green and blue from 0 to 1, and the distances, in meters
/// from the eye, where it starts and where it is whole.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DungeonFog {
    pub color: [f32; 3],
    pub near: f32,
    pub far: f32,
}

impl DungeonLight {
    /// The dungeon whose cells hold `cell`, if any.
    #[must_use]
    pub fn at(&self, cell: u32) -> Option<&DungeonLook> {
        self.dungeons
            .iter()
            .find(|d| d.first <= cell && cell <= d.last && d.first >> 16 == cell >> 16)
    }

    /// The blocks the record's dungeons lie in: every block a converted dungeon of the world
    /// stands in, and no other. Each is a cell id's upper half.
    #[must_use]
    pub fn blocks(&self) -> std::collections::BTreeSet<u16> {
        self.dungeons
            .iter()
            .filter_map(|d| u16::try_from(d.first >> 16).ok())
            .collect()
    }

    /// The record's bytes: its id, its layout's version, the count of dungeons, then each
    /// dungeon's first and last cell, its ambient's three channels, whether it has a fog (1 or 0),
    /// and the fog's three channels and two distances (zeros without one).
    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        let mut out = Vec::new();
        let u32 = |out: &mut Vec<u8>, v: u32| out.extend_from_slice(&v.to_le_bytes());
        let f32 = |out: &mut Vec<u8>, v: f32| out.extend_from_slice(&v.to_bits().to_le_bytes());
        u32(&mut out, DUNGEON_LIGHT.raw());
        u32(&mut out, VERSION);
        u32(
            &mut out,
            u32::try_from(self.dungeons.len()).unwrap_or(u32::MAX),
        );
        for d in &self.dungeons {
            u32(&mut out, d.first);
            u32(&mut out, d.last);
            for c in d.ambient {
                f32(&mut out, c);
            }
            u32(&mut out, u32::from(d.fog.is_some()));
            let fog = d.fog.unwrap_or(DungeonFog {
                color: [0.0; 3],
                near: 0.0,
                far: 0.0,
            });
            for c in fog.color {
                f32(&mut out, c);
            }
            f32(&mut out, fog.near);
            f32(&mut out, fog.far);
        }
        out
    }

    /// The dungeon light a record's bytes hold.
    ///
    /// # Errors
    /// When the record is not one: another id, another version, too short, a fog flag other
    /// than 0 or 1, or bytes left over.
    pub fn decode(bytes: &[u8]) -> Result<Self, AssetError> {
        /// The bytes of one dungeon's entry.
        const ENTRY: usize = 4 * 11;
        let mut c = Cursor::new(bytes);
        let id = c.data_id()?;
        if id != DUNGEON_LIGHT {
            return Err(AssetError::IdEchoMismatch {
                expected: DUNGEON_LIGHT,
                found: id,
            });
        }
        let version = c.u32()?;
        if version != VERSION {
            return Err(AssetError::Unsupported {
                what: "dungeon light version",
                value: version,
            });
        }
        let count = c.u32()?;
        if count as usize > c.remaining() / ENTRY {
            return Err(AssetError::Unsupported {
                what: "dungeon light count",
                value: count,
            });
        }
        let mut out = Self::default();
        for _ in 0..count {
            let (first, last) = (c.u32()?, c.u32()?);
            let ambient = [c.f32()?, c.f32()?, c.f32()?];
            let has_fog = c.u32()?;
            let color = [c.f32()?, c.f32()?, c.f32()?];
            let (near, far) = (c.f32()?, c.f32()?);
            let fog = match has_fog {
                0 => None,
                1 => Some(DungeonFog { color, near, far }),
                v => {
                    return Err(AssetError::Unsupported {
                        what: "dungeon light fog flag",
                        value: v,
                    });
                }
            };
            out.dungeons.push(DungeonLook {
                first,
                last,
                ambient,
                fog,
            });
        }
        c.expect_end()?;
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn light() -> DungeonLight {
        DungeonLight {
            dungeons: vec![
                DungeonLook {
                    first: 0xFE40_0100,
                    last: 0xFE40_0180,
                    ambient: [0.082, 0.129, 0.212],
                    fog: None,
                },
                DungeonLook {
                    first: 0x6E8F_0120,
                    last: 0x6E8F_0140,
                    ambient: [0.0, 0.0, 0.0],
                    fog: Some(DungeonFog {
                        color: [0.25, 0.17, 0.25],
                        near: -10.0,
                        far: 175.0,
                    }),
                },
            ],
        }
    }

    /// Behaviour: rendering.lighting.a-worlds-dungeon-light-lights-its-own-dungeons
    #[test]
    fn a_worlds_dungeon_light_reads_back_as_written() {
        let l = light();
        let b = l.encode();
        assert_eq!(&b[..4], &DUNGEON_LIGHT.raw().to_le_bytes());
        assert_eq!(DungeonLight::decode(&b).unwrap(), l);
        // Anything shorter, longer or of another layout is no record.
        assert!(DungeonLight::decode(&b[..b.len() - 1]).is_err());
        let mut longer = b.clone();
        longer.push(0);
        assert!(DungeonLight::decode(&longer).is_err());
        let mut other = b.clone();
        other[4] = 2;
        assert!(DungeonLight::decode(&other).is_err());
        let mut huge = b.clone();
        huge[8..12].copy_from_slice(&u32::MAX.to_le_bytes());
        assert!(DungeonLight::decode(&huge).is_err());
        let mut flag = b;
        // The first dungeon's fog flag, after the header and its cells and ambient.
        flag[12 + 20..12 + 24].copy_from_slice(&2u32.to_le_bytes());
        assert!(DungeonLight::decode(&flag).is_err());
    }

    /// Behaviour: rendering.lighting.a-worlds-dungeon-light-lights-its-own-dungeons
    #[test]
    fn a_dungeons_light_covers_its_own_cells_and_no_others() {
        let l = light();
        assert_eq!(l.at(0xFE40_0100).map(|d| d.first), Some(0xFE40_0100));
        assert_eq!(l.at(0xFE40_0180).map(|d| d.first), Some(0xFE40_0100));
        assert_eq!(l.at(0x6E8F_0130).map(|d| d.first), Some(0x6E8F_0120));
        // A cell past either end, the block's other cells and its land are no dungeon's.
        assert!(l.at(0xFE40_0181).is_none());
        assert!(l.at(0x6E8F_011F).is_none());
        assert!(l.at(0x6E8F_0105).is_none());
        assert!(l.at(0x6E8F_0021).is_none());
        assert!(l.at(0xA9B4_0130).is_none());
        // Its blocks are its dungeons' blocks, each once.
        assert_eq!(
            l.blocks().into_iter().collect::<Vec<_>>(),
            vec![0x6E8F, 0xFE40]
        );
        assert!(DungeonLight::default().blocks().is_empty());
    }
}
