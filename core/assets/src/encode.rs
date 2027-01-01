//! The write direction for the records a world builder makes: a landblock's terrain, its statics
//! and buildings, an indoor cell, a surface, an image texture and an image, a model (`GfxObj`), a
//! composite object (`Setup`), an animation (each frame's part frames and hooks), a particle
//! emitter and the script that starts it (its timed hooks), an environment
//! with its cell shapes, the character-creation table with the world's own starter areas, the
//! region with its sky, the skill, experience, spell and contract tables, a creature's motion
//! table and combat maneuvers, and a wave and the sound table that names it.
//!
//! Each `encode` is the exact inverse of its type's decoder: decoding a record and encoding the
//! value gives back the record's bytes, for every record of the kind the retail files hold. The
//! two directions are separate functions (field order is the format), so a test of one against
//! the other is a real check.
//!
//! Padding is written as zero bytes, which is what every retail record holds there. A frame is
//! written as its value: a decoder that replaced an invalid rotation with the identity hands back
//! the identity, and that is what is written.
//!
//! **Each era's layout.** The record layouts changed over the life of the game, so each record a
//! world builder writes is also written in the layout of a given era's files (`encode_for`), the
//! inverse of the decoder for those files ([`crate::Decode::decode_payload_for`]). Each type
//! chooses its layout by the era itself: Infiltration's files (February 2005, before Throne of
//! Destiny) lay out indoor cells, models, environments, surfaces and pictures otherwise than the
//! end of retail's, and keep landblocks, their statics and composite objects as the later files
//! do. A record the era's files cannot hold (a later picture format in an older file, a model
//! naming a detail record the older files reach another way) is refused, not written another way.

use dereth_dat::ContainerEra;
use dereth_primitives::{DataId, EraId, Frame, Vec3};

use crate::common::{BspKind, BspTree, Plane, Polygon, Sphere, VertexArray};
use crate::error::AssetError;
use crate::geometry::{Animation, CellStruct, Environment, GfxObj, Setup};
use crate::hook::{AnimHook, HookData};
use crate::material::{pre_tod_image_format, PFID_CUSTOM_B8G8R8, PFID_INDEX16, PFID_P8};
use crate::motion::{
    ClothingTable, GfxObjDegradeInfo, MotionData, MotionTable, MotionTableOrder, PhysicsScript,
    PhysicsScriptTable, CLASSIC_PALETTE_SCALE,
};
use crate::region::{
    GameTime, LandDefs, LandSurf, Region, RegionMisc, SkyInfo, LAND_HEIGHT_TABLE_LEN,
};
use crate::tables::{
    spell_component_key, CharGen, CombatManeuverTable, ContractTable, EnumMapper, GearItem,
    ObjDesc, SexCg, SkillFormula, SkillTable, SpellBase, SpellTable, XpTable,
};
use crate::world::{
    BuildInfo, BuildingPortal, CellLandblock, CellPortal, EnvCell, LandblockInfo, ObjectEntry,
    ParticleEmitterInfo, LANDBLOCK_BYTES,
};
use crate::{Palette, PaletteSet, RenderSurface, SoundTable, Surface, SurfaceTexture, Wave};

/// A record being written, little-endian, as the files are.
#[derive(Default)]
struct Out(Vec<u8>);

impl Out {
    fn u8(&mut self, v: u8) {
        self.0.push(v);
    }
    fn u16(&mut self, v: u16) {
        self.0.extend_from_slice(&v.to_le_bytes());
    }
    fn i16(&mut self, v: i16) {
        self.0.extend_from_slice(&v.to_le_bytes());
    }
    fn u32(&mut self, v: u32) {
        self.0.extend_from_slice(&v.to_le_bytes());
    }
    fn i32(&mut self, v: i32) {
        self.0.extend_from_slice(&v.to_le_bytes());
    }
    fn f32(&mut self, v: f32) {
        self.0.extend_from_slice(&v.to_bits().to_le_bytes());
    }
    fn f64(&mut self, v: f64) {
        self.0.extend_from_slice(&v.to_bits().to_le_bytes());
    }
    /// A record's string: its windows-1252 length in 16 bits (`0xFFFF` then 32 bits when longer),
    /// its bytes with no terminator, then zero bytes to four.
    fn packobj_string(&mut self, s: &str) {
        self.packobj_bytes(&dereth_primitives::text::cp1252::encode_lossy(s));
    }
    /// A record's string from its bytes, as [`Self::packobj_string`] writes one.
    fn packobj_bytes(&mut self, b: &[u8]) {
        match u16::try_from(b.len()) {
            Ok(n) if n != 0xFFFF => self.u16(n),
            _ => {
                self.u16(0xFFFF);
                self.count(b.len());
            }
        }
        self.0.extend_from_slice(b);
        self.align();
    }
    fn vec3(&mut self, v: Vec3) {
        self.f32(v.x);
        self.f32(v.y);
        self.f32(v.z);
    }
    fn sphere(&mut self, s: &Sphere) {
        self.vec3(s.center);
        self.f32(s.radius);
    }
    fn plane(&mut self, p: &Plane) {
        self.vec3(p.normal);
        self.f32(p.d);
    }
    /// The compressed count: one byte under `0x80`, two under `0x4000` (the high byte first, its
    /// top bit set), else four (the high word big-endian with its top two bits set, then the low
    /// word as a native `u16`).
    fn compressed(&mut self, n: usize) {
        let n = u32::try_from(n).unwrap_or(0x3FFF_FFFF);
        if n < 0x80 {
            self.u8(u8::try_from(n).unwrap_or(0));
        } else if n < 0x4000 {
            self.u8(0x80 | u8::try_from(n >> 8).unwrap_or(0));
            self.u8(u8::try_from(n & 0xFF).unwrap_or(0));
        } else {
            self.u8(0xC0 | u8::try_from((n >> 24) & 0x3F).unwrap_or(0));
            self.u8(u8::try_from((n >> 16) & 0xFF).unwrap_or(0));
            self.u16(u16::try_from(n & 0xFFFF).unwrap_or(0));
        }
    }
    fn id(&mut self, v: DataId) {
        self.u32(v.raw());
    }
    /// A table's header: how many entries it has, and the buckets a reader sorts them into.
    fn table_header(&mut self, count: usize, buckets: u32) -> Result<(), AssetError> {
        let half = |n: usize| u16::try_from(n).ok();
        let buckets = usize::try_from(buckets).ok().and_then(half);
        let (Some(n), Some(buckets)) = (half(count), buckets) else {
            return Err(AssetError::Unsupported {
                what: "table of more than 65,535 entries",
                value: u32::try_from(count).unwrap_or(u32::MAX),
            });
        };
        self.u16(n);
        self.u16(if n > 0 { buckets.max(1) } else { buckets });
        Ok(())
    }
    /// A count the format stores in 32 bits.
    fn count(&mut self, n: usize) {
        self.u32(u32::try_from(n).unwrap_or(u32::MAX));
    }
    /// Origin x, y, z, then the rotation w, x, y, z: the frame record's order.
    fn frame(&mut self, f: &Frame) {
        for v in [
            f.origin.x,
            f.origin.y,
            f.origin.z,
            f.rotation.w,
            f.rotation.x,
            f.rotation.y,
            f.rotation.z,
        ] {
            self.f32(v);
        }
    }
    /// Zero bytes up to the next multiple of four from the record's start.
    fn align(&mut self) {
        while !self.0.len().is_multiple_of(4) {
            self.0.push(0);
        }
    }
}

impl CellLandblock {
    /// The `0xXXYYFFFF` record: the id, `lbi_exists`, 81 terrain words, 81 height indices and one
    /// pad byte, always [`LANDBLOCK_BYTES`]. A block with a full grid writes the grid instead:
    /// its vertex count, words, heights, split bits and fine heights, padded to four.
    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        let mut o = Out(Vec::with_capacity(LANDBLOCK_BYTES));
        o.id(self.id);
        o.u32(self.lbi_exists);
        if let Some(d) = &self.dense {
            o.count(d.terrain.len());
            for &t in &d.terrain {
                o.u16(t);
            }
            o.0.extend_from_slice(&d.height);
            o.0.extend_from_slice(&d.split);
            o.0.extend_from_slice(&d.fine);
            o.align();
            return o.0;
        }
        for t in self.terrain {
            o.u16(t);
        }
        for h in self.height {
            o.u8(h);
        }
        o.align();
        o.0
    }

    /// The record in the layout of the files of `era`: the same in every era there is.
    ///
    /// # Errors
    /// None today; an era whose landblocks are laid out otherwise may refuse one.
    pub fn encode_for(&self, era: EraId) -> Result<Vec<u8>, AssetError> {
        match era {
            EraId::Launch => Err(AssetError::Unsupported {
                what: "Launch asset encoding",
                value: 0,
            }),
            EraId::Infiltration | EraId::Eor | EraId::NewDereth => Ok(self.encode()),
        }
    }
}

fn object(o: &mut Out, e: &ObjectEntry) {
    o.id(e.id);
    o.frame(&e.frame);
}

fn building_portal(o: &mut Out, p: &BuildingPortal) {
    o.u16(p.flags);
    o.u16(p.other_cell_id);
    o.i16(p.other_portal_id);
    o.u16(u16::try_from(p.stab_list.len()).unwrap_or(u16::MAX));
    for s in &p.stab_list {
        o.u16(*s);
    }
    o.align();
}

fn building(o: &mut Out, b: &BuildInfo) {
    o.id(b.id);
    o.frame(&b.frame);
    o.u32(b.num_leaves);
    o.count(b.portals.len());
    for p in &b.portals {
        building_portal(o, p);
    }
}

impl LandblockInfo {
    /// The `0xXXYYFFFE` record: the id, the cell count, the statics, the buildings (their count in
    /// the low half of a dword whose high half is the pack mask), and the restriction table when the
    /// pack mask's bit 0 says one follows.
    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        let mut o = Out(Vec::with_capacity(16 + self.objects.len() * 32));
        o.id(self.id);
        o.u32(self.num_cells);
        o.count(self.objects.len());
        for e in &self.objects {
            object(&mut o, e);
        }
        o.u16(u16::try_from(self.buildings.len()).unwrap_or(u16::MAX));
        o.u16(self.pack_mask);
        for b in &self.buildings {
            building(&mut o, b);
        }
        if self.pack_mask & 1 != 0 {
            let empty = crate::world::RestrictionTable {
                buckets: 0,
                entries: Vec::new(),
            };
            let t = self.restrictions.as_ref().unwrap_or(&empty);
            let count = u32::try_from(t.entries.len()).unwrap_or(0xFFFF) & 0xFFFF;
            o.u32((t.buckets << 16) | count);
            for (cell, owner) in &t.entries {
                o.u32(*cell);
                o.u32(*owner);
            }
        }
        o.0
    }

    /// The record in the layout of the files of `era`: the same in every era there is.
    ///
    /// # Errors
    /// None today; an era whose statics records are laid out otherwise may refuse one.
    pub fn encode_for(&self, era: EraId) -> Result<Vec<u8>, AssetError> {
        match era {
            EraId::Launch => Err(AssetError::Unsupported {
                what: "Launch asset encoding",
                value: 0,
            }),
            EraId::Infiltration | EraId::Eor | EraId::NewDereth => Ok(self.encode()),
        }
    }
}

fn cell_portal(o: &mut Out, p: &CellPortal) {
    o.u16(p.flags);
    o.u16(p.polygon_id);
    // A portal to the outdoors keeps no cell: the files hold 0xFFFF there.
    #[allow(clippy::cast_possible_truncation)] // the low 16 bits are what the file stores
    o.u16(if p.flags & 4 != 0 {
        0xFFFF
    } else {
        p.other_cell_id as u16
    });
    o.i16(p.other_portal_id);
}

