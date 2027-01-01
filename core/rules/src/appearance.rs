//! What a weenie's look is made from: the properties, changes and pieces its rows name, and the
//! data files they are read with.
//!
//! What a server makes of them (what a creature wears of what it wields, in which order, and the
//! description it sends) is the server's to say: a builder asks the server's own tools for it.
//! What a clothing table does to a body by itself is the client's
//! (`dereth_scene::preview::build_obj_desc`).
//!
//! Nothing here reads a file: the tables come through [`LookFiles`].

use std::sync::Arc;

use dereth_assets::motion::ClothingTable;
use dereth_assets::tables::CharGen;

/// The property ids a look is read from.
pub mod id {
    /// Data ids.
    pub const SETUP: u32 = 1;
    pub const PALETTE_BASE: u32 = 6;
    pub const CLOTHING_BASE: u32 = 7;
    pub const EYES_TEXTURE: u32 = 9;
    pub const NOSE_TEXTURE: u32 = 10;
    pub const MOUTH_TEXTURE: u32 = 11;
    pub const DEFAULT_EYES_TEXTURE: u32 = 12;
    pub const DEFAULT_NOSE_TEXTURE: u32 = 13;
    pub const DEFAULT_MOUTH_TEXTURE: u32 = 14;
    pub const HAIR_PALETTE: u32 = 15;
    pub const EYES_PALETTE: u32 = 16;
    pub const SKIN_PALETTE: u32 = 17;
    pub const HEAD_OBJECT: u32 = 18;
    /// Ints.
    pub const ITEM_TYPE: u32 = 1;
    pub const PALETTE_TEMPLATE: u32 = 3;
    pub const CLOTHING_PRIORITY: u32 = 4;
    pub const VALID_LOCATIONS: u32 = 9;
    pub const ARMOR_LEVEL: u32 = 28;
    pub const GENDER: u32 = 113;
    pub const HERITAGE: u32 = 188;
    pub const HAIR_STYLE: u32 = 9012;
    /// Floats.
    pub const SHADE: u32 = 12;
    pub const DEFAULT_SCALE: u32 = 39;
    /// Bools.
    pub const TOP_LAYER_PRIORITY: u32 = 123;
    /// Strings.
    pub const SEX: u32 = 3;
    pub const HERITAGE_NAME: u32 = 4;
}

/// The weenie types whose objects are creatures: creature, admin,
/// vendor, cow, sentinel, game piece, pet and combat pet. They are the ones whose weenies in a
/// server's world database have a creature's attributes.
pub const CREATURE_TYPES: [u32; 8] = [10, 11, 12, 15, 41, 61, 69, 71];

/// A weenie's properties, as a look reads them.
pub trait Properties {
    fn int(&self, id: u32) -> Option<i32>;
    fn float(&self, id: u32) -> Option<f64>;
    fn data_id(&self, id: u32) -> Option<u32>;
    fn bool(&self, id: u32) -> Option<bool>;
    fn string(&self, id: u32) -> Option<String>;
}

/// The data files a look is read from.
pub trait LookFiles {
    /// Clothing table `id`; `None` for one the files do not have, which dresses nothing.
    fn clothing(&self, id: u32) -> Option<Arc<ClothingTable>>;
    /// The color scheme clothing table `id` lists first in its file.
    fn first_palette_template(&self, id: u32) -> Option<u32>;
    /// The palettes of palette set `id`, in order; empty for one the files do not have.
    fn palette_set(&self, id: u32) -> Vec<u32>;
    /// The parts of setup `id`, in order; empty for one the files do not have.
    fn setup_parts(&self, id: u32) -> Vec<u32>;
    /// The character creation table.
    fn char_gen(&self) -> Option<&CharGen>;
}

/// A weenie's own part, texture and palette changes (its anim part, texture map and palette rows).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct OwnChanges {
    /// `(part, model)`.
    pub parts: Vec<(u8, u32)>,
    /// `(part, old texture, new texture)`.
    pub textures: Vec<(u8, u32, u32)>,
    /// `(palette, offset, length)`, the offset and length in eights of a palette's entries.
    pub palettes: Vec<(u32, u16, u16)>,
}

impl OwnChanges {
    /// Whether it lists none.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.parts.is_empty() && self.textures.is_empty() && self.palettes.is_empty()
    }
}

/// What a weenie's look is made from.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Look {
    pub weenie_type: u32,
    pub setup: Option<u32>,
    pub clothing_base: Option<u32>,
    pub palette_template: Option<i32>,
    pub shade: Option<f64>,
    pub palette_base: Option<u32>,
    pub head: Option<u32>,
    pub hair_style: Option<i32>,
    pub heritage: Option<i32>,
    pub gender: Option<i32>,
    /// The heritage and sex by name, which a creature's face is rolled from when it names no
    /// number for them.
    pub heritage_name: Option<String>,
    pub sex: Option<String>,
    pub hair_palette: Option<u32>,
    pub skin_palette: Option<u32>,
    pub eyes_palette: Option<u32>,
    /// Each face texture: the setup's own, and the one put over it.
    pub eyes: (Option<u32>, Option<u32>),
    pub nose: (Option<u32>, Option<u32>),
    pub mouth: (Option<u32>, Option<u32>),
    pub own: OwnChanges,
}

