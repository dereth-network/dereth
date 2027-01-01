//! Symbols: how a pack names what it makes, so that ids are given out per world.
//!
//! A symbol is `pack:name`. Inside its own pack a bare `name` means the pack's own; another pack's
//! is named in full. A pack name and a symbol name are lowercase letters, digits and hyphens,
//! starting with a letter or a digit. An instance placed in the world is bound to its landblock,
//! which its symbol carries: `guide@A9B4`.
//!
//! One name may stand for several kinds at once: the weenie `guide` and the instance
//! `guide@A9B4` are two symbols.
//!
//! The grammar of symbols is the shared pack format's (`dereth_pack::symbol`); the kinds here are
//! Asheron's Call's: what a symbol of one of its worlds can name.

use std::fmt;

pub use dereth_pack::symbol::{canonical_instance, instance_landblock, is_name, qualify};
use dereth_pack::Numbering;

/// Where new weenie class ids start unless the world says: above every class id of the
/// end-of-retail world database (its highest is 90,273).
pub const DEFAULT_WCID_START: u32 = 100_000;

/// The first id a pack's own loot table is numbered from.
pub const FIRST_TREASURE: u32 = 100_000;

/// What a symbol names, and so where its number comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Kind {
    /// A mesh record (`0x01`).
    GfxObj,
    /// A composite model (`0x02`).
    Setup,
    /// An indoor piece record (`0x0D`).
    Environment,
    /// A model's distance bands (`0x11`).
    Degrade,
    /// A picture record (`0x06`).
    RenderSurface,
    /// An image texture (`0x05`): the images of one texture, largest first.
    SurfaceTexture,
    /// A surface (`0x08`): how a texture or a colour is laid on a polygon.
    Surface,
    /// A palette (`0x04`): the colors an image's pixels are numbers of.
    Palette,
    /// A palette set (`0x0F`): the palettes a shade chooses from.
    PaletteSet,
    /// A clothing table (`0x10`): what a piece of clothing puts on each body, and its color
    /// schemes.
    Clothing,
    /// An animation (`0x03`).
    Animation,
    /// A motion table (`0x09`): what a body does for each command.
    MotionTable,
    /// A combat table (`0x30`): the attacks a body has.
    CombatTable,
    /// A wave (`0x0A`): one sound as it is played.
    Wave,
    /// A sound table (`0x20`): the waves a body has for each kind of sound.
    SoundTable,
    /// A particle emitter (`0x32`).
    Emitter,
    /// A script (`0x33`): the steps of one effect.
    Script,
    /// A script table (`0x34`): the scripts a body has for each kind of effect.
    ScriptTable,
    /// A weenie class id, numbered in the server's content.
    Wcid,
    /// A placed instance's id, `0x7XXYYnnn` in its landblock.
    Guid,
    /// A new indoor cell's id, `0xXXYYnnnn` in its landblock.
    Cell,
    /// A loot table's id, numbered in the server's content: a death treasure's or a wielded
    /// treasure's, which share their ids.
    Treasure,
}

impl Kind {
    /// Every kind, in the order the lockfile lists them.
    pub const ALL: [Self; 22] = [
        Self::GfxObj,
        Self::Setup,
        Self::Environment,
        Self::Degrade,
        Self::RenderSurface,
        Self::SurfaceTexture,
        Self::Surface,
        Self::Palette,
        Self::PaletteSet,
        Self::Clothing,
        Self::Animation,
        Self::MotionTable,
        Self::CombatTable,
        Self::Wave,
        Self::SoundTable,
        Self::Emitter,
        Self::Script,
        Self::ScriptTable,
        Self::Wcid,
        Self::Guid,
        Self::Cell,
        Self::Treasure,
    ];

    /// How sources and the lockfile write the kind.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::GfxObj => "gfxobj",
            Self::Setup => "setup",
            Self::Environment => "environment",
            Self::Degrade => "degrade",
            Self::RenderSurface => "render-surface",
            Self::SurfaceTexture => "surface-texture",
            Self::Surface => "surface",
            Self::Palette => "palette",
            Self::PaletteSet => "palette-set",
            Self::Clothing => "clothing",
            Self::Animation => "animation",
            Self::MotionTable => "motion-table",
            Self::CombatTable => "combat-table",
            Self::Wave => "wave",
            Self::SoundTable => "sound-table",
            Self::Emitter => "emitter",
            Self::Script => "script",
            Self::ScriptTable => "script-table",
            Self::Wcid => "wcid",
            Self::Guid => "guid",
            Self::Cell => "cell",
            Self::Treasure => "treasure",
        }
    }

    /// The kind a source names.
    #[must_use]
    pub fn parse(s: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|k| k.name() == s)
    }

    /// For the kinds that are records: the id span their new ids are taken from, inclusive. A
    /// world's own records end where its band does ([`dereth_dat::bands::worlds`]): past it come
    /// the props of a converted land's rooms, its creatures and the rest of it, so a world never
    /// takes an id a land holds or will. Its new ids follow the highest record its base holds in
    /// the span: just above retail's, over the client's files.
    #[must_use]
    pub fn span(self) -> Option<(u32, u32)> {
        let kind = match self {
            Self::GfxObj => 0x01,
            Self::Setup => 0x02,
            Self::SurfaceTexture => 0x05,
            Self::RenderSurface => 0x06,
            Self::Surface => 0x08,
            Self::Palette => 0x04,
            Self::PaletteSet => 0x0F,
            Self::Clothing => 0x10,
            Self::Animation => 0x03,
            Self::MotionTable => 0x09,
            Self::CombatTable => 0x30,
            Self::Wave => 0x0A,
            Self::SoundTable => 0x20,
            Self::Emitter => 0x32,
            Self::Script => 0x33,
            Self::ScriptTable => 0x34,
            Self::Environment => 0x0D,
            Self::Degrade => 0x11,
            Self::Wcid | Self::Guid | Self::Cell | Self::Treasure => return None,
        };
        dereth_dat::bands::worlds(kind).map(|(_, last)| (kind << 24, last))
    }

    /// For the kinds that are records: the ids kept for a world's own, inclusive, above every id of
    /// any month of the game.
    #[must_use]
    pub fn own_span(self) -> Option<(u32, u32)> {
        let (_, last) = self.span()?;
        dereth_dat::bands::worlds(last >> 24)
    }

    /// Whether ids of this kind are written in hexadecimal: every kind but the weenie class and
    /// the loot table, which ACE's own SQL writes in decimal.
    #[must_use]
    pub const fn hex(self) -> bool {
        !matches!(self, Self::Wcid | Self::Treasure)
    }

    /// Whether this kind is a record in the data files.
    #[must_use]
    pub fn is_record(self) -> bool {
        self.span().is_some()
    }
}

impl fmt::Display for Kind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

impl dereth_pack::SymbolKind for Kind {
    const KINDS: &'static [Self] = &Self::ALL;

    fn kind_name(self) -> &'static str {
        self.name()
    }

    fn numbering(self) -> Numbering {
        match self {
            Self::Wcid => Numbering::Counted {
                start: DEFAULT_WCID_START,
                world_sets: true,
            },
            Self::Treasure => Numbering::Counted {
                start: FIRST_TREASURE,
                world_sets: false,
            },
            Self::Guid | Self::Cell => Numbering::InLandblock,
            k => k
                .span()
                .map_or(Numbering::InLandblock, |(first, last)| Numbering::Record {
                    first,
                    last,
                }),
        }
    }

    fn written_in_hex(self) -> bool {
        self.hex()
    }
}