impl EnvCell {
    /// The `0xXXYY0100+` record: the id, the flags, the id again, the surface, portal and visible
    /// cell counts, the surfaces and the environment as their low 16 bits, the cell struct, the
    /// frame, the portals, the visible cells, then the statics when the flags' bit 1 says they
    /// follow and the restriction object when bit 3 does. Nothing pads.
    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        let mut o = Out(Vec::with_capacity(
            48 + 2 * self.surfaces.len()
                + 8 * self.portals.len()
                + 2 * self.visible_cells.len()
                + 32 * self.static_objects.len(),
        ));
        let low = |id: DataId| u16::try_from(id.raw() & 0xFFFF).unwrap_or(0);
        o.id(self.id);
        o.u32(self.flags);
        o.u32(self.cell_id_repeat);
        o.u8(u8::try_from(self.surfaces.len()).unwrap_or(u8::MAX));
        o.u8(u8::try_from(self.portals.len()).unwrap_or(u8::MAX));
        o.u16(u16::try_from(self.visible_cells.len()).unwrap_or(u16::MAX));
        for s in &self.surfaces {
            o.u16(low(*s));
        }
        o.u16(low(self.environment));
        o.u16(self.cell_struct);
        o.frame(&self.frame);
        for p in &self.portals {
            cell_portal(&mut o, p);
        }
        for v in &self.visible_cells {
            o.u16(*v);
        }
        if self.flags & 2 != 0 {
            o.count(self.static_objects.len());
            for e in &self.static_objects {
                object(&mut o, e);
            }
        }
        if self.flags & 8 != 0 {
            o.u32(self.restriction_obj.unwrap_or(0));
        }
        o.0
    }

    /// The record in the layout of the files of `era`. Infiltration's starts with the flags and
    /// then the id (it does not repeat the id), and pads to four bytes after the surfaces and
    /// after the visible cells; the end of retail's is [`Self::encode`].
    ///
    /// # Errors
    /// None today; an era whose cells are laid out otherwise may refuse one.
    pub fn encode_for(&self, era: EraId) -> Result<Vec<u8>, AssetError> {
        match era {
            EraId::Launch => Err(AssetError::Unsupported {
                what: "Launch asset encoding",
                value: 0,
            }),
            EraId::Infiltration => Ok(self.encode_older()),
            EraId::Eor | EraId::NewDereth => Ok(self.encode()),
        }
    }

    fn encode_older(&self) -> Vec<u8> {
        let mut o = Out(Vec::with_capacity(
            44 + 2 * self.surfaces.len()
                + 8 * self.portals.len()
                + 2 * self.visible_cells.len()
                + 32 * self.static_objects.len(),
        ));
        let low = |id: DataId| u16::try_from(id.raw() & 0xFFFF).unwrap_or(0);
        o.u32(self.flags);
        o.id(self.id);
        o.u8(u8::try_from(self.surfaces.len()).unwrap_or(u8::MAX));
        o.u8(u8::try_from(self.portals.len()).unwrap_or(u8::MAX));
        o.u16(u16::try_from(self.visible_cells.len()).unwrap_or(u16::MAX));
        for s in &self.surfaces {
            o.u16(low(*s));
        }
        o.align();
        o.u16(low(self.environment));
        o.u16(self.cell_struct);
        o.frame(&self.frame);
        for p in &self.portals {
            cell_portal(&mut o, p);
        }
        for v in &self.visible_cells {
            o.u16(*v);
        }
        o.align();
        if self.flags & 2 != 0 {
            o.count(self.static_objects.len());
            for e in &self.static_objects {
                object(&mut o, e);
            }
        }
        if self.flags & 8 != 0 {
            o.u32(self.restriction_obj.unwrap_or(0));
        }
        o.0
    }
}

impl Surface {
    /// The `0x08` record, which carries no id: the surface type, then the texture and palette when
    /// the type's bits 1 and 2 say it is textured (else the colour), then translucency,
    /// luminosity and diffuse.
    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        let mut o = Out(Vec::with_capacity(24));
        o.u32(self.surface_type);
        if self.surface_type & 6 != 0 {
            o.id(self.orig_texture_id.unwrap_or(DataId(0)));
            o.id(self.orig_palette_id.unwrap_or(DataId(0)));
        } else {
            o.u32(self.color_value.unwrap_or(0));
        }
        o.f32(self.translucency);
        o.f32(self.luminosity);
        o.f32(self.diffuse);
        o.0
    }

    /// The record `id` in the layout of the files of `era`: Infiltration's starts with its own
    /// id, which the end of retail's ([`Self::encode`]) does not carry.
    ///
    /// # Errors
    /// None today; an era whose surfaces are laid out otherwise may refuse one.
    pub fn encode_for(&self, era: EraId, id: DataId) -> Result<Vec<u8>, AssetError> {
        match era {
            EraId::Launch => Err(AssetError::Unsupported {
                what: "Launch asset encoding",
                value: 0,
            }),
            EraId::Infiltration => {
                let mut o = Out(Vec::with_capacity(28));
                o.id(id);
                o.0.extend_from_slice(&self.encode());
                Ok(o.0)
            }
            EraId::Eor | EraId::NewDereth => Ok(self.encode()),
        }
    }
}

impl Palette {
    /// The `0x04` record: the id, then the count and the colors.
    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        let mut o = Out(Vec::with_capacity(8 + self.colors_argb.len() * 4));
        o.id(self.id);
        o.count(self.colors_argb.len());
        for c in &self.colors_argb {
            o.u32(*c);
        }
        o.0
    }
}

impl PaletteSet {
    /// The `0x0F` record: the id, then the count and the palettes, in the order a shade runs
    /// through them.
    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        let mut o = Out(Vec::with_capacity(8 + self.palette_ids.len() * 4));
        o.id(self.id);
        o.count(self.palette_ids.len());
        for p in &self.palette_ids {
            o.id(*p);
        }
        o.0
    }
}

impl ClothingTable {
    /// The `0x10` record. The files list the entries of a table by the bucket each falls in (its
    /// key by the bucket count), and those of one bucket in no order a reader can tell; here they
    /// are by key.
    ///
    /// # Errors
    /// [`AssetError::Unsupported`] for more bodies or color schemes than the header counts.
    pub fn encode(&self) -> Result<Vec<u8>, AssetError> {
        self.encode_scaled(1)
    }

    /// The record in the layout of the files of `era`. Before Throne of Destiny a range counts the
    /// colors of a palette of 256, an eighth of what it counts here.
    ///
    /// # Errors
    /// [`AssetError::Unsupported`] as [`Self::encode`], for Launch's files, and for a range the
    /// older files cannot say.
    pub fn encode_for(&self, era: EraId) -> Result<Vec<u8>, AssetError> {
        match era {
            EraId::Launch => Err(AssetError::Unsupported {
                what: "Launch asset encoding",
                value: 0,
            }),
            EraId::Infiltration => self.encode_scaled(CLASSIC_PALETTE_SCALE),
            EraId::Eor | EraId::NewDereth => self.encode(),
        }
    }

    fn encode_scaled(&self, scale: u32) -> Result<Vec<u8>, AssetError> {
        let mut o = Out::default();
        o.id(self.id);
        o.table_header(self.clothing_bases.len(), self.clothing_base_buckets)?;
        for (setup, effects) in by_bucket(&self.clothing_bases, self.clothing_base_buckets, |id| {
            id.raw()
        }) {
            o.id(*setup);
            o.count(effects.len());
            for e in effects {
                o.u32(e.part_num);
                o.id(e.object_id);
                o.count(e.texture_effects.len());
                for t in &e.texture_effects {
                    o.id(t.old_texture);
                    o.id(t.new_texture);
                }
            }
        }
        o.table_header(self.palette_templates.len(), self.palette_template_buckets)?;
        for (key, template) in by_bucket(
            &self.palette_templates,
            self.palette_template_buckets,
            |k| *k,
        ) {
            o.u32(*key);
            o.id(template.icon);
            o.count(template.subpalette_effects.len());
            for e in &template.subpalette_effects {
                o.count(e.ranges.len());
                for r in &e.ranges {
                    for v in [r.offset, r.length] {
                        if v % scale != 0 {
                            return Err(AssetError::Unsupported {
                                what: "palette range that is not a multiple of eight, in files \
                                       whose palettes hold 256 colors",
                                value: v,
                            });
                        }
                        o.u32(v / scale);
                    }
                }
                o.id(e.palette_set);
            }
        }
        Ok(o.0)
    }
}

/// A table's entries in the order of the buckets their keys fall in, by key in each.
fn by_bucket<K, V>(
    entries: &std::collections::BTreeMap<K, V>,
    buckets: u32,
    key: impl Fn(&K) -> u32,
) -> Vec<(&K, &V)> {
    let mut all: Vec<_> = entries.iter().collect();
    all.sort_by_key(|(k, _)| key(k) % buckets.max(1));
    all
}

impl SurfaceTexture {
    /// The `0x05` record: the id, the category, the constant byte, then the images, largest first.
    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        let mut o = Out(Vec::with_capacity(13 + self.source_levels.len() * 4));
        o.id(self.id);
        o.u32(self.data_category);
        o.u8(self.unknown_byte);
        o.count(self.source_levels.len());
        for l in &self.source_levels {
            o.id(*l);
        }
        o.0
    }

    /// The record in the layout of the files of `era`. In Infiltration's files an image texture
    /// holds its own pixels rather than naming its images, so it is written from the image it
    /// holds ([`RenderSurface::encode_texture_for`]) and this refuses.
    ///
    /// # Errors
    /// [`AssetError::Unsupported`] for an era whose image textures carry their pixels.
    pub fn encode_for(&self, era: EraId) -> Result<Vec<u8>, AssetError> {
        match era {
            EraId::Launch => Err(AssetError::Unsupported {
                what: "Launch asset encoding",
                value: 0,
            }),
            EraId::Infiltration => Err(AssetError::Unsupported {
                what: "image texture naming its images, in files whose textures hold pixels",
                value: u32::try_from(self.source_levels.len()).unwrap_or(u32::MAX),
            }),
            EraId::Eor | EraId::NewDereth => Ok(self.encode()),
        }
    }
}

impl RenderSurface {
    /// The `0x06` record holding `pixels`: the id, the category, the width, the height, the pixel
    /// format, the pixels' length and the pixels, then the default palette for the two paletted
    /// formats. The pixels' length is `pixels.len()`; the header's own `image_size` is not read.
    #[must_use]
    pub fn encode(&self, pixels: &[u8]) -> Vec<u8> {
        let mut o = Out(Vec::with_capacity(28 + pixels.len()));
        o.id(self.id);
        o.u32(self.data_category);
        o.u32(self.width);
        o.u32(self.height);
        o.u32(self.format);
        o.count(pixels.len());
        o.0.extend_from_slice(pixels);
        if self.format == PFID_P8 || self.format == PFID_INDEX16 {
            o.id(self.default_palette_id.unwrap_or(DataId(0)));
        }
        o.0
    }

    /// The `0x06` record holding `pixels` in the layout of the files of `era`. Infiltration's
    /// is the id, the width, the height and three bytes a pixel ([`PFID_CUSTOM_B8G8R8`]), with
    /// nothing else; the end of retail's is [`Self::encode`].
    ///
    /// # Errors
    /// [`AssetError::Unsupported`] for a picture the era's images cannot hold: another pixel
    /// format, or pixels that are not the picture's size.
    pub fn encode_for(&self, era: EraId, pixels: &[u8]) -> Result<Vec<u8>, AssetError> {
        match era {
            EraId::Launch => Err(AssetError::Unsupported {
                what: "Launch asset encoding",
                value: 0,
            }),
            EraId::Infiltration => {
                if self.format != PFID_CUSTOM_B8G8R8 {
                    return Err(AssetError::Unsupported {
                        what: "pixel format of an image in files before Throne of Destiny",
                        value: self.format,
                    });
                }
                self.check_size(pixels, 3)?;
                let mut o = Out(Vec::with_capacity(12 + pixels.len()));
                o.id(self.id);
                o.u32(self.width);
                o.u32(self.height);
                o.0.extend_from_slice(pixels);
                Ok(o.0)
            }
            EraId::Eor | EraId::NewDereth => Ok(self.encode(pixels)),
        }
    }

    /// The `0x05` image texture holding this picture's `pixels` itself, in the layout of the
    /// files of `era` whose image textures carry their pixels. Infiltration's is the id, the
    /// image type ([`pre_tod_image_format`]'s number for this picture's format), the width, the
    /// height, the pixels, the default palette for a paletted picture, then padding to four
    /// bytes.
    ///
    /// # Errors
    /// [`AssetError::Unsupported`] for an era whose image textures name their images instead
    /// ([`SurfaceTexture::encode`]), a format the era's textures have no type for, or pixels that
    /// are not the picture's size.
    pub fn encode_texture_for(&self, era: EraId, pixels: &[u8]) -> Result<Vec<u8>, AssetError> {
        match era {
            EraId::Launch => Err(AssetError::Unsupported {
                what: "Launch asset encoding",
                value: 0,
            }),
            EraId::Infiltration => {
                let (image_type, bytes_per_pixel) = (0..=u32::from(u8::MAX))
                    .find_map(|t| {
                        pre_tod_image_format(t)
                            .filter(|(_, format)| *format == self.format)
                            .map(|(bpp, _)| (t, bpp))
                    })
                    .ok_or(AssetError::Unsupported {
                        what: "pixel format of an image texture before Throne of Destiny",
                        value: self.format,
                    })?;
                self.check_size(pixels, bytes_per_pixel)?;
                let mut o = Out(Vec::with_capacity(24 + pixels.len()));
                o.id(self.id);
                o.u32(image_type);
                o.u32(self.width);
                o.u32(self.height);
                o.0.extend_from_slice(pixels);
                if self.format == PFID_P8 {
                    o.id(self.default_palette_id.unwrap_or(DataId(0)));
                }
                o.align();
                Ok(o.0)
            }
            EraId::Eor | EraId::NewDereth => Err(AssetError::Unsupported {
                what: "image texture holding pixels, in files whose textures name images",
                value: self.format,
            }),
        }
    }

