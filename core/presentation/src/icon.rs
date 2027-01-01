//! The picture of a thing, and of a spell, as the game makes it of several pictures of its files.
//!
//! What a slot shows is not the picture an object names. The game makes one of 32 by 32 texels of up
//! to five, once for each object:
//!
//! ```text
//! drag surface = the object's icon
//!   its overlay over it, by four channels
//!   its effect's picture wherever the texel is opaque white: the icon's contour
//! icon surface = the tile of the object's type
//!   its underlay over it, by three channels
//!   the drag surface over that, by three channels
//! ```
//!
//! **The order can't be flattened.** The drag surface is finished before it is laid over the tile,
//! through its own alpha. In one list of five the icon's plain copy would erase the tile.
//!
//! A spell's is made in one go: the tile of its power, the icon, a wash in place of opaque white
//! that says whether the spell does good, and a badge.
//!
//! [`object`] and [`spell`] say which pictures these are, by the [`rows`] of the tables of the
//! game's files, or by [`before_tables`] where the files have none; [`composite`] makes the one of
//! them.

use dereth_client_contract::view::SlotDecoration;
use dereth_primitives::{DataId, TextureData, TextureFormat};

use crate::spell::SpellIconLayers;

/// Answers the picture in a row of one of the files' tables, by the table's group and the row's
/// value: two steps through the files' mappers, or [`before_tables`].
pub type Lookup<'a> = &'a dyn Fn(u32, u32) -> Option<DataId>;

/// The tables of an icon's shared pictures, and which row of each a thing or a spell has.
pub mod rows {
    use super::Lookup;
    use crate::spell::SpellIconLayers;
    use dereth_primitives::DataId;

    /// The tiles, by an item's type.
    pub const ITEM_TYPE_GROUP: u32 = 0x1000_0004;

    /// The **local player's** backpack picture: row [`ITEM_TYPE_GROUP`] of this group, and no row
    /// of the tiles.
    ///
    /// The game asks for the pair `(0x10000004, 7)`, and the two are **(value, group)**, as in all
    /// its lookups. The two orders lead to two different pictures of the shipped files: a backpack
    /// on nothing, `0x0600127E`, and another opaque tile, `0x060011F4`.
    pub const PLAYER_ICON_GROUP: u32 = 7;

    /// The row of the tiles and of the effects for what has no other.
    ///
    /// Of the tiles it is reached by exactly one type, none at all: every other row is the lowest
    /// set bit's number + 1, which is why there are 34 for 32 bits.
    pub const DEFAULT_INDEX: u32 = 0x21;

    /// The tile's row: the item type's lowest set bit + 1, or [`DEFAULT_INDEX`] for none.
    #[must_use]
    pub const fn enum_index(item_type: u32) -> u32 {
        if item_type == 0 {
            DEFAULT_INDEX
        } else {
            item_type.trailing_zeros() + 1
        }
    }

    /// The effects' pictures, which take the place of an icon's white contour.
    pub const EFFECT_GROUP: u32 = 0x1000_0005;
    /// The spells' tiles, by the level of power of the spell's power component.
    pub const SPELL_BACKGROUND_GROUP: u32 = 0x1000_0006;
    /// The spells' washes, and their badges.
    pub const SPELL_OVERLAY_GROUP: u32 = 0x1000_0007;

    /// The effect's row: the lowest set bit of the effects + 1, and 0 for none, which has no
    /// picture.
    #[must_use]
    pub const fn effect_index(effects: u32) -> u32 {
        if effects == 0 {
            0
        } else {
            effects.trailing_zeros() + 1
        }
    }

    /// The picture in place of the contour: the effect's, or the one of [`DEFAULT_INDEX`] where that
    /// has none, as with no effect at all. The shipped one of these is opaque black. It never hides
    /// the tile, as it takes the place of the icon's white texels alone.
    #[must_use]
    pub fn effect_surface_by(lookup: Lookup<'_>, effects: u32) -> Option<DataId> {
        lookup(EFFECT_GROUP, effect_index(effects)).or_else(|| lookup(EFFECT_GROUP, DEFAULT_INDEX))
    }

