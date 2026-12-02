//! [`SurfaceDetail`]: a world's own detail pictures for its surfaces, a record its overlay may
//! carry beside the region (`docs/formats/15-region.md`, "A world's surface detail").
//!
//! The game details buildings and dungeons by class: one picture from the region for every
//! building surface, one for every dungeon surface, multiplied over each at its tiling, and no
//! object at all. A world whose surfaces were made with detail pictures of their own, such as those
//! built from Asheron's Call 2, carries this record: for each such surface, its detail picture, the
//! picture's tiling over the surface's own, and how it is blended. Where the record names a
//! surface, that surface is detailed by its own picture in place of its class's, or a placed
//! object's where it had none, under the same option; a world without it, as every retail world
//! is, details its surfaces as the game does.
//!
//! The record is not one of the game's: no retail file holds it. Its id ([`SURFACE_DETAIL`]) is in
//! the regions' own range beside the sky tints and the dungeon light, so a world's overlay carries
//! it, a server patches it into clients and a client keeps it as it does the region; a client that
//! does not read it keeps it unread.

use dereth_dat::Cursor;
use dereth_primitives::DataId;

use crate::error::AssetError;

/// The surface detail's record id, after the dungeon light's (`0x13000002`) in the portal file.
pub const SURFACE_DETAIL: DataId = super::SURFACE_DETAIL;

/// The record layout this crate reads and writes.
pub const VERSION: u32 = 1;

/// How a surface's detail picture is laid over it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DetailBlend {
    /// The picture added, less a half, to the surface's own picture before it is lit: a mid-gray
    /// detail leaves the surface as it is, lighter and darker ones lighten and darken it by the
    /// same amount wherever they fall. Asheron's Call 2's detail.
    SignedAdd,
}

impl DetailBlend {
    const fn word(self) -> u32 {
        match self {
            Self::SignedAdd => 1,
        }
    }

    const fn of_word(w: u32) -> Option<Self> {
        match w {
            1 => Some(Self::SignedAdd),
            _ => None,
        }
    }
}

/// One surface's own detail.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SurfaceDetailEntry {
    /// The surface (`0x08`) it details.
    pub surface: DataId,
    /// The detail picture, a `SurfaceTexture` (`0x05`).
    pub texture: DataId,
    /// How many times the picture repeats across one repeat of the surface's own, across and down.
    pub tiling: [f32; 2],
    pub blend: DetailBlend,
}

/// A world's surfaces' own detail pictures, in ascending order of surface.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct SurfaceDetail {
    pub entries: Vec<SurfaceDetailEntry>,
}

impl SurfaceDetail {
    /// The entry for `surface`, if the record names it.
    #[must_use]
    pub fn of(&self, surface: DataId) -> Option<&SurfaceDetailEntry> {
        self.entries
            .binary_search_by_key(&surface.raw(), |e| e.surface.raw())
            .ok()
            .map(|i| &self.entries[i])
    }

    /// The record's bytes: its id, its layout's version, the count of entries, then each entry's
    /// surface, detail picture, tiling across and down, and blend (1, signed add), in ascending
    /// order of surface.
    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        let mut entries = self.entries.clone();
        entries.sort_by_key(|e| e.surface.raw());
        let mut out = Vec::new();
        let u32 = |out: &mut Vec<u8>, v: u32| out.extend_from_slice(&v.to_le_bytes());
        u32(&mut out, SURFACE_DETAIL.raw());
        u32(&mut out, VERSION);
        u32(&mut out, u32::try_from(entries.len()).unwrap_or(u32::MAX));
        for e in &entries {
            u32(&mut out, e.surface.raw());
            u32(&mut out, e.texture.raw());
            u32(&mut out, e.tiling[0].to_bits());
            u32(&mut out, e.tiling[1].to_bits());
            u32(&mut out, e.blend.word());
        }
        out
    }

    /// The surface detail a record's bytes hold.
    ///
    /// # Errors
    /// When the record is not one: another id, another version, too short, a blend this layout
    /// does not name, surfaces out of order, or bytes left over.
    pub fn decode(bytes: &[u8]) -> Result<Self, AssetError> {
        /// The bytes of one entry.
        const ENTRY: usize = 4 * 5;
        let mut c = Cursor::new(bytes);
        let id = c.data_id()?;
        if id != SURFACE_DETAIL {
            return Err(AssetError::IdEchoMismatch {
                expected: SURFACE_DETAIL,
                found: id,
            });
        }
        let version = c.u32()?;
        if version != VERSION {
            return Err(AssetError::Unsupported {
                what: "surface detail version",
                value: version,
            });
        }
        let count = c.u32()?;
        if count as usize > c.remaining() / ENTRY {
            return Err(AssetError::Unsupported {
                what: "surface detail count",
                value: count,
            });
        }
        let mut out = Self::default();
        for _ in 0..count {
            let (surface, texture) = (c.data_id()?, c.data_id()?);
            let tiling = [c.f32()?, c.f32()?];
            let w = c.u32()?;
            let blend = DetailBlend::of_word(w).ok_or(AssetError::Unsupported {
                what: "surface detail blend",
                value: w,
            })?;
            if out
                .entries
                .last()
                .is_some_and(|l: &SurfaceDetailEntry| l.surface.raw() >= surface.raw())
            {
                return Err(AssetError::Unsupported {
                    what: "surface detail order",
                    value: surface.raw(),
                });
            }
            out.entries.push(SurfaceDetailEntry {
                surface,
                texture,
                tiling,
                blend,
            });
        }
        c.expect_end()?;
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn detail() -> SurfaceDetail {
        SurfaceDetail {
            entries: vec![
                SurfaceDetailEntry {
                    surface: DataId(0x0800_CF48),
                    texture: DataId(0x0500_1D10),
                    tiling: [8.0, 8.0],
                    blend: DetailBlend::SignedAdd,
                },
                SurfaceDetailEntry {
                    surface: DataId(0x0800_D001),
                    texture: DataId(0x0500_1D11),
                    tiling: [10.0, 10.0],
                    blend: DetailBlend::SignedAdd,
                },
            ],
        }
    }

    /// Behaviour: rendering.detail-textures.a-worlds-surface-detail-details-its-own-surfaces
    #[test]
    fn a_worlds_surface_detail_reads_back_as_written_and_finds_each_surface() {
        let d = detail();
        let b = d.encode();
        assert_eq!(&b[..4], &SURFACE_DETAIL.raw().to_le_bytes());
        let back = SurfaceDetail::decode(&b).unwrap();
        assert_eq!(back, d);
        assert_eq!(
            back.of(DataId(0x0800_D001)).map(|e| e.tiling),
            Some([10.0, 10.0])
        );
        assert!(back.of(DataId(0x0800_CF49)).is_none());
        // Anything shorter, longer, of another layout, blend or order is no record.
        assert!(SurfaceDetail::decode(&b[..b.len() - 1]).is_err());
        let mut longer = b.clone();
        longer.push(0);
        assert!(SurfaceDetail::decode(&longer).is_err());
        let mut other = b.clone();
        other[4] = 2;
        assert!(SurfaceDetail::decode(&other).is_err());
        let mut blend = b.clone();
        blend[12 + 16..12 + 20].copy_from_slice(&7u32.to_le_bytes());
        assert!(SurfaceDetail::decode(&blend).is_err());
        let mut order = b;
        order[12 + 20..12 + 24].copy_from_slice(&0x0800_0001u32.to_le_bytes());
        assert!(SurfaceDetail::decode(&order).is_err());
    }
}