    /// Whether `pixels` is `bytes_per_pixel` bytes for each of the picture's pixels.
    fn check_size(&self, pixels: &[u8], bytes_per_pixel: u32) -> Result<(), AssetError> {
        let want = u64::from(self.width) * u64::from(self.height) * u64::from(bytes_per_pixel);
        if want == pixels.len() as u64 {
            Ok(())
        } else {
            Err(AssetError::Unsupported {
                what: "pixel count of a picture",
                value: u32::try_from(pixels.len()).unwrap_or(u32::MAX),
            })
        }
    }
}

/// A vertex array. Before Throne of Destiny each vertex pads to four bytes, which its fields
/// always fill already.
fn vertex_array(o: &mut Out, v: &VertexArray, layout: ContainerEra) {
    o.u32(v.vertex_type);
    o.count(v.vertices.len());
    for x in &v.vertices {
        o.i16(x.id);
        o.u16(u16::try_from(x.uvs.len()).unwrap_or(u16::MAX));
        o.vec3(x.position);
        o.vec3(x.normal);
        for (u, w) in &x.uvs {
            o.f32(*u);
            o.f32(*w);
        }
        if layout == ContainerEra::Classic {
            o.align();
        }
    }
}

/// One polygon. A one-sided polygon's record holds its positive surface as its negative one too,
/// which is what the decoder hands back. Before Throne of Destiny it pads to four bytes.
fn polygon(o: &mut Out, p: &Polygon, layout: ContainerEra) {
    o.i16(p.poly_id);
    o.u8(p.num_pts);
    o.u8(p.stippling);
    o.i32(p.sides_type);
    o.u16(p.pos_surface);
    o.u16(p.neg_surface);
    for v in &p.vertex_ids {
        o.u16(*v);
    }
    if p.stippling & 4 == 0 {
        for i in p.pos_uv_indices.iter().flatten() {
            o.u8(*i);
        }
    }
    if p.sides_type == 2 && p.stippling & 8 == 0 {
        for i in p.neg_uv_indices.iter().flatten() {
            o.u8(*i);
        }
    }
    if layout == ContainerEra::Classic {
        o.align();
    }
}

const TAG_PORT: u32 = 0x504F_5254;
const TAG_LEAF: u32 = 0x4C45_4146;

/// A BSP tree of `kind`, depth first from its root: each node's tag, then a leaf's index (and a
/// physics leaf's solid flag, sphere and polygons) or an interior node's plane and children, the
/// positive first; then what a node carries after its children (a drawing node's sphere and
/// polygons, a drawing portal node's portals, a physics node's sphere). Before Throne of Destiny
/// a node's polygon list (a drawing node's, with its portals, and a physics leaf's) pads to four
/// bytes.
fn bsp(o: &mut Out, tree: &BspTree, kind: BspKind, layout: ContainerEra) {
    let aligned = layout == ContainerEra::Classic;
    enum Task {
        Write(usize),
        After(usize),
    }
    let mut stack = vec![Task::Write(0)];
    while let Some(task) = stack.pop() {
        match task {
            Task::Write(i) => {
                let Some(n) = tree.nodes.get(i) else { continue };
                o.u32(n.tag);
                if n.tag == TAG_LEAF {
                    o.u32(n.leaf_index.unwrap_or(0));
                    if kind == BspKind::Physics {
                        o.i32(n.solid.unwrap_or(0));
                        o.sphere(&n.sphere.unwrap_or_default());
                        o.count(n.in_polys.len());
                        for p in &n.in_polys {
                            o.i16(*p);
                        }
                        if aligned {
                            o.align();
                        }
                    }
                    continue;
                }
                o.plane(&n.plane.unwrap_or_default());
                stack.push(Task::After(i));
                // Popped positive first.
                if let Some(c) = n.neg_child {
                    stack.push(Task::Write(c as usize));
                }
                if let Some(c) = n.pos_child {
                    stack.push(Task::Write(c as usize));
                }
            }
            Task::After(i) => {
                let n = &tree.nodes[i];
                match kind {
                    BspKind::Drawing => {
                        o.sphere(&n.sphere.unwrap_or_default());
                        o.count(n.in_polys.len());
                        if n.tag == TAG_PORT {
                            o.count(n.in_portals.len());
                        }
                        for p in &n.in_polys {
                            o.i16(*p);
                        }
                        if n.tag == TAG_PORT {
                            for (p, q) in &n.in_portals {
                                o.i16(*p);
                                o.i16(*q);
                            }
                        }
                        if aligned {
                            o.align();
                        }
                    }
                    BspKind::Physics if n.tag != TAG_PORT => {
                        o.sphere(&n.sphere.unwrap_or_default());
                    }
                    _ => {}
                }
            }
        }
    }
}

impl GfxObj {
    /// The `0x01` record: the id, the flags, the surfaces, the vertices, the physics polygons and
    /// tree (flags bit 0), the sort center, the drawing polygons and tree (bit 1), and the degrade
    /// record's id (bit 3). The counts are compressed.
    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        self.encode_in(ContainerEra::Modern, self.flags)
    }

    /// The record in the layout of the files of `era`. Infiltration's counts are plain dwords,
    /// its polygons and tree nodes pad to four bytes, it names no detail record (an object reaches
    /// its own by its id, [`crate::geometry::implicit_degrade_id`]) and the whole pads to four
    /// bytes; the end of retail's is [`Self::encode`].
    ///
    /// # Errors
    /// [`AssetError::Unsupported`] for an object Infiltration's files cannot hold: one with a
    /// triangle-strip block, or one naming a detail record other than the one its id reaches.
    pub fn encode_for(&self, era: EraId) -> Result<Vec<u8>, AssetError> {
        match era {
            EraId::Launch => Err(AssetError::Unsupported {
                what: "Launch asset encoding",
                value: 0,
            }),
            EraId::Infiltration => {
                if self.flags & 4 != 0 {
                    return Err(AssetError::Unsupported {
                        what: "triangle-strip block",
                        value: self.flags,
                    });
                }
                let implied = crate::geometry::implicit_degrade_id(self.id);
                if let Some(d) = self.did_degrade.filter(|d| *d != implied) {
                    return Err(AssetError::Unsupported {
                        what: "detail record other than the one the object's id reaches",
                        value: d.raw(),
                    });
                }
                Ok(self.encode_in(ContainerEra::Classic, self.flags & !8))
            }
            EraId::Eor | EraId::NewDereth => Ok(self.encode()),
        }
    }

    fn encode_in(&self, layout: ContainerEra, flags: u32) -> Vec<u8> {
        let older = layout == ContainerEra::Classic;
        let mut o = Out(Vec::with_capacity(
            64 + self.vertex_array.vertices.len() * 40,
        ));
        let count = |o: &mut Out, n: usize| {
            if older {
                o.count(n);
            } else {
                o.compressed(n);
            }
        };
        o.id(self.id);
        o.u32(flags);
        count(&mut o, self.surfaces.len());
        for s in &self.surfaces {
            o.id(*s);
        }
        vertex_array(&mut o, &self.vertex_array, layout);
        if flags & 1 != 0 {
            count(&mut o, self.physics_polygons.len());
            for p in &self.physics_polygons {
                polygon(&mut o, p, layout);
            }
            bsp(
                &mut o,
                self.physics_bsp.as_ref().unwrap_or(&BspTree::default()),
                BspKind::Physics,
                layout,
            );
        }
        o.vec3(self.sort_center);
        if flags & 2 != 0 {
            count(&mut o, self.polygons.len());
            for p in &self.polygons {
                polygon(&mut o, p, layout);
            }
            bsp(
                &mut o,
                self.drawing_bsp.as_ref().unwrap_or(&BspTree::default()),
                BspKind::Drawing,
                layout,
            );
        }
        if older {
            o.align();
        } else if flags & 8 != 0 {
            o.id(self.did_degrade.unwrap_or(DataId(0)));
        }
        o.0
    }
}

fn hook(o: &mut Out, h: &AnimHook) {
    o.u32(h.hook_type);
    o.i32(h.direction);
    match &h.data {
        HookData::Sound { sound_id } => o.id(*sound_id),
        HookData::SoundTable { sound_type } => o.u32(*sound_type),
        HookData::Attack(a) => {
            o.u32(a.part_index);
            o.f32(a.left.0);
            o.f32(a.left.1);
            o.f32(a.right.0);
            o.f32(a.right.1);
            o.f32(a.radius);
            o.f32(a.height);
        }
        HookData::ReplaceObject {
            part_index,
            part_id,
        } => {
            o.u8(*part_index);
            // A data id of a known type, against the model's base.
            let delta = part_id.raw().wrapping_sub(0x0100_0000);
            if delta < 0x8000 {
                o.u16(u16::try_from(delta).unwrap_or(0));
            } else {
                o.u16(0x8000 | u16::try_from((delta >> 16) & 0x3FFF).unwrap_or(0));
                o.u16(u16::try_from(delta & 0xFFFF).unwrap_or(0));
            }
        }
        HookData::Ethereal { ethereal } => o.i32(*ethereal),
        HookData::PartRamp(r) => {
            o.u32(r.part);
            o.f32(r.start);
            o.f32(r.end);
            o.f32(r.time);
        }
        HookData::Ramp(r) => {
            o.f32(r.start);
            o.f32(r.end);
            o.f32(r.time);
        }
        HookData::Scale(s) => {
            o.f32(s.end);
            o.f32(s.time);
        }
        HookData::CreateParticle(p) => {
            o.id(p.emitter_info_id);
            o.u32(p.part_index);
            o.frame(&p.offset);
            o.u32(p.emitter_id);
        }
        HookData::Particle { emitter_id } => o.u32(*emitter_id),
        HookData::NoDraw { nodraw } => o.u32(*nodraw),
        HookData::DefaultScriptPart { part_index } => o.u32(*part_index),
        HookData::CallPes(p) => {
            o.id(p.pes);
            o.f32(p.pause);
        }
        HookData::SoundTweaked(s) => {
            o.id(s.sound_id);
            o.f32(s.probability);
            o.f32(s.priority);
            o.f32(s.volume);
        }
        HookData::SetOmega { axis } => o.vec3(*axis),
        HookData::TextureVelocity(t) => {
            o.f32(t.u_speed);
            o.f32(t.v_speed);
        }
        HookData::TextureVelocityPart(t) => {
            o.u32(t.part_index);
            o.f32(t.u_speed);
            o.f32(t.v_speed);
        }
        HookData::SetLight { lights_on } => o.i32(*lights_on),
        // `HookData::None` and any later payload-less kind.
        _ => {}
    }
    o.align();
}

impl Animation {
    /// The `0x03` record: the id, the flags, the part count and the frame count, a whole-object
    /// frame per frame when flags bit 0 is set, then each frame's part frames and its hooks. The
    /// frame count written is the frames held.
    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        let parts = self.part_frames.first().map_or(0, |f| f.frames.len());
        let mut o = Out(Vec::with_capacity(
            16 + self.part_frames.len() * (4 + parts * 28),
        ));
        o.id(self.id);
        o.u32(self.flags);
        o.u32(self.num_parts);
        o.count(self.part_frames.len());
        if self.flags & 1 != 0 {
            for f in self.pos_frames.iter().flatten() {
                o.frame(f);
            }
        }
        for f in &self.part_frames {
            for p in &f.frames {
                o.frame(p);
            }
            o.count(f.hooks.len());
            for h in &f.hooks {
                hook(&mut o, h);
            }
        }
        o.0
    }

    /// The record in the layout of the files of `era`: the same in every era there is, Launch's
    /// included.
    ///
    /// # Errors
    /// None today; an era whose animations are laid out otherwise may refuse one.
    pub fn encode_for(&self, era: EraId) -> Result<Vec<u8>, AssetError> {
        match era {
            EraId::Launch | EraId::Infiltration | EraId::Eor | EraId::NewDereth => {
                Ok(self.encode())
            }
        }
    }
}