    /// The bit of a spell that is cast on oneself.
    pub const SPELL_SELF_TARGETED: u32 = 0x0000_0008;
    /// The bit of a spell that does harm.
    pub const SPELL_REVERSED: u32 = 0x0000_0010;
    /// The bit of a spell for a whole fellowship.
    pub const SPELL_FELLOWSHIP: u32 = 0x0000_2000;

    /// The wash's row: 1 for a spell that does harm, 2 for another.
    #[must_use]
    pub const fn spell_tint_index(bitfield: u32) -> u32 {
        SpellIconLayers::new(0, bitfield).tint_key()
    }

    /// The badge's row: 4 for a fellowship's spell, else 3 for one cast on oneself, else none. One
    /// that is both has the fellowship's.
    #[must_use]
    pub const fn spell_overlay_index(bitfield: u32) -> Option<u32> {
        SpellIconLayers::new(0, bitfield).badge_key()
    }
}

/// The pictures an icon is made of.
///
/// The icon's own two are made on the way to the one a slot shows, so this is a recipe and no list
/// of layers: see the [module](self).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum IconRecipe {
    /// A thing's.
    Object {
        /// The tile of its type, which is opaque.
        background: Option<DataId>,
        /// The picture of its effect, in place of the drag surface's opaque white texels.
        effects: Option<DataId>,
        /// Its own icon.
        icon: Option<DataId>,
        /// What it has over that.
        overlay: Option<DataId>,
        /// What it has over the tile, under the icon.
        underlay: Option<DataId>,
    },
    /// A spell's.
    Spell {
        /// The tile of its power.
        background: Option<DataId>,
        /// Its own icon.
        icon: Option<DataId>,
        /// The wash of what does harm or good: it takes the place of opaque white and isn't laid
        /// over the rest.
        tint: Option<DataId>,
        /// The badge of a fellowship's spell, or of one cast on oneself.
        overlay: Option<DataId>,
    },
}

impl IconRecipe {
    /// The picture this **is about**: the object's own icon, and not the tile its making starts
    /// from. A reader that doesn't know recipes then draws the thing and no bare square, and one of
    /// a draw list sees the thing's number.
    #[must_use]
    pub const fn base(self) -> Option<DataId> {
        match self {
            Self::Object {
                background, icon, ..
            }
            | Self::Spell {
                background, icon, ..
            } => match icon {
                Some(d) => Some(d),
                None => background,
            },
        }
    }

    /// The *first* of the two surfaces of a thing's icon as a recipe of its own: what follows the
    /// pointer while the thing is dragged.
    ///
    /// The game keeps both, and what it drags is the icon with its overlay and its effect, without
    /// the tile and the underlay. [`composite`] copies the drag surface plainly where there is no
    /// tile, so this is that surface exactly. A spell has no second one, and stays as it is.
    #[must_use]
    pub const fn drag_surface(self) -> Self {
        match self {
            Self::Object {
                effects,
                icon,
                overlay,
                ..
            } => Self::Object {
                background: None,
                effects,
                icon,
                overlay,
                underlay: None,
            },
            Self::Spell { .. } => self,
        }
    }

    /// How many of its pictures there are. None is no picture at all.
    #[must_use]
    pub fn layer_count(self) -> usize {
        let present = |v: Option<DataId>| usize::from(v.is_some());
        match self {
            Self::Object {
                background,
                effects,
                icon,
                overlay,
                underlay,
            } => {
                present(background)
                    + present(effects)
                    + present(icon)
                    + present(overlay)
                    + present(underlay)
            }
            Self::Spell {
                background,
                icon,
                tint,
                overlay,
            } => present(background) + present(icon) + present(tint) + present(overlay),
        }
    }
}

