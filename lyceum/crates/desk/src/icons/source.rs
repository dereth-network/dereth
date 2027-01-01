//! A month's icons, made of the pictures of its data files as the game makes them.

use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use dereth_assets::tables::{did_by_enum, SpellBase};
use dereth_assets::{Decode as _, RenderSurface};
use dereth_client_contract::spellbook::power_component;
use dereth_client_contract::view::SlotDecoration;
use dereth_presentation::icon::{self, before_tables, composite, IconRecipe, EXTENT};
use dereth_primitives::asset::ContainerEra;
use dereth_primitives::{AssetError, AssetSource, DataId, DataType, TextureData};
use dereth_rules::magic::scarab_power_level;
use lyceum_dats::{Differ, File, Month};
use lyceum_stage::read_picture;

use super::{Looks, Parts};
use crate::files::{spells, Of, SPELLS};

/// The side of an icon, in points, and what one is: red, green, blue and how solid, in rows from
/// the top.
pub(super) const SIDE: usize = EXTENT as usize;
pub(super) type Tile = Vec<u8>;

/// What a spell's icon is made of.
#[derive(Clone, Copy, Debug)]
struct Spell {
    power: u32,
    icon: u32,
    bits: u32,
}

/// The files of a month, and what of them was read for every icon.
pub(super) struct Source {
    month: Arc<Month>,
    /// The pictures that many icons share, by the rows of the files' tables.
    rows: Mutex<HashMap<(u32, u32), Option<DataId>>>,
    spells: OnceLock<BTreeMap<u32, Spell>>,
    icons: OnceLock<Vec<u32>>,
}

impl std::fmt::Debug for Source {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("Source").field(&self.month).finish()
    }
}

impl Source {
    pub fn new(month: Arc<Month>) -> Self {
        Self {
            month,
            rows: Mutex::default(),
            spells: OnceLock::new(),
            icons: OnceLock::new(),
        }
    }

    /// Whether the icons of `month` are the same as these, every one.
    pub fn is_like(&self, month: &Month) -> bool {
        let differ = self.month.differs(month);
        differ.is_some_and(|Differ { portal, .. }| !portal.iter().any(|id| is_of_icons(*id)))
    }

    /// The icon `key`; nothing when the files haven't got what it is of.
    pub fn make(&self, key: Looks) -> Option<Tile> {
        let rows = |group, value| self.row(group, value);
        let recipe = match key {
            Looks::Thing(parts) => icon::object(&rows, &worn(parts)),
            Looks::Spell(id) => {
                let s = self.spells().get(&id)?;
                icon::spell(&rows, s.power, Some(DataId(s.icon)), s.bits)
            }
            Looks::Picture(id) => {
                let picture = self.picture(DataId(id))?;
                if [picture.width, picture.height] != [EXTENT; 2] {
                    return Some(fitted(&picture));
                }
                // As the game has it before it lays it over a tile: white is where a contour is.
                let alone = Parts {
                    icon: id,
                    ..Parts::default()
                };
                icon::object(&rows, &worn(alone)).drag_surface()
            }
        };
        if let IconRecipe::Object { icon: Some(id), .. } = recipe {
            // The tile alone would say that there is one.
            self.picture(id)?;
        }
        let made = composite(recipe, &|id| self.picture(id))?;
        Some(rgba(made.levels.first()?))
    }

    /// The pictures of the size of an icon, by their numbers: those there are to choose from.
    pub fn icons(&self) -> &[u32] {
        self.icons.get_or_init(|| {
            let points = EXTENT * EXTENT;
            // From a byte for each point to four, and a few that say how large it is.
            let sizes = points..=points * 4 + 64;
            let all = self.month.sizes(File::Portal);
            let all = all.filter(|(id, size)| id.raw() >> 24 == 0x06 && sizes.contains(size));
            let is = |id: &DataId| {
                let bytes = self.month.read(File::Portal, *id);
                let header = bytes
                    .and_then(|b| RenderSurface::decode_payload_in(self.month.era(), *id, &b).ok());
                header.is_some_and(|h| (h.width, h.height) == (EXTENT, EXTENT))
            };
            all.map(|(id, _)| id).filter(is).map(DataId::raw).collect()
        })
    }

    /// The picture in a row of the files' tables, or of the client's own where they have none.
    fn row(&self, group: u32, value: u32) -> Option<DataId> {
        if self.month.era() == ContainerEra::Classic {
            return before_tables(group, value);
        }
        let mut rows = self.rows.lock().unwrap_or_else(PoisonError::into_inner);
        let row = rows.entry((group, value));
        *row.or_insert_with(|| did_by_enum(self, group, value))
    }

    fn spells(&self) -> &BTreeMap<u32, Spell> {
        self.spells.get_or_init(|| {
            let of = |s: SpellBase| Spell {
                power: scarab_power_level(power_component(s.raw_comps[0], s.comp_key)),
                icon: s.icon,
                bits: s.bitfield,
            };
            let all = spells(&self.month).into_iter();
            all.map(|(id, s)| (id, of(s))).collect()
        })
    }