impl Setup {
    /// The `0x02` record: the id, the flags, the parts (with their parents, flags bit 0, and
    /// scales, bit 1), the holding and connection points, the placement frames with their hooks,
    /// the cylinder-spheres and spheres, the height, radius and step heights (up before down),
    /// the sorting and selection spheres, the lights, and the five default ids; then padding to
    /// four bytes.
    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        let mut o = Out(Vec::with_capacity(128 + self.parts.len() * 64));
        o.id(self.id);
        o.u32(self.flags);
        o.count(self.parts.len());
        for p in &self.parts {
            o.id(*p);
        }
        if self.flags & 1 != 0 {
            for p in self.parent_index.iter().flatten() {
                o.u32(*p);
            }
        }
        if self.flags & 2 != 0 {
            for s in self.default_scale.iter().flatten() {
                o.vec3(*s);
            }
        }
        let w = &self.written_order;
        for (table, order) in [
            (&self.holding_locations, &w.holding_locations),
            (&self.connection_points, &w.connection_points),
        ] {
            o.count(table.len());
            for key in in_order(table, order) {
                let e = &table[&key];
                o.u32(key);
                o.u32(e.part_id);
                o.frame(&e.frame);
            }
        }
        o.count(self.placement_frames.len());
        for key in in_order(&self.placement_frames, &w.placement_frames) {
            let p = &self.placement_frames[&key];
            o.u32(key);
            for f in &p.frames {
                o.frame(f);
            }
            o.count(p.hooks.len());
            for h in &p.hooks {
                hook(&mut o, h);
            }
        }
        o.count(self.cylspheres.len());
        for c in &self.cylspheres {
            o.vec3(c.low_pt);
            o.f32(c.radius);
            o.f32(c.height);
        }
        o.count(self.spheres.len());
        for s in &self.spheres {
            o.sphere(s);
        }
        o.f32(self.height);
        o.f32(self.radius);
        o.f32(self.step_up_height);
        o.f32(self.step_down_height);
        o.sphere(&self.sorting_sphere);
        o.sphere(&self.selection_sphere);
        o.count(self.lights.len());
        for key in in_order(&self.lights, &w.lights) {
            let l = &self.lights[&key];
            o.u32(key);
            o.frame(&l.frame);
            o.u32(l.color_argb);
            o.f32(l.intensity);
            o.f32(l.falloff);
            o.f32(l.cone_angle);
        }
        for id in [
            self.default_anim_id,
            self.default_script_id,
            self.default_mtable_id,
            self.default_stable_id,
            self.default_phstable_id,
        ] {
            o.id(id);
        }
        o.align();
        o.0
    }

    /// The record in the layout of the files of `era`: the same in every era there is.
    ///
    /// # Errors
    /// None today; an era whose composite objects are laid out otherwise may refuse one.
    pub fn encode_for(&self, era: EraId) -> Result<Vec<u8>, AssetError> {
        match era {
            EraId::Launch => Err(AssetError::Unsupported {
                what: "Launch asset encoding",
                value: 0,
            }),
            EraId::Infiltration | EraId::Eor | EraId::NewDereth => Ok(self.encode()),
        }
    }
}

impl PhysicsScript {
    /// The `0x33` record: the id, then each step's start time and its hook, in order.
    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        let mut o = Out(Vec::with_capacity(8 + self.script_data.len() * 48));
        o.id(self.id);
        o.count(self.script_data.len());
        for s in &self.script_data {
            o.f64(s.start_time);
            hook(&mut o, &s.hook);
        }
        o.align();
        o.0
    }

    /// The record in the layout of the files of `era`: the same in every era there is.
    ///
    /// # Errors
    /// None today; an era whose scripts are laid out otherwise may refuse one.
    pub fn encode_for(&self, era: EraId) -> Result<Vec<u8>, AssetError> {
        match era {
            EraId::Launch => Err(AssetError::Unsupported {
                what: "Launch asset encoding",
                value: 0,
            }),
            EraId::Infiltration | EraId::Eor | EraId::NewDereth => Ok(self.encode()),
        }
    }
}

impl PhysicsScriptTable {
    /// The `0x34` record: the id, then each effect's number and its rows (how strong it is up to,
    /// and the script), by their numbers in order. The files list them in no order that means
    /// anything.
    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        let mut o = Out(Vec::with_capacity(8 + self.script_table.len() * 16));
        o.id(self.id);
        o.count(self.script_table.len());
        for (effect, rows) in &self.script_table {
            o.u32(*effect);
            o.count(rows.len());
            for row in rows {
                o.f32(row.modifier);
                o.id(row.script_id);
            }
        }
        o.0
    }
}

impl ParticleEmitterInfo {
    /// The `0x32` record: the id, the skipped word, the emitter and particle kinds, the two
    /// models, the birth rate and counts, the time limit and lifespans, the offset's axis and
    /// reach, the three motion vectors with their ranges, the scale and translucency ranges, and
    /// whether the particles follow their parent.
    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        let mut o = Out(Vec::with_capacity(184));
        o.id(self.id);
        o.u32(self.unknown_skipped);
        o.i32(self.emitter_type);
        o.i32(self.particle_type);
        o.id(self.gfxobj_id);
        o.id(self.hw_gfxobj_id);
        o.f64(self.birthrate);
        o.i32(self.max_particles);
        o.i32(self.initial_particles);
        o.i32(self.total_particles);
        o.f64(self.total_seconds);
        o.f64(self.lifespan);
        o.f64(self.lifespan_rand);
        o.vec3(self.offset_dir);
        o.f32(self.min_offset);
        o.f32(self.max_offset);
        for (v, lo, hi) in [
            (self.a, self.min_a, self.max_a),
            (self.b, self.min_b, self.max_b),
            (self.c, self.min_c, self.max_c),
        ] {
            o.vec3(v);
            o.f32(lo);
            o.f32(hi);
        }
        for v in [
            self.start_scale,
            self.final_scale,
            self.scale_rand,
            self.start_trans,
            self.final_trans,
            self.trans_rand,
        ] {
            o.f32(v);
        }
        o.i32(self.is_parent_local);
        o.0
    }

    /// The record in the layout of the files of `era`: the same in every era there is.
    ///
    /// # Errors
    /// None today; an era whose emitters are laid out otherwise may refuse one.
    pub fn encode_for(&self, era: EraId) -> Result<Vec<u8>, AssetError> {
        match era {
            EraId::Launch => Err(AssetError::Unsupported {
                what: "Launch asset encoding",
                value: 0,
            }),
            EraId::Infiltration | EraId::Eor | EraId::NewDereth => Ok(self.encode()),
        }
    }
}

impl GfxObjDegradeInfo {
    /// The `0x11` record: the id, then each level's model, mode and three distances, nearest
    /// first.
    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        let mut o = Out(Vec::with_capacity(8 + self.degrades.len() * 20));
        o.id(self.id);
        o.count(self.degrades.len());
        for d in &self.degrades {
            o.id(d.gfxobj_id);
            o.i32(d.degrade_mode);
            o.f32(d.min_dist);
            o.f32(d.ideal_dist);
            o.f32(d.max_dist);
        }
        o.0
    }

    /// The record in the layout of the files of `era`: the same in every era there is.
    ///
    /// # Errors
    /// None today; an era whose detail records are laid out otherwise may refuse one.
    pub fn encode_for(&self, era: EraId) -> Result<Vec<u8>, AssetError> {
        match era {
            EraId::Launch => Err(AssetError::Unsupported {
                what: "Launch asset encoding",
                value: 0,
            }),
            EraId::Infiltration | EraId::Eor | EraId::NewDereth => Ok(self.encode()),
        }
    }
}

/// One motion entry: its key, its animation count, its two header bytes and a pad byte, each
/// animation's id, frame range and rate, then the velocity and the omega its flags name.
fn motion_data(o: &mut Out, m: &MotionData) {
    o.u32(m.key);
    o.u8(u8::try_from(m.anims.len()).unwrap_or(u8::MAX));
    o.u8(m.bitfield);
    o.u8(m.flags);
    o.align();
    for a in &m.anims {
        o.id(a.anim_id);
        o.i32(a.low_frame);
        o.i32(a.high_frame);
        o.f32(a.framerate);
    }
    if m.flags & 1 != 0 {
        o.vec3(m.velocity.unwrap_or(Vec3::ZERO));
    }
    if m.flags & 2 != 0 {
        o.vec3(m.omega.unwrap_or(Vec3::ZERO));
    }
}

impl MotionTable {
    /// The `0x09` record: the id, the default style, each style's default motion, the cycles, the
    /// modifiers, then each link table (its key, then its entries). The two keyed tables are
    /// written in key order: a retail record holds them in its author's, which a reader does not
    /// depend on, so a retail table written again reads back the same but need not be the same
    /// bytes. [`Self::encode_in_order`] gives those.
    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        self.encode_in_order(&MotionTableOrder::default())
    }

    /// The `0x09` record with its keyed entries listed in `order` ([`MotionTable::order`]), those it
    /// doesn't name after them by key. A retail table in its own record's order is that record,
    /// byte for byte.
    #[must_use]
    pub fn encode_in_order(&self, order: &MotionTableOrder) -> Vec<u8> {
        let mut o = Out::default();
        o.id(self.id);
        o.u32(self.default_style);
        o.count(self.style_defaults.len());
        for k in stored_order(&self.style_defaults, &order.styles) {
            o.u32(k);
            o.u32(self.style_defaults[&k]);
        }
        o.count(self.cycles.len());
        for m in &self.cycles {
            motion_data(&mut o, m);
        }
        o.count(self.modifiers.len());
        for m in &self.modifiers {
            motion_data(&mut o, m);
        }
        o.count(self.links.len());
        for k in stored_order(&self.links, &order.links) {
            let entries = &self.links[&k];
            o.u32(k);
            o.count(entries.len());
            for m in entries {
                motion_data(&mut o, m);
            }
        }
        o.0
    }

    /// The record in the layout of the files of `era`, in `order` as [`Self::encode_in_order`]: the
    /// layout is the same in every era there is, Launch's included. The motion commands are
    /// written as they are: the files of another day may number them otherwise.
    ///
    /// # Errors
    /// A motion of more than 255 animations, which the record has no room to count.
    pub fn encode_for(&self, era: EraId, order: &MotionTableOrder) -> Result<Vec<u8>, AssetError> {
        let lists = self.links.values().chain([&self.cycles, &self.modifiers]);
        let most = lists.flatten().map(|m| m.anims.len()).max().unwrap_or(0);
        if most > usize::from(u8::MAX) {
            return Err(AssetError::Unsupported {
                what: "motion of more than 255 animations",
                value: u32::try_from(most).unwrap_or(u32::MAX),
            });
        }
        match era {
            EraId::Launch | EraId::Infiltration | EraId::Eor | EraId::NewDereth => {
                Ok(self.encode_in_order(order))
            }
        }
    }
}

impl CombatManeuverTable {
    /// The `0x30` record: the id, then each maneuver's style, attack height, attack type, least
    /// skill and motion.
    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        let mut o = Out(Vec::with_capacity(8 + self.maneuvers.len() * 20));
        o.id(self.id);
        o.count(self.maneuvers.len());
        for m in &self.maneuvers {
            o.u32(m.style);
            o.u32(m.attack_height);
            o.u32(m.attack_type);
            o.u32(m.min_skill_level);
            o.u32(m.motion);
        }
        o.0
    }
}

impl Wave {
    /// The `0x0A` record holding `samples`: the id, the header's and the samples' sizes, the
    /// header as stored, then the samples.
    #[must_use]
    pub fn encode(&self, samples: &[u8]) -> Vec<u8> {
        let mut o = Out(Vec::with_capacity(12 + self.header.len() + samples.len()));
        o.id(self.id);
        o.count(self.header.len());
        o.count(samples.len());
        o.0.extend_from_slice(&self.header);
        o.0.extend_from_slice(samples);
        o.0
    }
}

impl SoundTable {
    /// The `0x20` record: the id, then the root node and, after each node, its children, each
    /// node its key, its rows (wave, priority, probability, volume) and its child count; then
    /// zero bytes to four.
    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        let mut o = Out(Vec::new());
        o.id(self.id);
        // Depth first in file order, by a work list as the decoder reads it.
        let mut stack: Vec<usize> = if self.nodes.is_empty() {
            Vec::new()
        } else {
            vec![0]
        };
        while let Some(k) = stack.pop() {
            let Some(n) = self.nodes.get(k) else { continue };
            o.u32(n.key);
            o.count(n.data.len());
            for e in &n.data {
                o.id(e.sound_id);
                o.f32(e.priority);
                o.f32(e.probability);
                o.f32(e.volume);
            }
            o.count(n.children.len());
            stack.extend(n.children.iter().rev().map(|&c| c as usize));
        }
        o.align();
        o.0
    }
}