/// The pictures of the thing `d`. A number of 0 names none.
#[must_use]
pub fn object(lookup: Lookup<'_>, d: &SlotDecoration) -> IconRecipe {
    // Only the local player is a backpack, and has the tile of a container: another player isn't.
    let (item_type, icon) = if d.is_player {
        (
            0x200,
            lookup(rows::PLAYER_ICON_GROUP, rows::ITEM_TYPE_GROUP),
        )
    } else {
        (d.obj_type, (d.icon_id != 0).then_some(DataId(d.icon_id)))
    };
    IconRecipe::Object {
        background: lookup(rows::ITEM_TYPE_GROUP, rows::enum_index(item_type)),
        effects: rows::effect_surface_by(lookup, d.effects),
        icon,
        overlay: d.icon_overlay_id.filter(|x| x.0 != 0),
        underlay: d.icon_underlay_id.filter(|x| x.0 != 0),
    }
}

/// The pictures of a spell whose first component has the power `power`, by its icon and its bits.
///
/// The game draws no spell without a tile; one whose power has none here is drawn on nothing.
#[must_use]
pub fn spell(lookup: Lookup<'_>, power: u32, icon: Option<DataId>, bitfield: u32) -> IconRecipe {
    let layers = SpellIconLayers::new(power, bitfield);
    IconRecipe::Spell {
        background: lookup(rows::SPELL_BACKGROUND_GROUP, layers.power),
        icon: icon.filter(|x| x.0 != 0),
        tint: lookup(rows::SPELL_OVERLAY_GROUP, layers.tint_key()),
        overlay: layers
            .badge_key()
            .and_then(|i| lookup(rows::SPELL_OVERLAY_GROUP, i)),
    }
}

/// The [`Lookup`] for files from before Throne of Destiny. They have the pictures and no tables:
/// which row has which was a part of the client.
#[must_use]
pub fn before_tables(group: u32, value: u32) -> Option<DataId> {
    let id = match (group, value) {
        (rows::PLAYER_ICON_GROUP, rows::ITEM_TYPE_GROUP) => 0x0600_127E,
        (_, 0) => return None,
        (rows::ITEM_TYPE_GROUP, 1) => 0x0600_11CB,
        (rows::ITEM_TYPE_GROUP, 2) => 0x0600_11CF,
        (rows::ITEM_TYPE_GROUP, 3) => 0x0600_11F3,
        (rows::ITEM_TYPE_GROUP, 4) => 0x0600_11D5,
        (rows::ITEM_TYPE_GROUP, 5) => 0x0600_11D1,
        (rows::ITEM_TYPE_GROUP, 6) => 0x0600_11CC,
        (rows::ITEM_TYPE_GROUP, 7) => 0x0600_11F4,
        (rows::ITEM_TYPE_GROUP, 9) => 0x0600_11D2,
        (rows::ITEM_TYPE_GROUP, 10) => 0x0600_11CE,
        (rows::ITEM_TYPE_GROUP, 11) => 0x0600_11D0,
        (rows::ITEM_TYPE_GROUP, 12) => 0x0600_11D3,
        (rows::ITEM_TYPE_GROUP, 13) => 0x0600_11CD,
        (rows::ITEM_TYPE_GROUP, 21) => 0x0600_13F6,
        (rows::ITEM_TYPE_GROUP, _) => 0x0600_11D4,
        (rows::EFFECT_GROUP, 1 | 4) => 0x0600_11CA,
        (rows::EFFECT_GROUP, 2) => 0x0600_11C6,
        (rows::EFFECT_GROUP, 3) => 0x0600_1B05,
        (rows::EFFECT_GROUP, 5) => 0x0600_1B06,
        (rows::EFFECT_GROUP, 6) => 0x0600_1B2E,
        (rows::EFFECT_GROUP, 7) => 0x0600_1B2D,
        (rows::EFFECT_GROUP, 8) => 0x0600_1B2F,
        (rows::EFFECT_GROUP, 9) => 0x0600_1B2C,
        (rows::EFFECT_GROUP, 10) => 0x0600_33C3,
        (rows::EFFECT_GROUP, 11) => 0x0600_33C4,
        (rows::EFFECT_GROUP, 12) => 0x0600_33C2,
        (rows::EFFECT_GROUP, _) => 0x0600_11C5,
        (rows::SPELL_BACKGROUND_GROUP, level @ 1..=6) => 0x0600_13F3 + level,
        (rows::SPELL_BACKGROUND_GROUP, 7) => 0x0600_13F6,
        (rows::SPELL_BACKGROUND_GROUP, 8) => 0x0600_1F63,
        (rows::SPELL_OVERLAY_GROUP, 1) => 0x0600_13F2,
        // The client had a black of its own for these, lighter by next to nothing.
        (rows::SPELL_OVERLAY_GROUP, 2) => 0x0600_11C5,
        (rows::SPELL_OVERLAY_GROUP, 3) => 0x0600_13F3,
        (rows::SPELL_OVERLAY_GROUP, 4) => 0x0600_30D7,
        _ => return None,
    };
    Some(DataId(id))
}