    fn picture(&self, id: DataId) -> Option<TextureData> {
        let mut out = read_picture(&Of(Arc::clone(&self.month)), id)?;
        if self.month.era() == ContainerEra::Classic && id.raw() >> 24 == 0x06 {
            // Before Throne of Destiny an icon said by black where it isn't.
            for level in &mut out.levels {
                for point in level.as_chunks_mut::<4>().0 {
                    if point[..3] == [0, 0, 0] {
                        point[3] = 0;
                    }
                }
            }
        }
        Some(out)
    }
}

/// Whether any icon may be made of the record `id`: a picture, the tables, the spells.
fn is_of_icons(id: DataId) -> bool {
    id == SPELLS || matches!(id.raw() >> 24, 0x04..=0x06 | 0x25)
}

/// What the game knows of a thing in someone's pack, as far as its icon goes.
fn worn(p: Parts) -> SlotDecoration {
    SlotDecoration {
        obj_type: p.sort,
        effects: p.effects,
        icon_id: p.icon,
        icon_overlay_id: Some(DataId(p.over)),
        icon_underlay_id: Some(DataId(p.under)),
        ..SlotDecoration::default()
    }
}

fn rgba(bgra: &[u8]) -> Tile {
    let points = bgra.as_chunks::<4>().0.iter();
    points.flat_map(|&[b, g, r, a]| [r, g, b, a]).collect()
}

/// `picture` in the size of an icon, smaller or larger than it is: each point the average of those it
/// stands for, in the middle where it is higher than wide or wider than high.
fn fitted(picture: &TextureData) -> Tile {
    let (w, h) = (picture.width as usize, picture.height as usize);
    let most = w.max(h);
    let mut out = vec![0; SIDE * SIDE * 4];
    let Some(points) = picture.levels.first().map(|l| l.as_chunks::<4>().0) else {
        return out;
    };
    let (wide, high) = ((w * SIDE / most).max(1), (h * SIDE / most).max(1));
    let (left, top) = ((SIDE - wide) / 2, (SIDE - high) / 2);
    for y in 0..high {
        for x in 0..wide {
            let (mut sum, mut solid, mut n) = ([0u32; 3], 0u32, 0u32);
            for sy in y * h / high..((y + 1) * h).div_ceil(high) {
                for p in &points[sy * w + x * w / wide..sy * w + ((x + 1) * w).div_ceil(wide)] {
                    let a = u32::from(p[3]);
                    for (s, c) in sum.iter_mut().zip([p[2], p[1], p[0]]) {
                        *s += u32::from(c) * a;
                    }
                    (solid, n) = (solid + a, n + 1);
                }
            }
            let at = ((y + top) * SIDE + x + left) * 4;
            // LINT-OK: averages of bytes.
            #[allow(clippy::cast_possible_truncation)]
            for (o, s) in out[at..].iter_mut().zip(sum) {
                *o = (s / solid.max(1)) as u8;
            }
            #[allow(clippy::cast_possible_truncation)] // LINT-OK: an average of bytes.
            let solid = (solid / n.max(1)) as u8;
            out[at + 3] = solid;
        }
    }
    out
}

/// For what looks something up in the files' tables.
impl AssetSource for Source {
    fn read(&self, id: DataId) -> Result<Vec<u8>, AssetError> {
        let read = self.month.read(File::Portal, id);
        read.ok_or(AssetError::NotFound(id))
    }

    fn exists(&self, id: DataId) -> bool {
        self.month.has(File::Portal, id)
    }

    fn iter_type(&self, _: DataType) -> Box<dyn Iterator<Item = DataId> + '_> {
        Box::new(self.month.all(File::Portal))
    }

    fn container_era(&self) -> ContainerEra {
        self.month.era()
    }
}

#[cfg(test)]
mod tests {
    //! Behaviour: none (tooling: the world editor's icons)
    use super::*;
    use dereth_primitives::TextureFormat;

    #[test]
    fn a_large_picture_is_made_small_whole_and_in_the_middle() {
        // Twice as wide as high: the left half is red, the right half blue and half solid.
        let (w, h) = (128usize, 64usize);
        let point = |i: usize| match i % w < w / 2 {
            true => [0, 0, 200, 255],
            false => [100, 0, 0, 128],
        };
        let picture = TextureData {
            width: 128,
            height: 64,
            format: TextureFormat::Bgra8,
            levels: vec![(0..w * h).flat_map(point).collect()],
        };
        let made = fitted(&picture);
        let at = |x: usize, y: usize| &made[(y * SIDE + x) * 4..][..4];
        assert_eq!(made.len(), SIDE * SIDE * 4);
        assert_eq!(at(0, 7), [0, 0, 0, 0], "nothing is above it");
        assert_eq!(at(0, 8), [200, 0, 0, 255]);
        assert_eq!(at(31, 23), [0, 0, 100, 128]);
        assert_eq!(at(31, 24), [0, 0, 0, 0], "nor below");
        // And one of two points is made as large.
        let tiny = TextureData {
            width: 2,
            height: 1,
            format: TextureFormat::Bgra8,
            levels: vec![[point(0), point(w - 1)].concat()],
        };
        assert!(fitted(&tiny) == made);
    }
}