impl Look {
    /// The look of a weenie of type `weenie_type` with properties `p` and its own changes `own`.
    #[must_use]
    pub fn of(weenie_type: u32, p: &dyn Properties, own: OwnChanges) -> Self {
        Self {
            weenie_type,
            setup: p.data_id(id::SETUP),
            clothing_base: p.data_id(id::CLOTHING_BASE),
            palette_template: p.int(id::PALETTE_TEMPLATE),
            shade: p.float(id::SHADE),
            palette_base: p.data_id(id::PALETTE_BASE),
            head: p.data_id(id::HEAD_OBJECT),
            hair_style: p.int(id::HAIR_STYLE),
            heritage: p.int(id::HERITAGE),
            gender: p.int(id::GENDER),
            heritage_name: p.string(id::HERITAGE_NAME),
            sex: p.string(id::SEX),
            hair_palette: p.data_id(id::HAIR_PALETTE),
            skin_palette: p.data_id(id::SKIN_PALETTE),
            eyes_palette: p.data_id(id::EYES_PALETTE),
            eyes: (
                p.data_id(id::DEFAULT_EYES_TEXTURE),
                p.data_id(id::EYES_TEXTURE),
            ),
            nose: (
                p.data_id(id::DEFAULT_NOSE_TEXTURE),
                p.data_id(id::NOSE_TEXTURE),
            ),
            mouth: (
                p.data_id(id::DEFAULT_MOUTH_TEXTURE),
                p.data_id(id::MOUTH_TEXTURE),
            ),
            own,
        }
    }

    /// Whether it is a creature's, which wears what it wields.
    #[must_use]
    pub fn is_creature(&self) -> bool {
        CREATURE_TYPES.contains(&self.weenie_type)
    }
}

/// The columns of a create list's row that say how its piece is made.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Row {
    pub palette: i32,
    pub shade: f32,
    /// Whether the row is one of treasure, whose shade is its chance.
    pub treasure: bool,
}

/// A piece a creature's create list wields, as its weenie has it, and the row that makes it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Wield {
    pub weenie_type: u32,
    pub item_type: u32,
    /// Where it may be worn.
    pub locations: Option<u32>,
    /// What it covers.
    pub coverage: Option<u32>,
    /// Whether it goes over (true) or under (false) the rest.
    pub top_layer: Option<bool>,
    pub armor_level: Option<i32>,
    pub setup: Option<u32>,
    pub clothing_base: Option<u32>,
    pub palette_template: Option<i32>,
    pub shade: Option<f64>,
    /// The create list's row it is made by.
    pub row: Option<Row>,
}

impl Wield {
    /// A piece of type `weenie_type` with properties `p`, as its weenie has it.
    #[must_use]
    pub fn of(weenie_type: u32, p: &dyn Properties) -> Self {
        Self {
            weenie_type,
            item_type: p
                .int(id::ITEM_TYPE)
                .map_or(0, |n| u32::from_ne_bytes(n.to_ne_bytes())),
            locations: p
                .int(id::VALID_LOCATIONS)
                .map(|n| u32::from_ne_bytes(n.to_ne_bytes())),
            coverage: p
                .int(id::CLOTHING_PRIORITY)
                .map(|n| u32::from_ne_bytes(n.to_ne_bytes())),
            top_layer: p.bool(id::TOP_LAYER_PRIORITY),
            armor_level: p.int(id::ARMOR_LEVEL),
            setup: p.data_id(id::SETUP),
            clothing_base: p.data_id(id::CLOTHING_BASE),
            palette_template: p.int(id::PALETTE_TEMPLATE),
            shade: p.float(id::SHADE),
            row: None,
        }
    }

    /// The piece of a create list's row, whose columns are `palette` and `shade`; `treasure` when
    /// the row is one of treasure, whose shade is its chance.
    #[must_use]
    pub fn made(mut self, palette: i32, shade: f32, treasure: bool) -> Self {
        self.row = Some(Row {
            palette,
            shade,
            treasure,
        });
        self
    }
}

/// The palette a palette set gives at `shade`, as the client picks it: the set spread evenly over
/// 0 to 1. None (0) for an empty set, or a shade outside that.
#[must_use]
pub fn palette_at(palettes: &[u32], shade: f64) -> u32 {
    if palettes.is_empty() || !(0.0..=1.0).contains(&shade) {
        return 0;
    }
    #[allow(
        clippy::cast_precision_loss,
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss
    )]
    // LINT-OK: the client's own truncation. The little taken off the count keeps a shade of 1 on
    // the last palette, so the product is in `[0, len)`.
    let i = ((palettes.len() as f64 - 0.000_001) * shade) as usize;
    palettes.get(i).copied().unwrap_or(0)
}

#[cfg(test)]
mod tests {
    //! Behaviour: none (the client's choice of a palette is held by the character creation
    //! preview's tests)
    use super::palette_at;

    #[test]
    fn a_shade_picks_a_palette_of_the_set_and_one_outside_it_picks_none() {
        let set = [1, 2, 3, 4];
        for (shade, is) in [
            (0.0, 1),
            (0.25, 1),
            (0.26, 2),
            (0.5, 2),
            (0.76, 4),
            (1.0, 4),
        ] {
            assert_eq!(palette_at(&set, shade), is, "at {shade}");
        }
        assert_eq!(palette_at(&set, 1.01), 0);
        assert_eq!(palette_at(&set, -0.01), 0);
        assert_eq!(palette_at(&set, f64::NAN), 0);
        assert_eq!(palette_at(&[], 0.5), 0);
    }
}