impl Region {
    /// The `0x13000000` region record in the end of retail's layout: the id, number, version and
    /// name; the land definitions; the calendar; the parts mask; then, as the mask says, the sky
    /// (each sky object with its particle-script id), the sound descriptions and the scene
    /// descriptions; the terrain types; the texture-merging land surface; and the map and test
    /// record ids.
    ///
    /// # Errors
    /// [`AssetError::Unsupported`] for a palette-shift land surface, which the end of retail's
    /// files cannot hold, and for a land-height table that is not 256 long.
    pub fn encode(&self) -> Result<Vec<u8>, AssetError> {
        let mut o = Out(Vec::with_capacity(32 * 1024));
        o.id(self.id);
        o.u32(self.region_number);
        o.u32(self.version);
        o.packobj_string(&self.region_name);
        land_defs(&mut o, &self.land_defs)?;
        game_time(&mut o, &self.game_time);
        o.u32(self.parts_mask);
        if self.parts_mask & 0x10 != 0 {
            sky_info(&mut o, self.sky_info.as_ref());
        }
        if self.parts_mask & 0x01 != 0 {
            let sounds = self.sound_info.as_deref().unwrap_or_default();
            o.count(sounds.len());
            for s in sounds {
                o.id(s.stb_id);
                o.count(s.ambient_sounds.len());
                for a in &s.ambient_sounds {
                    o.u32(a.stype);
                    o.f32(a.volume);
                    o.f32(a.base_chance);
                    o.f32(a.min_rate);
                    o.f32(a.max_rate);
                }
            }
        }
        if self.parts_mask & 0x02 != 0 {
            let scenes = self.scene_info.as_deref().unwrap_or_default();
            o.count(scenes.len());
            for s in scenes {
                o.i32(s.stb_index);
                o.count(s.scenes.len());
                for id in &s.scenes {
                    o.id(*id);
                }
            }
        }
        o.count(self.terrain_types.len());
        for t in &self.terrain_types {
            o.packobj_string(&t.terrain_name);
            o.u32(t.terrain_color);
            o.count(t.scene_types.len());
            for s in &t.scene_types {
                o.i32(*s);
            }
        }
        land_surface(&mut o, &self.land_surf)?;
        if self.parts_mask & 0x200 != 0 {
            let m = self.region_misc.unwrap_or(RegionMisc {
                version: 0,
                game_map: DataId(0),
                autotest_map: DataId(0),
                autotest_map_size: 0,
                clear_cell: DataId(0),
                clear_monster: DataId(0),
            });
            o.u32(m.version);
            o.id(m.game_map);
            o.id(m.autotest_map);
            o.u32(m.autotest_map_size);
            o.id(m.clear_cell);
            o.id(m.clear_monster);
        }
        Ok(o.0)
    }
}

fn land_defs(o: &mut Out, d: &LandDefs) -> Result<(), AssetError> {
    if d.land_height_table.len() != LAND_HEIGHT_TABLE_LEN {
        return Err(AssetError::Unsupported {
            what: "land-height table length",
            value: u32::try_from(d.land_height_table.len()).unwrap_or(u32::MAX),
        });
    }
    o.u32(d.num_block_length);
    o.u32(d.num_block_width);
    o.f32(d.square_length);
    o.u32(d.lblock_length);
    o.u32(d.vertex_per_cell);
    o.f32(d.max_obj_height);
    o.f32(d.sky_height);
    o.f32(d.road_width);
    for h in &d.land_height_table {
        o.f32(*h);
    }
    Ok(())
}

fn game_time(o: &mut Out, g: &GameTime) {
    o.f64(g.zero_time_of_year);
    o.u32(g.zero_year);
    o.f32(g.day_length);
    o.u32(g.days_per_year);
    o.packobj_string(&g.year_spec);
    o.count(g.times_of_day.len());
    for t in &g.times_of_day {
        o.f32(t.begin);
        o.u32(t.is_night);
        o.packobj_string(&t.name);
    }
    o.count(g.days_of_the_week.len());
    for d in &g.days_of_the_week {
        o.packobj_string(d);
    }
    o.count(g.seasons.len());
    for s in &g.seasons {
        o.u32(s.begin);
        o.packobj_string(&s.name);
    }
}

/// The sky: the two tick sizes, then each day group's chance and name, its sky objects (nine words
/// each, the particle-script id among them) and its times of day with their replacements. A region
/// whose mask names a sky it does not carry is written with an empty one.
fn sky_info(o: &mut Out, sky: Option<&SkyInfo>) {
    let empty = SkyInfo {
        tick_size: 0.0,
        light_tick_size: 0.0,
        day_groups: Vec::new(),
    };
    let sky = sky.unwrap_or(&empty);
    o.f64(sky.tick_size);
    o.f64(sky.light_tick_size);
    o.align();
    o.count(sky.day_groups.len());
    for g in &sky.day_groups {
        o.f32(g.chance_of_occur);
        o.packobj_string(&g.day_name);
        o.count(g.sky_objects.len());
        for s in &g.sky_objects {
            o.f32(s.begin_time);
            o.f32(s.end_time);
            o.f32(s.begin_angle);
            o.f32(s.end_angle);
            o.f32(s.tex_velocity.0);
            o.f32(s.tex_velocity.1);
            o.id(s.default_gfx_object);
            o.id(s.default_pes_object);
            o.u32(s.properties);
            o.align();
        }
        o.count(g.sky_time.len());
        for t in &g.sky_time {
            o.f32(t.begin);
            o.f32(t.dir_bright);
            o.f32(t.dir_heading);
            o.f32(t.dir_pitch);
            o.u32(t.dir_color);
            o.f32(t.amb_bright);
            o.u32(t.amb_color);
            o.f32(t.min_world_fog);
            o.f32(t.max_world_fog);
            o.u32(t.world_fog_color);
            o.u32(t.world_fog);
            o.align();
            o.count(t.sky_obj_replace.len());
            for r in &t.sky_obj_replace {
                o.u32(r.object_index);
                o.id(r.gfx_obj_id);
                o.f32(r.rotate);
                o.f32(r.transparent);
                o.f32(r.luminosity);
                o.f32(r.max_bright);
                o.align();
            }
        }
    }
}

fn land_surface(o: &mut Out, s: &LandSurf) -> Result<(), AssetError> {
    let Some(t) = s.tex_merge.as_ref().filter(|_| s.surf_type == 0) else {
        return Err(AssetError::Unsupported {
            what: "land-surface type (PalShift)",
            value: s.surf_type,
        });
    };
    o.u32(0);
    o.u32(t.base_tex_size);
    for maps in [&t.corner_terrain_maps, &t.side_terrain_maps, &t.road_maps] {
        o.count(maps.len());
        for m in maps {
            o.u32(m.code);
            o.id(m.tex_gid);
        }
    }
    o.count(t.terrain_desc.len());
    for d in &t.terrain_desc {
        o.u32(d.terrain_type);
        o.id(d.tex_gid);
        o.u32(d.tex_tiling);
        o.u32(d.max_vert_bright);
        o.u32(d.min_vert_bright);
        o.u32(d.max_vert_saturate);
        o.u32(d.min_vert_saturate);
        o.u32(d.max_vert_hue);
        o.u32(d.min_vert_hue);
        o.u32(d.detail_tex_tiling);
        o.id(d.detail_tex_gid);
    }
    Ok(())
}

/// A table's keys in `order` when it names exactly the table's keys, else in key order.
fn in_order<V>(table: &std::collections::BTreeMap<u32, V>, order: &[u32]) -> Vec<u32> {
    let same = order.len() == table.len() && order.iter().all(|k| table.contains_key(k));
    if same {
        order.to_vec()
    } else {
        table.keys().copied().collect()
    }
}

fn cell_struct(o: &mut Out, c: &CellStruct, layout: ContainerEra) {
    o.u32(c.cellstruct_id);
    o.count(c.polygons.len());
    o.count(c.physics_polygons.len());
    o.count(c.portals.len());
    vertex_array(o, &c.vertex_array, layout);
    for p in &c.polygons {
        polygon(o, p, layout);
    }
    for p in &c.portals {
        o.u16(*p);
    }
    o.align();
    bsp(o, &c.cell_bsp, BspKind::Cell, layout);
    for p in &c.physics_polygons {
        polygon(o, p, layout);
    }
    bsp(o, &c.physics_bsp, BspKind::Physics, layout);
    o.u32(u32::from(c.drawing_bsp.is_some()));
    if let Some(t) = &c.drawing_bsp {
        bsp(o, t, BspKind::Drawing, layout);
    }
    o.align();
}

impl Environment {
    /// The `0x0D` record: the id and the cell shapes, each with its vertices, its drawing
    /// polygons, its portal polygons' ids, its cell tree, its physics polygons and tree, and its
    /// drawing tree when it has one.
    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        self.encode_in(ContainerEra::Modern)
    }

    /// The record in the layout of the files of `era`. Infiltration's shapes are the same, with
    /// each polygon and tree node padded to four bytes; the end of retail's is [`Self::encode`].
    ///
    /// # Errors
    /// None today; an era whose environments are laid out otherwise may refuse one.
    pub fn encode_for(&self, era: EraId) -> Result<Vec<u8>, AssetError> {
        match era {
            EraId::Launch => Err(AssetError::Unsupported {
                what: "Launch asset encoding",
                value: 0,
            }),
            EraId::Infiltration => Ok(self.encode_in(ContainerEra::Classic)),
            EraId::Eor | EraId::NewDereth => Ok(self.encode()),
        }
    }

    fn encode_in(&self, layout: ContainerEra) -> Vec<u8> {
        let mut o = Out(Vec::with_capacity(4096));
        o.id(self.id);
        o.count(self.cells.len());
        for c in &self.cells {
            cell_struct(&mut o, c, layout);
        }
        o.0
    }
}

impl Out {
    /// A data id relative to a known `0x0X000000` base: the difference as one `u16` under
    /// `0x4000`, else its high half with the top bit set, then its low half (the shipped table
    /// writes a model `0x01004483` in four bytes).
    fn known_id(&mut self, base: u32, id: DataId) {
        let d = id.raw().wrapping_sub(base);
        if d < 0x4000 {
            self.u16(u16::try_from(d).unwrap_or(0));
        } else {
            self.u16(0x8000 | u16::try_from((d >> 16) & 0x3FFF).unwrap_or(0));
            self.u16(u16::try_from(d & 0xFFFF).unwrap_or(0));
        }
    }
    /// A narrow string: its compressed length, then its windows-1252 bytes (a character with none
    /// written as `?`).
    fn archive_string(&mut self, s: &str) {
        let b = dereth_primitives::text::cp1252::encode_lossy(s);
        self.compressed(b.len());
        self.0.extend_from_slice(&b);
    }
    fn position(&mut self, p: &dereth_primitives::Position) {
        self.u32(p.cell.0);
        self.frame(&p.frame);
    }
    fn objdesc(&mut self, d: &ObjDesc) {
        self.align();
        self.u8(d.version);
        for n in [
            d.subpalettes.len(),
            d.texture_changes.len(),
            d.anim_part_changes.len(),
        ] {
            self.u8(u8::try_from(n).unwrap_or(u8::MAX));
        }
        if !d.subpalettes.is_empty() {
            self.known_id(0x0400_0000, d.palette.unwrap_or(DataId(0x0400_0000)));
        }
        for s in &d.subpalettes {
            self.known_id(0x0400_0000, s.subpalette);
            self.u8(u8::try_from(s.offset / 8).unwrap_or(0));
            let n = s.num_colors / 8;
            self.u8(if n == 256 {
                0
            } else {
                u8::try_from(n).unwrap_or(0)
            });
        }
        for &(part, old, new) in &d.texture_changes {
            self.u8(part);
            self.known_id(0x0500_0000, old);
            self.known_id(0x0500_0000, new);
        }
        for &(part, model) in &d.anim_part_changes {
            self.u8(part);
            self.known_id(0x0100_0000, model);
        }
        self.align();
    }
    fn gear(&mut self, items: &[GearItem]) {
        self.compressed(items.len());
        for g in items {
            self.archive_string(&g.name);
            self.id(g.clothing_table);
            self.u32(g.weenie_default);
        }
    }
    fn words(&mut self, v: &[u32]) {
        self.compressed(v.len());
        for &w in v {
            self.u32(w);
        }
    }
    fn sex(&mut self, s: &SexCg) {
        self.archive_string(&s.name);
        self.u32(s.scale);
        self.id(s.setup);
        self.id(s.sound_table);
        self.u32(s.icon);
        self.id(s.base_palette);
        self.id(s.skin_palset);
        self.id(s.physics_table);
        self.id(s.motion_table);
        self.id(s.combat_table);
        self.objdesc(&s.base_objdesc);
        self.words(&s.hair_colors);
        self.compressed(s.hair_styles.len());
        for h in &s.hair_styles {
            self.u32(h.icon);
            self.u8(h.bald);
            self.id(h.alternate_setup);
            self.objdesc(&h.objdesc);
        }
        self.words(&s.eye_colors);
        self.compressed(s.eye_strips.len());
        for e in &s.eye_strips {
            self.u32(e.icon);
            self.u32(e.icon_bald);
            self.objdesc(&e.objdesc);
            self.objdesc(&e.objdesc_bald);
        }
        for strips in [&s.nose_strips, &s.mouth_strips] {
            self.compressed(strips.len());
            for (icon, d) in strips {
                self.u32(*icon);
                self.objdesc(d);
            }
        }
        for g in [&s.headgear, &s.shirts, &s.pants, &s.footwear] {
            self.gear(g);
        }
        self.words(&s.clothing_colors);
    }
}

