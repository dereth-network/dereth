//! Who numbers new records where, in the id ranges they share. Not retail: a world's own records,
//! the props in a converted land's rooms, its creatures and the rest of the land each take a type's
//! new ids from a band of their own, so a world built over a land never takes an id the land holds,
//! and a land built again never takes one a world holds.
//!
//! Each band is a span of the low sixteen bits under a type's top byte, the most the client reads
//! for the types whose range ends at `0x..FFFF` ([`crate::divine::divine_type`]). Per type, from
//! the bottom:
//!
//! | band | from | to |
//! |---|---|---|
//! | retail's own records | `0x0000` | the type's retail end |
//! | a world's own records ([`worlds`]) | the retail end + 1 | the props band's start − 1 |
//! | the props in a land's rooms ([`props`]) | the type's [`Band::props`] | `0xAFFF` |
//! | a land's creatures ([`creatures`]) | `0xB000` | `0xBFFF` |
//! | the rest of the land ([`land`]) | `0xC000` | `0xFFFF` |
//!
//! The retail ends are the highest record of each type in the portal and high-resolution files of
//! any month. For most types that is the last client's, acclient 00.00.11.6096; the files before
//! Throne of Destiny held higher surfaces and detail records, up to April 2005's. Ids below them
//! belong to retail's records, which a world or a land may write over but never numbers anew. A
//! world may still hold ids it was given below them, by files that had none so high.

/// The types whose new records the bands number, by an id's top byte.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Band {
    /// The top byte of the type's ids.
    pub kind: u32,
    /// The low sixteen bits of retail's highest record of the type, in any month's files.
    pub retail_end: u32,
    /// The low sixteen bits of the first id of the props band.
    pub props: u32,
}

/// The first id of a land's creatures, in the low sixteen bits of any type.
pub const CREATURES: u32 = 0xB000;
/// The first id of the rest of a land's records, in the low sixteen bits of any type.
pub const LAND: u32 = 0xC000;
/// The last of the low sixteen bits.
const TOP: u32 = 0xFFFF;

/// Each type's band, by its top byte.
pub const BANDS: [Band; 18] = [
    // GfxObj.
    Band {
        kind: 0x01,
        retail_end: 0x4E59,
        props: 0x8000,
    },
    // Setup: a land's rooms hold several thousand props, each a setup of its own at each scale.
    Band {
        kind: 0x02,
        retail_end: 0x1C56,
        props: 0x6000,
    },
    // Animation.
    Band {
        kind: 0x03,
        retail_end: 0x0E24,
        props: 0x8000,
    },
    // Palette.
    Band {
        kind: 0x04,
        retail_end: 0x2059,
        props: 0x8000,
    },
    // SurfaceTexture.
    Band {
        kind: 0x05,
        retail_end: 0x3358,
        props: 0x8000,
    },
    // RenderSurface: retail's pictures reach highest, and props make few of their own.
    Band {
        kind: 0x06,
        retail_end: 0x7576,
        props: 0x9000,
    },
    // Surface.
    Band {
        kind: 0x08,
        retail_end: 0x22D2,
        props: 0x8000,
    },
    // MotionTable.
    Band {
        kind: 0x09,
        retail_end: 0x0231,
        props: 0x8000,
    },
    // Environment.
    Band {
        kind: 0x0D,
        retail_end: 0x063F,
        props: 0x8000,
    },
    // PaletteSet.
    Band {
        kind: 0x0F,
        retail_end: 0x0B6B,
        props: 0x8000,
    },
    // ClothingTable.
    Band {
        kind: 0x10,
        retail_end: 0x086C,
        props: 0x8000,
    },
    // GfxObjDegradeInfo.
    Band {
        kind: 0x11,
        retail_end: 0x3766,
        props: 0x8000,
    },
    // CombatTable.
    Band {
        kind: 0x30,
        retail_end: 0x004D,
        props: 0x8000,
    },
    // Wave.
    Band {
        kind: 0x0A,
        retail_end: 0x05B5,
        props: 0x8000,
    },
    // SoundTable.
    Band {
        kind: 0x20,
        retail_end: 0x00DA,
        props: 0x8000,
    },
    // ParticleEmitter.
    Band {
        kind: 0x32,
        retail_end: 0x0A83,
        props: 0x8000,
    },
    // PhysicsScript.
    Band {
        kind: 0x33,
        retail_end: 0x139F,
        props: 0x8000,
    },
    // PhysicsScriptTable.
    Band {
        kind: 0x34,
        retail_end: 0x00D7,
        props: 0x8000,
    },
];

/// The band of the type whose ids start with byte `kind`, if the bands number it.
#[must_use]
pub fn band(kind: u32) -> Option<Band> {
    BANDS.iter().copied().find(|b| b.kind == kind)
}

fn span(kind: u32, lo: u32, hi: u32) -> (u32, u32) {
    ((kind << 24) | lo, (kind << 24) | hi)
}

/// The ids a world's own new records of type `kind` take, inclusive.
#[must_use]
pub fn worlds(kind: u32) -> Option<(u32, u32)> {
    band(kind).map(|b| span(kind, b.retail_end + 1, b.props - 1))
}

/// The ids the props in a land's rooms take, inclusive.
#[must_use]
pub fn props(kind: u32) -> Option<(u32, u32)> {
    band(kind).map(|b| span(kind, b.props, CREATURES - 1))
}

/// The ids a land's creatures take, inclusive, for any type.
#[must_use]
pub fn creatures(kind: u32) -> (u32, u32) {
    span(kind, CREATURES, LAND - 1)
}

/// The ids the rest of a land takes, inclusive, for any type.
#[must_use]
pub fn land(kind: u32) -> (u32, u32) {
    span(kind, LAND, TOP)
}

#[cfg(test)]
mod tests {
    //! Behaviour: none (tooling: the id bands of worlds and converted lands)
    use super::*;
    use crate::divine::divine_type;
    use dereth_primitives::DataId;

    /// Each type's bands follow in order, from just above retail's end to the top of the low
    /// sixteen bits, leaving no id out and sharing none.
    #[test]
    fn each_types_bands_run_in_order_from_retails_end_to_the_top() {
        for b in BANDS {
            let (w0, w1) = worlds(b.kind).unwrap();
            let (p0, p1) = props(b.kind).unwrap();
            let (c0, c1) = creatures(b.kind);
            let (l0, l1) = land(b.kind);
            assert_eq!(w0 & 0xFFFF, b.retail_end + 1, "{:02X}", b.kind);
            for (end, next) in [(w1, p0), (p1, c0), (c1, l0)] {
                assert_eq!(end + 1, next, "{:02X}", b.kind);
            }
            assert!(w0 <= w1 && p0 <= p1, "{:02X}", b.kind);
            assert_eq!(l1 & 0xFFFF, 0xFFFF);
        }
    }

    /// Every id of every band is one the client reads as its type.
    #[test]
    fn every_band_lies_within_its_types_range() {
        for b in BANDS {
            let ty = divine_type(DataId(b.kind << 24 | b.retail_end));
            for (lo, hi) in [
                worlds(b.kind).unwrap(),
                props(b.kind).unwrap(),
                creatures(b.kind),
                land(b.kind),
            ] {
                assert_eq!(divine_type(DataId(lo)), ty, "{lo:#010X}");
                assert_eq!(divine_type(DataId(hi)), ty, "{hi:#010X}");
            }
        }
        assert_eq!(worlds(0x12), None, "a type the bands do not number");
    }
}