/// How many texels an icon has, across and down. A picture that is larger is cut to it, and a
/// smaller one covers its own corner.
pub const EXTENT: u32 = 32;

/// The texel, alpha highest, in whose place an effect's picture or a wash comes: opaque white.
pub const OPAQUE_WHITE: u32 = 0xFFFF_FFFF;

/// A plain copy: all four channels of the source.
#[must_use]
pub const fn blit_normal(_dst: u32, src: u32) -> u32 {
    src
}

/// A blend by the source's alpha of the three colors, which leaves the alpha of what is under it.
///
/// ```text
/// a = src >> 24;
/// a == 0:    dst as it is
/// a == 255:  the source's three channels
/// else, per channel:  d - (((d * (a+1)) >> 8) - ((s * (a+1)) >> 8)), held to 0..255
/// ```
///
/// The two shifts apart are the game's, and **not** the same as `d + ((s-d)*k >> 8)`: on many texels
/// they come out one apart.
#[must_use]
pub fn blit_3alpha(dst: u32, src: u32) -> u32 {
    let a = src >> 24;
    if a == 0 {
        return dst;
    }
    if a == 255 {
        return (dst & 0xFF00_0000) | (src & 0x00FF_FFFF);
    }
    let k = i64::from(a + 1);
    let ch = |sh: u32| -> u32 {
        let d = i64::from((dst >> sh) & 0xFF);
        let s = i64::from((src >> sh) & 0xFF);
        let v = d - (((d * k) >> 8) - ((s * k) >> 8));
        u32::try_from(v.clamp(0, 255)).unwrap_or(0)
    };
    (dst & 0xFF00_0000) | (ch(16) << 16) | (ch(8) << 8) | ch(0)
}

/// A blend of all four channels: the one of [`blit_3alpha`] where what is under it is opaque, the
/// source where there is nothing under it, and one *over* the other in between:
///
/// ```text
/// k = a + 1;  dk = da + 1;  outA = dk + k - ((dk * k) >> 8);
/// per channel: round(d - ((d - s) * k) / outA), held to 0..255;  alpha = outA - 1
/// ```
#[must_use]
pub fn blit_4alpha(dst: u32, src: u32) -> u32 {
    let a = src >> 24;
    if a == 0 {
        return dst;
    }
    if a == 255 {
        return src;
    }
    let da = dst >> 24;
    if da == 0 {
        return src;
    }
    if da == 255 {
        return 0xFF00_0000 | (blit_3alpha(dst, src) & 0x00FF_FFFF);
    }
    let k = a + 1;
    let dk = da + 1;
    let out_a = dk + k - ((dk * k) >> 8);
    let ch = |sh: u32| -> u32 {
        let d = f64::from((dst >> sh) & 0xFF);
        let s = f64::from((src >> sh) & 0xFF);
        let v = (d - (d - s) * f64::from(k) / f64::from(out_a)).round();
        u32::try_from(dereth_primitives::num::to_i32_f64(v).clamp(0, 255)).unwrap_or(0)
    };
    ((out_a - 1) << 24) | (ch(16) << 16) | (ch(8) << 8) | ch(0)
}

/// An icon's texels, alpha highest, row by row from the top.
type Texels = Vec<u32>;