impl CharGen {
    /// The `0x0E000002` record in the end of retail's layout: the two ids, the starter areas
    /// (each a name and its positions), then the heritage groups with their templates and sexes,
    /// in the table's own order (key order where it names no other). What only an older layout holds (the help strings, a heritage's
    /// description, a sex's naming help, a template's presentation for one sex) is not written.
    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        let mut o = Out(Vec::with_capacity(64 * 1024));
        o.id(self.id);
        o.id(self.second_data_id);
        o.compressed(self.starter_areas.len());
        for a in &self.starter_areas {
            o.archive_string(&a.name);
            o.compressed(a.locations.len());
            for p in &a.locations {
                o.position(p);
            }
        }
        o.u8(self.hg_table_marker);
        o.compressed(self.heritage_groups.len());
        for key in in_order(&self.heritage_groups, &self.heritage_order) {
            let h = &self.heritage_groups[&key];
            o.u32(key);
            o.archive_string(&h.name);
            o.u32(h.icon);
            o.id(h.setup);
            o.id(h.environment_setup);
            o.u32(h.attribute_credits);
            o.u32(h.skill_credits);
            o.words(&h.primary_start_areas);
            o.words(&h.secondary_start_areas);
            o.compressed(h.skills.len());
            for &(skill, normal, primary) in &h.skills {
                o.u32(skill);
                o.i32(normal);
                o.i32(primary);
            }
            o.compressed(h.templates.len());
            for t in &h.templates {
                o.archive_string(&t.name);
                o.u32(t.icon);
                o.u32(t.title);
                for &a in &t.attributes {
                    o.u32(a);
                }
                o.words(&t.normal_skills);
                o.words(&t.primary_skills);
            }
            o.u8(h.sex_table_marker);
            o.compressed(h.sexes.len());
            for sex_key in in_order(&h.sexes, &h.sex_order) {
                o.u32(sex_key);
                o.sex(&h.sexes[&sex_key]);
            }
        }
        o.0
    }
}

// ---------------------------------------------------------------------------------------------
// The gameplay tables: skills, experience, spells
// ---------------------------------------------------------------------------------------------

impl Out {
    /// The `u16` count then the `u16` bucket count of the older game tables' maps.
    fn count_then_buckets(&mut self, n: usize, buckets: u32) {
        self.u16(u16::try_from(n).unwrap_or(u16::MAX));
        self.u16(u16::try_from(buckets).unwrap_or(u16::MAX));
    }
    fn skill_formula(&mut self, f: &SkillFormula) {
        for v in [f.w, f.x, f.y, f.z, f.attr1, f.attr2] {
            self.u32(v);
        }
    }
    /// A spell's name or description: its windows-1252 bytes with each byte's nibbles swapped.
    fn obfuscated(&mut self, b: &[u8]) {
        let swapped: Vec<u8> = b.iter().map(|b| b.rotate_left(4)).collect();
        self.packobj_bytes(&swapped);
    }
}

/// A map's keys in the order a record stored them: those of `order` the map still holds, in that
/// order, then the map's others by key (a table made in code, or one a world added to).
fn stored_order<V>(map: &std::collections::BTreeMap<u32, V>, order: &[u32]) -> Vec<u32> {
    let mut seen = std::collections::BTreeSet::new();
    let mut keys: Vec<u32> = order
        .iter()
        .copied()
        .filter(|k| map.contains_key(k) && seen.insert(*k))
        .collect();
    keys.extend(map.keys().copied().filter(|k| !seen.contains(k)));
    keys
}

impl SkillTable {
    /// The `0x0E000004` record: the id, the skill count and bucket count, then each skill in the
    /// stored order ([`SkillTable::order`]).
    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        let mut o = Out(Vec::with_capacity(16 * 1024));
        o.id(self.id);
        o.count_then_buckets(self.skills.len(), self.buckets);
        for key in stored_order(&self.skills, &self.order) {
            let s = &self.skills[&key];
            o.u32(key);
            o.packobj_string(&s.description);
            o.packobj_string(&s.name);
            o.u32(s.icon);
            o.i32(s.trained_cost);
            o.i32(s.specialized_cost);
            o.u32(s.category);
            o.i32(s.chargen_use);
            o.u32(s.min_level);
            o.skill_formula(&s.formula);
            o.f64(s.upper_bound);
            o.f64(s.lower_bound);
            o.f64(s.learn_mod);
        }
        o.0
    }

    /// The record in the layout of the files of `era`: the same in every era there is.
    ///
    /// # Errors
    /// Launch's files, which no encoder writes yet.
    pub fn encode_for(&self, era: EraId) -> Result<Vec<u8>, AssetError> {
        match era {
            EraId::Launch => Err(launch_unsupported()),
            EraId::Infiltration | EraId::Eor | EraId::NewDereth => Ok(self.encode()),
        }
    }
}

impl XpTable {
    /// The `0x0E000018` record: the id, each list's last index (its length less one), then the
    /// attribute, vital, trained and specialized raise costs, the experience to each character
    /// level (64-bit) and the credits each level gives.
    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        self.write(|o, v| o.0.extend_from_slice(&v.to_le_bytes()))
    }

    /// The record in the layout of the files of `era`. Before Throne of Destiny the experience to
    /// each character level is 32-bit; the other lists are the same.
    ///
    /// # Errors
    /// Launch's files, which no encoder writes yet, and a level more than 32 bits can hold for the
    /// older files.
    pub fn encode_for(&self, era: EraId) -> Result<Vec<u8>, AssetError> {
        match era {
            EraId::Launch => Err(launch_unsupported()),
            EraId::Infiltration => {
                if let Some(&v) = self.level_xp.iter().find(|&&v| v > u64::from(u32::MAX)) {
                    return Err(AssetError::Unsupported {
                        what: "a character level's experience above 32 bits in the older files",
                        value: u32::try_from(v >> 32).unwrap_or(u32::MAX),
                    });
                }
                Ok(self.write(|o, v| o.u32(u32::try_from(v).unwrap_or(u32::MAX))))
            }
            EraId::Eor | EraId::NewDereth => Ok(self.encode()),
        }
    }

    fn write(&self, level: impl Fn(&mut Out, u64)) -> Vec<u8> {
        let mut o = Out(Vec::with_capacity(8 * 1024));
        o.id(self.id);
        for n in [
            self.attribute_xp.len(),
            self.vital_xp.len(),
            self.trained_xp.len(),
            self.specialized_xp.len(),
            self.level_xp.len(),
        ] {
            o.count(n.saturating_sub(1));
        }
        for list in [
            &self.attribute_xp,
            &self.vital_xp,
            &self.trained_xp,
            &self.specialized_xp,
        ] {
            for &v in list {
                o.u32(v);
            }
        }
        for &v in &self.level_xp {
            level(&mut o, v);
        }
        for &v in &self.level_credits {
            o.u32(v);
        }
        o.0
    }
}

impl SpellBase {
    /// The eight component slots as the record stores them: [`Self::comps`], each keyed by the
    /// name and description written ([`spell_component_key`]), so a renamed spell keeps its
    /// components. The components go back in the slots they were read from, which keeps an empty
    /// slot's place; when there are more or fewer of them than were read, they fill the first
    /// slots in order and the rest stay empty.
    #[must_use]
    pub fn stored_comps(&self) -> [u32; 8] {
        let name = dereth_primitives::text::cp1252::encode_lossy(&self.name);
        let desc = dereth_primitives::text::cp1252::encode_lossy(&self.description);
        let key = spell_component_key(&name, &desc);
        let filled: Vec<usize> = (0..8).filter(|&i| self.raw_comps[i] != 0).collect();
        let slots: Vec<usize> = if filled.len() == self.comps.len() {
            filled
        } else {
            (0..8).collect()
        };
        let mut out = [0u32; 8];
        for (&slot, &c) in slots.iter().zip(&self.comps) {
            out[slot] = c.wrapping_add(key);
        }
        out
    }
}

fn spell(o: &mut Out, s: &SpellBase) {
    o.obfuscated(&dereth_primitives::text::cp1252::encode_lossy(&s.name));
    o.obfuscated(&dereth_primitives::text::cp1252::encode_lossy(
        &s.description,
    ));
    o.u32(s.school);
    o.u32(s.icon);
    o.u32(s.category);
    o.u32(s.bitfield);
    o.i32(s.base_mana);
    o.f32(s.base_range_constant);
    o.f32(s.base_range_mod);
    o.i32(s.power);
    o.f32(s.spell_economy_mod);
    o.u32(s.formula_version);
    o.f32(s.component_loss);
    o.u32(s.meta_spell_type);
    o.u32(s.meta_spell_id);
    if let Some((a, b, c)) = s.duration {
        o.f64(a);
        o.f32(b);
        o.f32(c);
    }
    if let Some(t) = s.portal_lifetime {
        o.f64(t);
    }
    for v in s.stored_comps() {
        o.u32(v);
    }
    o.u32(s.caster_effect);
    o.u32(s.target_effect);
    o.u32(s.fizzle_effect);
    o.f64(s.recovery_interval);
    o.f32(s.recovery_amount);
    o.i32(s.display_order);
    o.u32(s.non_component_target_type);
    o.i32(s.mana_mod);
}

fn launch_unsupported() -> AssetError {
    AssetError::Unsupported {
        what: "Launch asset encoding",
        value: 0,
    }
}

impl EnumMapper {
    /// The `0x22` record: the id, the base mapper's id, then the names' table (its bucket-size
    /// index, its compressed count, then each id and its name in the stored order).
    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        let mut o = Out(Vec::with_capacity(16 + 32 * self.id_to_string.len()));
        o.id(self.id);
        o.id(self.base_emp_did);
        o.u8(self.bucket_index);
        o.compressed(self.id_to_string.len());
        for (k, name) in &self.id_to_string {
            o.u32(*k);
            o.archive_string(name);
        }
        o.0
    }

    /// The record in the layout of the files of `era`: the same in every era an encoder writes.
    ///
    /// # Errors
    /// Launch's files, which no encoder writes yet.
    pub fn encode_for(&self, era: EraId) -> Result<Vec<u8>, AssetError> {
        match era {
            EraId::Launch => Err(launch_unsupported()),
            EraId::Infiltration | EraId::Eor | EraId::NewDereth => Ok(self.encode()),
        }
    }
}

impl SpellTable {
    /// The record in the layout of the files of `era`. Before Throne of Destiny the table is the
    /// spells alone, with no spell-set table.
    ///
    /// # Errors
    /// Launch's files, which no encoder writes yet, and spell sets for the older files, which
    /// have no place for them.
    pub fn encode_for(&self, era: EraId) -> Result<Vec<u8>, AssetError> {
        match era {
            EraId::Launch => Err(launch_unsupported()),
            EraId::Infiltration => {
                if !self.spellsets.is_empty() {
                    return Err(AssetError::Unsupported {
                        what: "spell sets in the older files",
                        value: u32::try_from(self.spellsets.len()).unwrap_or(u32::MAX),
                    });
                }
                Ok(self.spells_only().0)
            }
            EraId::Eor | EraId::NewDereth => Ok(self.encode()),
        }
    }

    fn spells_only(&self) -> Out {
        let mut o = Out(Vec::with_capacity(2 * 1024 * 1024));
        o.id(self.id);
        o.count_then_buckets(self.spells.len(), self.spell_buckets);
        for (&key, s) in &self.spells {
            o.u32(key);
            spell(&mut o, s);
        }
        o
    }

    /// The `0x0E00000E` record: the id, the spell count and bucket count, each spell by key, then
    /// the spell-set table (its count with the bucket-size index in the high byte, then each set in
    /// the stored order ([`SpellTable::spellset_order`]), its tiers by piece count).
    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        let mut o = self.spells_only();
        let n = u32::try_from(self.spellsets.len()).unwrap_or(0x00FF_FFFF) & 0x00FF_FFFF;
        o.u32(n | (u32::from(self.spellset_bucket_index) << 24));
        for key in stored_order(&self.spellsets, &self.spellset_order) {
            let set = &self.spellsets[&key];
            o.u32(key);
            o.count(set.tiers.len());
            for (&pieces, spells) in &set.tiers {
                o.u32(pieces);
                o.count(spells.len());
                for &sp in spells {
                    o.u32(sp);
                }
            }
        }
        o.0
    }
}