/// Lays all of `src` over `dst`.
fn blit(dst: &mut [u32], src: &[u32], f: fn(u32, u32) -> u32) {
    for (d, s) in dst.iter_mut().zip(src) {
        *d = f(*d, *s);
    }
}

/// Puts the *same texel* of `src` in the place of every opaque white one.
fn replace_white(dst: &mut [u32], src: &[u32]) {
    for (d, s) in dst.iter_mut().zip(src) {
        if *d == OPAQUE_WHITE {
            *d = *s;
        }
    }
}

/// The one picture made of those `recipe` names, which `fetch` reads, blue lowest and with their
/// alpha; `None` when none of them could be read. One that can't be is passed over, as the game does.
#[must_use]
pub fn composite(
    recipe: IconRecipe,
    fetch: &dyn Fn(DataId) -> Option<TextureData>,
) -> Option<TextureData> {
    let empty = || vec![0u32; (EXTENT * EXTENT) as usize];
    let load = |id: Option<DataId>| -> Option<Texels> {
        let d = fetch(id?)?;
        if d.format != TextureFormat::Bgra8 {
            return None;
        }
        let src = d.levels.first()?;
        let mut out = empty();
        for y in 0..EXTENT.min(d.height) {
            for x in 0..EXTENT.min(d.width) {
                let at = ((y * d.width + x) * 4) as usize;
                let px = src.get(at..at + 4)?;
                out[(y * EXTENT + x) as usize] = u32::from_le_bytes([px[0], px[1], px[2], px[3]]);
            }
        }
        Some(out)
    };
    let mut main = empty();
    let mut got_any = false;
    let mut lay = |id: Option<DataId>, on: &mut Texels, how: &dyn Fn(&mut [u32], &[u32])| {
        let there = load(id);
        if let Some(p) = &there {
            got_any = true;
            how(on, p);
        }
        there.is_some()
    };
    match recipe {
        IconRecipe::Object {
            background,
            effects,
            icon,
            overlay,
            underlay,
        } => {
            let mut drag = empty();
            lay(icon, &mut drag, &|d, s| blit(d, s, blit_normal));
            lay(overlay, &mut drag, &|d, s| blit(d, s, blit_4alpha));
            lay(effects, &mut drag, &replace_white);
            let based = lay(background, &mut main, &|d, s| blit(d, s, blit_normal));
            lay(underlay, &mut main, &|d, s| blit(d, s, blit_3alpha));
            // The blend of three channels keeps the alpha of what is under it, so over nothing it
            // would leave an icon nobody sees. The game always has a tile; without one the drag
            // surface is copied.
            blit(
                &mut main,
                &drag,
                if based { blit_3alpha } else { blit_normal },
            );
        }
        IconRecipe::Spell {
            background,
            icon,
            tint,
            overlay,
        } => {
            lay(background, &mut main, &|d, s| blit(d, s, blit_normal));
            lay(icon, &mut main, &|d, s| blit(d, s, blit_4alpha));
            lay(tint, &mut main, &replace_white);
            lay(overlay, &mut main, &|d, s| blit(d, s, blit_4alpha));
        }
    }
    got_any.then(|| TextureData {
        width: EXTENT,
        height: EXTENT,
        format: TextureFormat::Bgra8,
        levels: vec![main.iter().flat_map(|t| t.to_le_bytes()).collect()],
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Oracle: the client's own two blends, whose two shifts apart are no plain lerp.
    ///
    /// Three channels keep the alpha of what is under them, which keeps a tile opaque under an icon;
    /// four may change it.
    #[test]
    fn the_blends_of_three_and_of_four_channels_differ_on_the_alpha_byte() {
        // Nothing of the source: what is under it stays, in both.
        assert_eq!(blit_3alpha(0xFF00_0000, 0x00FF_FFFF), 0xFF00_0000);
        assert_eq!(blit_4alpha(0xFF00_0000, 0x00FF_FFFF), 0xFF00_0000);
        // An opaque source: the same two texels, and two answers.
        assert_eq!(blit_3alpha(0x8012_3456, 0xFFAA_BBCC), 0x80AA_BBCC);
        assert_eq!(blit_4alpha(0x8012_3456, 0xFFAA_BBCC), 0xFFAA_BBCC);
        // A plain copy takes the alpha along.
        assert_eq!(blit_normal(0x8012_3456, 0x11AA_BBCC), 0x11AA_BBCC);
        // Over nothing four channels take the source as it is, with its own alpha.
        assert_eq!(blit_4alpha(0x0000_0000, 0x80FF_0000), 0x80FF_0000);
        // In part over an opaque one: that stays opaque, and the color moves toward the source.
        let got = blit_3alpha(0xFF00_0000, 0x8000_00FF);
        assert_eq!(got >> 24, 0xFF);
        assert!((1..0xFF).contains(&(got & 0xFF)), "{got:08X}");
        // With d = 1, s = 0 and a = 0x7F the game has 1 - (128 >> 8) = 1, a plain lerp 0.
        assert_eq!(blit_3alpha(0xFF00_0001, 0x7F00_0000) & 0xFF, 1);
    }

    /// Pictures of one color each, told by their numbers.
    fn of_one_color(colors: &[(u32, u32)]) -> impl Fn(DataId) -> Option<TextureData> + '_ {
        |id| {
            let color = colors.iter().find(|c| c.0 == id.0)?.1;
            Some(TextureData {
                width: EXTENT,
                height: EXTENT,
                format: TextureFormat::Bgra8,
                levels: vec![color.to_le_bytes().repeat((EXTENT * EXTENT) as usize)],
            })
        }
    }

    fn first(recipe: IconRecipe, colors: &[(u32, u32)]) -> Option<u32> {
        let made = composite(recipe, &of_one_color(colors))?;
        let texel = made.levels[0].first_chunk::<4>()?;
        Some(u32::from_le_bytes(*texel))
    }

    /// Behaviour: none (the order of the six steps of the game's icon renderer).
    #[test]
    fn a_things_effect_takes_the_place_of_white_and_its_tile_shows_where_the_icon_is_open() {
        const TILE: u32 = 0xFF20_3040;
        let [tile, effect, icon] = [1, 2, 3].map(DataId);
        let recipe = IconRecipe::Object {
            background: Some(tile),
            effects: Some(effect),
            icon: Some(icon),
            overlay: None,
            underlay: None,
        };
        let with = |icon| [(1, TILE), (2, 0xFFFF_0000), (3, icon)];
        assert_eq!(first(recipe, &with(OPAQUE_WHITE)), Some(0xFFFF_0000));
        assert_eq!(first(recipe, &with(0x0000_0000)), Some(TILE));
        assert_eq!(first(recipe, &with(0xFF11_2233)), Some(0xFF11_2233));
        // Dragged, it has no tile, and stays open where the icon is.
        let dragged = recipe.drag_surface();
        assert_eq!(first(dragged, &with(0x0000_0000)), Some(0));
        assert_eq!(first(recipe, &[]), None, "none of them reads");
    }

    /// Behaviour: none (the 1999 client's own rows: a spell, a thing of no type, one with no effect).
    #[test]
    fn files_without_tables_have_a_row_for_everything_that_has_one_in_the_client() {
        let d = SlotDecoration {
            icon_id: 0x0600_1234,
            ..SlotDecoration::default()
        };
        let IconRecipe::Object {
            background,
            effects,
            ..
        } = object(&before_tables, &d)
        else {
            panic!("it is a thing");
        };
        assert_eq!(background, Some(DataId(0x0600_11D4)));
        assert_eq!(effects, Some(DataId(0x0600_11C5)));
        let harm = spell(&before_tables, 6, None, rows::SPELL_REVERSED);
        let expected = IconRecipe::Spell {
            background: Some(DataId(0x0600_13F9)),
            icon: None,
            tint: Some(DataId(0x0600_13F2)),
            overlay: None,
        };
        assert_eq!(harm, expected);
    }
}