impl ContractTable {
    /// The `0x0E00001D` record: the id, the contract count and bucket count, then each contract by
    /// its id, as the retail table stores them: its version and id, its eleven strings (name,
    /// description, progress text, the two people, the six quest flags), then the people's places
    /// and the quest's.
    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        let mut o = Out(Vec::with_capacity(128 * 1024));
        o.id(self.id);
        o.count_then_buckets(self.contracts.len(), self.buckets);
        for (&key, c) in &self.contracts {
            o.u32(key);
            o.u32(c.version);
            o.u32(c.contract_id);
            for s in &c.strings {
                o.packobj_string(s);
            }
            o.position(&c.location_npc_start);
            o.position(&c.location_npc_end);
            o.position(&c.location_quest_area);
        }
        o.0
    }

    /// The record in the layout of the files of `era`.
    ///
    /// # Errors
    /// Launch's files, which no encoder writes yet, and the files before Throne of Destiny, which
    /// have no contract table.
    pub fn encode_for(&self, era: EraId) -> Result<Vec<u8>, AssetError> {
        match era {
            EraId::Launch => Err(launch_unsupported()),
            EraId::Infiltration => Err(AssetError::Unsupported {
                what: "a contract table in the older files",
                value: self.id.raw(),
            }),
            EraId::Eor | EraId::NewDereth => Ok(self.encode()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::RestrictionTable;
    use crate::Decode;
    use dereth_primitives::{Quat, Vec3};

    fn frame(x: f32) -> Frame {
        Frame::new(Vec3::new(x, 2.5, -1.0), Quat::new(0.6, 0.0, 0.0, 0.8))
    }

    #[test]
    fn a_landblock_is_252_bytes_and_reads_back() {
        let mut lb = CellLandblock {
            id: DataId(0xA9B4_FFFF),
            lbi_exists: 1,
            terrain: [0; 81],
            height: [0; 81],
            dense: None,
        };
        lb.terrain[9] = 0x7804;
        lb.height[80] = 200;
        let b = lb.encode();
        assert_eq!(b.len(), LANDBLOCK_BYTES);
        assert_eq!(CellLandblock::decode_payload(lb.id, &b).unwrap(), lb);
    }

    fn dense_block() -> CellLandblock {
        let n: u16 = 17 * 17;
        let terrain: Box<[u16]> = (0..n).map(|i| i.wrapping_mul(0x0105)).collect();
        let height: Box<[u8]> = (0..n).map(|i| u8::try_from(i % 251).unwrap_or(0)).collect();
        let split: Box<[u8]> = (0..32u8).map(|i| i.wrapping_mul(37)).collect();
        CellLandblock::from_dense(
            DataId(0x5B79_FFFF),
            0,
            crate::world::DenseLand {
                steps: 2,
                terrain,
                height,
                split,
                fine: (0..n).map(|i| u8::try_from(i % 241).unwrap_or(0)).collect(),
            },
        )
    }

    #[test]
    fn a_two_step_landblock_is_1200_bytes_and_reads_back() {
        let lb = dense_block();
        let b = lb.encode();
        assert_eq!(b.len(), 1200);
        assert_eq!(u32::from_le_bytes(b[8..12].try_into().unwrap()), 289);
        let back = CellLandblock::decode_payload(lb.id, &b).unwrap();
        assert_eq!(back, lb);
        assert_eq!(back.vertex_steps(), 2);
    }

    #[test]
    fn a_two_step_landblock_keeps_its_cell_corners_in_the_nine_by_nine_arrays() {
        let lb = dense_block();
        let d = lb.dense.as_ref().unwrap();
        for x in 0..9 {
            for y in 0..9 {
                let i = (2 * x) * 17 + 2 * y;
                assert_eq!(lb.terrain[x * 9 + y], d.terrain[i]);
                assert_eq!(lb.height[x * 9 + y], d.height[i]);
            }
        }
        assert_eq!(lb.grid_height().len(), 289);
    }

    #[test]
    fn a_landblock_with_a_vertex_count_that_is_no_grid_is_refused() {
        let mut b = dense_block().encode();
        b[8..12].copy_from_slice(&290u32.to_le_bytes());
        assert!(CellLandblock::decode_payload(DataId(0x5B79_FFFF), &b).is_err());
    }

    #[test]
    fn a_square_split_bit_reads_least_significant_first() {
        let mut lb = dense_block();
        let d = lb.dense.as_mut().unwrap();
        d.split.fill(0);
        d.split[2] = 0b0000_0100; // square index 18: x = 1, y = 2
        assert!(d.split_sw_to_ne(1, 2));
        assert!(!d.split_sw_to_ne(1, 1));
        assert!(!d.split_sw_to_ne(2, 1));
    }

    #[test]
    fn landblock_info_with_buildings_and_restrictions_reads_back() {
        let lbi = LandblockInfo {
            id: DataId(0xA9B4_FFFE),
            num_cells: 3,
            objects: vec![
                ObjectEntry {
                    id: DataId(0x0200_040B),
                    frame: frame(1.0),
                },
                ObjectEntry {
                    id: DataId(0x0100_0A2B),
                    frame: frame(2.0),
                },
            ],
            pack_mask: 1,
            buildings: vec![BuildInfo {
                id: DataId(0x0100_1234),
                frame: frame(3.0),
                num_leaves: 7,
                portals: vec![
                    // An odd stab count, so the portal pads to four.
                    BuildingPortal {
                        flags: 3,
                        other_cell_id: 0x0100,
                        other_portal_id: 2,
                        stab_list: vec![0x0100, 0x0101, 0x0102],
                    },
                    BuildingPortal {
                        flags: 0,
                        other_cell_id: 0x0102,
                        other_portal_id: -1,
                        stab_list: vec![0x0102, 0x0100],
                    },
                ],
            }],
            restrictions: Some(RestrictionTable {
                buckets: 8,
                entries: vec![(0xA9B4_0100, 0x7A9B_4001), (0xA9B4_0101, 0x7A9B_4001)],
            }),
        };
        let b = lbi.encode();
        assert_eq!(b.len() % 4, 0);
        assert_eq!(LandblockInfo::decode_payload(lbi.id, &b).unwrap(), lbi);
    }

    #[test]
    fn an_animation_made_frame_by_frame_reads_back() {
        let hook = AnimHook {
            hook_type: 1,
            direction: 0,
            data: HookData::Sound {
                sound_id: DataId(0x0A00_0012),
            },
        };
        let plain = Animation {
            id: DataId(0x0300_C000),
            flags: 0,
            num_parts: 2,
            num_frames: 3,
            has_hooks: false,
            pos_frames: None,
            part_frames: (0..3u8)
                .map(|k| crate::geometry::AnimFrame {
                    frames: vec![frame(f32::from(k)), frame(-f32::from(k))],
                    hooks: if k == 1 {
                        vec![hook.clone()]
                    } else {
                        Vec::new()
                    },
                })
                .collect(),
        };
        let b = plain.encode();
        assert_eq!(b.len(), 16 + 3 * (2 * 28 + 4) + 12);
        assert_eq!(Animation::decode_payload(plain.id, &b).unwrap(), plain);

        let moving = Animation {
            flags: 1,
            pos_frames: Some(vec![frame(4.0), frame(5.0), frame(6.0)]),
            ..plain.clone()
        };
        let b = moving.encode();
        assert_eq!(b.len(), 16 + 3 * 28 + 3 * (2 * 28 + 4) + 12);
        assert_eq!(Animation::decode_payload(moving.id, &b).unwrap(), moving);
        assert_eq!(moving.encode_for(EraId::Eor).unwrap(), b);
    }

    #[test]
    fn both_forms_of_a_surface_read_back() {
        let textured = Surface {
            surface_type: 2,
            orig_texture_id: Some(DataId(0x0500_1234)),
            orig_palette_id: Some(DataId(0)),
            color_value: None,
            translucency: 0.25,
            luminosity: 0.0,
            diffuse: 1.0,
        };
        let coloured = Surface {
            surface_type: 1,
            orig_texture_id: None,
            orig_palette_id: None,
            color_value: Some(0xFF80_4020),
            translucency: 0.0,
            luminosity: 0.5,
            diffuse: 0.75,
        };
        for s in [textured, coloured] {
            assert_eq!(Surface::decode_bytes(&s.encode()).unwrap(), s);
        }
    }

    #[test]
    fn a_surface_texture_and_a_paletted_image_read_back() {
        let st = SurfaceTexture {
            id: DataId(0x0500_3359),
            data_category: 0,
            unknown_byte: 2,
            source_levels: vec![DataId(0x0600_7577), DataId(0x0600_7578)],
        };
        assert_eq!(
            SurfaceTexture::decode_payload(st.id, &st.encode()).unwrap(),
            st
        );
        let pixels: Vec<u8> = (0..32u8).collect();
        let rs = RenderSurface {
            id: DataId(0x0600_7577),
            data_category: 4,
            width: 4,
            height: 4,
            format: PFID_INDEX16,
            image_size: 32,
            data_offset: 0x18,
            default_palette_id: Some(DataId(0x0400_0001)),
        };
        let b = rs.encode(&pixels);
        assert_eq!(b.len(), 24 + 32 + 4);
        let back = RenderSurface::decode_payload(rs.id, &b).unwrap();
        assert_eq!(back, rs);
        assert_eq!(back.payload(&b).unwrap(), pixels.as_slice());
    }

    const OLDER: EraId = EraId::Infiltration;

    /// An indoor cell in the older layout starts with its flags, then its id, and pads after an
    /// odd surface list and after the visible cells.
    #[test]
    fn an_older_indoor_cell_pads_after_its_surfaces_and_visible_cells() {
        let cell = EnvCell {
            id: DataId(0x0123_0100),
            flags: 2,
            cell_id_repeat: 0x0123_0100,
            surfaces: vec![
                DataId(0x0800_0010),
                DataId(0x0800_0011),
                DataId(0x0800_0012),
            ],
            environment: DataId(0x0D00_0170),
            cell_struct: 1,
            frame: frame(4.0),
            portals: vec![CellPortal {
                flags: 0,
                polygon_id: 3,
                other_cell_id: 0x0101,
                other_portal_id: 0,
            }],
            visible_cells: vec![0x0101],
            static_objects: vec![ObjectEntry {
                id: DataId(0x0200_0001),
                frame: frame(1.0),
            }],
            restriction_obj: None,
        };
        let b = cell.encode_for(OLDER).unwrap();
        assert_eq!(&b[..8], [2, 0, 0, 0, 0x00, 0x01, 0x23, 0x01]);
        // Three surfaces end at 18; the environment starts at 20.
        assert_eq!(&b[18..22], [0, 0, 0x70, 0x01]);
        assert_eq!(b.len() % 4, 0);
        let back = EnvCell::decode_payload_in(ContainerEra::Classic, cell.id, &b).unwrap();
        assert_eq!(back, cell);
        assert_eq!(cell.encode_for(EraId::Eor).unwrap(), cell.encode());
    }

    /// A surface in the older layout carries its id in front.
    #[test]
    fn an_older_surface_carries_its_id() {
        let s = Surface {
            surface_type: 2,
            orig_texture_id: Some(DataId(0x0500_1234)),
            orig_palette_id: Some(DataId(0)),
            color_value: None,
            translucency: 0.0,
            luminosity: 0.0,
            diffuse: 1.0,
        };
        let id = DataId(0x0800_0042);
        let b = s.encode_for(OLDER, id).unwrap();
        assert_eq!(&b[..4], &id.raw().to_le_bytes());
        assert_eq!(&b[4..], s.encode().as_slice());
        assert_eq!(
            Surface::decode_payload_in(ContainerEra::Classic, id, &b).unwrap(),
            s
        );
    }

    /// An older image is three bytes a pixel and nothing else; an older image texture holds its
    /// pixels, in one of its own types, padded to four bytes; a later image texture, which names
    /// its images, and a picture in a later format are refused there.
    #[test]
    fn older_pictures_hold_their_pixels_and_later_forms_are_refused() {
        let rgb: Vec<u8> = (0..27u8).collect();
        let image = RenderSurface {
            id: DataId(0x0600_2000),
            data_category: 0,
            width: 3,
            height: 3,
            format: PFID_CUSTOM_B8G8R8,
            image_size: 27,
            data_offset: 12,
            default_palette_id: None,
        };
        let b = image.encode_for(OLDER, &rgb).unwrap();
        assert_eq!(b.len(), 12 + 27);
        let back = RenderSurface::decode_payload_in(ContainerEra::Classic, image.id, &b).unwrap();
        assert_eq!(back, image);
        assert!(
            image.encode_for(OLDER, &rgb[1..]).is_err(),
            "a short picture"
        );

        // A 16-bit picture with alpha (type 4), three by three: 18 bytes, padded to 20.
        let texture = RenderSurface {
            id: DataId(0x0500_3000),
            format: 26,
            image_size: 18,
            data_offset: 16,
            ..image.clone()
        };
        let px: Vec<u8> = (0..18u8).collect();
        let b = texture.encode_texture_for(OLDER, &px).unwrap();
        assert_eq!(&b[4..8], &4u32.to_le_bytes(), "the type of A4R4G4B4");
        assert_eq!(b.len(), 16 + 20);
        let back = RenderSurface::from_classic_texture(texture.id, &b).unwrap();
        assert_eq!(back, texture);
        assert_eq!(back.payload(&b).unwrap(), px.as_slice());
        assert!(texture.encode_texture_for(EraId::Eor, &px).is_err());

        let later = SurfaceTexture {
            id: DataId(0x0500_3000),
            data_category: 0,
            unknown_byte: 2,
            source_levels: vec![DataId(0x0600_2000)],
        };
        assert!(later.encode_for(OLDER).is_err());
        assert_eq!(later.encode_for(EraId::Eor).unwrap(), later.encode());
        let argb = RenderSurface {
            format: 21,
            ..image
        };
        assert!(argb.encode_for(OLDER, &[0; 36]).is_err());
    }

    /// A character-creation table of a world's own, with two starter areas and a heritage that
    /// offers them, reads back as written.
    #[test]
    fn a_world_s_own_creation_table_reads_back() {
        use crate::tables::{
            CharGenTemplate, EyeStrip, HairStyle, HeritageGroup, StarterArea, SubPalette,
        };
        use dereth_primitives::{CellId, Position};
        let desc = ObjDesc {
            version: 0x11,
            palette: Some(DataId(0x0400_007E)),
            subpalettes: vec![SubPalette {
                subpalette: DataId(0x0400_1234),
                offset: 24,
                num_colors: 256 * 8,
            }],
            texture_changes: vec![(3, DataId(0x0500_0001), DataId(0x0501_8000))],
            anim_part_changes: vec![(9, DataId(0x0100_9000))],
        };
        let sex = SexCg {
            naming_help: None,
            name: "Female".into(),
            scale: 100,
            setup: DataId(0x0200_0001),
            sound_table: DataId(0x2000_0001),
            icon: 0x0600_1000,
            base_palette: DataId(0x0400_0001),
            skin_palset: DataId(0x0F00_0001),
            physics_table: DataId(0x3400_0001),
            motion_table: DataId(0x0900_0001),
            combat_table: DataId(0x3000_0001),
            base_objdesc: desc.clone(),
            hair_colors: vec![1, 2],
            hair_styles: vec![HairStyle {
                icon: 7,
                bald: 1,
                alternate_setup: DataId(0x0200_0002),
                objdesc: desc.clone(),
            }],
            eye_colors: vec![3],
            eye_strips: vec![EyeStrip {
                icon: 8,
                icon_bald: 9,
                objdesc: desc.clone(),
                objdesc_bald: ObjDesc {
                    subpalettes: Vec::new(),
                    palette: None,
                    ..desc.clone()
                },
            }],
            nose_strips: vec![(10, desc.clone())],
            mouth_strips: vec![(11, desc.clone())],
            headgear: vec![GearItem {
                name: "Cap".into(),
                clothing_table: DataId(0x1000_0001),
                weenie_default: 44,
            }],
            shirts: Vec::new(),
            pants: Vec::new(),
            footwear: Vec::new(),
            clothing_colors: vec![5, 6, 7],
        };
        let at = |cell: u32, x: f32| Position::new(CellId(cell), frame(x));
        let cg = CharGen {
            help_strings: Vec::new(),
            id: DataId(0x0E00_0002),
            second_data_id: DataId(0),
            starter_areas: vec![
                StarterArea {
                    name: "Kehan".into(),
                    locations: vec![at(0x5C8D_0021, 12.0)],
                },
                StarterArea {
                    name: "Caf\u{e9} Shore".into(),
                    locations: vec![at(0x1234_0001, 3.0), at(0x1234_0002, 27.5)],
                },
            ],
            hg_table_marker: 1,
            heritage_order: vec![7],
            heritage_groups: std::collections::BTreeMap::from([(
                7,
                HeritageGroup {
                    description: None,
                    name: "Aluvian".into(),
                    icon: 0x0600_2000,
                    setup: DataId(0x0200_0003),
                    environment_setup: DataId(0x0200_0004),
                    attribute_credits: 330,
                    skill_credits: 50,
                    primary_start_areas: vec![0],
                    secondary_start_areas: vec![1],
                    skills: vec![(6, 4, 8), (0x30, -1, 2)],
                    templates: vec![CharGenTemplate {
                        name: "Custom".into(),
                        icon: 1,
                        title: 2,
                        attributes: [10, 20, 30, 40, 50, 60],
                        normal_skills: vec![1],
                        primary_skills: vec![2, 3],
                    }],
                    sex_order: vec![2],
                    template_presentations: std::collections::BTreeMap::new(),
                    sex_table_marker: 1,
                    sexes: std::collections::BTreeMap::from([(2, sex)]),
                },
            )]),
        };
        let b = cg.encode();
        assert_eq!(CharGen::decode_payload(cg.id, &b).unwrap(), cg);
    }

    /// A small region: names of odd lengths, a sky of one day with two objects and two times, one
    /// sound description, one scene description and one terrain type.
    fn small_region() -> Region {
        use crate::region::*;
        let object = |begin: f32, gfx: u32| SkyObject {
            begin_time: begin,
            end_time: begin + 0.5,
            begin_angle: -30.0,
            end_angle: 210.0,
            tex_velocity: (0.01, -0.02),
            default_gfx_object: DataId(gfx),
            default_pes_object: DataId(0x3300_0001),
            properties: 5,
        };
        let time = |begin: f32, transparent: f32| SkyTime {
            begin,
            dir_bright: 0.65,
            dir_heading: 90.0,
            dir_pitch: 30.0,
            dir_color: 0x00FF_EECC,
            amb_bright: 0.25,
            amb_color: 0xFF80_8080,
            min_world_fog: -50.0,
            max_world_fog: 1500.0,
            world_fog_color: 0xFF40_5060,
            world_fog: 1,
            sky_obj_replace: vec![SkyObjectReplace {
                object_index: 1,
                gfx_obj_id: DataId(0),
                rotate: 270.0,
                transparent,
                luminosity: 100.0,
                max_bright: -1.0,
            }],
        };
        Region {
            id: DataId(0x1300_0000),
            region_number: 1,
            version: 3,
            region_name: "Odd".into(),
            land_defs: LandDefs {
                num_block_length: 255,
                num_block_width: 255,
                square_length: 24.0,
                lblock_length: 8,
                vertex_per_cell: 3,
                max_obj_height: 200.0,
                sky_height: 1000.0,
                road_width: 5.0,
                land_height_table: (0..256u16).map(|i| f32::from(i) * 2.0).collect(),
            },
            game_time: GameTime {
                zero_time_of_year: 3600.5,
                zero_year: 10,
                day_length: 7620.0,
                days_per_year: 360,
                year_spec: "PY".into(),
                times_of_day: vec![TimeOfDay {
                    begin: 0.25,
                    is_night: 0,
                    name: "Dawnsong".into(),
                }],
                days_of_the_week: vec!["Snowreap".into(), "Morn".into()],
                seasons: vec![Season {
                    begin: 0,
                    name: "Spring".into(),
                }],
            },
            parts_mask: 0x21B,
            sky_info: Some(SkyInfo {
                tick_size: 1.0,
                light_tick_size: 30.0,
                day_groups: vec![SkyDayPreset {
                    chance_of_occur: 6.0,
                    day_name: "Clear".into(),
                    sky_objects: vec![object(0.0, 0x0200_0001), object(0.25, 0x0100_0002)],
                    sky_time: vec![time(0.0, 100.0), time(0.5, 0.0)],
                }],
            }),
            sound_info: Some(vec![SoundDesc {
                stb_id: DataId(0x2000_0001),
                ambient_sounds: vec![AmbientSound {
                    stype: 3,
                    volume: 0.5,
                    base_chance: 0.1,
                    min_rate: 2.0,
                    max_rate: 9.0,
                }],
            }]),
            scene_info: Some(vec![SceneDesc {
                stb_index: -1,
                scenes: vec![DataId(0x1200_0001)],
            }]),
            terrain_types: vec![TerrainType {
                terrain_name: "Grassland".into(),
                terrain_color: 0x0022_AA22,
                scene_types: vec![0, 1, 2],
            }],
            land_surf: LandSurf {
                surf_type: 0,
                tex_merge: Some(TexMerge {
                    base_tex_size: 512,
                    corner_terrain_maps: vec![CodeTexture {
                        code: 1,
                        tex_gid: DataId(0x0500_0001),
                    }],
                    side_terrain_maps: Vec::new(),
                    road_maps: vec![CodeTexture {
                        code: 5,
                        tex_gid: DataId(0x0500_0002),
                    }],
                    roads_across_cells: false,
                    terrain_desc: Vec::new(),
                }),
                pal_shift: None,
            },
            region_misc: Some(RegionMisc {
                version: 1,
                game_map: DataId(0x0600_127D),
                autotest_map: DataId(0),
                autotest_map_size: 0,
                clear_cell: DataId(0),
                clear_monster: DataId(0),
            }),
        }
    }

    #[test]
    fn a_region_reads_back_as_written() {
        let r = small_region();
        let b = r.encode().unwrap();
        assert!(b.len().is_multiple_of(4));
        assert_eq!(Region::decode_payload(r.id, &b).unwrap(), r);
    }

    /// A finer land's region says in one bit of its parts mask that its roads are laid across the
    /// land cell; a region without the bit, as every retail one is and every finer land made
    /// before it, says they are not, and every other field reads the same.
    #[test]
    fn a_region_says_whether_its_roads_are_laid_across_its_land_cells() {
        use crate::region::{parts_mask_at, ROADS_ACROSS_CELLS};
        let without = small_region();
        let mut bytes = without.encode().unwrap();
        let at = parts_mask_at(&bytes).unwrap();
        assert_eq!(bytes[at..at + 4], without.parts_mask.to_le_bytes());
        bytes[at..at + 4].copy_from_slice(&(without.parts_mask | ROADS_ACROSS_CELLS).to_le_bytes());
        let with = Region::decode_payload(without.id, &bytes).unwrap();
        assert_eq!(with.encode().unwrap(), bytes);
        let mut want = without;
        want.parts_mask |= ROADS_ACROSS_CELLS;
        want.land_surf
            .tex_merge
            .as_mut()
            .unwrap()
            .roads_across_cells = true;
        assert_eq!(with, want);
        assert_eq!(parts_mask_at(&bytes[..at]), None, "cut short before it");
    }

    #[test]
    fn a_region_string_is_its_length_its_bytes_and_padding_to_four() {
        let b = small_region().encode().unwrap();
        // id, number, version, then the name.
        assert_eq!(&b[12..14], &3u16.to_le_bytes());
        assert_eq!(&b[14..17], b"Odd");
        assert_eq!(b[17..20], [0, 0, 0]);
        assert_eq!(
            &b[20..24],
            &255u32.to_le_bytes(),
            "the land definitions follow"
        );
    }

    #[test]
    fn a_region_with_a_palette_shift_land_surface_is_refused() {
        let mut r = small_region();
        r.land_surf = crate::region::LandSurf {
            surf_type: 1,
            tex_merge: None,
            pal_shift: Some(crate::region::PalShift {
                textures: Vec::new(),
            }),
        };
        assert!(r.encode().is_err());
    }
    /// A contract table of a world's own reads back as written: each contract's strings, its id
    /// and its three places.
    #[test]
    fn a_world_s_own_contract_table_reads_back() {
        use crate::tables::Contract;
        use dereth_primitives::{CellId, Position};
        let at = |cell: u32, x: f32| Position::new(CellId(cell), frame(x));
        let contract = |id: u32, name: &str| Contract {
            version: 0,
            contract_id: id,
            strings: [
                name.into(),
                "Kill ten beetles in the fields.".into(),
                "%d of 10 killed".into(),
                "Orrin Dask".into(),
                "".into(),
                "".into(),
                "kill_beetle".into(),
                "".into(),
                "kill_beetle".into(),
                "".into(),
                "beetle_wait".into(),
            ],
            location_npc_start: at(0x7697_0030, 12.0),
            location_npc_end: Position::new(CellId(0), Frame::default()),
            location_quest_area: at(0x7797_0001, 3.5),
        };
        let t = ContractTable {
            id: DataId(0x0E00_001D),
            buckets: 4096,
            contracts: std::collections::BTreeMap::from([
                (2811, contract(2811, "Beetles of Kehan")),
                (7, contract(7, "Caf\u{e9} Rats")),
            ]),
        };
        let bytes = t.encode();
        assert_eq!(bytes.len() % 4, 0);
        let back = ContractTable::decode_payload(DataId(0x0E00_001D), &bytes).unwrap();
        assert_eq!(back, t);
        assert_eq!(t.encode_for(EraId::NewDereth).unwrap(), bytes);
        assert!(t.encode_for(EraId::Infiltration).is_err());
    }
}
